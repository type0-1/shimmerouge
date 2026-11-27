//! Tauri commands: the `invoke` half of the contract (`get_run_state`, `get_team`,
//! `get_vault`, `pick_draft_card`, `acknowledge_warning`, `open_vault_window`), plus a
//! debug control surface used to manually fire every "big moment" for visual testing.

use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::mock;
use crate::state::AppState;
use crate::types::*;

// ---- Contract commands --------------------------------------------------

#[tauri::command]
pub fn get_run_state(state: State<AppState>) -> RunState {
    state.run.lock().unwrap().clone()
}

#[tauri::command]
pub fn get_team(state: State<AppState>) -> Vec<TeamSlot> {
    state.team.lock().unwrap().clone()
}

#[tauri::command]
pub fn get_vault(state: State<AppState>) -> VaultData {
    state.vault.lock().unwrap().clone()
}

#[tauri::command]
pub fn get_rules(state: State<AppState>) -> ActiveRules {
    state.rules.lock().unwrap().clone()
}

#[tauri::command]
pub fn get_area(state: State<AppState>) -> AreaState {
    state.area.lock().unwrap().clone()
}

#[tauri::command]
pub fn get_log(state: State<AppState>) -> Vec<LogEntry> {
    state.log.lock().unwrap().clone()
}

#[tauri::command]
pub fn pick_draft_card(
    app: AppHandle,
    state: State<AppState>,
    driver: State<mock::MockDriver>,
    card_id: String,
) -> Result<(), String> {
    let mut open = driver.open_draft.lock().unwrap();
    let choice = open.take().ok_or("No draft is currently open")?;
    let picked = choice
        .cards
        .into_iter()
        .find(|c| c.id == card_id)
        .ok_or_else(|| format!("Unknown card id: {card_id}"))?;

    let mut rules = state.rules.lock().unwrap();
    rules.drafted_cards.push(picked.clone());
    let rules_snapshot = rules.clone();
    drop(rules);
    let _ = app.emit("rules:update", rules_snapshot);
    let _ = app.emit("draft:resolved", DraftResolved { picked_card_id: picked.id.clone() });

    let mut log = state.log.lock().unwrap();
    let entry = LogEntry {
        timestamp: mock::now_iso(),
        message: format!("Drafted: {}", picked.name),
        kind: LogKind::Event,
    };
    log.insert(0, entry.clone());
    drop(log);
    let _ = app.emit("log:append", entry);

    Ok(())
}

#[tauri::command]
pub fn acknowledge_warning(app: AppHandle, driver: State<mock::MockDriver>) {
    driver.warning_active.store(false, std::sync::atomic::Ordering::SeqCst);
    let _ = app.emit("warning:cleared", serde_json::json!({}));
}

#[tauri::command]
pub fn open_vault_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("vault") {
        win.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    // Same SPA bundle as the main window; +page.svelte tells the two windows
    // apart by `getCurrentWindow().label`, so any valid app URL works here.
    WebviewWindowBuilder::new(&app, "vault", WebviewUrl::App("/".into()))
        .title("Shimmerogue - Vault")
        .inner_size(960.0, 680.0)
        .min_inner_size(720.0, 520.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---- Debug control surface ----------------------------------------------
// Mock-stage only: lets the UI (or devtools console via `invoke`) fire any big
// moment on demand so animation/visual work doesn't have to wait on the real
// memory bridge. None of this exists once the real rules engine lands.

#[tauri::command]
pub fn debug_trigger_variant_reveal(app: AppHandle, state: State<AppState>) -> VariantReveal {
    mock::trigger_variant_reveal(&app, &state)
}

#[tauri::command]
pub fn debug_trigger_draft(
    app: AppHandle,
    state: State<AppState>,
    driver: State<mock::MockDriver>,
) -> DraftChoice {
    mock::trigger_draft(&app, &state, &driver)
}

#[tauri::command]
pub fn debug_trigger_warning(
    app: AppHandle,
    state: State<AppState>,
    driver: State<mock::MockDriver>,
) -> RuleWarning {
    mock::trigger_warning(&app, &state, &driver)
}

#[tauri::command]
pub fn debug_trigger_run_over(app: AppHandle, state: State<AppState>) -> RunSummary {
    mock::trigger_run_over(&app, &state)
}

#[tauri::command]
pub fn debug_damage_random_slot(app: AppHandle, state: State<AppState>) -> Vec<TeamSlot> {
    mock::damage_random_slot(&app, &state)
}

#[tauri::command]
pub fn debug_add_log_entry(app: AppHandle, state: State<AppState>) -> LogEntry {
    mock::add_random_log_entry(&app, &state)
}

#[tauri::command]
pub fn debug_advance_area(app: AppHandle, state: State<AppState>) -> AreaState {
    mock::advance_area(&app, &state)
}

#[tauri::command]
pub fn debug_toggle_golden_run(app: AppHandle, state: State<AppState>) -> RunState {
    let mut run = state.run.lock().unwrap();
    run.is_golden_run = !run.is_golden_run;
    let snapshot = run.clone();
    drop(run);
    let _ = app.emit("run:update", snapshot.clone());
    snapshot
}
