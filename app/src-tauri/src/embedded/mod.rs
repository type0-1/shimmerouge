//! The embedded melonDS path ("Option B"), running the game inside this
//! process and feeding the same live dashboard state as the RetroArch bridge.
//!
//! # How this relates to the RetroArch path
//!
//! `live_driver` prefers this core while an embedded ROM is loaded, and falls
//! back to `retroarch_bridge` when it is idle. RAM is still read only through
//! the emulator thread's ordered command queue, so no other thread touches the
//! melonDS instance.
//!
//! The reason Option B exists at all is that the libretro core does not
//! publish VRAM, palette RAM or OAM over RetroArch's network commands, so the
//! sprite recolor the project is built around is unreachable from Option A.
//! `melonds-sys` solves that by compiling melonDS's core into this binary;
//! this module also makes it something a human can play in the main workspace.
//! See `docs/MELONDS_EMBEDDING.md`.
//!
//! # Layout
//!
//! * [`input`] -- keyboard/button token to DS key-mask translation.
//! * [`runner`] -- the dedicated emulator thread, frame pacing and the
//!   framebuffer double buffer.
//! * [`commands`] -- the `emu_*` Tauri commands and embedded Emulator view API.

mod audio;
pub mod commands;
pub mod input;
pub mod runner;

pub use commands::EmuState;
