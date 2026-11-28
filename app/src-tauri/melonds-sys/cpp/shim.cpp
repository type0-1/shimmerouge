// Implementation of the C ABI declared in shim.h.

#include "shim.h"
#include "shim_internal.h"

#include "NDS.h"
#include "NDSCart.h"
#include "SPU.h"
#include "Args.h"
#include "GPU.h"
#include "GPU2D.h"
#include "GPU3D_Soft.h"
#include "SPI_Firmware.h"
#include "version.h"

#include <cstdio>
#include <cstring>
#include <limits>
#include <memory>
#include <string>
#include <vector>

using melonDS::u8;
using melonDS::u32;

namespace
{

constexpr size_t kFramebufferPixels =
    static_cast<size_t>(MDS_SCREEN_WIDTH) * static_cast<size_t>(MDS_SCREEN_HEIGHT);

thread_local std::string g_last_error;

int32_t fail(int32_t code, const char* msg)
{
    g_last_error = msg ? msg : "";
    return code;
}

} // namespace

// ---------------------------------------------------------------------------
// Instance
// ---------------------------------------------------------------------------

struct MdsShim
{
    std::unique_ptr<melonDS::NDS> nds;

    std::string save_path;
    std::vector<u8> pending_save;
    bool save_dirty = false;

    int32_t stop_reason = -1;
    bool booted = false;
};

namespace shimglue
{

void on_signal_stop(void* userdata, int reason)
{
    if (auto* shim = static_cast<MdsShim*>(userdata))
        shim->stop_reason = reason;
}

void on_nds_save(void* userdata, const uint8_t* savedata, uint32_t savelen,
                 uint32_t writeoffset, uint32_t writelen)
{
    auto* shim = static_cast<MdsShim*>(userdata);
    if (!shim || !savedata || savelen == 0)
        return;

    // The core hands us the whole buffer every time and tells us which slice
    // changed. Buffer it here and let the caller decide when to hit the disk;
    // games commit saves in bursts and we don't want to rewrite 512KB per
    // burst from inside the emulation loop.
    (void)writeoffset;
    (void)writelen;

    shim->pending_save.assign(savedata, savedata + savelen);
    shim->save_dirty = true;
}

} // namespace shimglue

// ---------------------------------------------------------------------------
// Globals
// ---------------------------------------------------------------------------

extern "C" void mds_set_log_level(int level)
{
    melonDS::Platform::shim_set_log_level(level);
}

extern "C" void mds_set_data_dir(const char* path)
{
    melonDS::Platform::shim_set_data_dir(path);
}

extern "C" const char* mds_last_error(void)
{
    return g_last_error.c_str();
}

