//! Integration tests that need a real cartridge.
//!
//! Skipped (passing, with a note) unless `SHIMMEROGUE_ROM` points at a `.nds`
//! file, so `cargo test` stays green on a machine without one. No save path is
//! ever configured, so nothing is written next to the ROM.
//!
//! ```text
//! SHIMMEROGUE_ROM="/path/to/White2.nds" cargo test --release --test rom_integration -- --nocapture
//! ```
//!
//! Run these in release: a debug-profile emulator is roughly an order of
//! magnitude slower and the boot-to-title tests become tedious.

use std::sync::{Mutex, MutexGuard, OnceLock};

use melonds_sys::{Bgr555, Config, Emulator, Engine, Keys, LogLevel, MDS_PALETTE_SIZE};

/// Emulator instances are individually cheap but collectively heavy (the JIT
/// reserves large fast-memory regions per instance), so only ever stand one
/// up at a time even though cargo runs tests in parallel.
fn serialize() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
}

fn rom_path() -> Option<String> {
    std::env::var("SHIMMEROGUE_ROM").ok().filter(|p| !p.is_empty())
}

/// Boots a console and returns it, or `None` if no ROM is configured.
fn booted() -> Option<Emulator> {
    let path = rom_path()?;
    melonds_sys::set_log_level(LogLevel::Error);
    let mut emu = Emulator::new(&Config::default()).expect("creating the emulated DS");
    emu.load_rom_file(&path, None).expect("loading the ROM");
    emu.boot(Some("rom.nds")).expect("direct boot");
    Some(emu)
}

macro_rules! require_rom {
    ($emu:ident) => {
        let Some(mut $emu) = booted() else {
            eprintln!("skipping: set SHIMMEROGUE_ROM to run this test");
            return;
        };
    };
}

/// Steps the console until the top screen shows a reasonable amount of colour,
/// tapping A/START to push through the intro. Returns false if it never got
/// there.
fn advance_to_title(emu: &mut Emulator) -> bool {
    for _ in 0..120 {
        emu.set_keys(Keys::A | Keys::START).unwrap();
        emu.run_frames(4);
        emu.set_keys(Keys::none()).unwrap();
        emu.run_frames(16);

        if let Some(fb) = emu.framebuffer(0) {
            let mut seen = std::collections::HashSet::new();
            for px in fb {
                seen.insert(px & 0x00FF_FFFF);
                if seen.len() >= 16 {
                    return true;
                }
            }
        }
    }
    false
}

fn count_magenta(rgba: &[u8]) -> usize {
    rgba.as_chunks::<4>().0.iter()
        .filter(|p| {
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            r > 128 && b > 128 && g < 64 && (r - b).abs() < 32
        })
        .count()
}

#[test]
fn boots_and_runs_frames_without_stopping() {
    let _guard = serialize();
    require_rom!(emu);

    assert!(emu.is_running(), "console should be running right after boot");
    let ran = emu.run_frames(600);
    assert_eq!(ran, 600, "console stopped early: reason {:?}", emu.stop_reason());
    assert_eq!(emu.frame_count(), 600);
    assert_eq!(emu.stop_reason(), None, "core signalled a stop");
}

#[test]
fn game_code_matches_between_rom_header_and_main_ram() {
    let _guard = serialize();
    require_rom!(emu);

    let code = emu.game_code().expect("reading the game code");
    assert_eq!(code.len(), 4, "game code should be 4 characters, got {code:?}");

    // Direct boot copies the cart header into main RAM at 0x027FFE00, with the
    // game code at +0x0C. If main RAM addressing were off, this wouldn't line
    // up -- and the same addressing is what party reads will depend on.
    emu.run_frames(60);
    let header = emu.main_ram(0x027FFE00, 0x10).expect("reading main RAM");
    let in_ram = String::from_utf8_lossy(&header[0x0C..0x10]);
    assert_eq!(in_ram, code, "game code in main RAM disagrees with the ROM header");
}

#[test]
fn palette_writes_round_trip_and_do_not_bleed_into_neighbours() {
    let _guard = serialize();
    require_rom!(emu);
    emu.run_frames(300);

    for engine in [Engine::A, Engine::B] {
        let bank = 5u8;
        let original = emu.obj_palette_bank(engine, bank).unwrap();
        let before_prev = emu.obj_palette_bank(engine, bank - 1).unwrap();
        let before_next = emu.obj_palette_bank(engine, bank + 1).unwrap();

        // A pattern, not a constant: a constant would hide an off-by-one in
        // the byte ordering or the bank stride.
        let mut pattern = [Bgr555::default(); 16];
        for (i, c) in pattern.iter_mut().enumerate() {
            *c = Bgr555::from_parts(i as u8 * 2, 31 - i as u8, i as u8);
        }

        emu.write_obj_palette_bank(engine, bank, &pattern).unwrap();
        assert_eq!(
            emu.obj_palette_bank(engine, bank).unwrap(),
            pattern,
            "{engine:?} bank {bank} did not read back what was written"
        );
        assert_eq!(
            emu.obj_palette_bank(engine, bank - 1).unwrap(),
            before_prev,
            "{engine:?} bank {bank} write bled into bank {}",
            bank - 1
        );
        assert_eq!(
            emu.obj_palette_bank(engine, bank + 1).unwrap(),
            before_next,
            "{engine:?} bank {bank} write bled into bank {}",
            bank + 1
        );

        emu.write_obj_palette_bank(engine, bank, &original).unwrap();
        assert_eq!(emu.obj_palette_bank(engine, bank).unwrap(), original);
    }
}

