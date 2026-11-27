# Embedding melonDS ("Option B")

Status as of 2026-11-27: the embedded core **works** and the recolor mechanism
is **proven end to end** against the real White 2 cartridge. Nothing in the
existing RetroArch path (`retroarch_bridge.rs`, `live_driver.rs`, …) has been
touched. This document records what was built, what was measured, and the
recommended shape of the two large follow-ups: swapping `live_driver`'s data
source, and getting video into the Tauri window.

---

## 1. Why Option B exists

The shipped data path ("Option A") reaches RetroArch over UDP with
`READ_CORE_MEMORY` / `WRITE_CORE_MEMORY`. That works fine for ARM9 main RAM —
party structs, trainer IDs, zone ids — and everything currently in the app is
built on it. But an earlier spike established that the `melondsds_libretro`
core does not publish VRAM, palette RAM or OAM through that interface at all;
reads simply fail with "no descriptor for address". Those are exactly the
regions a sprite recolor has to touch.

Option B removes the middleman: melonDS's C++ core is compiled into our own
process, so palette RAM is a plain array at a known address rather than
something on the far end of a text protocol.

---

## 2. What was built

```
app/src-tauri/
  melonDS/                 git submodule, pinned to upstream tag 1.1 (b86390e4)
  melonds-sys/
    build.rs               CMake -> libcore.a, then cc -> the C++ glue
    cpp/platform_headless.cpp   melonDS::Platform:: implementation (no Qt/SDL)
    cpp/shim.{h,cpp}            extern "C" surface
    src/ffi.rs                  raw declarations
    src/lib.rs                  safe API + addressing/encoding logic + tests
    examples/headless_boot.rs
    examples/palette_recolor_proof.rs
    tests/rom_integration.rs
```

`melonds-sys` is a **standalone crate**, not a workspace member. That was
deliberate: it means zero risk to the existing `app` crate's lockfile, target
directory or Tauri build while this is still experimental. When integration
starts, `app` can depend on it with a plain `path = "melonds-sys"` dependency —
path dependencies do not require a workspace — and a workspace can be
introduced later purely to share `target/` if build times warrant it.

### Build decisions worth not re-deriving

**`ENABLE_OGLRENDERER=OFF` instead of patching `PlatformOGL.h`.** The known
upstream bug is real: `src/PlatformOGL.h` falls back to

```c
#define MELONDS_GL_HEADER "\"frontend/glad/glad.h\""
```

which expands to a header name containing literal quote characters, so the
`#include` fails. Upstream never notices because `src/frontend/qt_sdl/
CMakeLists.txt` overrides the macro with `target_compile_definitions`; a
`core`-only build is precisely the configuration that trips it. Rather than
patch the submodule (which makes its working tree permanently dirty) or sed it
from `build.rs` (same effect, plus a hidden mutation), we turn the GL renderer
off. `OpenGLSupport.cpp` then isn't in `core`'s source list and the header is
never reached. We want the software renderer anyway — it is headless-friendly
and a CPU framebuffer is far easier to hand to a webview than a shared GL
context. If OpenGL is ever wanted, pass
`-DMELONDS_GL_HEADER="frontend/glad/glad.h"` at configure time instead of
relying on the broken fallback.

**ABI defines are read back, not assumed.** `JIT_ENABLED`, `GDBSTUB_ENABLED`
and `OGLRENDERER_ENABLED` gate *member variables* in `NDS.h` and `ARM.h`. If
`core` and our glue disagree, every field offset past the mismatch is wrong and
the symptom is silent memory corruption, not a link error. So `build.rs`
parses `CMakeCache.txt` after configuring and sets the `cc` defines from what
CMake actually resolved. This is not paranoia: melonDS force-disables the JIT
on x86_64 macOS through `cmake_dependent_option`, so asking for it is not the
same as getting it.

**No BIOS or firmware dump is needed.** `NDSArgs` defaults to melonDS's
built-in FreeBIOS and a core-generated firmware image. Generated firmware isn't
bootable, which is exactly why `NDS::NeedsDirectBoot()` returns true and we can
`SetupDirectBoot()` straight into the cartridge entry point. The boot sequence
in `mds_boot` mirrors `EmuInstance::reset()`: `Reset` → `SetupDirectBoot` →
`Start`.

