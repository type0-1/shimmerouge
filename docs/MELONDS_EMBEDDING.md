# Embedding melonDS ("Option B")

Status as of 2026-11-27: the embedded core **works**, the recolor mechanism is
**proven end to end** against the real White 2 cartridge, and the core now runs
as a **live, interactive emulator inside the Tauri app** — a dedicated thread
at the DS's real frame rate, keyboard and touch input, and video in a window
that has been seen rendering the game at 59.8 fps. Nothing in the existing
RetroArch path (`retroarch_bridge.rs`, `live_driver.rs`, …) has been touched.

This document records what was built, what was measured, and the shape of the
remaining work. §§1–4 are the original crate; **§6 is the Emulator window**;
§5 is the still-unstarted `live_driver` swap.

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
directory or Tauri build while this is still experimental. `app` now depends
on it with a plain `path = "melonds-sys"` dependency — path dependencies do
not require a workspace — and a workspace could still be introduced later
purely to share `target/` if build times warrant it. (They might: `app` and
`melonds-sys` currently each build melonDS's `core` into their own `OUT_DIR`,
so the CMake build runs twice. Each is cached after the first run.)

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
title screen, which is static. It has since been re-measured at the main menu,
also over 120 frames, also **0 bytes/frame**. It has still **not** been
measured during an actual wild battle, which is the case that decides whether
a recolor can be written once per encounter or has to be rewritten every
frame. See §8 for the tool that answers this and why it is still open.

---

## 4. Running it

### The crate on its own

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

### The embedded emulator inside the app

```bash
cd app/src-tauri

cargo test --lib                 # includes the embedded/* unit tests
cargo test --test emu_ipc        # the emu_* commands through Tauri's mock IPC

export SHIMMEROGUE_ROM="/path/to/White 2.nds"
cargo run --release --example embedded_emu_proof
SHIMMEROGUE_DUMP_DIR=/tmp/emu cargo run --release --example embedded_emu_proof

# scripted input, PNG checkpoints and a GPU probe (see §8.1)
SHIMMEROGUE_DUMP_DIR=/tmp/script cargo run --release --example play_script -- \
  "wait:400, tap:a:4:16:40, shot:title, tap:start:4:16:8, shot:menu, probe:120"
```

### The actual window

```bash
cd app
npm install
npm run tauri dev                # or: npm run tauri build

# open the Emulator window at startup and boot $SHIMMEROGUE_ROM into it
SHIMMEROGUE_AUTOSTART_EMU=1 SHIMMEROGUE_ROM="…/White 2.nds" npm run tauri dev
```

**Do not launch a bare `cargo build --release` binary and expect a UI** — it
will show a blank white window, because Tauri only embeds `frontendDist` when
the `custom-protocol` feature is on. See §6.4. If you must drive cargo
directly: `cargo build --release --features tauri/custom-protocol`, after
`npm run build`.

Always use `--release` for anything that emulates; a debug-profile emulator is
roughly an order of magnitude slower. No example or test ever configures a
save path, and `emu_start` never defaults one, so the ROM's directory is never
written to. The repo `.gitignore` additionally refuses `*.nds`, `*.sav`,
`*.dsv`, BIOS and firmware images from anywhere in the tree, including inside
the submodule's working directory.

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

### 5.2 Threading and ownership — **this part is now built**

The emulator thread described here exists: see **§6.1** for what was actually
implemented and measured. `EmuRunner::read_main_ram(addr, len)` already takes
ARM9 addresses and is the method a `MemorySource` impl would forward to, so
the remaining work really is just the trait and making the three read paths
generic over it.

Two notes for whoever does that:

* The original sketch suggested publishing a per-frame **snapshot** of the
  regions `live_driver` cares about instead of doing request/response, to
  avoid stalling the emulator thread. The built runner does request/response
  (`EmuCommand::ReadMainRam` with a reply channel, bounded by a timeout so a
  wedged thread can never hang a Tauri handler). At one poll per second for a
  few hundred bytes this is not measurable. Switch to snapshots only if the
  polling rate rises a lot.
