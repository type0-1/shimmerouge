//! Drives the embedded emulator from a tiny text script, dumping PNGs as it
//! goes, and runs the GPU probe at the end.
//!
//! This exists because the two open battle-time questions
//! (`docs/MELONDS_EMBEDDING.md` §8) need the game to be *in a wild battle*,
//! and there is no savestate support yet. Reaching a given game state by hand
//! every time is the bottleneck; this makes it a repeatable one-liner, and
//! the PNG checkpoints make it possible to work out what the next step should
//! be without watching the screen.
//!
//! # Script syntax
//!
//! Steps are separated by `,`. Whitespace around a step is ignored.
//!
//! | Step | Meaning |
//! | --- | --- |
//! | `wait:N` | run `N` frames with nothing held |
//! | `hold:BTN:N` | hold `BTN` for `N` frames |
//! | `tap:BTN:ON:OFF:TIMES` | press `ON` frames, release `OFF`, `TIMES` over |
//! | `touch:X:Y:N` | touch the bottom screen at (X,Y) for `N` frames |
//! | `shot:NAME` | dump the current frame as `NAME.png` |
//! | `probe:N` | run the GPU probe over `N` frames and print it |
//!
//! `BTN` is any name `input::key_for_button_name` accepts: `a b x y l r start
//! select up down left right`.
//!
//! **Tap, don't hold, to get through menus.** BW2 ignores a button that is
//! held across its own screen transitions, so `hold:a:600` sits on the logo
//! sequence forever where `tap:a:4:16:30` walks through it.
//!
//! # Usage
//!
//! ```text
//! export SHIMMEROGUE_ROM="/path/to/White 2.nds"
//! export SHIMMEROGUE_DUMP_DIR=/tmp/script
//! cargo run --release --example play_script -- \
//!   "wait:600, tap:a:4:16:40, shot:title, tap:start:4:16:6, shot:menu, probe:120"
//!
//! # continue from a copy of a real save (never the original):
//! SHIMMEROGUE_SAVE=/tmp/white2-copy.sav cargo run --release --example play_script -- "..."
//! ```

use std::path::{Path, PathBuf};

use app_lib::embedded::input::key_for_button_name;
use app_lib::embedded::runner::{EmuRunner, FRAME_HEIGHT, FRAME_WIDTH, GpuProbe};
use melonds_sys::{Config, Keys};

const TOP_PIXELS: usize = 256 * 192;