### The `Platform::` surface

`cpp/platform_headless.cpp` defines every symbol `nm -u libcore.a` reports as
undefined, plus the few the core doesn't currently call (`Sleep`,
`GetMSCount`, …) so a future core bump doesn't break the link. stdio for files,
`std::thread` / `std::mutex` / `std::condition_variable` for the threading
primitives, stderr for logging at a runtime-settable level, and honest no-ops
for camera, microphone, AAC, local multiplayer and dynamic libraries.

`Platform::WriteNDSSave` is routed per-instance via the NDS's `userdata`
pointer (which `mds_create` points at the owning `MdsShim`). The handler
buffers the save and sets a dirty flag rather than writing 512KB from inside
the emulation loop; `mds_flush_save` commits it, and `mds_destroy` flushes on
the way out.

---

## 3. What was measured

All against the user's own White 2 dump, game code `IRDO`, on an arm64 Mac.

| Measurement | Result |
| --- | --- |
| Boot | FreeBIOS + generated firmware, direct boot, no dumps |
| Throughput | **833–859 fps**, ~14× realtime, ARM recompiler on, release build |
| Main RAM addressing | cart header at `0x027FFE00`, game code at `+0x0C`, matches the ROM header |
| Palette read/write | exact round-trip; neighbouring banks untouched |
| **Rendered effect** | flooding `GPU::Palette` with magenta: **0% → 100% → 0%** of the top screen, with the title screen pixel-identical on restore |
| Palette churn by the game | **0 / 2048 bytes per frame** at the title screen |

The ~14× realtime headroom matters: a 60fps embedded emulator plus the app's
own work fits comfortably, and savestate-based rewind or speculative execution
would also be affordable later.

Two measurement traps, both hit and both worth remembering:

* **Don't compare exact RGB.** melonDS renders internally at 6 bits per channel
  and the DS applies `MASTER_BRIGHT` on the way out, so palette entry
  `(31,0,31)` surfaced as `#DB00DB`, not `#FF00FF`, because the title screen
  was mid-fade. Judge hue, not value.
* **Don't use "how many pixels changed".** During that same fade, **98.6%** of
  pixels differ between two *untouched* consecutive frames. The three-point hue
  measurement (absent → present → absent again) is what actually carries the
  argument.

The 0-bytes-per-frame palette churn is encouraging but was measured at the
title screen, which is static. **Re-measure during an actual wild battle**
before designing the reapply cadence — that number decides whether a recolor
can be written once per encounter or has to be rewritten every frame.

---

## 4. Running it

```bash
git submodule update --init app/src-tauri/melonDS
cd app/src-tauri/melonds-sys

cargo test                       # 13 unit tests; ROM tests skip cleanly

export SHIMMEROGUE_ROM="/path/to/White 2.nds"
cargo run --release --example headless_boot -- 2400
cargo run --release --example palette_recolor_proof
SHIMMEROGUE_DUMP_DIR=/tmp/frames cargo run --release --example palette_recolor_proof
cargo test --release --test rom_integration -- --nocapture
```

Always use `--release`; a debug-profile emulator is roughly an order of
magnitude slower. No example or test ever configures a save path, so the ROM's
directory is never written to. The repo `.gitignore` additionally refuses
`*.nds`, `*.sav`, `*.dsv`, BIOS and firmware images from anywhere in the tree,
including inside the submodule's working directory.

---

## 5. Replacing RetroArch as `live_driver`'s data source

### 5.1 The shape of the change

`live_driver::start_driver` currently spawns a thread that, once a second,
opens a fresh `RetroArchClient` and performs four reads (party count, party
slots, trainer IDs, zone pointer, enemy slot). Every one of those is a
`read_core_memory(addr, len)` against an ARM9 address.

`mds_read_main_ram` takes the same ARM9 addresses and masks them with
`MainRAMMask`, so **`white2_addresses`' constants work unchanged** — `PARTY_BASE`,
`ENEMY_BASE`, `MAIN_POINTER_ADDR` and friends need no translation. That makes
the swap a genuinely narrow one.

The clean seam is a trait with the two methods `live_driver` actually uses:

```rust
pub trait MemorySource {
    fn read(&self, addr: u32, len: usize) -> Option<Vec<u8>>;
    fn write(&self, addr: u32, data: &[u8]) -> Option<()>;
}
```