* `live_driver` keeps its one-second tick, keeps `RunState.connected`, and
  keeps the "if the read fails, leave the previous team alone" behaviour.
  "Connected" simply becomes "the emulator thread has a ROM loaded and is
  running" instead of "RetroArch answered" — which `EmuStatus.romLoaded` and
  `EmuStatus.alive` already report.

### 5.3 What changes for the user

This is the part that is not a code problem. Today the user plays in RetroArch
and Shimmerogue watches. With the embedded core, **the app becomes the
emulator** — the user plays inside our window, with our input handling, against
our save file. That is a real product decision, not an implementation detail:

* **Input.** Built — see §6.2. Keyboard and touch work; gamepad support does
  not exist yet, but `input::key_for_button_name` is the seam for it.
* **Saves.** `mds_load_rom` takes a save path; the shim loads it as initial
  SRAM and writes it back on `flush_save`. Existing RetroArch/melonDS `.sav`
  files are raw save images and should load directly, but **verify this against
  the user's actual save before asking them to trust it**, and never write to
  the RetroArch save in place — copy it.
* **Savestates.** `NDS::DoSavestate(Savestate*)` exists and is not yet exposed
  through the shim. Worth adding early; it makes testing the battle-time
  recolor path enormously easier than booting to a battle by hand every run.
* **Audio.** The embedded runner drains interleaved stereo PCM from
  `SPU::ReadOutput` and plays it through the default output device using
  `cpal`. If no supported output device is available, emulation continues
  silently and reports the reason to stderr.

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


## 6. The Emulator window (built)

The game now runs inside the app: `app/src-tauri/src/embedded/` plus an
Emulator window in the existing SvelteKit bundle. Open it from the main
panel's **🎮 Emulator** button, or set `SHIMMEROGUE_AUTOSTART_EMU=1` to have
it open and boot `$SHIMMEROGUE_ROM` at startup.

```
app/src-tauri/src/embedded/
  audio.rs      default audio device output and bounded PCM queue
  mod.rs        what this is and how it relates to the RetroArch path
  input.rs      keyboard/button token -> DS key mask (pure, unit-tested)
  runner.rs     the emulator thread, frame pacing, the framebuffer double buffer
  commands.rs   the emu_* Tauri commands and the Emulator window
app/src/lib/emu.ts                           typed client + frame decoding
app/src/lib/components/emu/EmulatorView.svelte   the window itself
app/src-tauri/examples/embedded_emu_proof.rs the end-to-end proof (needs a ROM)
app/src-tauri/examples/play_script.rs        scripted input + PNG checkpoints
app/src-tauri/tests/emu_ipc.rs               the command layer, via mock IPC
```

### 6.1 The thread

One dedicated OS thread owns the `Emulator` and nothing else, because
`Emulator` is `Send` but not `Sync`. Its three input channels are split by
what each actually needs:

* **Mode knobs** (`paused`, `speed`) are atomics. "Go faster" has no ordering
  requirement relative to anything else, so a channel round-trip would be
  pure overhead.
* **Ordered work** (load ROM, key mask, touch, memory reads, probe) goes over
  an `mpsc` channel, because it *does* have to interleave with frames in a
  defined order. A key mask that landed one frame late is a dropped input.
* **The framebuffer** is published into a double buffer, swapped under a
  mutex held just long enough for a `mem::swap`. Production never blocks on
  presentation. After the swap the thread's scratch buffer holds the previous
  frame's storage and is fully rewritten next frame, so there is **no
  allocation per frame** — the naive `framebuffer_rgba()` path would have been
  23MB/s of allocator churn.

