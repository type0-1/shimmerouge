// C ABI over the melonDS core, scoped to what Shimmerogue needs:
// boot a ROM headlessly, step frames, and read/write the 2D GPU state that
// decides what colour a wild Pokémon's battle sprite comes out.
//
// Everything here is `extern "C"` so Rust can declare it directly without
// bindgen. Pointer parameters are never retained past the call unless noted.
//
// Threading: an `MdsShim` is NOT internally synchronised. Treat one instance
// as owned by one thread at a time (the Rust wrapper is !Sync for this
// reason). The global setters (`mds_set_log_level`, `mds_set_data_dir`) are
// process-wide and are safe to call from any thread.

#ifndef SHIMMEROGUE_SHIM_H
#define SHIMMEROGUE_SHIM_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct MdsShim MdsShim;

// --- error codes -----------------------------------------------------------
#define MDS_OK                 0
#define MDS_ERR_NULL          -1  // null instance or required pointer
#define MDS_ERR_BAD_ARG       -2  // out-of-domain argument (bad engine id, ...)
#define MDS_ERR_NO_CART       -3  // operation needs a loaded ROM
#define MDS_ERR_ROM_PARSE     -4  // melonDS rejected the ROM image
#define MDS_ERR_RANGE         -5  // offset+len outside the target region
#define MDS_ERR_IO            -6  // filesystem failure
#define MDS_ERR_NOT_RUNNING   -7  // emulation hasn't been started

// --- DS constants, mirrored so Rust doesn't have to hardcode them ----------
#define MDS_SCREEN_WIDTH      256
#define MDS_SCREEN_HEIGHT     192
#define MDS_PALETTE_SIZE      2048  // GPU::Palette
#define MDS_OAM_SIZE          2048  // GPU::OAM

/// Engine A ("main", top screen by default) and Engine B ("sub").
#define MDS_ENGINE_A          0
#define MDS_ENGINE_B          1

/// Byte offsets of the four standard palette regions inside GPU::Palette.
#define MDS_PAL_A_BG          0x000
#define MDS_PAL_A_OBJ         0x200
#define MDS_PAL_B_BG          0x400
#define MDS_PAL_B_OBJ         0x600

// --- global configuration --------------------------------------------------

/// 0=Debug 1=Info 2=Warn 3=Error 4=silent. Default 2.
void mds_set_log_level(int level);

/// Directory the core resolves "local" files against (it looks for optional
/// BIOS/firmware/ini files there). Must be set before `mds_create` if you care
/// where those land; defaults to the process working directory.
void mds_set_data_dir(const char* path);

/// Human-readable description of the last failure on the calling thread.
/// Valid until the next failing call on that thread. Never null.
const char* mds_last_error(void);

/// melonDS version string the shim was built against ("1.1").
const char* mds_core_version(void);

// --- lifecycle -------------------------------------------------------------

typedef struct MdsConfig
{
    /// Non-zero to let the core use its ARM recompiler. Falls back to the
    /// interpreter automatically in builds compiled without JIT support.
    int32_t jit;
    /// Non-zero to run the software 3D rasteriser on its own thread. Leave at
    /// 0 for deterministic frame stepping.
    int32_t threaded_3d;
    /// Audio output sample rate. The SPU always runs (games read its
    /// registers), output just goes nowhere unless drained.
    double sample_rate;
} MdsConfig;

/// Fills `cfg` with the defaults used when `mds_create` is passed NULL:
/// jit=1, threaded_3d=0, sample_rate=48000.
void mds_default_config(MdsConfig* cfg);

/// Creates an emulated DS with core-generated firmware and the built-in
/// FreeBIOS -- no BIOS or firmware dump required. Returns NULL on failure.
MdsShim* mds_create(const MdsConfig* cfg);

void mds_destroy(MdsShim* shim);

/// Inserts a ROM image (copied; the caller keeps ownership of `rom`).
///
/// `save`/`save_len` optionally preload cart SRAM. `save_path`, if non-NULL,
/// is where the shim writes save data back when the game commits it -- see
/// `mds_flush_save`. Passing NULL for `save_path` keeps saves in memory only,
/// which is what you want for throwaway headless runs.
///
/// This resets the console and leaves it stopped; call `mds_boot` next.
int32_t mds_load_rom(MdsShim* shim,
                     const uint8_t* rom, size_t rom_len,
                     const uint8_t* save, size_t save_len,
                     const char* save_path);

/// Resets, applies direct boot (skipping the DS firmware menu and going
/// straight to the game's entry point), and starts the console.
/// `rom_name` is the ROM's filename, which direct boot writes into the
/// emulated cart's "argv" area; it may be NULL.
int32_t mds_boot(MdsShim* shim, const char* rom_name);

/// Runs one frame. Returns the number of scanlines rendered (263 for a normal
/// frame), or 0 if the console isn't running.
uint32_t mds_run_frame(MdsShim* shim);

/// Reads up to `max_frames` stereo PCM frames from the SPU's output queue.
/// Samples are interleaved signed 16-bit left/right. Returns frames read,
/// which may be fewer than requested, or a negative error code.
int32_t mds_read_audio(MdsShim* shim, int16_t* out, uint32_t max_frames);

int32_t mds_is_running(const MdsShim* shim);

/// Frames completed since the last reset.
uint32_t mds_frame_count(const MdsShim* shim);