`RetroArchClient` already satisfies it. Implement it for a handle to the
embedded emulator, make `read_live_team` / `read_live_area` /
`read_enemy_slot_0` generic over `&dyn MemorySource`, and the three read paths
are source-agnostic. Keep both implementations: RetroArch remains useful as a
fallback and as a cross-check while the embedded path is bedding in.

### 5.2 Threading and ownership

The embedded core must live on **one dedicated thread** that owns the
`Emulator` and nothing else. `Emulator` is `Send` but deliberately not `Sync`:
melonDS stamps its `thread_local NDS* Current` at the top of every `RunFrame`,
so frames may be driven from a thread other than the constructing one, but two
threads must never touch one instance at once.

The recommended structure:

* An emulator thread runs a fixed-cadence loop at the DS's real refresh rate
  (**59.8261 Hz**, not 60 — drifting against that is audible and visible).
  Each iteration: drain pending commands, apply pending palette overrides,
  `run_frame()`, publish the framebuffer.
* Commands (load ROM, set keys, read memory, write palette, savestate) arrive
  over an `mpsc` channel. Memory *reads* need a reply, so either use a
  request/response channel with a `oneshot`-style reply sender, or — simpler —
  publish a snapshot of the small regions `live_driver` cares about into an
  `Arc<Mutex<…>>` once per frame and let the Tauri side read that. Given the
  driver only polls once a second and reads a few hundred bytes, the snapshot
  approach is cheaper and avoids a round-trip stall on the emulator thread.
* `live_driver` keeps its one-second tick, keeps `RunState.connected`, and
  keeps the "if the read fails, leave the previous team alone" behaviour.
  "Connected" simply becomes "the emulator thread has a ROM loaded and is
  running" instead of "RetroArch answered".

### 5.3 What changes for the user

This is the part that is not a code problem. Today the user plays in RetroArch
and Shimmerogue watches. With the embedded core, **the app becomes the
emulator** — the user plays inside our window, with our input handling, against
our save file. That is a real product decision, not an implementation detail:

* **Input.** We need a key mapping layer and probably gamepad support.
  `mds_set_key_mask` takes a friendly "set bit = held" mask; the DS's
  active-low convention is handled inside the shim.
* **Saves.** `mds_load_rom` takes a save path; the shim loads it as initial
  SRAM and writes it back on `flush_save`. Existing RetroArch/melonDS `.sav`
  files are raw save images and should load directly, but **verify this against
  the user's actual save before asking them to trust it**, and never write to
  the RetroArch save in place — copy it.
* **Savestates.** `NDS::DoSavestate(Savestate*)` exists and is not yet exposed
  through the shim. Worth adding early; it makes testing the battle-time
  recolor path enormously easier than booting to a battle by hand every run.
* **Audio.** Nothing drains the SPU today. `SPU::ReadOutput` needs exposing and
  wiring to an output device (`cpal` is the obvious choice and is
  cross-platform, which matters for the stated Windows target).

A reasonable transition is to keep both paths behind a setting: "watch
RetroArch" (today's behaviour, no recolor) and "play in Shimmerogue"
(embedded, with recolor). That also de-risks the rollout — if the embedded
path misbehaves mid-run, the user isn't stranded.

### 5.4 Where the recolor actually goes

Apply palette overrides on the emulator thread **immediately before**
`run_frame()`, so the write is in place when `SoftRenderer2D::DrawSprites`
runs for that frame. The sequence per encounter:

1. `check_wild_encounter` (already written) fires on a new enemy PID and rolls
   a tier.
2. Read the enemy sprite's OAM entry to find its palette bank:
   `emu.active_sprites(Engine::A)`, then `sprite.palette_bank()` — that is
   `attrib[2] >> 12`.
3. Compute the recolored 16 entries from the original bank
   (`emu.obj_palette_bank`) plus the tier's transform.
4. Register it as a standing override; the emulator thread rewrites it before
   every frame until the battle ends.

Three things to check at that point, none of which could be settled without a
real battle on screen:

* **`DISPCNT` bit 31.** If engine A has OBJ *extended* palettes enabled during
  battle, the standard 16-colour banks are bypassed and the recolor target
  moves into VRAM (`VRAMFlat_AOBJExtPal`, which *is* behind the coherence
  machinery). `emu.obj_extended_palettes_enabled(Engine::A)` answers this in
  one call; the shim already exposes the ext-pal read path for that case.
