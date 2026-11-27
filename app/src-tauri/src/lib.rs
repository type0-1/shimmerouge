mod commands;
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
        .setup(|app| {
            live_driver::start_driver(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_run_state,
            commands::get_team,
            commands::get_vault,
            commands::get_rules,
            commands::get_area,
            commands::get_log,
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
