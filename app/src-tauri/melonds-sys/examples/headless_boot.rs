//! End-to-end proof that the embedded melonDS core boots a real cartridge
//! headlessly and that `GPU::Palette` is readable *and writable* from Rust --
//! the one thing RetroArch's UDP interface could not do, and the whole reason
//! this crate exists.
//!
//! Usage:
//!
//! ```text
//! SHIMMEROGUE_ROM="/path/to/White2.nds" cargo run --example headless_boot
//! SHIMMEROGUE_ROM=... cargo run --release --example headless_boot -- 1800
//! ```
//!
//! The optional positional argument is how many frames to run (default 600,
//! ~10 seconds of emulated time). No input is injected, so the game sits on
//! its intro/title sequence -- which is fine: the proof is that the core runs
//! thousands of frames without crashing and that palette RAM round-trips.
//!
//! Nothing is written to disk: no save path is configured, so save data stays
//! in memory and the ROM's directory is never touched.

use std::time::Instant;

use melonds_sys::{Bgr555, Config, Emulator, Engine, LogLevel, PALETTE_BANK_COLORS};

fn main() {
    let rom_path = match std::env::var("SHIMMEROGUE_ROM") {
        Ok(p) => p,
        Err(_) => {
            eprintln!(
                "Set SHIMMEROGUE_ROM to the path of a .nds ROM.\n\
                 Nothing is written next to the ROM; saves stay in memory."
            );
            std::process::exit(2);
        }
    };

    let frames: u32 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(600);

    melonds_sys::set_log_level(LogLevel::Warn);

    println!("melonDS core version: {}", melonds_sys::core_version());
    println!(
        "ARM recompiler:       {}",
        if melonds_sys::jit_available() { "compiled in" } else { "not available (interpreter)" }
    );

    let mut emu = Emulator::new(&Config::default()).expect("creating the emulated DS");
    println!("[ok]  console created (FreeBIOS + generated firmware, no dumps needed)");

    emu.load_rom_file(&rom_path, None).expect("loading the ROM");
    let code = emu.game_code().unwrap_or_else(|_| "????".into());
    println!("[ok]  ROM loaded, game code {code:?}");

    let rom_name = std::path::Path::new(&rom_path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned());
    emu.boot(rom_name.as_deref()).expect("direct boot");
    println!("[ok]  direct-booted past the firmware menu; running: {}", emu.is_running());

    // ---- run frames -------------------------------------------------------
    let start = Instant::now();
    let ran = emu.run_frames(frames);
    let elapsed = start.elapsed();

    println!(
        "[ok]  ran {ran}/{frames} frames in {:.2}s ({:.0} fps, {:.1}x realtime)",
        elapsed.as_secs_f64(),
        ran as f64 / elapsed.as_secs_f64(),
        (ran as f64 / elapsed.as_secs_f64()) / 59.8261,
    );
    println!(
        "      frame counter {}, still running: {}, stop reason: {:?}",
        emu.frame_count(),
        emu.is_running(),
        emu.stop_reason()
    );

    if ran < frames {
        eprintln!("[!!]  the console stopped early -- see the stop reason above");
    }

    // ---- palette read/write round trip ------------------------------------
    // The key proof. Whatever is in palette RAM at this point in boot, we must
    // be able to read it, overwrite 32 bytes of it, read exactly that back,
    // and restore the original.
    let bank = 3u8;
    let original = emu
        .obj_palette_bank(Engine::A, bank)
        .expect("reading engine A OBJ palette bank 3");
    println!("\n[ok]  engine A OBJ palette bank {bank} before write:");
    print_bank(&original);

    let magenta = [Bgr555::from_rgb8(255, 0, 255); PALETTE_BANK_COLORS];
    emu.write_obj_palette_bank(Engine::A, bank, &magenta)
        .expect("writing engine A OBJ palette bank 3");

    let after = emu
        .obj_palette_bank(Engine::A, bank)
        .expect("re-reading engine A OBJ palette bank 3");
    assert_eq!(after, magenta, "palette write did not round-trip");
    println!("[ok]  wrote 16x magenta (0x{:04X}) and read back exactly that", magenta[0].0);

    // Writing one bank must not disturb its neighbours, or a recolor would
    // smear across unrelated sprites.
    let neighbour_before = emu.obj_palette_bank(Engine::A, bank + 1).unwrap();
    emu.write_obj_palette_bank(Engine::A, bank, &original).expect("restoring the bank");
    let restored = emu.obj_palette_bank(Engine::A, bank).unwrap();
    assert_eq!(restored, original, "restore did not round-trip");
    assert_eq!(
        emu.obj_palette_bank(Engine::A, bank + 1).unwrap(),
        neighbour_before,
        "writing bank {bank} disturbed bank {}",
        bank + 1
    );
    println!("[ok]  restored the original bank; adjacent bank untouched");

    // ---- OAM / DISPCNT ----------------------------------------------------
    for engine in [Engine::A, Engine::B] {
        let dispcnt = emu.dispcnt(engine).unwrap();
        let active = emu.active_sprites(engine).unwrap();
        println!(
            "\n[ok]  engine {engine:?}: DISPCNT=0x{dispcnt:08X} (OBJ {}, ext-pal {}), {} active sprite(s)",
            if dispcnt & (1 << 12) != 0 { "on" } else { "off" },
            if dispcnt & (1 << 31) != 0 { "ON" } else { "off" },
            active.len(),
        );
        for s in active.iter().take(6) {
            println!(
                "        #{:<3} x={:<3} y={:<3} {}x{} {} bank={} tile=0x{:03X} prio={}",
                s.index,
                s.x(),
                s.y(),
                s.size().0,
                s.size().1,
                if s.is_256_color() { "8bpp" } else { "4bpp" },
                s.palette_bank(),
                s.tile_index(),
                s.priority(),
            );
        }
        if active.len() > 6 {
            println!("        ... and {} more", active.len() - 6);
        }
    }

    // ---- OBJ VRAM (the path that *does* need coherence handling) ----------
    let mut tile = [0u8; 32];
    emu.read_obj_vram(Engine::A, 0, &mut tile).expect("reading engine A OBJ VRAM");
    println!(
        "\n[ok]  engine A OBJ VRAM first 32 bytes (post-coherence): {}",
        hex(&tile)
    );

    // ---- main RAM ---------------------------------------------------------
    // 0x027FFE00 holds the cartridge header that the firmware/direct boot
    // copies into main RAM, so the game code should appear at +0x0C. This is
    // a cheap check that main RAM reads land where we think they do.
    let header = emu.main_ram(0x027FFE00, 16).expect("reading main RAM");
    let code_in_ram = String::from_utf8_lossy(&header[0x0C..0x10]).into_owned();
    println!(
        "[ok]  main RAM @0x027FFE00: {} -> game code in RAM {code_in_ram:?}",
        hex(&header)
    );
    if code_in_ram == code {
        println!("      matches the ROM header: main RAM addressing is correct");
    } else {
        println!("      (does not match {code:?} -- the game may have reclaimed this area)");
    }

    // ---- framebuffer ------------------------------------------------------
    for screen in 0..2 {
        match emu.framebuffer_rgba(screen) {
            Ok(rgba) => {
                let nonblack = rgba
                    .as_chunks::<4>().0.iter()
                    .filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0)
                    .count();
                println!(
                    "[ok]  screen {screen}: {} RGBA bytes, {nonblack}/{} non-black pixels",
                    rgba.len(),
                    rgba.len() / 4
                );
            }
            Err(e) => println!("[!!]  screen {screen}: {e}"),
        }
    }

    println!("\nDone. Palette RAM is readable and writable from Rust in-process.");
}

fn print_bank(colors: &[Bgr555; PALETTE_BANK_COLORS]) {
    for (i, c) in colors.iter().enumerate() {
        let (r, g, b) = c.to_rgb8();
        print!("        {i:2}: 0x{:04X} #{r:02X}{g:02X}{b:02X}", c.0);
        if i % 4 == 3 {
            println!();
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}