/// Last `Platform::StopReason` reported by the core, or -1 if it hasn't
/// stopped. See melonDS's `Platform::StopReason`.
int32_t mds_stop_reason(const MdsShim* shim);

// --- input -----------------------------------------------------------------

/// Bitmask of held buttons. Bit order matches the DS KEYINPUT register:
/// 0=A 1=B 2=Select 3=Start 4=Right 5=Left 6=Up 7=Down 8=R 9=L,
/// plus 16=X 17=Y. A set bit means "pressed" (the shim inverts to the
/// console's active-low convention).
int32_t mds_set_key_mask(MdsShim* shim, uint32_t pressed);

int32_t mds_touch_screen(MdsShim* shim, uint16_t x, uint16_t y);
int32_t mds_release_screen(MdsShim* shim);

// --- the bits this whole exercise exists for -------------------------------

/// Reads from `GPU::Palette` (2KB, always current -- not behind the VRAM
/// bank dirty-tracking machinery).
int32_t mds_read_palette(const MdsShim* shim, uint32_t offset, uint8_t* out, uint32_t len);

/// Writes into `GPU::Palette`, going through the core's `WritePalette` so
/// palette dirty bits stay consistent for accelerated renderers.
///
/// This is the recolor primitive: a 4bpp OBJ palette bank is 32 bytes
/// (16 BGR555 entries), bank `n` of engine A lives at `0x200 + n*32`.
int32_t mds_write_palette(MdsShim* shim, uint32_t offset, const uint8_t* data, uint32_t len);

/// Reads from `GPU::OAM` (2KB). Engine A's 128 sprite entries occupy
/// `0x000..0x400`, engine B's `0x400..0x800`; each entry is 8 bytes
/// (4 u16 attributes), and `attrib[2] & 0xF000` selects the 16-colour
/// palette bank in 4bpp mode.
int32_t mds_read_oam(const MdsShim* shim, uint32_t offset, uint8_t* out, uint32_t len);

int32_t mds_write_oam(MdsShim* shim, uint32_t offset, const uint8_t* data, uint32_t len);

/// Reads a 2D engine's DISPCNT. Needed to interpret OAM: bit 4 selects
/// 1D/2D OBJ tile mapping, bit 12 enables OBJ rendering, bit 31 enables OBJ
/// *extended* palettes (in which case 4bpp bank indices don't apply).
int32_t mds_read_dispcnt(const MdsShim* shim, int32_t engine, uint32_t* out);

/// Reads an engine's OBJ tile pixel data out of `VRAMFlat_AOBJ` /
/// `VRAMFlat_BOBJ`, bringing the flat mirror up to date first (the same
/// `DeriveState` + `MakeVRAMFlat_*OBJCoherent` dance `SoftRenderer2D::
/// DrawSprites` performs). Unlike the palette, this buffer IS stale until
/// that happens.
int32_t mds_read_obj_vram(MdsShim* shim, int32_t engine, uint32_t offset, uint8_t* out, uint32_t len);

/// Reads an engine's OBJ extended palette mirror (8KB), with the same
/// coherence handling. Only meaningful when DISPCNT bit 31 is set.
int32_t mds_read_obj_extpal(MdsShim* shim, int32_t engine, uint32_t offset, uint8_t* out, uint32_t len);

/// Reads emulated main RAM. `addr` may be a full ARM9 address (0x02xxxxxx) or
/// a bare offset; it is masked either way. This is the region the existing
/// RetroArch bridge reads party data out of.
int32_t mds_read_main_ram(const MdsShim* shim, uint32_t addr, uint8_t* out, uint32_t len);

int32_t mds_write_main_ram(MdsShim* shim, uint32_t addr, const uint8_t* data, uint32_t len);

// --- video -----------------------------------------------------------------

/// Pointer to the front framebuffer for `screen` (0 = top, 1 = bottom),
/// 256*192 u32s laid out as 0x00RRGGBB (bytes B,G,R,x on a little-endian
/// host). Invalidated by the next `mds_run_frame`. NULL if unavailable.
const uint32_t* mds_framebuffer(const MdsShim* shim, int32_t screen);

/// Copies one screen into `out` as tightly packed RGBA8888 bytes (alpha
/// forced to 255), which is what a canvas/ImageData or a GPU texture upload
/// wants. `out_len` must be at least 256*192*4.
int32_t mds_copy_framebuffer_rgba(const MdsShim* shim, int32_t screen, uint8_t* out, size_t out_len);

// --- saves -----------------------------------------------------------------

/// Writes pending save data to the path given to `mds_load_rom`, if any.
/// No-op when there's nothing pending or no path was configured.
int32_t mds_flush_save(MdsShim* shim);

/// Copies the cart's save memory out. Pass out=NULL to query the length.
/// Returns the number of bytes available (not copied), or a negative error.
int32_t mds_save_memory(const MdsShim* shim, uint8_t* out, size_t out_len);

// --- cart info -------------------------------------------------------------

/// 4-character game code from the ROM header (e.g. "IREO" for White 2 USA),
/// NUL-terminated. `out_len` must be >= 5.
int32_t mds_game_code(const MdsShim* shim, char* out, size_t out_len);

#ifdef __cplusplus
} // extern "C"
#endif

#endif // SHIMMEROGUE_SHIM_H
