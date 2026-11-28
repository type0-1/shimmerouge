//! Headless embedding of the melonDS NDS core, with direct access to the 2D
//! GPU state that decides what colour a sprite comes out.
//!
//! # Why this crate exists
//!
//! Shimmerogue's live data path ("Option A") talks to the `melondsds_libretro`
//! core through RetroArch's UDP `READ_CORE_MEMORY` / `WRITE_CORE_MEMORY`
//! network commands. That reaches main RAM fine -- party structs, player
//! state, map ids -- but a spike proved it cannot reach VRAM, palette RAM or
//! OAM at all: the libretro core simply doesn't publish those regions through
//! that interface. Recoloring a battle sprite therefore needs the emulator
//! *in process*, which is what this crate is: melonDS's `core` static library,
//! a minimal headless `Platform::` implementation, and a thin C ABI over the
//! handful of calls we actually need.
//!
//! # The recolor mechanism
//!
//! BW2 battle sprites are ordinary 2D indexed OBJ sprites (4bpp, 16 colours),
//! not 3D-engine textures. The relevant state is:
//!
//! * [`Emulator::palette`] / [`Emulator::write_palette`] -- melonDS's
//!   `GPU::Palette`, a flat 2KB array that is *always current*. It sits in
//!   front of none of the VRAM bank dirty-tracking machinery the 3D texture
//!   cache needs, so overwriting the right 32 bytes before a frame renders is
//!   the whole trick. Engine A's OBJ palettes live at `0x200..0x400` and
//!   engine B's at `0x600..0x800` ([`PaletteRegion`]); each 4bpp bank is 32
//!   bytes of BGR555 ([`Bgr555`]).
//! * [`Emulator::sprites`] -- `GPU::OAM`, the sprite attribute table. Attribute
//!   2's top nibble is the palette bank a given on-screen sprite uses, so this
//!   is how you find out *which* 32 bytes to overwrite.
//! * [`Emulator::read_obj_vram`] -- the actual tile pixel data. Unlike the
//!   palette this *is* behind the dirty/coherence machinery, which the shim
//!   handles. Only needed for identifying what's on screen, not for recoloring.
//!
//! # Example
//!
//! ```no_run
//! use melonds_sys::{Emulator, Config, Engine};
//!
//! let mut emu = Emulator::new(&Config::default())?;
//! emu.load_rom_file("White2.nds", None)?;
//! emu.boot(Some("White2.nds"))?;
//! emu.run_frames(600);
//!
//! // Paint engine A's OBJ palette bank 3 solid magenta.
//! let bank = [melonds_sys::Bgr555::from_rgb8(255, 0, 255); 16];
//! emu.write_obj_palette_bank(Engine::A, 3, &bank)?;
//! # Ok::<(), melonds_sys::Error>(())
//! ```

use std::ffi::{CStr, CString};
use std::fmt;
use std::path::Path;

pub mod ffi;

pub use ffi::{MDS_OAM_SIZE, MDS_PALETTE_SIZE, MDS_SCREEN_HEIGHT, MDS_SCREEN_WIDTH};

/// Bytes in one 4bpp (16-colour) OBJ palette bank.
pub const PALETTE_BANK_BYTES: usize = 32;
/// Colour entries in one 4bpp OBJ palette bank.
pub const PALETTE_BANK_COLORS: usize = 16;
/// Sprite attribute entries per 2D engine.
pub const SPRITES_PER_ENGINE: usize = 128;
/// Bytes per OAM sprite entry (four u16 attributes).
pub const OAM_ENTRY_BYTES: usize = 8;
/// `MDS_SCREEN_WIDTH * MDS_SCREEN_HEIGHT`.
pub const SCREEN_PIXELS: usize = MDS_SCREEN_WIDTH * MDS_SCREEN_HEIGHT;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// A failure reported by the shim, carrying both the numeric code and the
/// C-side message that explains it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub code: i32,
    pub message: String,
}

impl Error {
    fn from_code(code: i32) -> Self {
        // SAFETY: `mds_last_error` always returns a valid NUL-terminated
        // string owned by thread-local storage on the calling thread.
        let message = unsafe { CStr::from_ptr(ffi::mds_last_error()) }
            .to_string_lossy()
            .into_owned();
        Error { code, message }
    }