Pacing advances an **absolute monotonic deadline** rather than sleeping a
fixed interval. macOS routinely overshoots `thread::sleep` by a millisecond or
more; at 16.7ms per frame, sleeping `period` each time would accumulate that
into a permanent several-percent slowdown. A stall longer than four frames
resyncs the deadline instead of working off the debt, which otherwise turns
one hitch into a fast-forward. Measured: **59.63–59.90 fps against a target of
59.8261**, with every emulated frame published exactly once.

When there is no ROM, or the thread is paused, it blocks on
`recv_timeout(16ms)` rather than spinning — an idle Emulator window costs
nothing.

### 6.2 Input

The shim already had it: `mds_set_key_mask` (which inverts to the console's
active-low convention internally), `mds_touch_screen`, `mds_release_screen`.
**No C++ changes were needed.** What was missing was the keyboard layer.

The frontend sends raw `KeyboardEvent.code` strings and `input.rs` owns the
translation, so the mapping is unit-testable without a browser and the bit
layout lives in one place. Bindings follow melonDS's own frontend — the one
people get wrong in both directions is that **A is the `X` key** (the
right-hand DS face button) and B is `Z`:

| DS | key | DS | key |
| --- | --- | --- | --- |
| D-pad | arrows | L / R | `Q` / `W` |
| A / B | `X` / `Z` | Start | `Enter` |
| X / Y | `S` / `A` | Select | `Backspace`, right `Shift` |

Held keys are kept as *codes*, not as a folded mask. A webview that loses
focus mid-press never delivers the `keyup`, and the DS would keep walking into
a wall; with the codes retained, one `emu_clear_keys` on blur restores a
known-good state and an auto-repeat `keydown` is idempotent. The window also
offers an on-screen pad (same tokens, so both compose) and bottom-screen touch
via pointer events.

### 6.3 Video transport

As recommended in the original survey below: **option (a), raw bytes over
Tauri IPC into a `<canvas>`.** `emu_frame` returns a
`tauri::ipc::Response::new(Vec<u8>)`, which Tauri delivers as
`InvokeResponseBody::Raw` — a real binary body, no base64, arriving in JS as
an `ArrayBuffer` that becomes an `ImageData` with no copy beyond the one
`putImageData` needs anyway. Both screens are stacked into one 256×384 image
so the frontend uploads once.

One addition to the plan: a **sequence number**. `requestAnimationFrame` runs
at the display's rate (60Hz, often 120) and beats against the DS's 59.8261Hz,
so a steady fraction of polls land on a frame the page already has. The caller
passes back the last sequence number it drew and those polls cost 16 bytes
instead of 384KB. The wire format:

```
0..8    u64 LE  sequence number
8..12   u32 LE  width   (256)
12..16  u32 LE  height  (384)
16..    RGBA8888, top screen then bottom — omitted when the caller is current
```

`tests/emu_ipc.rs` asserts the body really is `Raw` and not JSON. Getting that
wrong would not fail to compile; it would quietly inflate every frame by an
order of magnitude and show up only as a sluggish window.

### 6.4 Two traps that cost real time

**`cargo build --release` does not embed the frontend.** Tauri only compiles
`frontendDist` into the binary when the `custom-protocol` Cargo feature is on,
which `tauri build` passes and a plain `cargo build` does not. Without it the
app loads `devUrl` (`http://localhost:1420`) instead — so with no dev server
running you get a **blank white window**, and with a stale WebKit cache you
get something worse: an *old* copy of the UI that looks like it works. Build
the real thing with `npm run tauri build`, or
`cargo build --release --features tauri/custom-protocol` when driving cargo
directly.