extern "C" const char* mds_core_version(void)
{
    return MELONDS_VERSION;
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

extern "C" void mds_default_config(MdsConfig* cfg)
{
    if (!cfg)
        return;
    cfg->jit = 1;
    cfg->threaded_3d = 0;
    cfg->sample_rate = 48000.0;
}

extern "C" MdsShim* mds_create(const MdsConfig* cfg)
{
    MdsConfig defaults;
    mds_default_config(&defaults);
    const MdsConfig& c = cfg ? *cfg : defaults;

    auto shim = std::make_unique<MdsShim>();

    melonDS::NDSArgs args {};
    // Everything else keeps its NDSArgs default: FreeBIOS for both CPUs and a
    // core-generated DS firmware image, so no copyrighted console dump is
    // needed. Generated firmware isn't bootable, which is exactly why
    // NeedsDirectBoot() returns true and mds_boot() can jump straight into
    // the game.
    if (!c.jit)
        args.JIT = std::nullopt;

    args.OutputSampleRate = c.sample_rate > 0.0 ? c.sample_rate : 48000.0;

    auto renderer = std::make_unique<melonDS::SoftRenderer>();
    melonDS::SoftRenderer* renderer_raw = renderer.get();
    args.Renderer3D = std::move(renderer);

    // `userdata` is what Platform:: callbacks get handed back, so point it at
    // the instance that owns them.
    try
    {
        shim->nds = std::make_unique<melonDS::NDS>(std::move(args), shim.get());
    }
    catch (const std::exception& e)
    {
        fail(MDS_ERR_NULL, e.what());
        return nullptr;
    }

    // SetThreaded needs the GPU, so it can only be called post-construction.
    renderer_raw->SetThreaded(c.threaded_3d != 0, shim->nds->GPU);

    shim->nds->Reset();
    return shim.release();
}

extern "C" void mds_destroy(MdsShim* shim)
{
    if (!shim)
        return;
    mds_flush_save(shim);
    if (shim->nds)
        shim->nds->Stop();
    delete shim;
}

extern "C" int32_t mds_load_rom(MdsShim* shim,
                                const uint8_t* rom, size_t rom_len,
                                const uint8_t* save, size_t save_len,
                                const char* save_path)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_load_rom: null instance");
    if (!rom || rom_len == 0)
        return fail(MDS_ERR_BAD_ARG, "mds_load_rom: empty ROM buffer");
    if (rom_len > 0xFFFFFFFFull)
        return fail(MDS_ERR_BAD_ARG, "mds_load_rom: ROM larger than 4GB");

    auto romcopy = std::make_unique<u8[]>(rom_len);
    memcpy(romcopy.get(), rom, rom_len);

    melonDS::NDSCart::NDSCartArgs cartargs {};
    if (save && save_len > 0)
    {
        cartargs.SRAM = std::make_unique<u8[]>(save_len);
        memcpy(cartargs.SRAM.get(), save, save_len);
        cartargs.SRAMLength = static_cast<u32>(save_len);
    }

    std::unique_ptr<melonDS::NDSCart::CartCommon> cart;
    try
    {
        cart = melonDS::NDSCart::ParseROM(std::move(romcopy), static_cast<u32>(rom_len),
                                          shim, std::move(cartargs));
    }
    catch (const std::exception& e)
    {
        return fail(MDS_ERR_ROM_PARSE, e.what());
    }

    if (!cart)
        return fail(MDS_ERR_ROM_PARSE, "melonDS could not parse the ROM image");

    shim->nds->SetNDSCart(std::move(cart));
    shim->save_path = save_path ? save_path : "";
    shim->pending_save.clear();
    shim->save_dirty = false;
    shim->stop_reason = -1;
    shim->booted = false;
    shim->nds->Reset();

    return MDS_OK;
}

extern "C" int32_t mds_boot(MdsShim* shim, const char* rom_name)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_boot: null instance");
    if (!shim->nds->CartInserted())
        return fail(MDS_ERR_NO_CART, "mds_boot: no ROM loaded");

    shim->stop_reason = -1;
    shim->nds->Reset();

    // Mirrors EmuInstance::reset(): Reset -> SetupDirectBoot -> Start.
    // With generated firmware NeedsDirectBoot() is always true, but ask
    // anyway so a future real-firmware path keeps working.
    if (shim->nds->NeedsDirectBoot())
        shim->nds->SetupDirectBoot(rom_name ? std::string(rom_name) : std::string("rom.nds"));

    shim->nds->Start();
    shim->booted = true;
    return MDS_OK;
}

extern "C" uint32_t mds_run_frame(MdsShim* shim)
{
    if (!shim || !shim->nds || !shim->nds->IsRunning())
        return 0;
    return shim->nds->RunFrame();
}

extern "C" int32_t mds_read_audio(MdsShim* shim, int16_t* out, uint32_t max_frames)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_read_audio: null instance");
    if (!out && max_frames != 0)
        return fail(MDS_ERR_NULL, "mds_read_audio: null output buffer");
    if (max_frames > static_cast<uint32_t>(std::numeric_limits<int>::max()))
        return fail(MDS_ERR_BAD_ARG, "mds_read_audio: frame count too large");
    if (max_frames == 0)
        return 0;
    return shim->nds->SPU.ReadOutput(out, static_cast<int>(max_frames));
}

extern "C" int32_t mds_is_running(const MdsShim* shim)
{
    if (!shim || !shim->nds)
        return 0;
    return shim->nds->IsRunning() ? 1 : 0;
}

extern "C" uint32_t mds_frame_count(const MdsShim* shim)
{
    if (!shim || !shim->nds)
        return 0;
    return shim->nds->NumFrames;
}

extern "C" int32_t mds_stop_reason(const MdsShim* shim)
{
    return shim ? shim->stop_reason : -1;
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

extern "C" int32_t mds_set_key_mask(MdsShim* shim, uint32_t pressed)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_set_key_mask: null instance");

    // melonDS takes the console's active-low mask: a *clear* bit means held.
    // Accept the friendlier "set bit = held" convention and invert.
    shim->nds->SetKeyMask(~pressed);
    return MDS_OK;
}

extern "C" int32_t mds_touch_screen(MdsShim* shim, uint16_t x, uint16_t y)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_touch_screen: null instance");
    shim->nds->TouchScreen(x, y);
    return MDS_OK;
}