    fn local(code: i32, message: impl Into<String>) -> Self {
        Error { code, message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.message.is_empty() {
            write!(f, "melonDS shim error {}", self.code)
        } else {
            write!(f, "{} (code {})", self.message, self.code)
        }
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

fn check(code: i32) -> Result<()> {
    if code == ffi::MDS_OK { Ok(()) } else { Err(Error::from_code(code)) }
}

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// How much of melonDS's own logging reaches stderr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Debug = 0,
    Info = 1,
    Warn = 2,
    Error = 3,
    Silent = 4,
}

/// Process-wide: set how chatty the embedded core is. Defaults to
/// [`LogLevel::Warn`].
pub fn set_log_level(level: LogLevel) {
    unsafe { ffi::mds_set_log_level(level as i32) };
}

/// Process-wide: directory the core resolves its optional "local" files
/// (BIOS, firmware, ini) against. Call before [`Emulator::new`].
pub fn set_data_dir(path: impl AsRef<Path>) -> Result<()> {
    let c = path_to_cstring(path.as_ref())?;
    unsafe { ffi::mds_set_data_dir(c.as_ptr()) };
    Ok(())
}

/// Version of melonDS this was built against.
pub fn core_version() -> &'static str {
    // SAFETY: a static string literal from the C side.
    unsafe { CStr::from_ptr(ffi::mds_core_version()) }.to_str().unwrap_or("unknown")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// Let the core use its ARM recompiler. Ignored (with a build warning) on
    /// targets where melonDS force-disables it.
    pub jit: bool,
    /// Run the software 3D rasteriser on its own thread. Leave `false` for
    /// deterministic frame stepping.
    pub threaded_3d: bool,
    /// SPU output rate. The embedded runner sets this to the default audio
    /// device's rate and drains samples through [`Emulator::read_audio`].
    pub sample_rate: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config { jit: true, threaded_3d: false, sample_rate: 48_000.0 }
    }
}

impl Config {
    fn to_ffi(self) -> ffi::MdsConfig {
        ffi::MdsConfig {
            jit: self.jit as i32,
            threaded_3d: self.threaded_3d as i32,
            sample_rate: self.sample_rate,
        }
    }
}

/// Whether the ARM recompiler was actually compiled in. A `Config` asking for
/// the JIT on a target where upstream disables it silently gets the
/// interpreter; this reports the truth.
pub const fn jit_available() -> bool {
    cfg!(melonds_jit_on)
}

// ---------------------------------------------------------------------------
// Addressing helpers
// ---------------------------------------------------------------------------

/// The DS's two independent 2D engines. Engine A drives the top screen and
/// engine B the bottom, unless `POWCNT1` bit 15 swaps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    A = 0,
    B = 1,
}

impl Engine {
    /// Byte offset of this engine's OBJ palette block inside `GPU::Palette`.
    pub const fn obj_palette_base(self) -> u32 {
        match self {
            Engine::A => PaletteRegion::ObjA.base(),
            Engine::B => PaletteRegion::ObjB.base(),
        }
    }

    /// Byte offset of this engine's sprite attribute block inside `GPU::OAM`.
    pub const fn oam_base(self) -> u32 {
        match self {
            Engine::A => 0x000,
            Engine::B => 0x400,
        }
    }
}

/// The four standard palette blocks inside the 2KB `GPU::Palette` array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteRegion {
    BgA,
    ObjA,
    BgB,
    ObjB,
}

impl PaletteRegion {
    pub const fn base(self) -> u32 {
        match self {
            PaletteRegion::BgA => 0x000,
            PaletteRegion::ObjA => 0x200,
            PaletteRegion::BgB => 0x400,
            PaletteRegion::ObjB => 0x600,
        }
    }

    /// Every standard palette block is 512 bytes (256 BGR555 entries, read
    /// either as one 256-colour palette or as 16 banks of 16).
    pub const fn len(self) -> u32 {
        0x200
    }

    /// Always `false` -- palette regions are a fixed hardware layout and are
    /// never empty. Present only because clippy insists `len` has a partner.
    pub const fn is_empty(self) -> bool {
        false
    }
}

/// A DS palette entry: 5 bits each of blue, green and red packed into a u16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bgr555(pub u16);

impl Bgr555 {
    pub const fn from_parts(r: u8, g: u8, b: u8) -> Self {
        Bgr555(((b as u16 & 0x1F) << 10) | ((g as u16 & 0x1F) << 5) | (r as u16 & 0x1F))
    }

    /// Quantises 8-bit-per-channel colour down to the DS's 5 bits.
    pub const fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Self::from_parts(r >> 3, g >> 3, b >> 3)
    }

    pub const fn r(self) -> u8 {
        (self.0 & 0x1F) as u8
    }
    pub const fn g(self) -> u8 {
        ((self.0 >> 5) & 0x1F) as u8
    }
    pub const fn b(self) -> u8 {
        ((self.0 >> 10) & 0x1F) as u8
    }

    /// Expands to 8-bit-per-channel, replicating the high bits into the low
    /// ones so pure white stays pure white.
    pub const fn to_rgb8(self) -> (u8, u8, u8) {
        (expand5to8(self.r()), expand5to8(self.g()), expand5to8(self.b()))
    }

    fn to_le_bytes(self) -> [u8; 2] {
        self.0.to_le_bytes()
    }
}

