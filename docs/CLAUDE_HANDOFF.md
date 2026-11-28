# Claude Code Handoff

Updated: 2026-11-28

## Goal and Current Result

The requested direction is a single Play workspace: embedded melonDS beside the
run dashboard, with the embedded game as the preferred live data source and
RetroArch retained as a fallback.

This integration is now implemented in the current worktree:

- The main Panel has a **Play** mode that embeds `EmulatorView` beside the run
  HUD. The standalone `emu` window route remains available for development.
- The Play sidebar has Dashboard and Vault tabs; the Vault can be browsed
  without leaving the running game. The standalone Vault window remains
  available from the regular dashboard.
- In the embedded layout, the dual-screen canvas is centered and sized against
  available height; pause/speed/input/save controls occupy a side rail instead
  of leaving a wide empty strip beside a fixed 1x canvas.
- The main Tauri window defaults to 1360x900 with an 820px minimum width.
- `live_driver` polls every second. If an embedded ROM is loaded, it reads
  White 2 data through the emulator-owning thread. If no embedded ROM is
  loaded, it reads through the existing RetroArch UDP client.
- `RunState.source` is `none`, `embedded`, or `retroarch`; the HUD and setup
  screen show which source is active.
- `RunState.started` is exposed in the HUD. A connected inactive save gets a
  visible **Start run** action; starting it marks the per-save record active,
  and the live driver advances/persists its timer once per connected tick.
- Player-facing source labels use “Shimmerogue”/“Playing” rather than exposing
  the internal `embedded` source name.
- Embedded RAM reads use a bounded batch command on `EmuRunner`'s existing
  serialized command queue. Batch limits are 8 regions, 4096 bytes per region,
  and 8192 bytes total. The live snapshot reads party count/slots, trainer IDs,
  main pointer, and enemy slot together; area reads follow the pointer in a
  second batch.
- Party, area, and enemy decoding is shared with the existing RetroArch path.
  Per-save run identity, mode, run number, and timer continue through the
  existing persistence store.

## Key Files

- `app/src-tauri/src/embedded/runner.rs`: bounded RAM batch command; reads
  remain on the emulator owner thread.
- `app/src-tauri/src/embedded/commands.rs`: exposes loaded status and batched
  reads to backend Rust code, not to an additional frontend IPC endpoint.
- `app/src-tauri/src/live_driver.rs`: embedded-first source selection and
  shared White 2 decoding.
- `app/src-tauri/src/types.rs`, `app/src/lib/types.ts`,
  `app/src/lib/components/RunHeader.svelte`: live-source contract and HUD.
- `app/src/lib/components/Panel.svelte`: integrated Play workspace.
- `app/src/lib/components/emu/EmulatorView.svelte`: reusable embedded game
  pane; also supports the standalone Emulator window.
- `docs/MELONDS_EMBEDDING.md`, `docs/EVENT_CONTRACT.md`,
  `docs/PROJECT_BRIEF.MD`: updated architecture and remaining gaps.

## Validation Already Run

- `cargo test --manifest-path app/src-tauri/Cargo.toml`: 74 unit tests and 6
  IPC tests passed.
- `npm --prefix app run check`: 0 errors, 0 warnings.
- `npm --prefix app run build`: passed.
- `cargo fmt --manifest-path app/src-tauri/Cargo.toml -- --check` and
  `git diff --check`: passed on the current worktree.

Re-run the checks against the current tree before committing.

## Important Limits / Next Work

1. Do a manual run with a legally dumped White 2 ROM in the integrated Play
   workspace. Confirm source shows Embedded, party/area/enemy updates arrive,
   and Start Run starts the timer for the embedded save identity.
2. Verify save behavior only with a copy. A missing save path intentionally
   keeps SRAM in memory and avoids writing beside the ROM.
3. There is no reliable wild-versus-trainer battle discriminator yet, so the
   encounter poll can treat a single-opponent trainer battle as an encounter.
4. HP is not decoded from the current Gen 5 party structure. Do not interpret
   empty HP fields as live HP measurements.
5. Automatic battle recoloring is not connected to the encounter reveal.
   Measure palette churn and OBJ extended-palette behavior during a real
   battle, then identify the correct sprite/engine/bank before wiring a
   standing override. The current Flood/Probe controls are diagnostics only.
6. Classic/Chaos/Custom settings are persisted, but run rules are not enforced
   yet. Savestates are also not exposed through the native shim.
7. RetroArch remains a fallback source when no embedded ROM is loaded. If both
   are active, the embedded source takes priority; do not merge data from both
   sessions in one tick.

There is no exposed session-limit meter for the previous assistant, so this
handoff is written proactively. Inspect the worktree before editing: these
changes are not yet committed, and the user may have continued work in the
meantime.