#[test]
fn palette_reads_and_writes_are_bounds_checked() {
    let _guard = serialize();
    require_rom!(emu);

    let mut out = [0u8; 8];
    assert!(emu.read_palette_into(MDS_PALETTE_SIZE as u32 - 4, &mut out).is_err());
    assert!(emu.write_palette(MDS_PALETTE_SIZE as u32 - 4, &out).is_err());
    // Exactly reaching the end is fine.
    assert!(emu.read_palette_into(MDS_PALETTE_SIZE as u32 - 8, &mut out).is_ok());
}

#[test]
fn framebuffers_have_the_right_shape_and_survive_frames() {
    let _guard = serialize();
    require_rom!(emu);
    emu.run_frames(300);

    for screen in 0..2 {
        let fb = emu.framebuffer(screen).expect("framebuffer should be allocated");
        assert_eq!(fb.len(), melonds_sys::SCREEN_PIXELS);

        let rgba = emu.framebuffer_rgba(screen).expect("RGBA copy");
        assert_eq!(rgba.len(), melonds_sys::SCREEN_PIXELS * 4);
        assert!(rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0xFF), "alpha must be opaque");
    }
}

/// The one that matters: a palette write from Rust must change what the
/// emulated GPU actually draws, not merely what reads back out of memory.
#[test]
fn writing_the_palette_changes_the_rendered_frame() {
    let _guard = serialize();
    require_rom!(emu);

    if !advance_to_title(&mut emu) {
        eprintln!("skipping: never reached a frame with enough colour to judge");
        return;
    }

    let baseline = count_magenta(&emu.framebuffer_rgba(0).unwrap());
    let total = melonds_sys::SCREEN_PIXELS;
    assert!(
        baseline < total / 100,
        "the screen was already magenta before the test touched anything"
    );

    let original = emu.palette(0, MDS_PALETTE_SIZE as u32).unwrap();
    let marker = Bgr555::from_rgb8(255, 0, 255);
    let flooded: Vec<u8> = std::iter::repeat_n(marker.0.to_le_bytes(), MDS_PALETTE_SIZE / 2)
        .flatten()
        .collect();

    emu.write_palette(0, &flooded).unwrap();
    emu.run_frame();
    let after = count_magenta(&emu.framebuffer_rgba(0).unwrap());
    assert!(
        after > total / 2,
        "flooding palette RAM only turned {after}/{total} pixels magenta; the write \
         did not reach the renderer"
    );

    emu.write_palette(0, &original).unwrap();
    emu.run_frame();
    let restored = count_magenta(&emu.framebuffer_rgba(0).unwrap());
    assert!(
        restored < total / 100,
        "restoring the palette left {restored}/{total} pixels magenta"
    );
}

/// OBJ VRAM is the one region that is genuinely stale until the coherence
/// pass runs. This doesn't assert on content (what's in VRAM depends entirely
/// on where the game is), only that the call path works and is stable.
#[test]
fn obj_vram_reads_succeed_and_are_bounds_checked() {
    let _guard = serialize();
    require_rom!(emu);
    advance_to_title(&mut emu);

    let mut buf = [0u8; 64];
    emu.read_obj_vram(Engine::A, 0, &mut buf).expect("engine A OBJ VRAM");
    emu.read_obj_vram(Engine::B, 0, &mut buf).expect("engine B OBJ VRAM");

    // Engine A's flat OBJ mirror is 256KB, engine B's 128KB.
    let mut one = [0u8; 1];
    assert!(emu.read_obj_vram(Engine::A, 256 * 1024 - 1, &mut one).is_ok());
    assert!(emu.read_obj_vram(Engine::A, 256 * 1024, &mut one).is_err());
    assert!(emu.read_obj_vram(Engine::B, 128 * 1024 - 1, &mut one).is_ok());
    assert!(emu.read_obj_vram(Engine::B, 128 * 1024, &mut one).is_err());

    // Reading twice with no frame in between must agree -- if the coherence
    // pass were being applied inconsistently, it wouldn't.
    let mut again = [0u8; 64];
    emu.read_obj_vram(Engine::A, 0, &mut again).unwrap();
    emu.read_obj_vram(Engine::A, 0, &mut buf).unwrap();
    assert_eq!(buf, again);
}

#[test]
fn oam_decodes_into_sprites() {
    let _guard = serialize();
    require_rom!(emu);
    advance_to_title(&mut emu);

    for engine in [Engine::A, Engine::B] {
        let sprites = emu.sprites(engine).expect("decoding OAM");
        assert_eq!(sprites.len(), melonds_sys::SPRITES_PER_ENGINE);
        for (i, s) in sprites.iter().enumerate() {
            assert_eq!(s.index, i);
            assert!(s.palette_bank() < 16);
            assert!(s.tile_index() < 1024);
            assert!(s.priority() < 4);
            assert!(s.x() < 512);
        }
        // Raw OAM bytes must agree with the decoded view.
        let raw = emu.oam(engine.oam_base(), 8).unwrap();
        assert_eq!(u16::from_le_bytes([raw[4], raw[5]]), sprites[0].attrib[2]);
    }
}