/// Widens a 5-bit channel to 8 bits, replicating the high bits into the low
/// ones so that 31 maps to 255 rather than 248.
const fn expand5to8(v: u8) -> u8 {
    (v << 3) | (v >> 2)
}

/// One decoded OAM sprite attribute entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sprite {
    /// Index within this engine's 128 entries.
    pub index: usize,
    pub attrib: [u16; 4],
}

impl Sprite {
    pub const fn y(self) -> u8 {
        (self.attrib[0] & 0xFF) as u8
    }

    pub const fn x(self) -> u16 {
        self.attrib[1] & 0x1FF
    }

    /// `true` when the sprite is rotation/scaling-disabled *and* its disable
    /// bit is set, i.e. it isn't drawn at all.
    pub const fn is_disabled(self) -> bool {
        let rotscale = self.attrib[0] & (1 << 8) != 0;
        !rotscale && (self.attrib[0] & (1 << 9) != 0)
    }

    /// `false` for 4bpp (16-colour, bank-selected) sprites, `true` for 8bpp
    /// (256-colour) ones. Only 4bpp sprites have a meaningful palette bank.
    pub const fn is_256_color(self) -> bool {
        self.attrib[0] & (1 << 13) != 0
    }

    /// Which 16-colour bank this sprite draws from, in 4bpp mode. This is the
    /// value that tells you which 32 bytes of `GPU::Palette` to recolor.
    pub const fn palette_bank(self) -> u8 {
        ((self.attrib[2] >> 12) & 0xF) as u8
    }

    /// Base tile number within the engine's OBJ VRAM.
    pub const fn tile_index(self) -> u16 {
        self.attrib[2] & 0x3FF
    }

    pub const fn priority(self) -> u8 {
        ((self.attrib[2] >> 10) & 0x3) as u8
    }

    /// Shape (attrib0 bits 14-15) and size (attrib1 bits 14-15) resolved into
    /// pixel dimensions.
    pub const fn size(self) -> (u8, u8) {
        let shape = ((self.attrib[0] >> 14) & 0x3) as usize;
        let size = ((self.attrib[1] >> 14) & 0x3) as usize;
        // Standard OBJ size table, indexed [shape][size].
        const DIMS: [[(u8, u8); 4]; 4] = [
            [(8, 8), (16, 16), (32, 32), (64, 64)], // square
            [(16, 8), (32, 8), (32, 16), (64, 32)], // horizontal
            [(8, 16), (8, 32), (16, 32), (32, 64)], // vertical
            [(8, 8), (8, 8), (8, 8), (8, 8)],       // prohibited
        ];
        DIMS[shape][size]
    }
}

// ---------------------------------------------------------------------------
// Emulator
// ---------------------------------------------------------------------------

/// An emulated Nintendo DS.
///
/// Boots with melonDS's built-in FreeBIOS and a core-generated firmware
/// image, so no BIOS or firmware dump is required. Generated firmware isn't
/// bootable, which is precisely why [`Emulator::boot`] can direct-boot
/// straight into the cartridge's entry point and skip the DS menu.
pub struct Emulator {
    raw: *mut ffi::MdsShim,
}

// SAFETY: the instance owns all its state and holds no thread-affine
// resources. melonDS stamps its `thread_local NDS* Current` at the top of
// every `RunFrame`, so frames may be driven from a different thread than the
// one that constructed the instance -- which is the realistic architecture
// (a dedicated emulator thread, with Tauri commands on other threads). It is
// *not* `Sync`: two threads must never touch one instance at once.
unsafe impl Send for Emulator {}

impl Emulator {
    pub fn new(config: &Config) -> Result<Self> {
        let cfg = config.to_ffi();
        let raw = unsafe { ffi::mds_create(&cfg) };
        if raw.is_null() {
            return Err(Error::from_code(ffi::MDS_ERR_NULL));
        }
        Ok(Emulator { raw })
    }

    /// Inserts a ROM image. The bytes are copied into the emulated cart.
    ///
    /// `save_path`, if given, is where save data is written when the game
    /// commits it (see [`Emulator::flush_save`]); existing contents at that
    /// path are loaded in as the cart's initial SRAM. Pass `None` to keep
    /// saves purely in memory, which is what you want for throwaway runs.
    pub fn load_rom(&mut self, rom: &[u8], save_path: Option<&Path>) -> Result<()> {
        let existing_save = match save_path {
            Some(p) if p.exists() => Some(
                std::fs::read(p)
                    .map_err(|e| Error::local(ffi::MDS_ERR_IO, format!("reading {}: {e}", p.display())))?,
            ),
            _ => None,
        };

        let save_path_c = match save_path {
            Some(p) => Some(path_to_cstring(p)?),
            None => None,
        };

        let (save_ptr, save_len) = match &existing_save {
            Some(bytes) => (bytes.as_ptr(), bytes.len()),
            None => (std::ptr::null(), 0),
        };

        let code = unsafe {
            ffi::mds_load_rom(
                self.raw,
                rom.as_ptr(),
                rom.len(),
                save_ptr,
                save_len,
                save_path_c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            )
        };
        check(code)
    }

