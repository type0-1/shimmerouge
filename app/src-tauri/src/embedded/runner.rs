//! The emulator thread: one dedicated OS thread that owns the embedded
//! melonDS instance and nothing else.
//!
//! # Why a thread and not a Tauri async task
//!
//! [`melonds_sys::Emulator`] is `Send` but deliberately **not** `Sync`:
//! melonDS stamps a `thread_local NDS* Current` at the top of every
//! `RunFrame`, so frames may be driven from a thread other than the one that
//! constructed the instance, but two threads must never touch one instance at
//! once. A plain owned-by-one-thread loop makes that unrepresentable. It also
//! keeps a 16ms blocking workload off Tauri's async runtime, which would
//! otherwise have its worker occupied ~100% of the time.
//!
//! # Shape of the design
//!
//! Three channels of communication, each chosen for what it is good at:
//!
//! * **Mode knobs** (`paused`, `speed`) live in atomics on [`EmuShared`]. They
//!   have no ordering requirement relative to anything else -- "go faster" is
//!   true from whenever the thread next notices -- so a channel round-trip
//!   would be pure overhead.
//! * **Ordered work** (load a ROM, set the key mask, touch the screen, read
//!   memory) goes over an `mpsc` channel, because it *does* have to interleave
//!   with frames in a defined order. A key mask that landed one frame late is
//!   a dropped input.
//! * **The framebuffer** is published into a double buffer under a mutex held
//!   only for a `mem::swap`. Production never blocks on presentation:
//!   dropping a frame when the UI is slow is correct, stalling emulation is
//!   not.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::audio::AudioOutput;
use melonds_sys::{
    Bgr555, Config, Emulator, Engine, Keys, LogLevel, MDS_PALETTE_SIZE, MDS_SCREEN_HEIGHT,
    MDS_SCREEN_WIDTH, PALETTE_BANK_BYTES, PALETTE_BANK_COLORS, SCREEN_PIXELS,
};

// ---------------------------------------------------------------------------
// Frame geometry
// ---------------------------------------------------------------------------

/// The DS's real vertical refresh. **Not 60** -- a DS frame is 355*263 dot
/// clocks at 33.513982 MHz, which comes out at 59.8261 Hz. Pacing at a round
/// 60 drifts about one frame every four seconds, which is visible as a
/// periodic hitch in scrolling and as audio cadence drift.
pub const DS_FRAME_RATE: f64 = 59.8261;

/// Published frames stack the two screens vertically into one image, so the
/// frontend uploads a single `ImageData` instead of two.
pub const FRAME_WIDTH: usize = MDS_SCREEN_WIDTH;
pub const FRAME_HEIGHT: usize = MDS_SCREEN_HEIGHT * 2;
pub const FRAME_BYTES: usize = FRAME_WIDTH * FRAME_HEIGHT * 4;

/// Bytes the [`EmuShared::encode_frame`] header occupies ahead of the pixels.
pub const FRAME_HEADER_BYTES: usize = 16;
const MAX_RAM_BATCH_REGIONS: usize = 8;
const MAX_RAM_BATCH_BYTES: u32 = 8192;

/// How long the thread blocks waiting for a command when there is nothing to
/// emulate. Short enough that `emu_start` feels instant, long enough that an
/// idle emulator window costs nothing.
const IDLE_POLL: Duration = Duration::from_millis(16);

/// A hitch longer than this many frames is treated as a clock discontinuity
/// (the machine slept, the thread was descheduled) and the deadline is reset
/// instead of trying to catch up. Without this, one stall turns into a
/// permanent fast-forward as the loop works off accumulated debt.
const RESYNC_AFTER_FRAMES: u32 = 4;

// ---------------------------------------------------------------------------
// Shared state
// ---------------------------------------------------------------------------

struct FrameSlot {
    /// Monotonically increasing; the frontend passes the last value it drew
    /// back in so an unchanged frame costs an empty response instead of 384KB.
    seq: u64,
    bytes: Vec<u8>,
}

/// Everything readable from outside the emulator thread.
pub struct EmuShared {
    frame: Mutex<FrameSlot>,
    /// Mirror of `seq` for lock-free polling.
    seq: AtomicU64,
    frame_count: AtomicU32,
    /// Measured frames per second x100, so it fits an atomic without float.
    fps_centi: AtomicU32,
    /// Requested speed x100. 100 = realtime, 0 = as fast as the core goes.
    speed_centi: AtomicU32,
    paused: AtomicBool,
    rom_loaded: AtomicBool,
    /// False once the thread has exited for any reason.
    alive: AtomicBool,
    game_code: Mutex<String>,
    rom_path: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
}