**The macOS deployment target has to match rustc's.** melonDS's
`CMakeLists.txt` pins `CMAKE_OSX_DEPLOYMENT_TARGET` to 10.15. `ARMJIT.cpp`
guards `pthread_jit_write_protect_np` with
`__builtin_available(macOS 11.0, *)`; with a 10.15 minimum clang cannot fold
that check and emits a call to `___isPlatformVersionAtLeast`, which lives in
compiler-rt — a library rustc never links, because it passes `-nodefaultlibs`
and substitutes its own `libcompiler_builtins`. The result is "Undefined
symbols for architecture arm64" at the final link of any binary that pulls in
the JIT, with nothing in the error mentioning deployment targets.
`melonds-sys/build.rs` now raises the C++ minimum to rustc's own 11.0 (and
honours `MACOSX_DEPLOYMENT_TARGET` if set), which lets the check fold. Nothing
is lost: rustc was not going to emit a binary that ran on anything older.

### 6.5 Palette overrides must restore what they overwrote

`GPU::Palette` is ordinary memory, and the game's own churn is **zero bytes
per frame** at the screens measured so far. So *ceasing* to write an override
does not bring the picture back — the screen stays whatever colour it was
painted until the game happens to write that palette again, which may be
never. Both the whole-palette flood and the single-bank override now snapshot
what they are about to paint over and write it back when cleared. The proof
checks this the strict way: the restored bank is compared **byte for byte**,
not just "no longer magenta".

### 6.6 How it was verified

`cargo run --release --example embedded_emu_proof` (with `$SHIMMEROGUE_ROM`
set) goes after the things the original palette proof could not reach:

| Check | Result |
| --- | --- |
| Thread runs continuously | 179–180 frames in 3.00s = **59.63–59.90 fps** vs 59.8261 target |
| No dropped/duplicated frames | published count == emulated count |
| Frames are alive, not frozen | 8 samples over 1s: 8 distinct sequence numbers, 3 distinct images |
| Up-to-date caller is cheap | 16-byte reply vs 393,232 when behind |
| **Input reaches the game** | see below |
| Flood through the live loop | 0.0% → **100.0%** → 0.0% magenta on the top screen |
| Single-bank override | reaches palette RAM; cleared restores the original 32 bytes exactly |

The input check is a **differential experiment**, because a working renderer
can fake everything else. Two instances boot the same ROM and step the same
1800 frames; one is tapped with A/START, the other is given nothing. melonDS
is deterministic, so any divergence can only have come from the input — and
the two end on visibly different screens (1316 vs 36 distinct colours on the
top screen) with different framebuffer digests. Booting **paused** is what
makes this valid: `load_rom_paused` applies the pause on the emulator thread
as part of handling the load, so neither instance slips in a few live frames
before stepping starts and the frame counts stay identical.

Frames are dumped as PNGs with `SHIMMEROGUE_DUMP_DIR=…`, which is how the
output was checked by eye: the White 2 title screen renders correctly on the
top screen with Kyurem on the bottom; flooding turns the 2D layers magenta;
clearing it restores the frame exactly, with "PRESS START" having appeared in
the meantime — the game kept running throughout.

One incidental observation from that dump, worth knowing: **the flood left the
Kyurem artwork untouched** while turning the title logo and the "Developed by
GAME FREAK inc." sprites magenta. That artwork is 3D-engine output, which
samples its own texture palettes in VRAM rather than `GPU::Palette`. It is a
useful diagnostic — if a recolor ever "does nothing" to something on screen,
3D rendering is the first thing to suspect.

### 6.7 The window, confirmed

Screenshotted and working. With
`SHIMMEROGUE_AUTOSTART_EMU=1 SHIMMEROGUE_ROM=… ./app` (built with
`--features tauri/custom-protocol`), the Emulator window shows the White 2
title screen on the top half and Kyurem on the bottom, reporting **59.8 fps
emulated / 60 frames drawn** in its status line, with the control strip,
on-screen pad and key legend below. Successive captures show a different frame
each time — the intro cinematic playing through to "PRESS START" — so the
canvas is genuinely live and not a single decoded frame.

That the emulated rate reads 59.8 while the canvas draws 60 is the expected
beat between the DS's refresh and the display's; it is exactly the case the
sequence number in §6.3 exists to make cheap.