    /// Convenience: read a ROM off disk and [`load_rom`](Self::load_rom) it.
    pub fn load_rom_file(&mut self, path: impl AsRef<Path>, save_path: Option<&Path>) -> Result<()> {
        let path = path.as_ref();
        let rom = std::fs::read(path)
            .map_err(|e| Error::local(ffi::MDS_ERR_IO, format!("reading {}: {e}", path.display())))?;
        self.load_rom(&rom, save_path)
    }

    /// Resets, direct-boots past the firmware menu, and starts the console.
    ///
    /// `rom_name` is the cart filename direct boot writes into the emulated
    /// "argv" area. Games generally don't care; homebrew does.
    pub fn boot(&mut self, rom_name: Option<&str>) -> Result<()> {
        let name = match rom_name {
            Some(n) => Some(
                CString::new(n)
                    .map_err(|_| Error::local(ffi::MDS_ERR_BAD_ARG, "rom_name contains a NUL byte"))?,
            ),
            None => None,
        };
        let code = unsafe {
            ffi::mds_boot(self.raw, name.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()))
        };
        check(code)
    }

    /// Runs one frame; returns the number of scanlines rendered (263 for a
    /// normal frame, 0 if the console isn't running).
    pub fn run_frame(&mut self) -> u32 {
        unsafe { ffi::mds_run_frame(self.raw) }
    }

    /// Reads up to `out.len() / 2` stereo PCM frames into an interleaved
    /// signed 16-bit left/right buffer. Returns the number of frames read.
    pub fn read_audio(&mut self, out: &mut [i16]) -> Result<usize> {
        if out.len() % 2 != 0 {
            return Err(Error::local(ffi::MDS_ERR_BAD_ARG, "audio buffer length must be even"));
        }
        let max_frames = u32::try_from(out.len() / 2)
            .map_err(|_| Error::local(ffi::MDS_ERR_BAD_ARG, "audio buffer is too large"))?;
        let frames = unsafe { ffi::mds_read_audio(self.raw, out.as_mut_ptr(), max_frames) };
        if frames < 0 {
            return Err(Error::from_code(frames));
        }
        Ok(frames as usize)
    }

    /// Runs up to `n` frames, stopping early if the console stops. Returns how
    /// many frames actually ran.
    pub fn run_frames(&mut self, n: u32) -> u32 {
        let mut ran = 0;
        for _ in 0..n {
            if self.run_frame() == 0 {
                break;
            }
            ran += 1;
        }
        ran
    }

    pub fn is_running(&self) -> bool {
        unsafe { ffi::mds_is_running(self.raw) != 0 }
    }

    pub fn frame_count(&self) -> u32 {
        unsafe { ffi::mds_frame_count(self.raw) }
    }

    /// The last `Platform::StopReason` the core reported, or `None` if it
    /// hasn't stopped. 0=Unknown 1=External 2=GBAModeNotSupported
    /// 3=BadExceptionRegion 4=PowerOff.
    pub fn stop_reason(&self) -> Option<i32> {
        let r = unsafe { ffi::mds_stop_reason(self.raw) };
        if r < 0 { None } else { Some(r) }
    }

    /// 4-character game code from the ROM header ("IREO" for White 2 USA/EUR).
    pub fn game_code(&self) -> Result<String> {
        let mut buf = [0 as std::os::raw::c_char; 8];
        let code = unsafe { ffi::mds_game_code(self.raw, buf.as_mut_ptr(), buf.len()) };
        check(code)?;
        // SAFETY: the shim NUL-terminates within the buffer we supplied.
        let s = unsafe { CStr::from_ptr(buf.as_ptr()) };
        Ok(s.to_string_lossy().into_owned())
    }

    // --- input -----------------------------------------------------------

    /// Sets the currently-held buttons. A set bit means pressed; see [`Keys`].
    pub fn set_keys(&mut self, keys: Keys) -> Result<()> {
        check(unsafe { ffi::mds_set_key_mask(self.raw, keys.bits()) })
    }

    pub fn touch(&mut self, x: u16, y: u16) -> Result<()> {
        check(unsafe { ffi::mds_touch_screen(self.raw, x, y) })
    }

    pub fn release_touch(&mut self) -> Result<()> {
        check(unsafe { ffi::mds_release_screen(self.raw) })
    }

    // --- palette ---------------------------------------------------------

    /// Reads `out.len()` bytes of `GPU::Palette` starting at `offset`.
    pub fn read_palette_into(&self, offset: u32, out: &mut [u8]) -> Result<()> {
        check(unsafe {
            ffi::mds_read_palette(self.raw, offset, out.as_mut_ptr(), out.len() as u32)
        })
    }

    /// Reads `len` bytes of `GPU::Palette` starting at `offset`.
    pub fn palette(&self, offset: u32, len: u32) -> Result<Vec<u8>> {
        let mut out = vec![0u8; len as usize];
        self.read_palette_into(offset, &mut out)?;
        Ok(out)
    }

    /// Writes raw bytes into `GPU::Palette`.
    ///
    /// Goes through melonDS's own `WritePalette`, so the palette dirty bits
    /// stay consistent for accelerated renderers. Because `GPU::Palette` is a
    /// flat always-current array rather than a dirty-tracked VRAM mirror, a
    /// write here takes effect on the next scanline that reads it -- no
    /// coherence dance required.
    pub fn write_palette(&mut self, offset: u32, data: &[u8]) -> Result<()> {
        check(unsafe {
            ffi::mds_write_palette(self.raw, offset, data.as_ptr(), data.len() as u32)
        })
    }

    /// Reads one 16-colour OBJ palette bank (`bank` in `0..16`).
    pub fn obj_palette_bank(&self, engine: Engine, bank: u8) -> Result<[Bgr555; PALETTE_BANK_COLORS]> {
        let offset = obj_bank_offset(engine, bank)?;
        let mut raw = [0u8; PALETTE_BANK_BYTES];
        self.read_palette_into(offset, &mut raw)?;

        let mut out = [Bgr555::default(); PALETTE_BANK_COLORS];
        for (i, entry) in out.iter_mut().enumerate() {
            *entry = Bgr555(u16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]));
        }
        Ok(out)
    }

    /// Overwrites one 16-colour OBJ palette bank. **This is the recolor
    /// primitive.** Index 0 of a 4bpp OBJ palette is the transparent entry and
    /// is never drawn, but it is written anyway so round-trips are exact.
    pub fn write_obj_palette_bank(
        &mut self,
        engine: Engine,
        bank: u8,
        colors: &[Bgr555; PALETTE_BANK_COLORS],
    ) -> Result<()> {
        let offset = obj_bank_offset(engine, bank)?;
        let mut raw = [0u8; PALETTE_BANK_BYTES];
        for (i, c) in colors.iter().enumerate() {
            raw[i * 2..i * 2 + 2].copy_from_slice(&c.to_le_bytes());
        }
        self.write_palette(offset, &raw)
    }

    // --- OAM -------------------------------------------------------------

    pub fn read_oam_into(&self, offset: u32, out: &mut [u8]) -> Result<()> {
        check(unsafe { ffi::mds_read_oam(self.raw, offset, out.as_mut_ptr(), out.len() as u32) })
    }

    pub fn oam(&self, offset: u32, len: u32) -> Result<Vec<u8>> {
        let mut out = vec![0u8; len as usize];
        self.read_oam_into(offset, &mut out)?;
        Ok(out)
    }

    pub fn write_oam(&mut self, offset: u32, data: &[u8]) -> Result<()> {
        check(unsafe { ffi::mds_write_oam(self.raw, offset, data.as_ptr(), data.len() as u32) })
    }

    /// Decodes all 128 sprite attribute entries for one engine.
    pub fn sprites(&self, engine: Engine) -> Result<Vec<Sprite>> {
        let base = engine.oam_base();
        let mut raw = vec![0u8; SPRITES_PER_ENGINE * OAM_ENTRY_BYTES];
        self.read_oam_into(base, &mut raw)?;

        Ok((0..SPRITES_PER_ENGINE)
            .map(|i| {
                let e = &raw[i * OAM_ENTRY_BYTES..(i + 1) * OAM_ENTRY_BYTES];
                Sprite {
                    index: i,
                    attrib: [
                        u16::from_le_bytes([e[0], e[1]]),
                        u16::from_le_bytes([e[2], e[3]]),
                        u16::from_le_bytes([e[4], e[5]]),
                        u16::from_le_bytes([e[6], e[7]]),
                    ],
                }
            })
            .collect())
    }

    /// Sprites that are actually being drawn, i.e. not disabled and not an
    /// all-zero entry. Handy for finding the battle sprite on screen.
    pub fn active_sprites(&self, engine: Engine) -> Result<Vec<Sprite>> {
        Ok(self
            .sprites(engine)?
            .into_iter()
            .filter(|s| !s.is_disabled() && s.attrib != [0, 0, 0, 0])
            .collect())
    }

    /// An engine's `DISPCNT`. Bit 12 enables OBJ rendering, bit 4 selects
    /// 1D/2D OBJ tile mapping, bit 31 enables OBJ *extended* palettes (in
    /// which case 4bpp bank indices don't apply).
    pub fn dispcnt(&self, engine: Engine) -> Result<u32> {
        let mut out = 0u32;
        check(unsafe { ffi::mds_read_dispcnt(self.raw, engine as i32, &mut out) })?;
        Ok(out)
    }

    /// `true` when this engine is set up for OBJ extended palettes, meaning
    /// the standard 16-colour banks in `GPU::Palette` are bypassed for
    /// sprites and the recolor target would be VRAM instead.
    pub fn obj_extended_palettes_enabled(&self, engine: Engine) -> Result<bool> {
        Ok(self.dispcnt(engine)? & (1 << 31) != 0)
    }

    // --- VRAM ------------------------------------------------------------

    /// Reads an engine's OBJ tile pixel data. The shim brings the flat mirror
    /// up to date first (the dirty/coherence handling that `GPU::Palette`
    /// does *not* need).
    pub fn read_obj_vram(&mut self, engine: Engine, offset: u32, out: &mut [u8]) -> Result<()> {
        check(unsafe {
            ffi::mds_read_obj_vram(self.raw, engine as i32, offset, out.as_mut_ptr(), out.len() as u32)
        })
    }

    /// Reads an engine's OBJ extended palette mirror. Only meaningful when
    /// [`Self::obj_extended_palettes_enabled`] is true.
    pub fn read_obj_extpal(&mut self, engine: Engine, offset: u32, out: &mut [u8]) -> Result<()> {
        check(unsafe {
            ffi::mds_read_obj_extpal(self.raw, engine as i32, offset, out.as_mut_ptr(), out.len() as u32)
        })
    }

    // --- main RAM --------------------------------------------------------

    /// Reads emulated main RAM. `addr` may be a full ARM9 address
    /// (`0x02xxxxxx`) or a bare offset; it is masked either way. This is the
    /// region `gen5_party` decrypts party structs out of, which is how this
    /// crate eventually replaces the RetroArch bridge.
    pub fn read_main_ram(&self, addr: u32, out: &mut [u8]) -> Result<()> {
        check(unsafe {
            ffi::mds_read_main_ram(self.raw, addr, out.as_mut_ptr(), out.len() as u32)
        })
    }

    pub fn main_ram(&self, addr: u32, len: u32) -> Result<Vec<u8>> {
        let mut out = vec![0u8; len as usize];
        self.read_main_ram(addr, &mut out)?;
        Ok(out)
    }

    pub fn write_main_ram(&mut self, addr: u32, data: &[u8]) -> Result<()> {
        check(unsafe {
            ffi::mds_write_main_ram(self.raw, addr, data.as_ptr(), data.len() as u32)
        })
    }

    // --- video -----------------------------------------------------------

    /// Borrows the front framebuffer for `screen` (0 = top, 1 = bottom) as
    /// 256*192 pixels of `0x00RRGGBB`. Invalidated by the next frame.
    pub fn framebuffer(&self, screen: usize) -> Option<&[u32]> {
        let ptr = unsafe { ffi::mds_framebuffer(self.raw, screen as i32) };
        if ptr.is_null() {
            return None;
        }
        // SAFETY: the shim guarantees 256*192 u32s when the pointer is
        // non-null, and the borrow cannot outlive `&self`.
        Some(unsafe { std::slice::from_raw_parts(ptr, SCREEN_PIXELS) })
    }

    /// Copies one screen out as tightly packed RGBA8888, alpha forced to 255 --
    /// the layout a canvas `ImageData` or a GPU texture upload expects.
    pub fn framebuffer_rgba(&self, screen: usize) -> Result<Vec<u8>> {
        let mut out = vec![0u8; SCREEN_PIXELS * 4];
        check(unsafe {
            ffi::mds_copy_framebuffer_rgba(self.raw, screen as i32, out.as_mut_ptr(), out.len())
        })?;
        Ok(out)
    }

    // --- saves -----------------------------------------------------------

    /// Writes pending save data to the path given to [`Self::load_rom`].
    /// No-op when nothing is pending or no path was configured.
    pub fn flush_save(&mut self) -> Result<()> {
        check(unsafe { ffi::mds_flush_save(self.raw) })
    }

    /// Copies the cart's save memory out, or `None` if the cart has none.
    pub fn save_memory(&self) -> Result<Option<Vec<u8>>> {
        let len = unsafe { ffi::mds_save_memory(self.raw, std::ptr::null_mut(), 0) };
        if len < 0 {
            return Err(Error::from_code(len));
        }
        if len == 0 {
            return Ok(None);
        }
        let mut out = vec![0u8; len as usize];
        let got = unsafe { ffi::mds_save_memory(self.raw, out.as_mut_ptr(), out.len()) };
        if got < 0 {
            return Err(Error::from_code(got));
        }
        Ok(Some(out))
    }
}