impl EmuShared {
    fn new() -> Self {
        EmuShared {
            frame: Mutex::new(FrameSlot {
                seq: 0,
                bytes: vec![0u8; FRAME_BYTES],
            }),
            seq: AtomicU64::new(0),
            frame_count: AtomicU32::new(0),
            fps_centi: AtomicU32::new(0),
            speed_centi: AtomicU32::new(100),
            paused: AtomicBool::new(false),
            rom_loaded: AtomicBool::new(false),
            alive: AtomicBool::new(true),
            game_code: Mutex::new(String::new()),
            rom_path: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }

    pub fn seq(&self) -> u64 {
        self.seq.load(Ordering::Acquire)
    }

    pub fn frame_count(&self) -> u32 {
        self.frame_count.load(Ordering::Relaxed)
    }

    pub fn fps(&self) -> f32 {
        self.fps_centi.load(Ordering::Relaxed) as f32 / 100.0
    }

    pub fn speed(&self) -> f32 {
        self.speed_centi.load(Ordering::Relaxed) as f32 / 100.0
    }

    pub fn set_speed(&self, speed: f32) {
        let clamped = if speed <= 0.0 {
            0.0
        } else {
            speed.clamp(0.05, 16.0)
        };
        self.speed_centi
            .store((clamped * 100.0) as u32, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn rom_loaded(&self) -> bool {
        self.rom_loaded.load(Ordering::Acquire)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    pub fn game_code(&self) -> String {
        self.game_code.lock().unwrap().clone()
    }

    pub fn rom_path(&self) -> Option<String> {
        self.rom_path.lock().unwrap().clone()
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().unwrap().clone()
    }

    fn set_error(&self, message: impl Into<String>) {
        *self.last_error.lock().unwrap() = Some(message.into());
    }

    fn clear_error(&self) {
        *self.last_error.lock().unwrap() = None;
    }

    /// Serialises the latest frame for the IPC transport:
    ///
    /// ```text
    /// 0..8    u64 LE  sequence number of this frame
    /// 8..12   u32 LE  width  in pixels
    /// 12..16  u32 LE  height in pixels
    /// 16..    RGBA8888, top screen then bottom screen -- omitted entirely
    ///         when the caller already has this sequence number
    /// ```
    ///
    /// The header is always present so a caller that is up to date still
    /// learns the current sequence number (and therefore that the emulator is
    /// alive but idle) from a 16-byte reply rather than 384KB.
    pub fn encode_frame(&self, since_seq: u64) -> Vec<u8> {
        let slot = self.frame.lock().unwrap();
        let fresh = slot.seq != since_seq;
        let mut out =
            Vec::with_capacity(FRAME_HEADER_BYTES + if fresh { slot.bytes.len() } else { 0 });
        out.extend_from_slice(&slot.seq.to_le_bytes());
        out.extend_from_slice(&(FRAME_WIDTH as u32).to_le_bytes());
        out.extend_from_slice(&(FRAME_HEIGHT as u32).to_le_bytes());
        if fresh {
            out.extend_from_slice(&slot.bytes);
        }
        out
    }

    /// Copies the latest frame out as bare RGBA, for tests and for writing a
    /// PNG/PPM to disk.
    pub fn frame_rgba(&self) -> (u64, Vec<u8>) {
        let slot = self.frame.lock().unwrap();
        (slot.seq, slot.bytes.clone())
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// A standing palette rewrite, reapplied immediately before every frame.
///
/// Reapplying per-frame rather than once is the conservative default: the game
/// does its own palette DMA (fades, battle flashes), and anything it writes
/// would otherwise silently undo a recolor. See `docs/MELONDS_EMBEDDING.md`
/// for the measured churn rate that decides whether this is necessary.
#[derive(Debug, Clone)]
pub struct PaletteOverride {
    pub engine: Engine,
    pub bank: u8,
    pub colors: [Bgr555; PALETTE_BANK_COLORS],
}

/// What the emulator thread was asked to do, in order.
pub enum EmuCommand {
    LoadRom {
        rom: PathBuf,
        save: Option<PathBuf>,
        /// Whether the thread should be paused once the ROM is up.
        ///
        /// Set by the thread itself as part of handling this command, not by
        /// the caller afterwards -- otherwise the loop gets to run an
        /// unpredictable handful of frames in the gap between `load_rom`
        /// returning and a `set_paused(true)` landing, which is fatal to any
        /// experiment that compares two instances frame for frame.
        start_paused: bool,
        reply: Sender<Result<String, String>>,
    },
    SetKeys(Keys),
    Touch {
        x: u16,
        y: u16,
    },
    ReleaseTouch,
    /// Advance exactly `frames` frames even while paused, for frame-stepping.
    Step {
        frames: u32,
        reply: Sender<u32>,
    },
    SetPaletteOverride(Option<PaletteOverride>),
    /// Flood all 2KB of `GPU::Palette` with one colour. The visual smoke test
    /// from `examples/palette_recolor_proof.rs`, exposed so it can be fired at
    /// the live window.
    FloodPalette(Option<Bgr555>),
    ReadMainRam {
        addr: u32,
        len: u32,
        reply: Sender<Result<Vec<u8>, String>>,
    },
    ReadMainRamBatch {
        regions: Vec<(u32, u32)>,
        reply: Sender<Result<Vec<Vec<u8>>, String>>,
    },
    /// Reads `GPU::Palette`. Needed from outside the thread to verify that a
    /// cleared override really put the original bytes back.
    ReadPalette {
        offset: u32,
        len: u32,
        reply: Sender<Result<Vec<u8>, String>>,
    },
    Probe {
        sample_frames: u32,
        reply: Sender<GpuProbe>,
    },
    FlushSave {
        reply: Sender<Result<(), String>>,
    },
    Shutdown,
}

/// A snapshot of the 2D GPU state that decides whether the recolor mechanism
/// applies at this moment, plus the per-frame palette churn measured over a
/// short sample.
#[derive(Debug, Default, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuProbe {
    pub frame: u32,
    pub dispcnt_a: u32,
    pub dispcnt_b: u32,
    /// `DISPCNT` bit 31. When set, 4bpp OBJ bank indices do not apply and the
    /// recolor target moves from `GPU::Palette` into VRAM.
    pub obj_extpal_a: bool,
    pub obj_extpal_b: bool,
    /// `DISPCNT` bit 30, the BG equivalent. Reported for context.
    pub bg_extpal_a: bool,
    pub bg_extpal_b: bool,
    /// `DISPCNT` bit 12.
    pub obj_enabled_a: bool,
    pub obj_enabled_b: bool,
    pub sample_frames: u32,
    /// Bytes of the full 2KB `GPU::Palette` the game itself rewrote, summed
    /// over the sample (so divide by `sample_frames` for a per-frame rate).
    pub palette_churn_bytes: u64,
    /// The same, counting only engine A's OBJ block (`0x200..0x400`) -- the
    /// 512 bytes a sprite recolor actually competes for.
    pub obj_a_churn_bytes: u64,
    /// Highest single-frame churn seen in the sample, since an average hides
    /// a once-per-second full-palette rewrite.
    pub peak_frame_churn_bytes: u32,
    pub active_sprites_a: usize,
    pub active_sprites_b: usize,
    /// Palette banks used by 64x64 4bpp sprites on engine A -- the shape a
    /// Pokemon battle sprite is assembled from, so the recolor candidates.
    pub large_4bpp_banks_a: Vec<u8>,
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------
// Handle
// ---------------------------------------------------------------------------

/// The outside world's view of the emulator thread. Cloneable, `Send + Sync`,
/// and safe to hold in Tauri's managed state.
pub struct EmuRunner {
    shared: Arc<EmuShared>,
    tx: Sender<EmuCommand>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl EmuRunner {
    /// Spawns the emulator thread. The thread starts with no ROM: it idles
    /// until [`Self::load_rom`] arrives, so creating a runner is cheap and
    /// cannot fail.
    pub fn spawn(config: Config) -> Arc<Self> {
        let shared = Arc::new(EmuShared::new());
        let (tx, rx) = channel();
        let thread_shared = Arc::clone(&shared);
        let join = std::thread::Builder::new()
            .name("shimmerogue-emu".into())
            .spawn(move || {
                emu_thread(thread_shared, rx, config);
            })
            .expect("spawning the emulator thread");

        Arc::new(EmuRunner {
            shared,
            tx,
            join: Mutex::new(Some(join)),
        })
    }

    pub fn shared(&self) -> &Arc<EmuShared> {
        &self.shared
    }

    fn send(&self, cmd: EmuCommand) -> Result<(), String> {
        self.tx
            .send(cmd)
            .map_err(|_| "the emulator thread is gone".to_string())
    }

    /// Sends a command that expects a reply and waits for it, bounded so a
    /// wedged emulator thread can never hang a Tauri command handler.
    fn request<T>(
        &self,
        make: impl FnOnce(Sender<T>) -> EmuCommand,
        timeout: Duration,
    ) -> Result<T, String> {
        let (reply_tx, reply_rx) = channel();
        self.send(make(reply_tx))?;
        reply_rx
            .recv_timeout(timeout)
            .map_err(|e| format!("the emulator thread did not answer: {e}"))
    }

    /// Boots a ROM and starts running it.
    pub fn load_rom(&self, rom: PathBuf, save: Option<PathBuf>) -> Result<String, String> {
        self.load_rom_inner(rom, save, false)
    }

    /// Boots a ROM but leaves the thread paused, so the caller drives it with
    /// [`Self::step`] instead. This is what makes frame-exact experiments
    /// possible: the pause is applied by the emulator thread as part of
    /// booting, so not a single frame slips through first.
    pub fn load_rom_paused(&self, rom: PathBuf, save: Option<PathBuf>) -> Result<String, String> {
        self.load_rom_inner(rom, save, true)
    }

    fn load_rom_inner(
        &self,
        rom: PathBuf,
        save: Option<PathBuf>,
        start_paused: bool,
    ) -> Result<String, String> {
        // Loading copies the whole cart image and boots; 60s is generous
        // rather than tight, because a cold page cache on a 512MB dump is
        // slow and timing out here would look like a crash.
        self.request(
            |reply| EmuCommand::LoadRom {
                rom,
                save,
                start_paused,
                reply,
            },
            Duration::from_secs(60),
        )?
    }

    pub fn set_keys(&self, keys: Keys) -> Result<(), String> {
        self.send(EmuCommand::SetKeys(keys))
    }

    pub fn touch(&self, x: u16, y: u16) -> Result<(), String> {
        self.send(EmuCommand::Touch { x, y })
    }

    pub fn release_touch(&self) -> Result<(), String> {
        self.send(EmuCommand::ReleaseTouch)
    }

    pub fn step(&self, frames: u32) -> Result<u32, String> {
        // Stepping runs frames back to back with no pacing, so a big request
        // is still fast -- but scale the budget with it anyway.
        let timeout = Duration::from_secs(10) + Duration::from_millis(frames as u64 * 5);
        self.request(|reply| EmuCommand::Step { frames, reply }, timeout)
    }

    pub fn set_palette_override(&self, over: Option<PaletteOverride>) -> Result<(), String> {
        self.send(EmuCommand::SetPaletteOverride(over))
    }

    pub fn flood_palette(&self, color: Option<Bgr555>) -> Result<(), String> {
        self.send(EmuCommand::FloodPalette(color))
    }

    pub fn read_main_ram(&self, addr: u32, len: u32) -> Result<Vec<u8>, String> {
        self.request(
            |reply| EmuCommand::ReadMainRam { addr, len, reply },
            Duration::from_secs(5),
        )?
    }

    pub fn read_main_ram_batch(&self, regions: &[(u32, u32)]) -> Result<Vec<Vec<u8>>, String> {
        validate_ram_batch(regions)?;
        self.request(
            |reply| EmuCommand::ReadMainRamBatch {
                regions: regions.to_vec(),
                reply,
            },
            Duration::from_secs(5),
        )?
    }

    pub fn read_palette(&self, offset: u32, len: u32) -> Result<Vec<u8>, String> {
        self.request(
            |reply| EmuCommand::ReadPalette { offset, len, reply },
            Duration::from_secs(5),
        )?
    }

    pub fn probe(&self, sample_frames: u32) -> Result<GpuProbe, String> {
        let timeout = Duration::from_secs(10) + Duration::from_millis(sample_frames as u64 * 5);
        self.request(
            |reply| EmuCommand::Probe {
                sample_frames,
                reply,
            },
            timeout,
        )
    }

    pub fn flush_save(&self) -> Result<(), String> {
        self.request(
            |reply| EmuCommand::FlushSave { reply },
            Duration::from_secs(30),
        )?
    }

    /// Asks the thread to stop and waits for it. Idempotent.
    pub fn shutdown(&self) {
        let _ = self.send(EmuCommand::Shutdown);
        if let Some(handle) = self.join.lock().unwrap().take() {
            let _ = handle.join();
        }
    }
}

// ---------------------------------------------------------------------------
// Frame pacing
// ---------------------------------------------------------------------------

/// Paces the loop against a monotonic deadline rather than sleeping a fixed
/// interval per frame. Sleeping `period` each time accumulates every
/// oversleep (macOS routinely overshoots `thread::sleep` by a millisecond or
/// more), which at 16.7ms per frame is a several-percent permanent slowdown.
/// Advancing an absolute deadline makes oversleep self-correcting.
struct FrameClock {
    next: Instant,
    period: Duration,
}

impl FrameClock {
    fn new() -> Self {
        FrameClock {
            next: Instant::now(),
            period: Duration::from_secs_f64(1.0 / DS_FRAME_RATE),
        }
    }

    fn resync(&mut self) {
        self.next = Instant::now();
    }

    /// Blocks until this frame's slot is up. `speed` of 0 means unlimited.
    fn pace(&mut self, speed: f32) {
        if speed <= 0.0 {
            self.next = Instant::now();
            return;
        }
        let period = self.period.div_f32(speed);
        self.next += period;
        let now = Instant::now();
        if self.next <= now {
            if now - self.next > period * RESYNC_AFTER_FRAMES {
                self.next = now;
            }
            return;
        }
        std::thread::sleep(self.next - now);
    }
}

/// Rolling frames-per-second measurement over a fixed wall-clock window.
struct FpsMeter {
    window_start: Instant,
    frames: u32,
}

impl FpsMeter {
    fn new() -> Self {
        FpsMeter {
            window_start: Instant::now(),
            frames: 0,
        }
    }

    /// Returns a new measurement once per window, `None` in between.
    fn tick(&mut self) -> Option<f32> {
        self.frames += 1;
        let elapsed = self.window_start.elapsed();
        if elapsed < Duration::from_millis(500) {
            return None;
        }
        let fps = self.frames as f32 / elapsed.as_secs_f32();
        self.window_start = Instant::now();
        self.frames = 0;
        Some(fps)
    }

    fn reset(&mut self) {
        self.window_start = Instant::now();
        self.frames = 0;
    }
}

// ---------------------------------------------------------------------------
// The thread itself
// ---------------------------------------------------------------------------

/// Mutable state the loop carries between iterations.
struct ThreadState {
    emu: Option<Emulator>,
    /// The back half of the frame double buffer. After publishing, this holds
    /// what used to be on screen; every pixel is rewritten next frame, so it
    /// is never read stale.
    scratch: Vec<u8>,
    keys: Keys,
    palette_override: Option<PaletteOverride>,
    flood: Option<Bgr555>,
    /// The palette as it was before a flood started.
    ///
    /// `GPU::Palette` is ordinary memory and the game does not necessarily
    /// rewrite it -- measured churn at the title screen is **zero** bytes per
    /// frame. So simply ceasing to flood does not bring the picture back; the
    /// screen stays whatever colour it was painted until the game happens to
    /// write the palette again, which may be never. Anything that overwrites
    /// the palette has to be able to put it back.
    flood_saved: Option<Vec<u8>>,
    /// The same, for the single-bank override: `(engine, bank, original)`.
    override_saved: Option<(Engine, u8, [Bgr555; PALETTE_BANK_COLORS])>,
    audio_scratch: Vec<i16>,
}

fn emu_thread(shared: Arc<EmuShared>, rx: Receiver<EmuCommand>, mut config: Config) {
    // The core logs hardware-quirk warnings constantly during normal play;
    // anything below Error is noise in a GUI app's stderr.
    melonds_sys::set_log_level(LogLevel::Error);

    let mut audio = match AudioOutput::new() {
        Ok(output) => {
            config.sample_rate = output.sample_rate();
            Some(output)
        }
        Err(error) => {
            eprintln!("game audio unavailable: {error}");
            None
        }
    };

    let mut state = ThreadState {
        emu: None,
        scratch: vec![0u8; FRAME_BYTES],
        keys: Keys::none(),
        palette_override: None,
        flood: None,
        flood_saved: None,
        override_saved: None,
        audio_scratch: vec![0; 4096],
    };
    let mut clock = FrameClock::new();
    let mut meter = FpsMeter::new();

    'outer: loop {
        // --- drain everything pending, in order ---------------------------
        loop {
            match rx.try_recv() {
                Ok(cmd) => {
                    if !handle_command(cmd, &mut state, &shared, &config, &mut audio) {
                        break 'outer;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break 'outer,
            }
        }

        let active = state.emu.is_some() && !shared.is_paused();
        if !active {
            // Idle: block for work rather than spinning a core at 60Hz doing
            // nothing. The timeout keeps pause/resume responsive without
            // needing to wake the thread explicitly.
            shared.fps_centi.store(0, Ordering::Relaxed);
            match rx.recv_timeout(IDLE_POLL) {
                Ok(cmd) => {
                    if !handle_command(cmd, &mut state, &shared, &config, &mut audio) {
                        break 'outer;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break 'outer,
            }
            clock.resync();
            meter.reset();
            continue;
        }

        let emu = state.emu.as_mut().expect("active implies a loaded ROM");

        // --- one frame ----------------------------------------------------
        if let Err(e) = emu.set_keys(state.keys) {
            shared.set_error(format!("setting keys: {e}"));
        }
        apply_palette_writes(emu, &state.flood, &state.palette_override, &shared);

        let lines = emu.run_frame();
        if lines == 0 {
            // The console stopped. Park rather than spin on a dead core.
            let reason = emu.stop_reason();
            shared.set_error(format!(
                "the emulated console stopped (Platform::StopReason {})",
                reason.map_or("unknown".to_string(), |r| r.to_string())
            ));
            shared.set_paused(true);
            continue;
        }
        drain_audio(
            emu,
            audio.as_mut(),
            &mut state.audio_scratch,
            shared.speed(),
        );

        shared
            .frame_count
            .store(emu.frame_count(), Ordering::Relaxed);
        publish_frame(emu, &mut state.scratch, &shared);

        if let Some(fps) = meter.tick() {
            shared
                .fps_centi
                .store((fps * 100.0) as u32, Ordering::Relaxed);
        }

        clock.pace(shared.speed());
    }

    // Best effort: commit any pending save before the instance drops. `Drop`
    // on the shim also flushes, but doing it here means an error is visible.
    if let Some(emu) = state.emu.as_mut()
        && let Err(e) = emu.flush_save()
    {
        shared.set_error(format!("flushing the save on shutdown: {e}"));
    }
    state.emu = None;
    shared.rom_loaded.store(false, Ordering::Release);
    shared.alive.store(false, Ordering::Release);
}

/// Returns `false` when the thread should exit.
fn handle_command(
    cmd: EmuCommand,
    state: &mut ThreadState,
    shared: &EmuShared,
    config: &Config,
    audio: &mut Option<AudioOutput>,
) -> bool {
    match cmd {
        EmuCommand::Shutdown => return false,

        EmuCommand::LoadRom {
            rom,
            save,
            start_paused,
            reply,
        } => {
            let result = load_rom(state, shared, config, &rom, save.as_deref());
            match &result {
                Ok(code) => {
                    shared.clear_error();
                    *shared.game_code.lock().unwrap() = code.clone();
                    *shared.rom_path.lock().unwrap() = Some(rom.display().to_string());
                    shared.rom_loaded.store(true, Ordering::Release);
                    shared.set_paused(start_paused);
                }
                Err(e) => {
                    shared.set_error(e.clone());
                    shared.rom_loaded.store(false, Ordering::Release);
                }
            }
            let _ = reply.send(result);
        }

        EmuCommand::SetKeys(keys) => state.keys = keys,

        EmuCommand::Touch { x, y } => {
            if let Some(emu) = state.emu.as_mut()
                && let Err(e) = emu.touch(x, y)
            {
                shared.set_error(format!("touch: {e}"));
            }
        }

        EmuCommand::ReleaseTouch => {
            if let Some(emu) = state.emu.as_mut()
                && let Err(e) = emu.release_touch()
            {
                shared.set_error(format!("release touch: {e}"));
            }
        }

        EmuCommand::Step { frames, reply } => {
            let mut ran = 0;
            if let Some(emu) = state.emu.as_mut() {
                for _ in 0..frames {
                    let _ = emu.set_keys(state.keys);
                    apply_palette_writes(emu, &state.flood, &state.palette_override, shared);
                    if emu.run_frame() == 0 {
                        break;
                    }
                    drain_audio(emu, audio.as_mut(), &mut state.audio_scratch, 0.0);
                    ran += 1;
                }
                shared
                    .frame_count
                    .store(emu.frame_count(), Ordering::Relaxed);
                publish_frame(emu, &mut state.scratch, shared);
            }
            let _ = reply.send(ran);
        }

        EmuCommand::SetPaletteOverride(over) => {
            if let Some(emu) = state.emu.as_mut() {
                // Put back whatever the outgoing override was painting over,
                // unless the incoming one targets the same bank (in which
                // case the saved copy is still the right one to keep).
                let keep = matches!(
                    (&state.override_saved, &over),
                    (Some((e, b, _)), Some(o)) if *e == o.engine && *b == o.bank
                );
                if !keep
                    && let Some((engine, bank, colors)) = state.override_saved.take()
                    && let Err(e) = emu.write_obj_palette_bank(engine, bank, &colors)
                {
                    shared.set_error(format!("restoring palette bank {bank}: {e}"));
                }
                if let Some(o) = &over
                    && state.override_saved.is_none()
                {
                    state.override_saved = emu
                        .obj_palette_bank(o.engine, o.bank)
                        .ok()
                        .map(|c| (o.engine, o.bank, c));
                }
            }
            state.palette_override = over;
        }

        EmuCommand::FloodPalette(color) => {
            if let Some(emu) = state.emu.as_mut() {
                match (state.flood.is_some(), color.is_some()) {
                    // Starting: snapshot before the first destructive write.
                    (false, true) => {
                        state.flood_saved = emu.palette(0, MDS_PALETTE_SIZE as u32).ok();
                    }
                    // Stopping: the game won't necessarily repaint, so we must.
                    (true, false) => {
                        if let Some(saved) = state.flood_saved.take()
                            && let Err(e) = emu.write_palette(0, &saved)
                        {
                            shared.set_error(format!("restoring the palette: {e}"));
                        }
                    }
                    _ => {}
                }
            }
            state.flood = color;
        }

        EmuCommand::ReadMainRam { addr, len, reply } => {
            let result = match state.emu.as_ref() {
                Some(emu) => emu.main_ram(addr, len).map_err(|e| e.to_string()),
                None => Err("no ROM loaded".to_string()),
            };
            let _ = reply.send(result);
        }

        EmuCommand::ReadMainRamBatch { regions, reply } => {
            let result = match state.emu.as_ref() {
                Some(emu) => regions
                    .into_iter()
                    .map(|(addr, len)| emu.main_ram(addr, len).map_err(|e| e.to_string()))
                    .collect(),
                None => Err("no ROM loaded".to_string()),
            };
            let _ = reply.send(result);
        }

        EmuCommand::ReadPalette { offset, len, reply } => {
            let result = match state.emu.as_ref() {
                Some(emu) => emu.palette(offset, len).map_err(|e| e.to_string()),
                None => Err("no ROM loaded".to_string()),
            };
            let _ = reply.send(result);
        }

        EmuCommand::Probe {
            sample_frames,
            reply,
        } => {
            let probe = match state.emu.as_mut() {
                Some(emu) => run_probe(emu, sample_frames, &mut state.audio_scratch),
                None => GpuProbe {
                    error: Some("no ROM loaded".into()),
                    ..Default::default()
                },
            };
            if let Some(emu) = state.emu.as_mut() {
                publish_frame(emu, &mut state.scratch, shared);
            }
            let _ = reply.send(probe);
        }

        EmuCommand::FlushSave { reply } => {
            let result = match state.emu.as_mut() {
                Some(emu) => emu.flush_save().map_err(|e| e.to_string()),
                None => Err("no ROM loaded".to_string()),
            };
            let _ = reply.send(result);
        }
    }
    true
}

fn validate_ram_batch(regions: &[(u32, u32)]) -> Result<(), String> {
    if regions.is_empty() || regions.len() > MAX_RAM_BATCH_REGIONS {
        return Err(format!(
            "RAM batch must contain 1..={MAX_RAM_BATCH_REGIONS} regions"
        ));
    }
    let total_bytes = regions.iter().try_fold(0u32, |total, (_, len)| {
        if *len == 0 || *len > 4096 {
            return None;
        }
        total.checked_add(*len)
    });
    match total_bytes {
        Some(total) if total <= MAX_RAM_BATCH_BYTES => Ok(()),
        _ => Err(format!(
            "RAM batch regions must be 1..=4096 bytes each and total at most {MAX_RAM_BATCH_BYTES} bytes"
        )),
    }
}

fn drain_audio(
    emu: &mut Emulator,
    output: Option<&mut AudioOutput>,
    scratch: &mut [i16],
    speed: f32,
) {
    match emu.read_audio(scratch) {
        Ok(frames) => {
            if let Some(output) = output {
                output.push_pcm(&scratch[..frames * 2], speed);
            }
        }
        Err(error) => eprintln!("reading emulator audio: {error}"),
    }
}

fn load_rom(
    state: &mut ThreadState,
    shared: &EmuShared,
    config: &Config,
    rom: &std::path::Path,
    save: Option<&std::path::Path>,
) -> Result<String, String> {
    // Drop any previous instance first. Two live melonDS instances is fine in
    // principle, but holding the old one while building the new one doubles
    // peak memory for no reason.
    state.emu = None;
    shared.rom_loaded.store(false, Ordering::Release);

    let mut emu = Emulator::new(config).map_err(|e| format!("creating the emulated DS: {e}"))?;
    emu.load_rom_file(rom, save)
        .map_err(|e| format!("loading {}: {e}", rom.display()))?;
    emu.boot(rom.file_name().and_then(|n| n.to_str()))
        .map_err(|e| format!("direct boot: {e}"))?;
    let code = emu.game_code().unwrap_or_default();

    state.keys = Keys::none();
    state.flood = None;
    state.palette_override = None;
    // The snapshots belonged to the previous cart's palette; keeping them
    // would write one game's colours into another's.
    state.flood_saved = None;
    state.override_saved = None;
    state.emu = Some(emu);
    Ok(code)
}

/// Writes any standing palette overrides **immediately before** the frame
/// renders, so they are in place when `SoftRenderer2D::DrawSprites` runs for
/// this frame rather than the next one.
fn apply_palette_writes(
    emu: &mut Emulator,
    flood: &Option<Bgr555>,
    over: &Option<PaletteOverride>,
    shared: &EmuShared,
) {
    if let Some(color) = flood {
        let bytes: Vec<u8> = std::iter::repeat_n(color.0.to_le_bytes(), MDS_PALETTE_SIZE / 2)
            .flatten()
            .collect();
        if let Err(e) = emu.write_palette(0, &bytes) {
            shared.set_error(format!("flooding the palette: {e}"));
        }
    }
    if let Some(o) = over
        && let Err(e) = emu.write_obj_palette_bank(o.engine, o.bank, &o.colors)
    {
        shared.set_error(format!("applying the palette override: {e}"));
    }
}

/// Converts both screens into the shared RGBA buffer and swaps it in.
///
/// The conversion is done here rather than through `framebuffer_rgba()`
/// because that allocates a fresh 192KB `Vec` per screen per frame -- 23MB/s
/// of allocator churn at 60fps, for no benefit when there is already a
/// correctly-sized destination to write into.
fn publish_frame(emu: &Emulator, scratch: &mut Vec<u8>, shared: &EmuShared) {
    for screen in 0..2usize {
        let dst = &mut scratch[screen * SCREEN_PIXELS * 4..(screen + 1) * SCREEN_PIXELS * 4];
        match emu.framebuffer(screen) {
            Some(fb) => {
                // melonDS stores 0x00RRGGBB per pixel; unpacking from the u32
                // keeps this endian-independent.
                for (px, out) in fb.iter().zip(dst.as_chunks_mut::<4>().0) {
                    out[0] = (px >> 16) as u8;
                    out[1] = (px >> 8) as u8;
                    out[2] = *px as u8;
                    out[3] = 0xFF;
                }
            }
            // No framebuffer allocated yet. Blank it rather than leaving the
            // previous contents, which would look like a frozen screen.
            None => dst.fill(0),
        }
    }

    let mut slot = shared.frame.lock().unwrap();
    std::mem::swap(&mut slot.bytes, scratch);
    slot.seq += 1;
    shared.seq.store(slot.seq, Ordering::Release);
}

/// Samples the 2D GPU state and measures how much of `GPU::Palette` the game
/// rewrites per frame over `sample_frames` frames.
///
/// Runs the sample frames back to back with no pacing, so asking for a second
/// of game time costs a tens-of-milliseconds hitch rather than a second.
fn run_probe(emu: &mut Emulator, sample_frames: u32, audio_scratch: &mut [i16]) -> GpuProbe {
    let mut probe = GpuProbe {
        frame: emu.frame_count(),
        sample_frames,
        ..Default::default()
    };

    record_dispcnt(emu, &mut probe);

    if let Ok(sprites) = emu.active_sprites(Engine::A) {
        probe.active_sprites_a = sprites.len();
        let mut banks: Vec<u8> = sprites
            .iter()
            .filter(|s| !s.is_256_color() && s.size() == (64, 64))
            .map(|s| s.palette_bank())
            .collect();
        banks.sort_unstable();
        banks.dedup();
        probe.large_4bpp_banks_a = banks;
    }
    if let Ok(sprites) = emu.active_sprites(Engine::B) {
        probe.active_sprites_b = sprites.len();
    }

    // --- churn --------------------------------------------------------------
    let obj_a = Engine::A.obj_palette_base() as usize;
    let obj_a_end = obj_a + 0x200;
    let mut previous = match emu.palette(0, MDS_PALETTE_SIZE as u32) {
        Ok(p) => p,
        Err(e) => {
            probe.error = Some(e.to_string());
            return probe;
        }
    };
    for _ in 0..sample_frames {
        if emu.run_frame() == 0 {
            break;
        }
        drain_audio(emu, None, audio_scratch, 0.0);
        let current = match emu.palette(0, MDS_PALETTE_SIZE as u32) {
            Ok(p) => p,
            Err(e) => {
                probe.error = Some(e.to_string());
                break;
            }
        };
        let mut frame_churn = 0u32;
        for (i, (a, b)) in previous.iter().zip(&current).enumerate() {
            if a != b {
                frame_churn += 1;
                if (obj_a..obj_a_end).contains(&i) {
                    probe.obj_a_churn_bytes += 1;
                }
            }
        }
        probe.palette_churn_bytes += frame_churn as u64;
        probe.peak_frame_churn_bytes = probe.peak_frame_churn_bytes.max(frame_churn);
        previous = current;
    }

    // Re-read DISPCNT at the end of the sample: it is a per-frame-mutable
    // register and the state that matters is "during", not "just before".
    record_dispcnt(emu, &mut probe);
    probe.frame = emu.frame_count();
    probe
}

/// Reads both engines' `DISPCNT` and unpacks the bits the recolor decision
/// turns on.
fn record_dispcnt(emu: &Emulator, probe: &mut GpuProbe) {
    match emu.dispcnt(Engine::A) {
        Ok(d) => {
            probe.dispcnt_a = d;
            probe.obj_extpal_a = d & (1 << 31) != 0;
            probe.bg_extpal_a = d & (1 << 30) != 0;
            probe.obj_enabled_a = d & (1 << 12) != 0;
        }
        Err(e) => probe.error = Some(e.to_string()),
    }
    match emu.dispcnt(Engine::B) {
        Ok(d) => {
            probe.dispcnt_b = d;
            probe.obj_extpal_b = d & (1 << 31) != 0;
            probe.bg_extpal_b = d & (1 << 30) != 0;
            probe.obj_enabled_b = d & (1 << 12) != 0;
        }
        Err(e) => probe.error = Some(e.to_string()),
    }
}

/// Convenience for the recolor path: a bank where every entry is the same
/// colour. Entry 0 of a 4bpp OBJ palette is the transparent index and is never
/// drawn, so it is written only to keep round-trips exact.
pub fn solid_bank(color: Bgr555) -> [Bgr555; PALETTE_BANK_COLORS] {
    [color; PALETTE_BANK_COLORS]
}

const _: () = assert!(PALETTE_BANK_BYTES == PALETTE_BANK_COLORS * 2);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_geometry_matches_two_stacked_ds_screens() {
        assert_eq!(FRAME_WIDTH, 256);
        assert_eq!(FRAME_HEIGHT, 384);
        assert_eq!(FRAME_BYTES, 256 * 384 * 4);
        // Each screen's slice must land exactly on a screen boundary, or the
        // bottom screen would be drawn offset by a few rows.
        assert_eq!(SCREEN_PIXELS * 4 * 2, FRAME_BYTES);
    }

    #[test]
    fn ds_frame_rate_is_not_sixty() {
        // Paced at a round 60 the emulator drifts ~1 frame every 4 seconds.
        assert!((DS_FRAME_RATE - 59.8261).abs() < 1e-4);
        let period = Duration::from_secs_f64(1.0 / DS_FRAME_RATE);
        assert!(period.as_micros() > 16_700 && period.as_micros() < 16_720);
    }

    #[test]
    fn frame_header_layout_is_what_the_frontend_parses() {
        let shared = EmuShared::new();
        // Seq starts at 0, so asking "anything newer than 0?" at startup gets
        // a header-only reply: there genuinely is no frame yet.
        let empty = shared.encode_frame(0);
        assert_eq!(empty.len(), FRAME_HEADER_BYTES);
        assert_eq!(u64::from_le_bytes(empty[0..8].try_into().unwrap()), 0);
        assert_eq!(
            u32::from_le_bytes(empty[8..12].try_into().unwrap()),
            FRAME_WIDTH as u32
        );
        assert_eq!(
            u32::from_le_bytes(empty[12..16].try_into().unwrap()),
            FRAME_HEIGHT as u32
        );

        // Any other `since` value is treated as stale and gets the pixels.
        let full = shared.encode_frame(u64::MAX);
        assert_eq!(full.len(), FRAME_HEADER_BYTES + FRAME_BYTES);
    }

    #[test]
    fn publishing_swaps_buffers_rather_than_allocating() {
        // The double buffer's whole point: after a publish, the scratch Vec is
        // the *previous* frame's storage, reused in place. If this ever
        // regressed to a clone-per-frame it would be 23MB/s of allocation.
        let shared = EmuShared::new();
        let mut scratch = vec![0xABu8; FRAME_BYTES];
        let scratch_ptr = scratch.as_ptr();
        let published_before = shared.frame.lock().unwrap().bytes.as_ptr();

        {
            let mut slot = shared.frame.lock().unwrap();
            std::mem::swap(&mut slot.bytes, &mut scratch);
            slot.seq += 1;
        }

        assert_eq!(shared.frame.lock().unwrap().bytes.as_ptr(), scratch_ptr);
        assert_eq!(scratch.as_ptr(), published_before);
        assert_eq!(
            shared.seq.load(Ordering::Relaxed),
            0,
            "seq mirror lags until stored"
        );
        assert_eq!(shared.frame.lock().unwrap().seq, 1);
    }

    #[test]
    fn speed_zero_means_unlimited_and_anything_else_is_clamped() {
        let shared = EmuShared::new();
        assert_eq!(shared.speed(), 1.0);

        shared.set_speed(0.0);
        assert_eq!(shared.speed(), 0.0);

        shared.set_speed(4.0);
        assert_eq!(shared.speed(), 4.0);

        // Absurd values would make the clock meaningless; clamp instead.
        shared.set_speed(1000.0);
        assert_eq!(shared.speed(), 16.0);
        shared.set_speed(-5.0);
        assert_eq!(
            shared.speed(),
            0.0,
            "negative is read as unlimited, not as reverse"
        );
        shared.set_speed(0.0001);
        assert_eq!(shared.speed(), 0.05);
    }

    #[test]
    fn frame_clock_absorbs_oversleep_instead_of_accumulating_it() {
        let mut clock = FrameClock::new();
        let period = clock.period;
        let start = clock.next;

        // Three paced frames must advance the deadline by exactly three
        // periods, regardless of how long each sleep actually took.
        clock.pace(1.0);
        clock.pace(1.0);
        clock.pace(1.0);
        assert_eq!(clock.next, start + period * 3);
    }

    #[test]
    fn frame_clock_resyncs_after_a_long_stall_rather_than_fast_forwarding() {
        let mut clock = FrameClock::new();
        let period = clock.period;
        // Simulate the thread having been descheduled for a long time: the
        // deadline is far in the past.
        clock.next = Instant::now() - period * 100;
        clock.pace(1.0);
        // The deadline must be at "now", not 99 periods in the past -- so the
        // loop runs one frame per period from here rather than sprinting to
        // work off a hundred frames of debt.
        assert!(
            clock.next.elapsed() < period,
            "clock should have resynced to now"
        );
    }

    #[test]
    fn frame_clock_at_unlimited_speed_never_sleeps() {
        let mut clock = FrameClock::new();
        let before = Instant::now();
        for _ in 0..1000 {
            clock.pace(0.0);
        }
        assert!(before.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn fps_meter_reports_only_once_per_window() {
        let mut meter = FpsMeter::new();
        // Nothing until the window elapses, so the readout doesn't flicker.
        for _ in 0..100 {
            assert!(meter.tick().is_none());
        }
        meter.window_start = Instant::now() - Duration::from_secs(1);
        let fps = meter.tick().expect("a full window should report");
        assert!(
            fps > 50.0 && fps < 150.0,
            "got {fps} from 101 frames in ~1s"
        );
        // And it starts a fresh window rather than reporting every tick.
        assert!(meter.tick().is_none());
    }

    #[test]
    fn solid_bank_fills_every_entry() {
        let magenta = Bgr555::from_rgb8(255, 0, 255);
        let bank = solid_bank(magenta);
        assert_eq!(bank.len(), PALETTE_BANK_COLORS);
        assert!(bank.iter().all(|c| *c == magenta));
    }

    #[test]
    fn an_idle_runner_spawns_without_a_rom_and_shuts_down_cleanly() {
        // No ROM is needed to exercise the thread's lifecycle, which is what
        // makes this safe to run in CI.
        let runner = EmuRunner::spawn(Config::default());
        assert!(runner.shared().is_alive());
        assert!(!runner.shared().rom_loaded());

        // Commands that need a ROM must fail cleanly, not hang or panic.
        assert!(runner.read_main_ram(0x0200_0000, 4).is_err());
        assert!(
            runner
                .read_main_ram_batch(&[(0x0200_0000, 4), (0x0200_0004, 4)])
                .unwrap_err()
                .contains("no ROM loaded")
        );
        assert!(runner.probe(1).unwrap().error.is_some());

        // Input with no ROM is accepted and simply has nowhere to go.
        assert!(runner.set_keys(Keys::A).is_ok());
        assert!(runner.touch(10, 10).is_ok());

        runner.shutdown();
        assert!(!runner.shared().is_alive());
        // Shutting down twice must not panic on the already-taken join handle.
        runner.shutdown();
    }

    #[test]
    fn ram_batch_limits_regions_and_total_bytes() {
        assert!(validate_ram_batch(&[(0x0200_0000, 4)]).is_ok());
        assert!(validate_ram_batch(&[]).is_err());
        assert!(validate_ram_batch(&[(0x0200_0000, 0)]).is_err());
        assert!(validate_ram_batch(&[(0x0200_0000, 4097)]).is_err());
        assert!(
            validate_ram_batch(&[(0x0200_0000, 4096), (0x0200_1000, 4096), (0x0200_2000, 1)])
                .is_err()
        );
        assert!(validate_ram_batch(&vec![(0x0200_0000, 1); MAX_RAM_BATCH_REGIONS + 1]).is_err());
    }
}
