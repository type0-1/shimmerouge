# Shimmerogue

A desktop companion for Pokémon White 2 challenge runs. The app combines a
RetroArch memory bridge, run setup and tracking, and an embedded melonDS
emulator with audio.

## Current status

- The dashboard reads party, area, and encounter data from RetroArch.
- The embedded Emulator window can boot and play a ROM, with keyboard/touch
	input, save handling, speed controls, and audio output.
- Run setup is stored per save and starting a run resets its run-scoped state.
- The RetroArch dashboard and embedded Emulator are currently separate session
	sources. Playing in the embedded Emulator does not yet update the dashboard.
- Selected Nuzlocke rules and automatic battle recoloring are not enforced or
	connected to the embedded session yet.

## Requirements

- macOS development environment with Rust and the Tauri prerequisites.
- Node.js and npm.
- Git submodules initialized, including the vendored melonDS core.
- A legally dumped White 2 ROM. The app does not distribute ROM, BIOS, or save
	files; keep personal game files out of version control.

## Run the app

```sh
git submodule update --init --recursive
cd app
npm install
npm run tauri dev
```

The dashboard's live game data currently comes from RetroArch running White 2
with the melonDS DS core and Network Commands enabled. The embedded Emulator is
opened separately from the dashboard. Set `SHIMMEROGUE_ROM` to a ROM path to
prefill its ROM field; saves are not written unless a save path is explicitly
provided.

## Checks

```sh
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

For embedded-emulator examples, diagnostics, architecture notes, and remaining
work, see [MELONDS_EMBEDDING.md](docs/MELONDS_EMBEDDING.md). Product decisions
and the feature roadmap are in [PROJECT_BRIEF.MD](docs/PROJECT_BRIEF.MD).