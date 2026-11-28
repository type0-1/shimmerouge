mod commands;
pub mod embedded;
pub mod gen5_party;
mod live_driver;
mod mock;
mod persistence;
pub mod retroarch_bridge;
pub mod rules_engine;
mod state;
mod types;
pub mod white2_addresses;
pub mod white2_zones;

use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .manage(mock::MockDriver::default())
        // The embedded melonDS core. Managed state only -- no thread is
        // spawned until `emu_start`, so this costs nothing in sessions that
        // never open the Emulator window.
        .manage(embedded::EmuState::default())
        .setup(|app| {
            live_driver::start_driver(app.handle().clone());
            // No-op unless $SHIMMEROGUE_AUTOSTART_EMU is set; see
            // `embedded::commands::autostart_from_env`.
            embedded::commands::autostart_from_env(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_run_state,
            commands::get_team,
            commands::get_vault,
            commands::get_rules,
            commands::get_area,
            commands::get_log,
            commands::start_run,
            commands::pick_draft_card,
            commands::acknowledge_warning,
            commands::open_vault_window,
            commands::debug_trigger_variant_reveal,
            commands::debug_trigger_draft,
            commands::debug_trigger_warning,
            commands::debug_trigger_run_over,
            commands::debug_damage_random_slot,
            commands::debug_add_log_entry,
            commands::debug_advance_area,
            commands::debug_toggle_golden_run,
            // --- embedded melonDS ("Option B"), additive to the above ---
            embedded::commands::open_emulator_window,
            embedded::commands::emu_start,
            embedded::commands::emu_stop,
            embedded::commands::emu_status,
            embedded::commands::emu_default_rom_path,
            embedded::commands::emu_frame,
            embedded::commands::emu_key,
            embedded::commands::emu_clear_keys,
            embedded::commands::emu_held_keys,
            embedded::commands::emu_touch,
            embedded::commands::emu_release_touch,
            embedded::commands::emu_set_paused,
            embedded::commands::emu_set_speed,
            embedded::commands::emu_step,
            embedded::commands::emu_tap,
            embedded::commands::emu_flush_save,
            embedded::commands::emu_probe,
            embedded::commands::emu_flood_palette,
            embedded::commands::emu_set_palette_override,
            embedded::commands::emu_read_main_ram,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
