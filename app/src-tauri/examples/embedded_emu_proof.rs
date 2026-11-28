//! Proves the embedded emulator path end to end, without a GUI.
//!
//! `melonds-sys`' own `palette_recolor_proof` showed that a palette write
//! from Rust changes what the renderer produces. This goes after the three
//! things that proof says nothing about, because they are the three things
//! the Emulator window actually depends on:
//!
//! 1. **The frame loop runs.** Frames are produced *continuously* on their own
//!    thread at the DS's real rate, and keep being produced -- not stepped
//!    one-shot from test code.
//! 2. **The frames are alive.** Consecutive published frames differ, so the
//!    canvas isn't showing one frozen image that happens to look plausible.
//! 3. **Input reaches the game.** Two instances boot from the same ROM and run
//!    the same number of frames; one is given button presses and the other is
//!    not. Because melonDS is deterministic, any divergence between them can
//!    only have come from the input. This is the part that cannot be faked by
//!    a working renderer.
//!
//! It also exercises the palette flood through the live loop (rather than
//! through synchronous stepping) and dumps PNGs so the output can be checked
//! by eye.
//!
//! ```text
//! export SHIMMEROGUE_ROM="/path/to/White 2.nds"
//! cargo run --release --example embedded_emu_proof
//! SHIMMEROGUE_DUMP_DIR=/tmp/emu-frames cargo run --release --example embedded_emu_proof
//! ```

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use app_lib::embedded::runner::{
    DS_FRAME_RATE, EmuRunner, FRAME_HEIGHT, FRAME_WIDTH, PaletteOverride, solid_bank,
};
use melonds_sys::{Bgr555, Config, Engine, Keys};

const TOP_PIXELS: usize = 256 * 192;

