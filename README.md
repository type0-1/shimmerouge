# Shimmerogue

A desktop companion for Pokémon White 2 challenge runs. Its main Play workspace
combines an embedded melonDS emulator, run setup, and a live dashboard.

## Current status

- The main Play workspace embeds melonDS beside the run dashboard.
- The Play sidebar can switch between the live dashboard and the Vault without
  leaving the game.
- The dashboard reads party, area, and encounter data from the embedded core
  while a ROM is loaded, and falls back to RetroArch when it is idle.
- The embedded player supports keyboard/touch input, save handling, speed
  controls, and audio output.
- Run setup is stored per save and starting a run resets its run-scoped state.
- When a game is connected but no run is active, use **Start run** in the HUD;
  the timer advances while that run remains connected.
- Selected Nuzlocke rules are not enforced yet, and automatic battle
	recoloring is not wired to the embedded session.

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

Choose **Play** in the main window to boot a ROM in the embedded workspace.
Set `SHIMMEROGUE_ROM` to prefill the ROM field. Saves are not written unless a
save path is explicitly provided. When no embedded ROM is loaded, the dashboard
can read from RetroArch running White 2 with the melonDS DS core and Network
Commands enabled.

## Checks

```sh
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

For embedded-emulator examples, diagnostics, architecture notes, and remaining
work, see [MELONDS_EMBEDDING.md](docs/MELONDS_EMBEDDING.md). Product decisions
and the feature roadmap are in [PROJECT_BRIEF.MD](docs/PROJECT_BRIEF.MD).