* **Which engine.** Battle sprites are on the top screen, but `POWCNT1` bit 15
  can swap which engine drives which screen, so read it rather than assuming A.
* **Identifying the right sprite.** A battle scene has many sprites. The
  64×64-shaped 4bpp OBJs are the likely candidates; `Sprite::size()` and
  `tile_index()` plus a read of `read_obj_vram` are the tools. Cross-checking
  against the species already decoded from `ENEMY_BASE` is the robust move.

---

## 6. Getting video into the Tauri window

Four options, in rough order of how much they cost to build:

**(a) Per-frame bytes over Tauri IPC → `<canvas>`.** The emulator thread
publishes the latest RGBA frame into a shared buffer; the frontend calls a
Tauri command on `requestAnimationFrame` and draws the returned bytes with
`ImageData` + `putImageData`. Tauri v2 can return raw binary from a command
(`tauri::ipc::Response`), which avoids base64. Two screens at 256×192 RGBA is
384KB per frame, ~23MB/s at 60fps. That is a lot to push through IPC but is
likely survivable, and it is by far the fastest thing to get working.

**(b) A custom URI protocol.** Register a protocol (e.g. `shimmer://frame`)
that serves the current frame as raw bytes or a PNG/BMP. The webview fetches it
like any resource, which keeps it off the IPC channel and lets the browser's
image pipeline do the decoding. Slightly more setup than (a), meaningfully
better behaved under load.

**(c) A localhost WebSocket.** The emulator thread pushes frames; the frontend
draws them as they arrive. Decouples frame production from the render loop and
gives natural backpressure. More moving parts, and an open port on the user's
machine.

**(d) A native surface composited behind/next to the webview.** Render the DS
screens with `wgpu`/`softbuffer` into their own window or child surface and let
the webview be a transparent overlay for the Shimmerogue UI. Best possible
latency and zero per-frame copying, and it dodges the webview entirely — but
it is the most platform-specific work, especially with Windows as a future
target.

**Recommendation: start with (a) to prove the loop, then move to (b)** once
there is something to profile. Do not reach for (d) until there is measured
evidence the webview path is the bottleneck; the DS's native resolution is
small and modern webviews push far more pixels than this without complaint.

Whichever transport is chosen, keep these on the emulator side:

* **Decouple production from presentation.** The emulator thread should write
  into a double or triple buffer and never block on the UI. Dropping a frame
  when the UI is slow is correct; stalling emulation is not.
* **Pace against 59.8261 Hz**, and resync to a monotonic clock rather than
  accumulating `sleep` error. The 14× headroom means the loop will be idle most
  of the time, which is exactly what you want.
* **Use `mds_framebuffer` (borrowed `&[u32]`), not `framebuffer_rgba`, on the
  hot path** if the transport can consume `0x00RRGGBB` directly — the RGBA copy
  allocates and touches every pixel. (The byte layout was pinned down from
  melonDS's own GL path, which samples the texture as RGBA and then swizzles
  `.bgr`; `Framebuffer` holds `0x00RRGGBB`, i.e. bytes B,G,R,x on a
  little-endian host.)

---

## 7. Known gaps

* **No audio.** The SPU runs; nothing drains it. Needs `SPU::ReadOutput`
  exposed and a `cpal` sink.
* **No savestates through the shim.** `NDS::DoSavestate` exists; exposing it
  would make battle-time testing far cheaper.
* **Not built or tested on Windows or Linux.** `build.rs` emits the right link
  libraries for both (mirroring `core`'s own `target_link_libraries`), and the
  Platform implementation is portable C++ with one Unix-flavoured absolute-path
  check in `GetLocalFilePath`, but neither has been compiled. Windows is a
  stated future target, so this should be exercised sooner rather than later.
* **Palette churn during battle is unmeasured.** See §3.
* **Extended-palette behaviour during battle is unverified.** See §5.4.
* **GPL.** melonDS is GPLv3. Anything that links `melonds-sys` inherits that.
  This is a personal, non-distributed project on the user's own legally-dumped
  cartridge, so it isn't a problem today, but it constrains any future
  distribution.