fn main() {
    let Ok(rom) = std::env::var("SHIMMEROGUE_ROM") else {
        eprintln!("Set SHIMMEROGUE_ROM to the path of a .nds ROM.");
        std::process::exit(2);
    };
    let save = std::env::var("SHIMMEROGUE_SAVE").ok().map(PathBuf::from);
    let dump_dir = std::env::var("SHIMMEROGUE_DUMP_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("shimmerogue-script"));
    std::fs::create_dir_all(&dump_dir).expect("creating the dump directory");

    let script = std::env::args().nth(1).unwrap_or_else(|| {
        // A sensible default: get past the intro to the title screen.
        "wait:400, tap:a:4:16:40, shot:after-intro, probe:120".to_string()
    });

    let steps = match parse(&script) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("bad script: {e}");
            std::process::exit(2);
        }
    };

    let runner = EmuRunner::spawn(Config::default());
    let shared = runner.shared().clone();
    // Paused, so every step is frame-exact and the script is reproducible.
    let code = runner
        .load_rom_paused(PathBuf::from(&rom), save.clone())
        .expect("booting the ROM");
    println!(
        "booted {code:?}{}",
        save.map_or(String::new(), |p| format!(" with save {}", p.display()))
    );
    println!("dumping to {}", dump_dir.display());

    for (i, step) in steps.iter().enumerate() {
        let before = shared.frame_count();
        match step {
            Step::Wait(n) => {
                runner.set_keys(Keys::none()).unwrap();
                runner.step(*n).unwrap();
            }
            Step::Hold(keys, n) => {
                runner.set_keys(*keys).unwrap();
                runner.step(*n).unwrap();
                runner.set_keys(Keys::none()).unwrap();
            }
            Step::Tap {
                keys,
                on,
                off,
                times,
            } => {
                for _ in 0..*times {
                    runner.set_keys(*keys).unwrap();
                    runner.step(*on).unwrap();
                    runner.set_keys(Keys::none()).unwrap();
                    runner.step(*off).unwrap();
                }
            }
            Step::Touch { x, y, frames } => {
                runner.touch(*x, *y).unwrap();
                runner.step(*frames).unwrap();
                runner.release_touch().unwrap();
                runner.step(2).unwrap();
            }
            Step::Shot(name) => {
                let (_, frame) = shared.frame_rgba();
                let path = dump_dir.join(format!("{name}.png"));
                write_png(&path, &frame);
                println!(
                    "  [{i}] shot {name}: frame {}, {} colours, {} -> {}",
                    shared.frame_count(),
                    distinct_colors(&frame[..TOP_PIXELS * 4]),
                    describe_state(&runner),
                    path.display()
                );
                continue;
            }
            Step::Probe(n) => {
                let probe = runner.probe(*n).expect("probing");
                print_probe(&probe);
                continue;
            }
        }
        println!(
            "  [{i}] {step:?}: frames {} -> {}",
            before,
            shared.frame_count()
        );
    }

    // Always leave a final frame behind, so a run that ends somewhere
    // unexpected is still diagnosable.
    let (_, frame) = shared.frame_rgba();
    let path = dump_dir.join("final.png");
    write_png(&path, &frame);
    println!(
        "\nended at frame {} ({} distinct colours on the top screen) -> {}",
        shared.frame_count(),
        distinct_colors(&frame[..TOP_PIXELS * 4]),
        path.display()
    );

    runner.shutdown();
}

// ---------------------------------------------------------------------------
// Script parsing
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum Step {
    Wait(u32),
    Hold(Keys, u32),
    Tap {
        keys: Keys,
        on: u32,
        off: u32,
        times: u32,
    },
    Touch {
        x: u16,
        y: u16,
        frames: u32,
    },
    Shot(String),
    Probe(u32),
}

fn parse(script: &str) -> Result<Vec<Step>, String> {
    script
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(parse_step)
        .collect()
}

fn parse_step(step: &str) -> Result<Step, String> {
    let parts: Vec<&str> = step.split(':').collect();
    let num = |s: &str| {
        s.parse::<u32>()
            .map_err(|_| format!("'{s}' is not a number"))
    };
    let btn = |s: &str| key_for_button_name(s).ok_or_else(|| format!("'{s}' is not a DS button"));

    Ok(match parts.as_slice() {
        ["wait", n] => Step::Wait(num(n)?),
        ["hold", b, n] => Step::Hold(btn(b)?, num(n)?),
        ["tap", b, on, off, times] => Step::Tap {
            keys: btn(b)?,
            on: num(on)?,
            off: num(off)?,
            times: num(times)?,
        },
        ["tap", b, times] => Step::Tap {
            keys: btn(b)?,
            on: 4,
            off: 16,
            times: num(times)?,
        },
        ["touch", x, y, n] => Step::Touch {
            x: num(x)? as u16,
            y: num(y)? as u16,
            frames: num(n)?,
        },
        ["shot", name] => Step::Shot((*name).to_string()),
        ["probe", n] => Step::Probe(num(n)?),
        ["probe"] => Step::Probe(120),
        _ => return Err(format!("unrecognised step '{step}'")),
    })
}

// ---------------------------------------------------------------------------
// Output
// ---------------------------------------------------------------------------