impl Drop for Emulator {
    fn drop(&mut self) {
        unsafe { ffi::mds_destroy(self.raw) };
    }
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// Held-button set. Bit positions match the DS `KEYINPUT` register, with X and
/// Y (which live in `EXTKEYIN`) folded in at bits 16 and 17 the way melonDS's
/// own key mask does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Keys(u32);

impl Keys {
    pub const A: Keys = Keys(1 << 0);
    pub const B: Keys = Keys(1 << 1);
    pub const SELECT: Keys = Keys(1 << 2);
    pub const START: Keys = Keys(1 << 3);
    pub const RIGHT: Keys = Keys(1 << 4);
    pub const LEFT: Keys = Keys(1 << 5);
    pub const UP: Keys = Keys(1 << 6);
    pub const DOWN: Keys = Keys(1 << 7);
    pub const R: Keys = Keys(1 << 8);
    pub const L: Keys = Keys(1 << 9);
    pub const X: Keys = Keys(1 << 16);
    pub const Y: Keys = Keys(1 << 17);

    pub const fn none() -> Keys {
        Keys(0)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn with(self, other: Keys) -> Keys {
        Keys(self.0 | other.0)
    }

    pub const fn contains(self, other: Keys) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Keys {
    type Output = Keys;
    fn bitor(self, rhs: Keys) -> Keys {
        Keys(self.0 | rhs.0)
    }
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

fn obj_bank_offset(engine: Engine, bank: u8) -> Result<u32> {
    if bank as usize >= PALETTE_BANK_COLORS {
        return Err(Error::local(
            ffi::MDS_ERR_BAD_ARG,
            format!("palette bank {bank} out of range (0..16)"),
        ));
    }
    Ok(engine.obj_palette_base() + bank as u32 * PALETTE_BANK_BYTES as u32)
}

fn path_to_cstring(path: &Path) -> Result<CString> {
    let s = path.to_str().ok_or_else(|| {
        Error::local(ffi::MDS_ERR_BAD_ARG, format!("path is not valid UTF-8: {}", path.display()))
    })?;
    CString::new(s).map_err(|_| {
        Error::local(ffi::MDS_ERR_BAD_ARG, format!("path contains a NUL byte: {}", path.display()))
    })
}

// ---------------------------------------------------------------------------
// Tests
//
// Everything here is pure addressing/encoding logic -- no emulator instance,
// so these stay fast and don't need a ROM. The tests that do need the real
// cartridge live in `tests/` and `examples/`.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_palette_bases_match_the_hardware_map() {
        // Engine A OBJ palettes are bytes 0x200..0x400 of GPU::Palette and
        // engine B's are 0x600..0x800. Getting these backwards would recolor
        // the wrong screen.
        assert_eq!(Engine::A.obj_palette_base(), 0x200);
        assert_eq!(Engine::B.obj_palette_base(), 0x600);
        assert_eq!(PaletteRegion::BgA.base(), 0x000);
        assert_eq!(PaletteRegion::BgB.base(), 0x400);
    }

    #[test]
    fn oam_bases_match_the_hardware_map() {
        assert_eq!(Engine::A.oam_base(), 0x000);
        assert_eq!(Engine::B.oam_base(), 0x400);
        // Each engine's 128 entries x 8 bytes exactly fills its half.
        assert_eq!(SPRITES_PER_ENGINE * OAM_ENTRY_BYTES, 0x400);
        assert_eq!(Engine::B.oam_base() as usize + 0x400, MDS_OAM_SIZE);
    }

    #[test]
    fn bank_offsets_walk_in_32_byte_steps_and_stay_in_region() {
        assert_eq!(obj_bank_offset(Engine::A, 0).unwrap(), 0x200);
        assert_eq!(obj_bank_offset(Engine::A, 1).unwrap(), 0x220);
        assert_eq!(obj_bank_offset(Engine::A, 15).unwrap(), 0x3E0);
        assert_eq!(obj_bank_offset(Engine::B, 15).unwrap(), 0x7E0);

        // The last bank must end exactly at the region boundary.
        assert_eq!(
            obj_bank_offset(Engine::A, 15).unwrap() as usize + PALETTE_BANK_BYTES,
            PaletteRegion::BgB.base() as usize
        );
        assert_eq!(
            obj_bank_offset(Engine::B, 15).unwrap() as usize + PALETTE_BANK_BYTES,
            MDS_PALETTE_SIZE
        );

        assert!(obj_bank_offset(Engine::A, 16).is_err());
    }

    #[test]
    fn bgr555_round_trips_through_parts() {
        for r in 0..32u8 {
            for g in [0u8, 7, 16, 31] {
                for b in [0u8, 1, 30, 31] {
                    let c = Bgr555::from_parts(r, g, b);
                    assert_eq!((c.r(), c.g(), c.b()), (r, g, b), "failed for {r},{g},{b}");
                }
            }
        }
        // Bit 15 is unused on the DS and must stay clear.
        assert_eq!(Bgr555::from_parts(31, 31, 31).0, 0x7FFF);
    }

    #[test]
    fn bgr555_channel_packing_is_blue_high_red_low() {
        assert_eq!(Bgr555::from_parts(31, 0, 0).0, 0x001F);
        assert_eq!(Bgr555::from_parts(0, 31, 0).0, 0x03E0);
        assert_eq!(Bgr555::from_parts(0, 0, 31).0, 0x7C00);
    }

    #[test]
    fn rgb8_conversion_preserves_the_extremes() {
        assert_eq!(Bgr555::from_rgb8(0, 0, 0).to_rgb8(), (0, 0, 0));
        assert_eq!(Bgr555::from_rgb8(255, 255, 255).to_rgb8(), (255, 255, 255));
        // Magenta, the obvious "did the recolor land" test colour.
        let m = Bgr555::from_rgb8(255, 0, 255);
        assert_eq!(m.to_rgb8(), (255, 0, 255));
        assert_eq!(m.0, 0x7C1F);
    }

    fn sprite(a0: u16, a1: u16, a2: u16) -> Sprite {
        Sprite { index: 0, attrib: [a0, a1, a2, 0] }
    }

    #[test]
    fn sprite_palette_bank_comes_from_attrib2_top_nibble() {
        // This is the field that tells us which 32 bytes to overwrite.
        assert_eq!(sprite(0, 0, 0x3000).palette_bank(), 3);
        assert_eq!(sprite(0, 0, 0xF123).palette_bank(), 15);
        assert_eq!(sprite(0, 0, 0x0FFF).palette_bank(), 0);
    }

    #[test]
    fn sprite_tile_index_and_priority_decode() {
        assert_eq!(sprite(0, 0, 0x3345).tile_index(), 0x345);
        assert_eq!(sprite(0, 0, 0x0C00).priority(), 3);
        // Priority must not bleed into the tile index.
        assert_eq!(sprite(0, 0, 0x0C00).tile_index(), 0);
    }

    #[test]
    fn sprite_color_depth_and_disable_bits() {
        assert!(!sprite(0, 0, 0).is_256_color());
        assert!(sprite(1 << 13, 0, 0).is_256_color());

        // Bit 9 only means "disabled" when rotation/scaling (bit 8) is off;
        // with bit 8 set it's the double-size flag instead.
        assert!(sprite(1 << 9, 0, 0).is_disabled());
        assert!(!sprite((1 << 9) | (1 << 8), 0, 0).is_disabled());
        assert!(!sprite(0, 0, 0).is_disabled());
    }

    #[test]
    fn sprite_position_decodes_with_the_right_widths() {
        // X is 9 bits, Y is 8.
        assert_eq!(sprite(0x00C8, 0x01FF, 0).y(), 200);
        assert_eq!(sprite(0, 0x01FF, 0).x(), 511);
        // Size/shape bits in attrib1 must not leak into X.
        assert_eq!(sprite(0, 0xC000 | 100, 0).x(), 100);
    }

    #[test]
    fn sprite_sizes_cover_the_obj_dimension_table() {
        let sz = |shape: u16, size: u16| sprite(shape << 14, size << 14, 0).size();
        assert_eq!(sz(0, 0), (8, 8));
        assert_eq!(sz(0, 3), (64, 64));
        assert_eq!(sz(1, 1), (32, 8));
        assert_eq!(sz(2, 3), (32, 64));
        // A 64x64 square is the biggest an OBJ can be, which is what a
        // Pokemon battle sprite is assembled from.
        assert_eq!(sz(0, 3), (64, 64));
    }

    #[test]
    fn keys_pack_into_the_keyinput_bit_order() {
        assert_eq!(Keys::A.bits(), 1);
        assert_eq!(Keys::START.bits(), 1 << 3);
        assert_eq!(Keys::X.bits(), 1 << 16);
        let combo = Keys::A | Keys::START | Keys::X;
        assert!(combo.contains(Keys::START));
        assert!(!combo.contains(Keys::B));
        assert_eq!(combo.bits(), 1 | (1 << 3) | (1 << 16));
    }

    #[test]
    fn palette_regions_tile_the_whole_2kb_array() {
        let mut covered = 0u32;
        for r in [PaletteRegion::BgA, PaletteRegion::ObjA, PaletteRegion::BgB, PaletteRegion::ObjB] {
            assert_eq!(r.base(), covered);
            covered += r.len();
        }
        assert_eq!(covered as usize, MDS_PALETTE_SIZE);
    }
}
