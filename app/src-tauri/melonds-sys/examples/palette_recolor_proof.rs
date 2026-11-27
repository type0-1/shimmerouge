//! Proves that a palette write from Rust actually changes what the emulated
//! GPU renders -- not just that the bytes round-trip in memory.
//!
//! The round-trip test in `headless_boot` shows `GPU::Palette` is reachable.
//! This goes one step further and closes the loop that the whole variant
//! feature depends on:
//!
//!   1. boot, and step frames (tapping A/START) until something is on screen
//!   2. snapshot the top screen
//!   3. overwrite palette RAM with a flat marker colour
//!   4. run exactly one more frame
//!   5. snapshot again -- if the renderer honoured the write, the frame is now
//!      dominated by the marker colour
//!   6. restore the original palette, run one frame, and confirm the frame
//!      comes back
//!
//! It also measures something practically important: how much of palette RAM
//! the game rewrites on its own each frame. A recolor has to be reapplied
//! often enough to beat the game's own palette DMA, and this says how often.
//!
//! Usage:
//!
//! ```text
//! SHIMMEROGUE_ROM="/path/to/White2.nds" cargo run --release --example palette_recolor_proof
//! # optionally also dump before/after/restored frames as PPM images:
//! SHIMMEROGUE_ROM=... SHIMMEROGUE_DUMP_DIR=/tmp/frames cargo run --release --example palette_recolor_proof
//! ```

use std::path::PathBuf;

use melonds_sys::{Bgr555, Config, Emulator, Engine, Keys, LogLevel, MDS_PALETTE_SIZE};

const TOP_SCREEN: usize = 0;

fn main() {
    let Ok(rom_path) = std::env::var("SHIMMEROGUE_ROM") else {
        eprintln!("Set SHIMMEROGUE_ROM to the path of a .nds ROM.");
        std::process::exit(2);
    };
    let dump_dir = std::env::var("SHIMMEROGUE_DUMP_DIR").ok().map(PathBuf::from);

    melonds_sys::set_log_level(LogLevel::Error);

    let mut emu = Emulator::new(&Config::default()).expect("creating the emulated DS");
    emu.load_rom_file(&rom_path, None).expect("loading the ROM");
    emu.boot(Some("rom.nds")).expect("direct boot");
    println!("booted {:?}", emu.game_code().unwrap_or_default());

    // ---- 1. get to something worth looking at -----------------------------
    // No input at all leaves the game on its logo/cinematic sequence. Tapping
    // A and START pushes through it. We stop as soon as the top screen has a
    // reasonable amount of colour variety, so this doesn't depend on exact
    // frame timings of the intro.
    let mut reached = None;
    for chunk in 0..120 {
        // Hold for 4 frames, release for 16 -- the game ignores inputs that
        // are held across its own transitions.
        emu.set_keys(Keys::A | Keys::START).unwrap();
        emu.run_frames(4);
        emu.set_keys(Keys::none()).unwrap();
        emu.run_frames(16);

        let colors = distinct_colors(&emu, TOP_SCREEN);
        if colors >= 16 {
            reached = Some((chunk * 20 + 20, colors));
            break;
        }
    }

    match reached {
        Some((frame, colors)) => {
            println!("frame {frame}: top screen has {colors} distinct colours -- good enough")
        }
        None => {
            println!(
                "never got a varied frame after {} frames; carrying on anyway",
                emu.frame_count()
            );
        }
    }

    // ---- how much palette RAM does the game rewrite per frame? ------------
    let before_frame = emu.palette(0, MDS_PALETTE_SIZE as u32).unwrap();
    emu.run_frame();
    let after_frame = emu.palette(0, MDS_PALETTE_SIZE as u32).unwrap();
    let churn = before_frame
        .iter()
        .zip(&after_frame)
        .filter(|(a, b)| a != b)
        .count();
    println!(
        "palette churn: {churn}/{MDS_PALETTE_SIZE} bytes changed by the game in one frame \
         ({:.1}%)",
        churn as f64 * 100.0 / MDS_PALETTE_SIZE as f64
    );

    // ---- 2. control: how much does a frame change on its own? -------------
    // Without this the comparison below proves nothing: the game animates,
    // so *some* pixels change every frame regardless of what we do.
    let original_palette = emu.palette(0, MDS_PALETTE_SIZE as u32).unwrap();
    let control_a = emu.framebuffer_rgba(TOP_SCREEN).unwrap();
    emu.run_frame();
    let frame_before = emu.framebuffer_rgba(TOP_SCREEN).unwrap();
    let total_px = frame_before.len() / 4;
    let control_changed = diff_pixels(&control_a, &frame_before);
    let baseline_magenta = count_magenta(&frame_before);
    println!(
        "control: {control_changed}/{total_px} pixels differ between two untouched frames \
         ({:.1}%) -- the title screen is mid-fade, so raw \"did pixels change\" is a weak \
         signal here",
        pct(control_changed, total_px)
    );
    println!(
        "control: {baseline_magenta} magenta-hued pixels before we touch anything ({:.1}%)",
        pct(baseline_magenta, total_px)
    );

    // ---- 3+4. flood the palette and render one frame ----------------------
    let marker = Bgr555::from_rgb8(255, 0, 255); // magenta: nothing in BW2 looks like this
    let flooded: Vec<u8> = std::iter::repeat_n(marker.0.to_le_bytes(), MDS_PALETTE_SIZE / 2)
        .flatten()
        .collect();
    emu.write_palette(0, &flooded).expect("flooding palette RAM");
    emu.run_frame();

    let frame_after = emu.framebuffer_rgba(TOP_SCREEN).unwrap();

    // ---- 5. did it land? --------------------------------------------------
    //
    // Deliberately not an exact RGB match. melonDS renders internally at 6
    // bits per channel and the DS applies MASTER_BRIGHT on the way out, so a
    // palette entry of (31,0,31) can surface as #DB00DB rather than #FF00FF
    // whenever the screen is mid-fade. Judge the hue, not the exact value.
    let changed_px = diff_pixels(&frame_before, &frame_after);
    let (dominant, dominant_count) = dominant_color(&frame_after);
    let marker_px = count_magenta(&frame_after);

    println!(
        "\nafter flooding the palette: {changed_px}/{total_px} pixels changed ({:.1}%)",
        pct(changed_px, total_px)
    );
    println!(
        "  dominant colour #{:02X}{:02X}{:02X} covers {dominant_count} px ({:.1}%)",
        dominant[0],
        dominant[1],
        dominant[2],
        pct(dominant_count, total_px)
    );
    println!(
        "  magenta-hued pixels: {marker_px} ({:.1}%)",
        pct(marker_px, total_px)
    );

    // ---- 6. restore -------------------------------------------------------
    emu.write_palette(0, &original_palette).expect("restoring palette RAM");
    emu.run_frame();
    let frame_restored = emu.framebuffer_rgba(TOP_SCREEN).unwrap();
    let still_marker = count_magenta(&frame_restored);
    println!(
        "after restoring the palette: {still_marker} magenta-hued pixels remain ({:.1}%)",
        pct(still_marker, total_px)
    );

    if let Some(dir) = &dump_dir {
        std::fs::create_dir_all(dir).expect("creating the dump directory");
        for (name, frame) in [
            ("before", &frame_before),
            ("after", &frame_after),
            ("restored", &frame_restored),
        ] {
            let path = dir.join(format!("top_{name}.ppm"));
            write_ppm(&path, frame).expect("writing PPM");
            println!("wrote {}", path.display());
        }
    }

    // ---- verdict ----------------------------------------------------------
    println!();
    // The hue is the signal, in three parts: it isn't there to begin with, it
    // is there after the write, and it is gone again after the restore. Raw
    // "pixels changed" can't carry the argument because the screen fades on
    // its own every frame.
    let appeared = marker_px > total_px / 2 && baseline_magenta < total_px / 100;
    let recovered = still_marker < total_px / 100;
    if appeared && recovered {
        println!(
            "PASS: {:.1}% of the frame was magenta-hued after writing GPU::Palette from \
             Rust, up from {:.1}% before, and back to {:.1}% once the original palette \
             was restored.",
            pct(marker_px, total_px),
            pct(baseline_magenta, total_px),
            pct(still_marker, total_px),
        );
        println!("The recolor mechanism works end to end, in process, with no RetroArch.");
    } else if appeared {
        println!(
            "PARTIAL: the write landed ({:.1}% magenta) but restoring the palette left \
             {:.1}% behind -- something else is writing palette RAM.",
            pct(marker_px, total_px),
            pct(still_marker, total_px),
        );
    } else if changed_px > control_changed {
        println!(
            "PARTIAL: the palette write changed the frame well beyond the baseline, but \
             the result isn't predominantly the marker hue. That is what you'd expect if \
             the visible layers draw from extended palettes in VRAM rather than the \
             standard 2KB block -- engine A DISPCNT is 0x{:08X} (ext BG pal bit 30 = {}, \
             ext OBJ pal bit 31 = {}).",
            emu.dispcnt(Engine::A).unwrap_or(0),
            emu.dispcnt(Engine::A).unwrap_or(0) >> 30 & 1,
            emu.dispcnt(Engine::A).unwrap_or(0) >> 31 & 1,
        );
    } else {
        println!(
            "FAIL: flooding palette RAM changed no more than the natural per-frame churn. \
             Either nothing on screen draws from the standard palette right now, or the \
             write isn't reaching the renderer."
        );
        std::process::exit(1);
    }
}

