//! Raw declarations for the C ABI in `cpp/shim.h`.
//!
//! Hand-written rather than bindgen-generated: the surface is small, stable,
//! and this keeps the build free of a libclang dependency.

use std::os::raw::{c_char, c_double, c_int};

/// Opaque emulator instance. Defined in `cpp/shim.cpp`.
#[repr(C)]
pub struct MdsShim {
    _private: [u8; 0],
}

pub const MDS_OK: i32 = 0;
pub const MDS_ERR_NULL: i32 = -1;
pub const MDS_ERR_BAD_ARG: i32 = -2;
pub const MDS_ERR_NO_CART: i32 = -3;
pub const MDS_ERR_ROM_PARSE: i32 = -4;
pub const MDS_ERR_RANGE: i32 = -5;
pub const MDS_ERR_IO: i32 = -6;
pub const MDS_ERR_NOT_RUNNING: i32 = -7;

pub const MDS_SCREEN_WIDTH: usize = 256;
pub const MDS_SCREEN_HEIGHT: usize = 192;
pub const MDS_PALETTE_SIZE: usize = 2048;
pub const MDS_OAM_SIZE: usize = 2048;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MdsConfig {
    pub jit: i32,
    pub threaded_3d: i32,
    pub sample_rate: c_double,
}

unsafe extern "C" {
    pub fn mds_set_log_level(level: c_int);
    pub fn mds_set_data_dir(path: *const c_char);
    pub fn mds_last_error() -> *const c_char;
    pub fn mds_core_version() -> *const c_char;

    pub fn mds_default_config(cfg: *mut MdsConfig);
    pub fn mds_create(cfg: *const MdsConfig) -> *mut MdsShim;
    pub fn mds_destroy(shim: *mut MdsShim);

    pub fn mds_load_rom(
        shim: *mut MdsShim,
        rom: *const u8,
        rom_len: usize,
        save: *const u8,
        save_len: usize,
        save_path: *const c_char,
    ) -> i32;
    pub fn mds_boot(shim: *mut MdsShim, rom_name: *const c_char) -> i32;
    pub fn mds_run_frame(shim: *mut MdsShim) -> u32;
    pub fn mds_read_audio(shim: *mut MdsShim, out: *mut i16, max_frames: u32) -> i32;
    pub fn mds_is_running(shim: *const MdsShim) -> i32;
    pub fn mds_frame_count(shim: *const MdsShim) -> u32;
    pub fn mds_stop_reason(shim: *const MdsShim) -> i32;

    pub fn mds_set_key_mask(shim: *mut MdsShim, pressed: u32) -> i32;
    pub fn mds_touch_screen(shim: *mut MdsShim, x: u16, y: u16) -> i32;
    pub fn mds_release_screen(shim: *mut MdsShim) -> i32;

    pub fn mds_read_palette(shim: *const MdsShim, offset: u32, out: *mut u8, len: u32) -> i32;
    pub fn mds_write_palette(shim: *mut MdsShim, offset: u32, data: *const u8, len: u32) -> i32;
    pub fn mds_read_oam(shim: *const MdsShim, offset: u32, out: *mut u8, len: u32) -> i32;
    pub fn mds_write_oam(shim: *mut MdsShim, offset: u32, data: *const u8, len: u32) -> i32;
    pub fn mds_read_dispcnt(shim: *const MdsShim, engine: i32, out: *mut u32) -> i32;
    pub fn mds_read_obj_vram(
        shim: *mut MdsShim,
        engine: i32,
        offset: u32,
        out: *mut u8,
        len: u32,
    ) -> i32;
    pub fn mds_read_obj_extpal(
        shim: *mut MdsShim,
        engine: i32,
        offset: u32,
        out: *mut u8,
        len: u32,
    ) -> i32;
    pub fn mds_read_main_ram(shim: *const MdsShim, addr: u32, out: *mut u8, len: u32) -> i32;
    pub fn mds_write_main_ram(shim: *mut MdsShim, addr: u32, data: *const u8, len: u32) -> i32;

    pub fn mds_framebuffer(shim: *const MdsShim, screen: i32) -> *const u32;
    pub fn mds_copy_framebuffer_rgba(
        shim: *const MdsShim,
        screen: i32,
        out: *mut u8,
        out_len: usize,
    ) -> i32;

    pub fn mds_flush_save(shim: *mut MdsShim) -> i32;
    pub fn mds_save_memory(shim: *const MdsShim, out: *mut u8, out_len: usize) -> i32;
    pub fn mds_game_code(shim: *const MdsShim, out: *mut c_char, out_len: usize) -> i32;
}