**One link in the chain is still unverified: the browser's `keydown` handler.**
Everything on either side of it is covered — `tests/emu_ipc.rs` proves
`emu_key` reaches the held-key state through real IPC, and
`examples/embedded_emu_proof.rs` proves a key mask reaches the game — but the
few lines of Svelte that turn a `KeyboardEvent` into that `invoke` were never
exercised, because injecting synthetic keystrokes needs macOS accessibility
permission that this environment does not have. **Press an arrow key in the
window once** and the whole path is closed. If nothing happens, check that the
window has focus and that `emu_held_keys` reports the key.

### 6.8 The original transport survey

Kept because the reasoning still applies if (a) ever needs replacing:

**(b) A custom URI protocol.** Register a protocol (e.g. `shimmer://frame`)
that serves the current frame as raw bytes or a PNG/BMP. The webview fetches
it like any resource, which keeps it off the IPC channel and lets the
browser's image pipeline do the decoding. Slightly more setup than (a),
meaningfully better behaved under load.

**(c) A localhost WebSocket.** The emulator thread pushes frames; the frontend
draws them as they arrive. Decouples frame production from the render loop and
gives natural backpressure. More moving parts, and an open port on the user's
machine.

**(d) A native surface composited behind/next to the webview.** Render the DS
screens with `wgpu`/`softbuffer` into their own window or child surface and
let the webview be a transparent overlay for the Shimmerogue UI. Best possible
latency and zero per-frame copying, and it dodges the webview entirely — but
it is the most platform-specific work, especially with Windows as a future
target.

Do not reach for (d) until there is measured evidence the webview path is the
bottleneck; the DS's native resolution is small and modern webviews push far
more pixels than this without complaint.

### 6.9 Command surface

| Command | Purpose |
| --- | --- |
| `open_emulator_window` | opens/focuses the Emulator window |
| `emu_start` / `emu_stop` / `emu_status` | lifecycle; `emu_start` falls back to `$SHIMMEROGUE_ROM` |
| `emu_default_rom_path` | prefills the window's ROM field |
| `emu_frame(sinceSeq)` | the video transport (raw binary body) |
| `emu_key(token, pressed)` / `emu_clear_keys` / `emu_held_keys` | input |
| `emu_touch(x, y)` / `emu_release_touch` | bottom screen |
| `emu_set_paused` / `emu_set_speed` / `emu_step` | run control; speed 0 = unlimited |
| `emu_tap(token, hold, release, repeat)` | scripted taps — BW2 ignores held buttons across transitions |
| `emu_probe(sampleFrames)` | DISPCNT, ext-pal bits, palette churn, sprite census |
| `emu_flood_palette` / `emu_set_palette_override` | the recolor primitives |
| `emu_read_main_ram(addr, len)` | ARM9 addresses, same as `white2_addresses` |
| `emu_flush_save` | commits pending SRAM |

`emu_start` never defaults a save path. Defaulting it would risk writing next
to the user's cartridge dump, and silently adopting an existing RetroArch
`.sav` would risk corrupting a real playthrough. Point it at a **copy**.

---

## 7. Known gaps

* **The keyboard handler in the window is unexercised.** See §6.7. Cheap to
  close: press an arrow key.
* **No savestates through the shim.** `NDS::DoSavestate` exists and is still
  not exposed. This is now the main thing standing between the project and
  the battle-time measurements below — booting to a battle by hand every run
  is the reason they are still open.