fn pct(n: usize, total: usize) -> f64 {
    if total == 0 { 0.0 } else { n as f64 * 100.0 / total as f64 }
}

fn diff_pixels(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(x, y)| x[0..3] != y[0..3])
        .count()
}

/// Pixels that read as magenta regardless of exact brightness: red and blue
/// both high and roughly equal, green near zero.
fn count_magenta(rgba: &[u8]) -> usize {
    rgba.as_chunks::<4>().0.iter()
        .filter(|p| {
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            r > 128 && b > 128 && g < 64 && (r - b).abs() < 32
        })
        .count()
}

fn dominant_color(rgba: &[u8]) -> ([u8; 3], usize) {
    let mut counts: std::collections::HashMap<[u8; 3], usize> = std::collections::HashMap::new();
    for p in rgba.as_chunks::<4>().0 {
        *counts.entry([p[0], p[1], p[2]]).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .unwrap_or(([0, 0, 0], 0))
}

fn distinct_colors(emu: &Emulator, screen: usize) -> usize {
    let Some(fb) = emu.framebuffer(screen) else {
        return 0;
    };
    let mut seen = std::collections::HashSet::new();
    for px in fb {
        seen.insert(px & 0x00FF_FFFF);
        if seen.len() > 64 {
            break;
        }
    }
    seen.len()
}

/// Binary PPM (P6) -- no image crate needed, and `open` / Preview handle it.
fn write_ppm(path: &std::path::Path, rgba: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = Vec::with_capacity(rgba.len());
    write!(
        out,
        "P6\n{} {}\n255\n",
        melonds_sys::MDS_SCREEN_WIDTH,
        melonds_sys::MDS_SCREEN_HEIGHT
    )?;
    for px in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&px[0..3]);
    }
    std::fs::write(path, out)
}