extern "C" int32_t mds_release_screen(MdsShim* shim)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_release_screen: null instance");
    shim->nds->ReleaseScreen();
    return MDS_OK;
}

// ---------------------------------------------------------------------------
// GPU state
// ---------------------------------------------------------------------------

namespace
{

bool range_ok(uint32_t offset, uint32_t len, size_t region)
{
    return static_cast<size_t>(offset) + static_cast<size_t>(len) <= region;
}

} // namespace

extern "C" int32_t mds_read_palette(const MdsShim* shim, uint32_t offset, uint8_t* out, uint32_t len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_read_palette: null instance");
    if (!out)
        return fail(MDS_ERR_NULL, "mds_read_palette: null output buffer");
    if (!range_ok(offset, len, MDS_PALETTE_SIZE))
        return fail(MDS_ERR_RANGE, "mds_read_palette: range outside GPU::Palette");

    memcpy(out, &shim->nds->GPU.Palette[offset], len);
    return MDS_OK;
}

extern "C" int32_t mds_write_palette(MdsShim* shim, uint32_t offset, const uint8_t* data, uint32_t len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_write_palette: null instance");
    if (!data)
        return fail(MDS_ERR_NULL, "mds_write_palette: null input buffer");
    if (!range_ok(offset, len, MDS_PALETTE_SIZE))
        return fail(MDS_ERR_RANGE, "mds_write_palette: range outside GPU::Palette");

    // Byte-at-a-time through WritePalette rather than a raw memcpy: that keeps
    // GPU::PaletteDirty (private, and consulted by SyncDirtyFlags for the
    // accelerated renderers) in step with what we changed. 32 bytes per
    // recolor makes the cost irrelevant.
    melonDS::GPU& gpu = shim->nds->GPU;
    for (uint32_t i = 0; i < len; i++)
        gpu.WritePalette<u8>(offset + i, data[i]);

    return MDS_OK;
}

extern "C" int32_t mds_read_oam(const MdsShim* shim, uint32_t offset, uint8_t* out, uint32_t len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_read_oam: null instance");
    if (!out)
        return fail(MDS_ERR_NULL, "mds_read_oam: null output buffer");
    if (!range_ok(offset, len, MDS_OAM_SIZE))
        return fail(MDS_ERR_RANGE, "mds_read_oam: range outside GPU::OAM");

    memcpy(out, &shim->nds->GPU.OAM[offset], len);
    return MDS_OK;
}

extern "C" int32_t mds_write_oam(MdsShim* shim, uint32_t offset, const uint8_t* data, uint32_t len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_write_oam: null instance");
    if (!data)
        return fail(MDS_ERR_NULL, "mds_write_oam: null input buffer");
    if (!range_ok(offset, len, MDS_OAM_SIZE))
        return fail(MDS_ERR_RANGE, "mds_write_oam: range outside GPU::OAM");

    melonDS::GPU& gpu = shim->nds->GPU;
    for (uint32_t i = 0; i < len; i++)
        gpu.WriteOAM<u8>(offset + i, data[i]);

    return MDS_OK;
}

extern "C" int32_t mds_read_dispcnt(const MdsShim* shim, int32_t engine, uint32_t* out)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_read_dispcnt: null instance");
    if (!out)
        return fail(MDS_ERR_NULL, "mds_read_dispcnt: null output");
    if (engine != MDS_ENGINE_A && engine != MDS_ENGINE_B)
        return fail(MDS_ERR_BAD_ARG, "mds_read_dispcnt: engine must be 0 or 1");

    melonDS::GPU& gpu = shim->nds->GPU;
    *out = (engine == MDS_ENGINE_A) ? gpu.GPU2D_A.DispCnt : gpu.GPU2D_B.DispCnt;
    return MDS_OK;
}