* **Not built or tested on Windows or Linux.** `build.rs` emits the right link
  libraries for both (mirroring `core`'s own `target_link_libraries`), and the
  Platform implementation is portable C++ with one Unix-flavoured absolute-path
  check in `GetLocalFilePath`, but neither has been compiled. The macOS
  deployment-target fix in §6.4 is Apple-only and does not affect them.
  Windows is a stated future target, so this should be exercised sooner rather
  than later.
* **Palette churn during battle is still unmeasured.** `emu_probe` is the
  tool and it works — but see §8.
* **Extended-palette behaviour during battle is still unverified.** Same tool,
  same blocker.
* **GPL.** melonDS is GPLv3. Anything that links `melonds-sys` inherits that.
  This is a personal, non-distributed project on the user's own legally-dumped
  cartridge, so it isn't a problem today, but it constrains any future
  distribution.

---

## 8. The two battle-time questions, and why they are still open

Both questions — how much `GPU::Palette` the game rewrites per frame during a
wild battle, and whether `DISPCNT` bit 31 (OBJ extended palettes) is set then —
are now answerable in **one call**: `emu_probe` returns both, along with a
census of the 64×64 4bpp sprites that a Pokémon battle sprite is assembled
from. The measurement tool is built and tested.

What is missing is a battle to point it at. There is no save file on this
machine — no `.sav` beside the ROM, nothing in RetroArch's `saves/` — so the
only route is to play the Aspertia City opening from a cold boot.

### 8.1 How far the automated attempt got

`examples/play_script` was written for exactly this and it works. From a cold
boot, scripted input reliably reaches **Aspertia City with the player outside
their house**, confirmed from main RAM rather than from pixels:

```
zone 427 (Aspertia City), party 0, no battle
```

The script that gets there (about 14,000 frames, ~15s of wall time at
unlimited speed):

```text
wait:400, tap:a:4:16:40, tap:start:4:16:8, tap:a:4:16:480,
hold:left:60, hold:down:180, hold:left:120, hold:down:120,
tap:a:4:16:120, hold:left:90, hold:down:360
```

Pleasantly, the name-entry screen was **not** the blocker it was expected to
be — mashing A walks straight through both the player and rival name prompts.

The blocker is navigation. After leaving the house the player can be walked
around a few screens of the city, but every route out of the reachable pocket
is closed: `hold:up` from the eastern corner (the pond) and from the western
edge (by the two-storey building) both leave the view unchanged, and the zone
id never moves off 427. A wild battle needs a Pokémon in the party, the
starter comes from Bianca at the Aspertia Outlook, and blind wall-following
did not find the way up there in roughly a dozen rounds. What is needed is
either someone who knows the route, or coordinates to steer by — the player's
X/Y are presumably near the zone fields off `MAIN_POINTER_ADDR` and finding
them would turn this from guesswork into a search.

### 8.2 Two ways to close it, in order of preference

1. **Expose `NDS::DoSavestate` through the shim** (§7). Then a savestate taken
   once in a battle makes this measurement — and every future recolor
   experiment — a one-command operation instead of a playthrough. This is the
   change that pays for itself fastest.
2. **Point `emu_start` at a copy of a real save**, open the Emulator window,
   walk into grass, and press **Probe GPU** in the window. The readout names
   OBJ ext-pal per engine, churn in bytes per frame over a 120-frame sample
   (with the peak single-frame figure, since an average hides a once-a-second
   full-palette rewrite), and the 4bpp banks in use. This is the ten-minute
   version for anyone who has a save; `SHIMMEROGUE_SAVE=…` does the same from
   `play_script`. Use a **copy** — `emu_start` never defaults a save path
   precisely so a real playthrough can't be damaged by accident.

Note that the *first rival battle*, immediately after receiving the starter,
would answer both questions nearly as well as a wild encounter: the battle
scene is rendered the same way, and it is much closer to the opening than
Route 19's grass is. If the navigation problem above gets solved, stop there
first.

What is already known, and does not change: churn is **0 bytes/frame** at both
the title screen and the main menu, measured over 120 frames each, and
`DISPCNT` bit 31 is **clear** on both engines at both. That is encouraging for
"write the recolor once per encounter" but it is not evidence about battle,
which is the case that matters. Do not design the reapply cadence on it.

Note also §6.5: whatever the churn turns out to be, an override that is
cleared must restore the bytes it overwrote, because at 0 bytes/frame the game
will not repaint over a stale recolor on its own.
