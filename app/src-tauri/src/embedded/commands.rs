//! Tauri commands for the embedded emulator.
//!
//! Every command here is prefixed `emu_` and touches nothing the existing
//! RetroArch path uses. The emulator thread is spawned lazily by
//! [`emu_start`], so an app session that never opens the Emulator window pays
//! nothing for this module existing.
//!
//! # Video transport
//!
//! `docs/MELONDS_EMBEDDING.md` §6 recommended starting with option (a), raw
//! bytes over Tauri IPC into a `<canvas>`, and that is what [`emu_frame`]
//! implements. Tauri v2 can return a `Vec<u8>` as a genuine binary body
//! (`InvokeResponseBody::Raw`), so there is no base64 inflation; the frontend
//! receives an `ArrayBuffer` and wraps it in `ImageData` with no copy beyond
//! the one `putImageData` needs anyway.
//!
//! The one addition to the plan is the sequence number. Polling on
//! `requestAnimationFrame` means the display refresh (typically 60Hz, often
//! 120) and the DS's 59.8261Hz beat against each other, so a meaningful
//! fraction of polls land on a frame the frontend already has. Passing the
//! last-drawn sequence number back lets those polls cost 16 bytes instead of
//! 384KB, which cuts measured IPC volume by roughly the beat ratio for free.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use melonds_sys::{Bgr555, Config, Engine};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

use super::input::HeldKeys;
use super::runner::{EmuRunner, FRAME_HEIGHT, FRAME_WIDTH, GpuProbe, PaletteOverride, solid_bank};

/// Environment variable naming the ROM, so the emulator can be driven from a
/// shell or a test without a file picker. The same variable the `melonds-sys`
/// examples and ROM integration tests already use.
pub const ROM_ENV_VAR: &str = "SHIMMEROGUE_ROM";

/// Owns the embedded emulator runner and held input. The live driver reads
/// RAM through this API and publishes decoded game state into `AppState`.
#[derive(Default)]
pub struct EmuState {
    /// `None` until `emu_start` spawns the thread.
    runner: Mutex<Option<Arc<EmuRunner>>>,
    /// Physically-held keys. Lives on the Rust side so a lost `keyup` can be
    /// recovered with one `emu_clear_keys` on blur.
    held: Mutex<HeldKeys>,
}

impl EmuState {
    fn runner(&self) -> Result<Arc<EmuRunner>, String> {
        self.runner
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "the embedded emulator has not been started".to_string())
    }

    pub fn is_rom_loaded(&self) -> bool {
        self.runner
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|runner| runner.shared().rom_loaded())
    }

    pub fn read_main_ram_batch(&self, regions: &[(u32, u32)]) -> Result<Vec<Vec<u8>>, String> {
        self.runner()?.read_main_ram_batch(regions)
    }
}

/// What the Emulator window renders its status line from.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmuStatus {
    /// The emulator thread exists and has not exited.
    pub alive: bool,
    pub rom_loaded: bool,
    pub paused: bool,
    /// Requested speed multiplier; 0 means "as fast as the core will go".
    pub speed: f32,
    /// Measured, so a value well under 59.8 means the host can't keep up.
    pub fps: f32,
    pub frame_count: u32,
    /// Sequence number of the most recently published frame. A frozen value
    /// with `paused == false` is the signature of a stalled emulator thread.
    pub frame_seq: u64,
    pub game_code: String,
    pub rom_path: Option<String>,
    pub last_error: Option<String>,
    pub frame_width: u32,
    pub frame_height: u32,
}