extern "C" int32_t mds_read_obj_vram(MdsShim* shim, int32_t engine, uint32_t offset,
                                     uint8_t* out, uint32_t len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_read_obj_vram: null instance");
    if (!out)
        return fail(MDS_ERR_NULL, "mds_read_obj_vram: null output buffer");
    if (engine != MDS_ENGINE_A && engine != MDS_ENGINE_B)
        return fail(MDS_ERR_BAD_ARG, "mds_read_obj_vram: engine must be 0 or 1");

    melonDS::GPU& gpu = shim->nds->GPU;

    // The flat OBJ mirror is only valid after the per-bank dirty set has been
    // folded in -- same two lines SoftRenderer2D::DrawSprites runs before it
    // touches this buffer. (The palette needs none of this; it's always live.)
    if (engine == MDS_ENGINE_A)
    {
        if (!range_ok(offset, len, sizeof(gpu.VRAMFlat_AOBJ)))
            return fail(MDS_ERR_RANGE, "mds_read_obj_vram: range outside VRAMFlat_AOBJ");
        auto dirty = gpu.VRAMDirty_AOBJ.DeriveState(gpu.VRAMMap_AOBJ, gpu);
        gpu.MakeVRAMFlat_AOBJCoherent(dirty);
        memcpy(out, &gpu.VRAMFlat_AOBJ[offset], len);
    }
    else
    {
        if (!range_ok(offset, len, sizeof(gpu.VRAMFlat_BOBJ)))
            return fail(MDS_ERR_RANGE, "mds_read_obj_vram: range outside VRAMFlat_BOBJ");
        auto dirty = gpu.VRAMDirty_BOBJ.DeriveState(gpu.VRAMMap_BOBJ, gpu);
        gpu.MakeVRAMFlat_BOBJCoherent(dirty);
        memcpy(out, &gpu.VRAMFlat_BOBJ[offset], len);
    }

    return MDS_OK;
}

extern "C" int32_t mds_read_obj_extpal(MdsShim* shim, int32_t engine, uint32_t offset,
                                       uint8_t* out, uint32_t len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_read_obj_extpal: null instance");
    if (!out)
        return fail(MDS_ERR_NULL, "mds_read_obj_extpal: null output buffer");
    if (engine != MDS_ENGINE_A && engine != MDS_ENGINE_B)
        return fail(MDS_ERR_BAD_ARG, "mds_read_obj_extpal: engine must be 0 or 1");

    melonDS::GPU& gpu = shim->nds->GPU;

    if (engine == MDS_ENGINE_A)
    {
        if (!range_ok(offset, len, sizeof(gpu.VRAMFlat_AOBJExtPal)))
            return fail(MDS_ERR_RANGE, "mds_read_obj_extpal: range outside VRAMFlat_AOBJExtPal");
        auto dirty = gpu.VRAMDirty_AOBJExtPal.DeriveState(&gpu.VRAMMap_AOBJExtPal, gpu);
        gpu.MakeVRAMFlat_AOBJExtPalCoherent(dirty);
        memcpy(out, &gpu.VRAMFlat_AOBJExtPal[offset], len);
    }
    else
    {
        if (!range_ok(offset, len, sizeof(gpu.VRAMFlat_BOBJExtPal)))
            return fail(MDS_ERR_RANGE, "mds_read_obj_extpal: range outside VRAMFlat_BOBJExtPal");
        auto dirty = gpu.VRAMDirty_BOBJExtPal.DeriveState(&gpu.VRAMMap_BOBJExtPal, gpu);
        gpu.MakeVRAMFlat_BOBJExtPalCoherent(dirty);
        memcpy(out, &gpu.VRAMFlat_BOBJExtPal[offset], len);
    }

    return MDS_OK;
}

extern "C" int32_t mds_read_main_ram(const MdsShim* shim, uint32_t addr, uint8_t* out, uint32_t len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_read_main_ram: null instance");
    if (!out)
        return fail(MDS_ERR_NULL, "mds_read_main_ram: null output buffer");

    melonDS::NDS& nds = *shim->nds;
    if (!nds.MainRAM)
        return fail(MDS_ERR_NOT_RUNNING, "mds_read_main_ram: main RAM not allocated");

    const u32 mask = nds.MainRAMMask;
    const u32 base = addr & mask;
    if (static_cast<uint64_t>(base) + len > static_cast<uint64_t>(mask) + 1)
        return fail(MDS_ERR_RANGE, "mds_read_main_ram: read would wrap past the end of main RAM");

    memcpy(out, &nds.MainRAM[base], len);
    return MDS_OK;
}

extern "C" int32_t mds_write_main_ram(MdsShim* shim, uint32_t addr, const uint8_t* data, uint32_t len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_write_main_ram: null instance");
    if (!data)
        return fail(MDS_ERR_NULL, "mds_write_main_ram: null input buffer");

    melonDS::NDS& nds = *shim->nds;
    if (!nds.MainRAM)
        return fail(MDS_ERR_NOT_RUNNING, "mds_write_main_ram: main RAM not allocated");

    const u32 mask = nds.MainRAMMask;
    const u32 base = addr & mask;
    if (static_cast<uint64_t>(base) + len > static_cast<uint64_t>(mask) + 1)
        return fail(MDS_ERR_RANGE, "mds_write_main_ram: write would wrap past the end of main RAM");

    memcpy(&nds.MainRAM[base], data, len);
    return MDS_OK;
}