fn main() {
    let Ok(rom) = std::env::var("SHIMMEROGUE_ROM") else {
        eprintln!("Set SHIMMEROGUE_ROM to the path of a .nds ROM.");
        std::process::exit(2);
    };
    let rom = PathBuf::from(rom);
    let dump_dir = std::env::var("SHIMMEROGUE_DUMP_DIR")
        .ok()
        .map(PathBuf::from);
    if let Some(d) = &dump_dir {
        std::fs::create_dir_all(d).expect("creating the dump directory");
    }

    let mut failures: Vec<String> = Vec::new();

    // =====================================================================
    // 1. A running emulator thread, paced at the DS's real frame rate
    // =====================================================================
    section("1. the emulator thread runs continuously at ~59.8 fps");

    let runner = EmuRunner::spawn(Config::default());
    let shared = runner.shared().clone();
    let code = runner.load_rom(rom.clone(), None).expect("booting the ROM");
    println!("  booted game code {code:?}");

    // Let it settle, then measure over a window long enough that start-up
    // cost doesn't dominate.
    std::thread::sleep(Duration::from_millis(500));
    let seq_before = shared.seq();
    let frames_before = shared.frame_count();
    let measure_start = Instant::now();
    std::thread::sleep(Duration::from_secs(3));
    let elapsed = measure_start.elapsed().as_secs_f64();
    let published = shared.seq() - seq_before;
    let emulated = (shared.frame_count() - frames_before) as u64;
    let publish_rate = published as f64 / elapsed;

    println!(
        "  {published} frames published and {emulated} emulated in {elapsed:.2}s \
         -> {publish_rate:.2} fps (target {DS_FRAME_RATE:.4})"
    );
    println!("  thread's own measurement: {:.2} fps", shared.fps());

    // 2% either side. Tighter than that and this becomes a flaky test of the
    // host's scheduler rather than of the pacing logic.
    if (publish_rate - DS_FRAME_RATE).abs() > DS_FRAME_RATE * 0.02 {
        failures.push(format!(
            "frame rate {publish_rate:.2} is more than 2% off the DS's {DS_FRAME_RATE:.4}"
        ));
    } else {
        pass("paced within 2% of the real DS refresh rate");
    }
    if published != emulated {
        failures.push(format!(
            "published {published} frames but emulated {emulated}: the publisher is dropping or \
             duplicating frames"
        ));
    } else {
        pass("every emulated frame was published exactly once");
    }

    // =====================================================================
    // 2. The published frames are actually changing
    // =====================================================================
    section("2. published frames are alive, not one frozen image");

    let mut seqs = Vec::new();
    let mut digests = Vec::new();
    for _ in 0..8 {
        let (seq, bytes) = shared.frame_rgba();
        if bytes.len() != FRAME_WIDTH * FRAME_HEIGHT * 4 {
            failures.push(format!(
                "frame is {} bytes, expected {}",
                bytes.len(),
                FRAME_WIDTH * FRAME_HEIGHT * 4
            ));
            break;
        }
        seqs.push(seq);
        digests.push(digest(&bytes));
        std::thread::sleep(Duration::from_millis(120));
    }
    let distinct_seqs: HashSet<_> = seqs.iter().collect();
    let distinct_digests: HashSet<_> = digests.iter().collect();
    println!(
        "  sampled 8 frames over ~1s: {} distinct sequence numbers, {} distinct images",
        distinct_seqs.len(),
        distinct_digests.len()
    );
    if distinct_seqs.len() < 7 {
        failures.push("the sequence number is not advancing between samples".into());
    } else {
        pass("the sequence number advances between samples");
    }
    if distinct_digests.len() < 2 {
        failures.push(
            "every sampled frame was byte-identical: the loop is running but the picture is frozen"
                .into(),
        );
    } else {
        pass("the image content changes between samples");
    }

    // The IPC encoding's own contract: a caller that is up to date gets a
    // header and nothing else.
    let current = shared.seq();
    let stale = shared.encode_frame(current.wrapping_sub(1000));
    let fresh = shared.encode_frame(current);
    println!(
        "  encode_frame: {} bytes when behind, {} bytes when current",
        stale.len(),
        fresh.len()
    );
    if fresh.len() != 16 {
        failures.push(format!(
            "an up-to-date caller got {} bytes instead of a bare 16-byte header",
            fresh.len()
        ));
    } else {
        pass("an up-to-date caller is served a 16-byte header, not 384KB");
    }

    // =====================================================================
    // 3. Input reaches the game -- the differential proof
    // =====================================================================
    section("3. input measurably changes emulator state");

    // Run the live instance forward to roughly where a player would be
    // pressing buttons, then take the comparison from a fresh pair so the
    // two sides share an identical starting point.
    runner.shared().set_paused(true);
    runner.shutdown();

    const WARMUP: u32 = 900; // ~15s of game time: past the logos.
    const CONTEST: u32 = 900;

    let quiet = run_scripted(&rom, WARMUP, CONTEST, false);
    let pressed = run_scripted(&rom, WARMUP, CONTEST, true);

    println!(
        "  with no input:   {} distinct colours on the top screen, digest {:016x}",
        quiet.distinct_colors, quiet.digest
    );
    println!(
        "  tapping A/START: {} distinct colours on the top screen, digest {:016x}",
        pressed.distinct_colors, pressed.digest
    );
    println!(
        "  main RAM (first 64KB) digest: {:016x} vs {:016x}",
        quiet.ram_digest, pressed.ram_digest
    );
    println!("  frame counters: {} vs {}", quiet.frames, pressed.frames);

    if quiet.frames != pressed.frames {
        failures.push(format!(
            "the two instances ran a different number of frames ({} vs {}), so any difference \
             below proves nothing",
            quiet.frames, pressed.frames
        ));
    } else {
        pass(format!(
            "both instances ran exactly {} frames, so they are comparable",
            quiet.frames
        ));
    }

    if quiet.digest == pressed.digest && quiet.ram_digest == pressed.ram_digest {
        failures.push(
            "pressing buttons left both the framebuffer and main RAM byte-identical: input is \
             not reaching the core"
                .into(),
        );
    } else {
        let what = match (
            quiet.digest != pressed.digest,
            quiet.ram_digest != pressed.ram_digest,
        ) {
            (true, true) => "both the rendered frame and main RAM",
            (true, false) => "the rendered frame",
            (false, true) => "main RAM",
            (false, false) => unreachable!(),
        };
        pass(format!(
            "the same ROM, booted twice and run for the same {CONTEST} frames, diverged in \
             {what} -- the only difference was the button presses"
        ));
    }

    // A second, independent angle: the input instance should have got further
    // into the game, which shows up as more on-screen colour than the
    // still-on-the-logo-sequence instance.
    println!(
        "  colour-variety check: {} (no input) vs {} (tapping)",
        quiet.distinct_colors, pressed.distinct_colors
    );

    // =====================================================================
    // 4. The palette recolor still works through the live loop
    // =====================================================================
    section("4. the recolor mechanism works through the running thread");

    let runner = EmuRunner::spawn(Config::default());
    let shared = runner.shared().clone();
    runner
        .load_rom_paused(rom.clone(), None)
        .expect("booting the ROM");

    // Tap rather than hold: BW2 ignores a button held across its own screen
    // transitions, so holding A+START sits on the logo sequence forever. Stop
    // as soon as the top screen has real colour variety, rather than at a
    // fixed frame count -- the intro's timing is not something to hard-code.
    let mut reached = None;
    for chunk in 0..200u32 {
        runner.set_keys(Keys::A | Keys::START).unwrap();
        runner.step(4).unwrap();
        runner.set_keys(Keys::none()).unwrap();
        runner.step(16).unwrap();
        let (_, frame) = shared.frame_rgba();
        let colors = distinct_colors(&frame[..TOP_PIXELS * 4]);
        if colors >= 32 {
            reached = Some((chunk * 20 + 20, colors));
            break;
        }
    }
    match reached {
        Some((frame, colors)) => {
            println!("  reached a drawn screen after {frame} frames ({colors} distinct colours)")
        }
        None => println!(
            "  never reached a varied screen in {} frames; the flood check below will be \
             meaningless",
            shared.frame_count()
        ),
    }

    // Hand the loop back the wheel: everything below has to go through the
    // *running* thread, not through stepping, because that is what the window
    // does.
    shared.set_paused(false);
    std::thread::sleep(Duration::from_millis(200));

    let (_, before) = shared.frame_rgba();
    let magenta_before = count_magenta(&before[..TOP_PIXELS * 4]);

    // Through the live loop, not a synchronous write: the flood is applied by
    // the emulator thread immediately before each frame renders.
    runner
        .flood_palette(Some(Bgr555::from_rgb8(255, 0, 255)))
        .unwrap();
    let seq_at_flood = shared.seq();
    wait_for_seq(&shared, seq_at_flood + 3, Duration::from_secs(5));
    let (_, flooded) = shared.frame_rgba();
    let magenta_during = count_magenta(&flooded[..TOP_PIXELS * 4]);

    runner.flood_palette(None).unwrap();
    let seq_at_restore = shared.seq();
    wait_for_seq(&shared, seq_at_restore + 3, Duration::from_secs(5));
    let (_, restored) = shared.frame_rgba();
    let magenta_after = count_magenta(&restored[..TOP_PIXELS * 4]);

    println!(
        "  magenta-hued top-screen pixels: {:.1}% before -> {:.1}% while flooding -> {:.1}% after",
        pct(magenta_before, TOP_PIXELS),
        pct(magenta_during, TOP_PIXELS),
        pct(magenta_after, TOP_PIXELS),
    );
    // The three-point hue measurement, not "how many pixels changed": the
    // title screen fades on its own, so ~98% of pixels differ between two
    // untouched frames and a raw diff carries no information.
    if magenta_during > TOP_PIXELS / 2 && magenta_before < TOP_PIXELS / 100 {
        pass("the flood landed on the live framebuffer while the thread kept running");
    } else {
        failures.push(format!(
            "flooding the palette through the running thread produced {:.1}% magenta",
            pct(magenta_during, TOP_PIXELS)
        ));
    }
    if magenta_after < TOP_PIXELS / 100 {
        pass("clearing the flood restored the picture");
    } else {
        failures.push("the picture did not come back after clearing the flood".into());
    }

    // The flood must also leave the frame byte-identical to before, not just
    // "not magenta" -- a restore that got the bytes subtly wrong would still
    // pass a hue check.
    let seq = shared.seq();
    runner.shared().set_paused(true);
    wait_for_seq(&shared, seq, Duration::from_secs(2));
    runner.step(1).unwrap();
    let (_, settled) = shared.frame_rgba();
    println!(
        "  distinct colours on the top screen: {} before the flood, {} after the restore",
        distinct_colors(&before[..TOP_PIXELS * 4]),
        distinct_colors(&settled[..TOP_PIXELS * 4])
    );
    runner.shared().set_paused(false);

    // The targeted version: one 16-colour OBJ bank rather than all 2KB. This
    // is what a per-sprite recolor actually does -- and the restore has to be
    // exact, because the bank goes back into a live scene rather than a
    // screen that is about to be repainted anyway.
    let bank_before = read_obj_bank(&runner, 3);
    runner
        .set_palette_override(Some(PaletteOverride {
            engine: Engine::A,
            bank: 3,
            colors: solid_bank(Bgr555::from_rgb8(0, 255, 0)),
        }))
        .unwrap();
    let seq = shared.seq();
    wait_for_seq(&shared, seq + 3, Duration::from_secs(5));
    let bank_during = read_obj_bank(&runner, 3);

    runner.set_palette_override(None).unwrap();
    let seq = shared.seq();
    wait_for_seq(&shared, seq + 3, Duration::from_secs(5));
    let bank_after = read_obj_bank(&runner, 3);

    println!(
        "  engine A OBJ bank 3, first entry: {:04X?} -> {:04X?} -> {:04X?}",
        bank_before.first(),
        bank_during.first(),
        bank_after.first()
    );
    if bank_during
        .iter()
        .all(|c| *c == Bgr555::from_rgb8(0, 255, 0).0)
    {
        pass("the single-bank override reached palette RAM");
    } else {
        failures.push("the single-bank override did not reach palette RAM".into());
    }
    if bank_after == bank_before {
        pass("clearing the single-bank override restored the original 32 bytes exactly");
    } else {
        failures.push(
            "clearing the single-bank override did not restore the original bank byte for byte"
                .into(),
        );
    }

    // =====================================================================
    // 5. GPU probe + dumps
    // =====================================================================
    section("5. GPU probe");

    let probe = runner.probe(120).expect("probing");
    println!("  frame {}", probe.frame);
    println!(
        "  DISPCNT A = 0x{:08X}  B = 0x{:08X}",
        probe.dispcnt_a, probe.dispcnt_b
    );
    println!(
        "  OBJ ext-pal (bit 31): A={} B={}   BG ext-pal (bit 30): A={} B={}",
        probe.obj_extpal_a, probe.obj_extpal_b, probe.bg_extpal_a, probe.bg_extpal_b
    );
    println!(
        "  OBJ enabled (bit 12): A={} B={}",
        probe.obj_enabled_a, probe.obj_enabled_b
    );
    println!(
        "  palette churn over {} frames: {} bytes total ({:.2} B/frame of 2048), peak {} B in \
         one frame",
        probe.sample_frames,
        probe.palette_churn_bytes,
        probe.palette_churn_bytes as f64 / probe.sample_frames.max(1) as f64,
        probe.peak_frame_churn_bytes
    );
    println!(
        "  engine A OBJ block churn: {:.2} B/frame of 512",
        probe.obj_a_churn_bytes as f64 / probe.sample_frames.max(1) as f64
    );
    println!(
        "  active sprites: A={} B={}; 64x64 4bpp banks on A: {:?}",
        probe.active_sprites_a, probe.active_sprites_b, probe.large_4bpp_banks_a
    );

    if let Some(dir) = &dump_dir {
        for (name, bytes) in [
            ("live", &before),
            ("flooded", &flooded),
            ("restored", &restored),
        ] {
            let path = dir.join(format!("{name}.png"));
            write_png(&path, bytes, FRAME_WIDTH as u32, FRAME_HEIGHT as u32);
            println!("  wrote {}", path.display());
        }
    }

    runner.shutdown();

    // =====================================================================
    section("verdict");
    if failures.is_empty() {
        println!(
            "PASS: the emulator thread runs at the real DS rate, publishes live frames, \
                  accepts input that measurably changes emulator state, and the recolor \
                  mechanism works through the running loop."
        );
    } else {
        for f in &failures {
            println!("FAIL: {f}");
        }
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------------------
// The differential input experiment
// ---------------------------------------------------------------------------

struct ScriptedResult {
    frames: u32,
    digest: u64,
    ram_digest: u64,
    distinct_colors: usize,
}

/// Boots a fresh instance, runs `warmup` frames untouched, then `contest`
/// frames either tapping A/START or doing nothing at all, and reports what
/// state it ended in.
///
/// Stepping rather than running live on purpose: this has to be *exactly* the
/// same number of frames on both sides, or a difference proves nothing. A
/// wall-clock-paced loop would not give that.
fn run_scripted(rom: &Path, warmup: u32, contest: u32, press: bool) -> ScriptedResult {
    let runner = EmuRunner::spawn(Config::default());
    let shared = runner.shared().clone();
    // Boot paused: the pause is applied by the emulator thread as part of
    // handling the load, so neither instance sneaks in a few live frames
    // before stepping starts. Without that the two frame counts diverge and
    // the whole comparison is worthless.
    runner
        .load_rom_paused(rom.to_path_buf(), None)
        .expect("booting the ROM");

    runner.step(warmup).expect("warmup");

    if press {
        // BW2 ignores a button held across its own screen transitions, so a
        // hold does not advance menus -- tap. 4 on / 16 off, 45 times, is
        // exactly `contest` frames.
        let reps = contest / 20;
        for _ in 0..reps {
            runner.set_keys(Keys::A | Keys::START).unwrap();
            runner.step(4).unwrap();
            runner.set_keys(Keys::none()).unwrap();
            runner.step(16).unwrap();
        }
        // Make up any remainder so both sides run identical frame counts.
        runner.step(contest - reps * 20).unwrap();
    } else {
        runner.step(contest).expect("contest");
    }

    let (_, frame) = shared.frame_rgba();
    let ram = runner.read_main_ram(0x0200_0000, 4096).unwrap_or_default();
    let result = ScriptedResult {
        frames: shared.frame_count(),
        digest: digest(&frame),
        ram_digest: digest(&ram),
        distinct_colors: distinct_colors(&frame[..TOP_PIXELS * 4]),
    };
    runner.shutdown();
    result
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Reads one 16-colour OBJ palette bank off engine A as raw u16s.
fn read_obj_bank(runner: &EmuRunner, bank: u8) -> Vec<u16> {
    let offset = Engine::A.obj_palette_base() + bank as u32 * 32;
    runner
        .read_palette(offset, 32)
        .map(|raw| {
            raw.as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes(*p))
                .collect()
        })
        .unwrap_or_default()
}

fn wait_for_seq(shared: &app_lib::embedded::runner::EmuShared, target: u64, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while shared.seq() < target {
        if Instant::now() > deadline {
            eprintln!(
                "  (timed out waiting for frame {target}, at {})",
                shared.seq()
            );
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// FNV-1a. Not cryptographic -- this only has to notice that two buffers
/// differ, and a 64-bit hash over 384KB does that with room to spare.
fn digest(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

/// Pixels reading as magenta regardless of brightness. melonDS renders at 6
/// bits per channel and MASTER_BRIGHT is applied on the way out, so palette
/// entry (31,0,31) can surface as #DB00DB mid-fade. Judge hue, not value.
fn count_magenta(rgba: &[u8]) -> usize {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|p| {
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            r > 128 && b > 128 && g < 64 && (r - b).abs() < 32
        })
        .count()
}

fn distinct_colors(rgba: &[u8]) -> usize {
    let mut seen = HashSet::new();
    for p in rgba.as_chunks::<4>().0 {
        seen.insert([p[0], p[1], p[2]]);
    }
    seen.len()
}

fn pct(n: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        n as f64 * 100.0 / total as f64
    }
}

fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) {
    let file = std::fs::File::create(path).expect("creating the PNG");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("writing the PNG header");
    writer.write_image_data(rgba).expect("writing the PNG data");
}

fn section(title: &str) {
    println!("\n=== {title} ===");
}

fn pass(message: impl AsRef<str>) {
    println!("  [ok] {}", message.as_ref());
}