fn status_of(runner: Option<&Arc<EmuRunner>>) -> EmuStatus {
    let mut status = EmuStatus {
        frame_width: FRAME_WIDTH as u32,
        frame_height: FRAME_HEIGHT as u32,
        ..Default::default()
    };
    if let Some(runner) = runner {
        let shared = runner.shared();
        status.alive = shared.is_alive();
        status.rom_loaded = shared.rom_loaded();
        status.paused = shared.is_paused();
        status.speed = shared.speed();
        status.fps = shared.fps();
        status.frame_count = shared.frame_count();
        status.frame_seq = shared.seq();
        status.game_code = shared.game_code();
        status.rom_path = shared.rom_path();
        status.last_error = shared.last_error();
    }
    status
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

/// Starts the emulator thread (if it isn't already running) and boots a ROM.
///
/// `rom_path` falls back to `$SHIMMEROGUE_ROM`. `save_path` is optional and
/// **never defaults**: letting it default to the ROM's directory risks writing
/// next to the user's cartridge dump, and silently adopting an existing
/// RetroArch `.sav` risks corrupting a real playthrough. Opt in explicitly.
#[tauri::command]
pub fn emu_start(
    state: State<EmuState>,
    rom_path: Option<String>,
    save_path: Option<String>,
) -> Result<EmuStatus, String> {
    let rom = rom_path
        .filter(|p| !p.trim().is_empty())
        .or_else(|| std::env::var(ROM_ENV_VAR).ok())
        .filter(|p| !p.trim().is_empty())
        .ok_or_else(|| format!("no ROM path given and ${ROM_ENV_VAR} is not set"))?;
    let rom = PathBuf::from(rom.trim());
    if !rom.is_file() {
        return Err(format!("not a file: {}", rom.display()));
    }

    let runner = {
        let mut guard = state.runner.lock().unwrap();
        // A thread that has exited (core panic, Shutdown) is replaced rather
        // than reused, so "start" always means "startable".
        if guard.as_ref().is_none_or(|r| !r.shared().is_alive()) {
            *guard = Some(EmuRunner::spawn(Config::default()));
        }
        guard.clone().expect("just populated")
    };

    state.held.lock().unwrap().clear();
    let save = save_path
        .filter(|p| !p.trim().is_empty())
        .map(|p| PathBuf::from(p.trim()));
    runner.load_rom(rom, save)?;
    Ok(status_of(Some(&runner)))
}

/// Stops the emulator thread and drops the core. Flushes any pending save on
/// the way out.
#[tauri::command]
pub fn emu_stop(state: State<EmuState>) -> EmuStatus {
    let runner = state.runner.lock().unwrap().take();
    if let Some(runner) = &runner {
        runner.shutdown();
    }
    state.held.lock().unwrap().clear();
    status_of(None)
}

#[tauri::command]
pub fn emu_status(state: State<EmuState>) -> EmuStatus {
    let runner = state.runner.lock().unwrap().clone();
    status_of(runner.as_ref())
}

/// The ROM path `emu_start` would use with no argument, so the window can
/// prefill its field instead of making the user retype it.
#[tauri::command]
pub fn emu_default_rom_path() -> Option<String> {
    std::env::var(ROM_ENV_VAR)
        .ok()
        .filter(|p| !p.trim().is_empty())
}

// ---------------------------------------------------------------------------
// Video
// ---------------------------------------------------------------------------

/// Returns the latest frame as a raw binary body. See the module docs for the
/// header layout; `since_seq` is the sequence number the caller last drew.
#[tauri::command]
pub fn emu_frame(state: State<EmuState>, since_seq: u64) -> tauri::ipc::Response {
    let runner = state.runner.lock().unwrap().clone();
    let bytes = match runner {
        Some(runner) => runner.shared().encode_frame(since_seq),
        // No thread yet: a header claiming sequence 0 and no pixels, which the
        // frontend already handles as "nothing new".
        None => {
            let mut out = Vec::with_capacity(16);
            out.extend_from_slice(&0u64.to_le_bytes());
            out.extend_from_slice(&(FRAME_WIDTH as u32).to_le_bytes());
            out.extend_from_slice(&(FRAME_HEIGHT as u32).to_le_bytes());
            out
        }
    };
    tauri::ipc::Response::new(bytes)
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

/// A keyboard press or release. `token` is a `KeyboardEvent.code`
/// (`"ArrowUp"`, `"KeyX"`, ...) or a bare button name (`"a"`, `"start"`).
/// Unbound tokens are ignored.
#[tauri::command]
pub fn emu_key(state: State<EmuState>, token: String, pressed: bool) -> Result<(), String> {
    let mask = {
        let mut held = state.held.lock().unwrap();
        // Browsers repeat `keydown` while a key is held; only a genuine change
        // is worth a channel send.
        if !held.apply(&token, pressed) {
            return Ok(());
        }
        held.mask()
    };
    // Not an error when nothing is running -- the window is allowed to have
    // focus before a ROM is loaded.
    if let Ok(runner) = state.runner() {
        runner.set_keys(mask)?;
    }
    Ok(())
}

/// Releases every held button. The frontend calls this on blur, because a
/// webview losing focus mid-press never delivers the `keyup` and the DS would
/// otherwise keep walking into a wall.
#[tauri::command]
pub fn emu_clear_keys(state: State<EmuState>) -> Result<(), String> {
    let changed = state.held.lock().unwrap().clear();
    if changed && let Ok(runner) = state.runner() {
        runner.set_keys(melonds_sys::Keys::none())?;
    }
    Ok(())
}

/// Bound keys currently held, for the window's input readout. Useful for
/// confirming by eye that keystrokes are reaching Rust at all.
#[tauri::command]
pub fn emu_held_keys(state: State<EmuState>) -> Vec<String> {
    state.held.lock().unwrap().held_codes()
}

/// Touches the bottom screen, in 256x192 bottom-screen coordinates.
#[tauri::command]
pub fn emu_touch(state: State<EmuState>, x: u16, y: u16) -> Result<(), String> {
    state.runner()?.touch(x, y)
}

#[tauri::command]
pub fn emu_release_touch(state: State<EmuState>) -> Result<(), String> {
    state.runner()?.release_touch()
}

// ---------------------------------------------------------------------------
// Run control
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn emu_set_paused(state: State<EmuState>, paused: bool) -> Result<(), String> {
    state.runner()?.shared().set_paused(paused);
    Ok(())
}

/// Sets the speed multiplier. `0` means unlimited, which on this machine is
/// around 14x realtime and is how you get to a battle without playing in real
/// time.
#[tauri::command]
pub fn emu_set_speed(state: State<EmuState>, speed: f32) -> Result<(), String> {
    state.runner()?.shared().set_speed(speed);
    Ok(())
}

/// Advances exactly `frames` frames, even while paused. Returns how many
/// actually ran (fewer if the core stopped).
#[tauri::command]
pub fn emu_step(state: State<EmuState>, frames: u32) -> Result<u32, String> {
    state.runner()?.step(frames.min(60_000))
}

/// Taps a button for `hold` frames and then releases it for `release` frames,
/// stepping the emulator meanwhile.
///
/// BW2 ignores inputs held across its own screen transitions, so "press and
/// hold forever" does not advance menus -- a tap pattern does. This exists so
/// scripted navigation (reaching a battle, dismissing the intro) is one call
/// rather than a dozen round-trips, and so a test can drive the game.
#[tauri::command]
pub fn emu_tap(
    state: State<EmuState>,
    token: String,
    hold: u32,
    release: u32,
    repeat: u32,
) -> Result<u32, String> {
    let runner = state.runner()?;
    let key = super::input::key_for_token(&token)
        .ok_or_else(|| format!("'{token}' is not a bound DS button"))?;
    let mut ran = 0;
    for _ in 0..repeat.clamp(1, 10_000) {
        runner.set_keys(key)?;
        ran += runner.step(hold.clamp(1, 600))?;
        runner.set_keys(melonds_sys::Keys::none())?;
        ran += runner.step(release.min(600))?;
    }
    // Restore whatever the keyboard is physically holding, so a scripted tap
    // doesn't swallow a key the user is pressing.
    let mask = state.held.lock().unwrap().mask();
    runner.set_keys(mask)?;
    Ok(ran)
}

#[tauri::command]
pub fn emu_flush_save(state: State<EmuState>) -> Result<(), String> {
    state.runner()?.flush_save()
}

// ---------------------------------------------------------------------------
// GPU / recolor
// ---------------------------------------------------------------------------

/// Samples the 2D GPU state and measures the game's own palette churn over
/// `sample_frames` frames.
///
/// This is the measurement `docs/MELONDS_EMBEDDING.md` §3 flagged as missing:
/// churn was only ever measured at the static title screen. Run it during a
/// wild battle and the two open questions (churn rate, and whether OBJ
/// extended palettes are on) are both answered in one call.
#[tauri::command]
pub fn emu_probe(state: State<EmuState>, sample_frames: Option<u32>) -> Result<GpuProbe, String> {
    state
        .runner()?
        .probe(sample_frames.unwrap_or(120).clamp(1, 3600))
}

/// Floods all 2KB of `GPU::Palette` with magenta before every frame, or stops
/// doing so.
///
/// The visual smoke test from `examples/palette_recolor_proof.rs`, exposed at
/// the live window: if the screen goes magenta while the game keeps running,
/// then the emulator thread, the palette write path and the video transport
/// are all working at once, which no single mechanical check covers.
#[tauri::command]
pub fn emu_flood_palette(state: State<EmuState>, enabled: bool) -> Result<(), String> {
    let color = enabled.then(|| Bgr555::from_rgb8(255, 0, 255));
    state.runner()?.flood_palette(color)
}

/// Paints one 16-colour OBJ palette bank a solid colour before every frame --
/// the actual recolor primitive, aimed at a single sprite's bank rather than
/// the whole palette. Pass `bank = None` to clear.
#[tauri::command]
pub fn emu_set_palette_override(
    state: State<EmuState>,
    bank: Option<u8>,
    engine_b: bool,
    r: u8,
    g: u8,
    b: u8,
) -> Result<(), String> {
    let engine = if engine_b { Engine::B } else { Engine::A };
    let over = match bank {
        Some(bank) if (bank as usize) < melonds_sys::PALETTE_BANK_COLORS => Some(PaletteOverride {
            engine,
            bank,
            colors: solid_bank(Bgr555::from_rgb8(r, g, b)),
        }),
        Some(bank) => return Err(format!("palette bank {bank} out of range (0..16)")),
        None => None,
    };
    state.runner()?.set_palette_override(over)
}

/// Reads emulated main RAM. Accepts the same ARM9 addresses
/// (`0x02xxxxxx`) `white2_addresses` already uses, which is what makes this
/// the eventual drop-in for `retroarch_bridge::read_core_memory`.
#[tauri::command]
pub fn emu_read_main_ram(state: State<EmuState>, addr: u32, len: u32) -> Result<Vec<u8>, String> {
    if len == 0 || len > 4096 {
        return Err(format!("len {len} out of range (1..=4096)"));
    }
    state.runner()?.read_main_ram(addr, len)
}

// ---------------------------------------------------------------------------
// Window
// ---------------------------------------------------------------------------

/// Opens (or focuses) the Emulator window.
///
/// Same SPA bundle as the main panel and the Vault; `+page.svelte` dispatches
/// on `getCurrentWindow().label`, so the label *is* the route. Sized to fit
/// two 256x192 screens at 2x plus the control strip.
#[tauri::command]
pub fn open_emulator_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("emu") {
        win.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, "emu", WebviewUrl::App("/".into()))
        .title("Shimmerogue - Emulator")
        .inner_size(560.0, 980.0)
        .min_inner_size(300.0, 480.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Environment variable that opens the Emulator window at startup, and boots
/// `$SHIMMEROGUE_ROM` into it if one is set.
///
/// A development affordance, not a feature: iterating on the Emulator window
/// otherwise means clicking through the main panel on every launch, and
/// automated checks have no way to reach a webview button at all. Unset, this
/// does nothing and the embedded path stays entirely opt-in.
pub const AUTOSTART_ENV_VAR: &str = "SHIMMEROGUE_AUTOSTART_EMU";

fn truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Honours [`AUTOSTART_ENV_VAR`]. Called from `lib.rs`'s setup hook; failures
/// are logged rather than propagated, because a broken ROM path must not stop
/// the rest of the app (including the RetroArch panel) from coming up.
pub fn autostart_from_env(app: &AppHandle) {
    let Ok(flag) = std::env::var(AUTOSTART_ENV_VAR) else {
        return;
    };
    if !truthy(&flag) {
        return;
    }

    if let Err(e) = open_emulator_window(app.clone()) {
        eprintln!("[emu] could not open the Emulator window: {e}");
        return;
    }
    if std::env::var(ROM_ENV_VAR).is_err() {
        return;
    }
    // Booting copies a cart image and direct-boots, which takes long enough
    // to be worth keeping off the setup hook -- a slow disk would otherwise
    // delay the main window appearing.
    let state = app.state::<EmuState>();
    match emu_start(state, None, None) {
        Ok(status) => eprintln!("[emu] autostarted {:?}", status.game_code),
        Err(e) => eprintln!("[emu] autostart failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedded::runner::FRAME_HEADER_BYTES;

    #[test]
    fn status_with_no_runner_still_reports_the_frame_geometry() {
        // The window needs the canvas dimensions before anything is running,
        // or it can't size itself until the first frame arrives.
        let s = status_of(None);
        assert_eq!(s.frame_width, 256);
        assert_eq!(s.frame_height, 384);
        assert!(!s.alive && !s.rom_loaded);
        assert_eq!(s.frame_seq, 0);
        assert!(s.last_error.is_none());
    }

    #[test]
    fn commands_needing_a_runner_fail_cleanly_before_start() {
        let state = EmuState::default();
        // `EmuRunner` isn't `Debug` (it owns a JoinHandle and a Sender), so
        // pull the error out by hand rather than with `unwrap_err`.
        let err = match state.runner() {
            Ok(_) => panic!("a default EmuState must not have a runner"),
            Err(e) => e,
        };
        assert!(err.contains("not been started"), "got {err}");
    }

    #[test]
    fn held_keys_survive_without_a_runner_so_focus_can_precede_boot() {
        // The Emulator window takes focus before a ROM is loaded. Keystrokes
        // in that gap must be tracked, not dropped or errored, so the first
        // frame after boot already reflects what is held.
        let state = EmuState::default();
        assert!(state.held.lock().unwrap().apply("KeyX", true));
        assert_eq!(state.held.lock().unwrap().mask(), melonds_sys::Keys::A);
    }

    #[test]
    fn autostart_only_fires_on_an_affirmative_value() {
        // "0" and "false" must not count as set-and-therefore-on, which is
        // the classic way an opt-in env var becomes impossible to turn off.
        for yes in ["1", "true", "TRUE", "yes", "on", " 1 "] {
            assert!(truthy(yes), "{yes:?} should enable autostart");
        }
        for no in ["0", "false", "no", "off", "", "maybe"] {
            assert!(!truthy(no), "{no:?} should not enable autostart");
        }
    }

    #[test]
    fn frame_header_is_emitted_even_with_no_emulator_thread() {
        // Mirrors `emu_frame`'s no-runner branch: the frontend's parser must
        // never see a short buffer.
        let mut out = Vec::new();
        out.extend_from_slice(&0u64.to_le_bytes());
        out.extend_from_slice(&(FRAME_WIDTH as u32).to_le_bytes());
        out.extend_from_slice(&(FRAME_HEIGHT as u32).to_le_bytes());
        assert_eq!(out.len(), FRAME_HEADER_BYTES);
    }
}