// ---------------------------------------------------------------------------
// Video
// ---------------------------------------------------------------------------

extern "C" const uint32_t* mds_framebuffer(const MdsShim* shim, int32_t screen)
{
    if (!shim || !shim->nds || (screen != 0 && screen != 1))
        return nullptr;

    const melonDS::GPU& gpu = shim->nds->GPU;
    return gpu.Framebuffer[gpu.FrontBuffer][screen].get();
}

extern "C" int32_t mds_copy_framebuffer_rgba(const MdsShim* shim, int32_t screen,
                                             uint8_t* out, size_t out_len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_copy_framebuffer_rgba: null instance");
    if (!out)
        return fail(MDS_ERR_NULL, "mds_copy_framebuffer_rgba: null output buffer");
    if (screen != 0 && screen != 1)
        return fail(MDS_ERR_BAD_ARG, "mds_copy_framebuffer_rgba: screen must be 0 or 1");
    if (out_len < kFramebufferPixels * 4)
        return fail(MDS_ERR_RANGE, "mds_copy_framebuffer_rgba: output buffer too small");

    const uint32_t* src = mds_framebuffer(shim, screen);
    if (!src)
        return fail(MDS_ERR_NOT_RUNNING, "mds_copy_framebuffer_rgba: no framebuffer allocated");

    // melonDS stores 0x00RRGGBB per pixel (its own GL path samples the bytes
    // as RGBA and then swizzles .bgr, which is what pins the layout down).
    // Unpack from the u32 so this is endian-independent.
    for (size_t i = 0; i < kFramebufferPixels; i++)
    {
        const uint32_t px = src[i];
        out[i * 4 + 0] = static_cast<uint8_t>((px >> 16) & 0xFF); // R
        out[i * 4 + 1] = static_cast<uint8_t>((px >> 8) & 0xFF);  // G
        out[i * 4 + 2] = static_cast<uint8_t>(px & 0xFF);         // B
        out[i * 4 + 3] = 0xFF;
    }

    return MDS_OK;
}

// ---------------------------------------------------------------------------
// Saves / cart info
// ---------------------------------------------------------------------------

extern "C" int32_t mds_flush_save(MdsShim* shim)
{
    if (!shim)
        return fail(MDS_ERR_NULL, "mds_flush_save: null instance");
    if (!shim->save_dirty || shim->save_path.empty() || shim->pending_save.empty())
        return MDS_OK;

    FILE* fp = fopen(shim->save_path.c_str(), "wb");
    if (!fp)
        return fail(MDS_ERR_IO, "mds_flush_save: could not open the save path for writing");

    size_t written = fwrite(shim->pending_save.data(), 1, shim->pending_save.size(), fp);
    bool ok = (written == shim->pending_save.size());
    ok = (fclose(fp) == 0) && ok;

    if (!ok)
        return fail(MDS_ERR_IO, "mds_flush_save: short write");

    shim->save_dirty = false;
    return MDS_OK;
}

extern "C" int32_t mds_save_memory(const MdsShim* shim, uint8_t* out, size_t out_len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_save_memory: null instance");
    if (!shim->nds->CartInserted())
        return fail(MDS_ERR_NO_CART, "mds_save_memory: no ROM loaded");

    const u8* save = shim->nds->GetNDSSave();
    const u32 len = shim->nds->GetNDSSaveLength();
    if (!save || len == 0)
        return 0;

    if (out)
    {
        size_t n = out_len < len ? out_len : len;
        memcpy(out, save, n);
    }

    return static_cast<int32_t>(len);
}

extern "C" int32_t mds_game_code(const MdsShim* shim, char* out, size_t out_len)
{
    if (!shim || !shim->nds)
        return fail(MDS_ERR_NULL, "mds_game_code: null instance");
    if (!out || out_len < 5)
        return fail(MDS_ERR_BAD_ARG, "mds_game_code: output buffer must hold 5 bytes");

    const melonDS::NDSCart::CartCommon* cart = shim->nds->GetNDSCart();
    if (!cart)
        return fail(MDS_ERR_NO_CART, "mds_game_code: no ROM loaded");

    memcpy(out, cart->GetHeader().GameCode, 4);
    out[4] = '\0';
    return MDS_OK;
}