fn print_probe(p: &GpuProbe) {
    println!("  --- GPU probe at frame {} ---", p.frame);
    println!(
        "      DISPCNT A=0x{:08X}  B=0x{:08X}",
        p.dispcnt_a, p.dispcnt_b
    );
    println!(
        "      OBJ ext-pal (bit 31): A={} B={}   BG ext-pal (bit 30): A={} B={}",
        p.obj_extpal_a, p.obj_extpal_b, p.bg_extpal_a, p.bg_extpal_b
    );
    println!(
        "      OBJ enabled (bit 12): A={} B={}",
        p.obj_enabled_a, p.obj_enabled_b
    );
    println!(
        "      palette churn: {:.2} B/frame of 2048 over {} frames (peak {} B in one frame)",
        p.palette_churn_bytes as f64 / p.sample_frames.max(1) as f64,
        p.sample_frames,
        p.peak_frame_churn_bytes
    );
    println!(
        "      engine A OBJ block: {:.2} B/frame of 512",
        p.obj_a_churn_bytes as f64 / p.sample_frames.max(1) as f64
    );
    println!(
        "      active sprites A={} B={}; 64x64 4bpp banks on A: {:?}",
        p.active_sprites_a, p.active_sprites_b, p.large_4bpp_banks_a
    );
    if let Some(e) = &p.error {
        println!("      error: {e}");
    }
}

/// Where the game thinks it is, read out of main RAM rather than guessed from
/// pixels: the current zone (via `white2_addresses`' pointer chain), the party
/// size, and whether a battle is live.
///
/// Navigating by screenshot alone is slow and ambiguous — two streets look
/// alike, and "did that dialogue actually advance?" is invisible. These three
/// numbers answer "have I changed map", "do I have a Pokemon yet" and "am I in
/// a battle", which are exactly the questions a run to a battle has to keep
/// asking. It also re-uses the addresses the RetroArch path already trusts,
/// so it doubles as a cross-check that `emu_read_main_ram` agrees with them.
fn describe_state(runner: &EmuRunner) -> String {
    use app_lib::white2_addresses as addr;

    let zone = (|| {
        let ptr = runner.read_main_ram(addr::MAIN_POINTER_ADDR, 4).ok()?;
        let main_ptr = u32::from_le_bytes(ptr.try_into().ok()?);
        let base = 0x0200_0000u32.wrapping_add(main_ptr & 0x00FF_FFFF);
        let cur = runner
            .read_main_ram(base.wrapping_add(addr::CURRENT_ZONE_OFFSET), 2)
            .ok()?;
        let par = runner
            .read_main_ram(base.wrapping_add(addr::PARENT_ZONE_OFFSET), 2)
            .ok()?;
        let cur = u16::from_le_bytes(cur.try_into().ok()?);
        let par = u16::from_le_bytes(par.try_into().ok()?);
        if cur > 2000 || par > 2000 {
            return None;
        }
        Some(format!(
            "zone {cur} ({})",
            app_lib::white2_zones::area_name(cur, par)
        ))
    })()
    .unwrap_or_else(|| "zone ?".to_string());

    let party = runner
        .read_main_ram(addr::PARTY_COUNT, 1)
        .ok()
        .and_then(|b| b.first().copied())
        .map(|n| n.to_string())
        .unwrap_or_else(|| "?".into());

    // A decodable Pokemon at ENEMY_BASE is the same signal `live_driver` uses
    // to detect a wild encounter.
    let battle = runner
        .read_main_ram(addr::ENEMY_BASE, 220)
        .ok()
        .and_then(|b| app_lib::gen5_party::decrypt_party_pokemon(&b))
        .map(|p| format!("BATTLE vs species {} lv{}", p.species, p.level))
        .unwrap_or_else(|| "no battle".into());

    format!("{zone}, party {party}, {battle}")
}

fn distinct_colors(rgba: &[u8]) -> usize {
    let mut seen = std::collections::HashSet::new();
    for p in rgba.as_chunks::<4>().0 {
        seen.insert([p[0], p[1], p[2]]);
    }
    seen.len()
}

fn write_png(path: &Path, rgba: &[u8]) {
    let file = std::fs::File::create(path).expect("creating the PNG");
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(file),
        FRAME_WIDTH as u32,
        FRAME_HEIGHT as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("writing the PNG header");
    writer.write_image_data(rgba).expect("writing the PNG data");
}
