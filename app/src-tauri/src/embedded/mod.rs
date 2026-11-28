//! The embedded melonDS path ("Option B"), running the game inside this
//! process instead of watching RetroArch over UDP.
//!
//! # How this relates to the RetroArch path
//!
//! It doesn't, yet, and that is deliberate. `retroarch_bridge` /
//! `live_driver` remain the app's only data source; this module adds a second,
//! independent capability (an Emulator window you can actually play in) with
//! no shared state and no shared code path. The two can run at the same time.
//!
//! The reason Option B exists at all is that the libretro core does not
//! publish VRAM, palette RAM or OAM over RetroArch's network commands, so the
//! sprite recolor the project is built around is unreachable from Option A.
//! `melonds-sys` solves that by compiling melonDS's core into this binary;
//! this module is the part that makes it something a human can sit in front
//! of. See `docs/MELONDS_EMBEDDING.md`.
//!
//! # Layout
//!
//! * [`input`] -- keyboard/button token to DS key-mask translation.
//! * [`runner`] -- the dedicated emulator thread, frame pacing and the
//!   framebuffer double buffer.
//! * [`commands`] -- the `emu_*` Tauri commands and the Emulator window.

mod audio;
pub mod commands;
pub mod input;
pub mod runner;

pub use commands::EmuState;
