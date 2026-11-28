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
pub fn start_run(
    app: AppHandle,
    state: State<AppState>,
    driver: State<mock::MockDriver>,
    setup: RunSetup,
) -> Result<RunStartResult, String> {
    let result = start_run_state(&state, &driver, setup)?;
    let _ = app.emit("run:update", result.run.clone());
    let _ = app.emit("rules:update", result.rules.clone());
    let _ = app.emit("area:update", result.area.clone());
    let _ = app.emit("log:reset", result.log.clone());
    Ok(result)
}

fn start_run_state(
    state: &AppState,
    driver: &mock::MockDriver,
    setup: RunSetup,
) -> Result<RunStartResult, String> {
    let mut persisted = state.persistence.lock().unwrap();
    let mut run = state.run.lock().unwrap();
    if !run.connected {
        return Err("Connect to a White 2 game before starting a run.".into());
    }

    let save_key = persisted
        .current_save_key
        .clone()
        .ok_or_else(|| "No live save identity is available yet.".to_string())?;
    let record = persisted
        .store
        .saves
        .get_mut(&save_key)
        .ok_or_else(|| "The connected save has no run record yet.".to_string())?;
    if record.started {
        record.run_number = record.run_number.saturating_add(1);
    }
    record.started = true;
    record.timer_seconds = 0;
    record.setup = setup.clone();
    let run_number = record.run_number;
    if let Some(path) = &persisted.store_path {
        crate::persistence::save(path, &persisted.store);
    }

    run.run_number = run_number;
    run.mode = setup.mode;
    run.started = true;
    run.timer_seconds = 0;
    run.currency = 0;
    run.is_golden_run = false;
    let run = run.clone();
    drop(persisted);

    let rules = ActiveRules {
        drafted_cards: Vec::new(),
        level_cap: 0,
        strikes: 0,
    };
    *state.rules.lock().unwrap() = rules.clone();

    let area = AreaState {
        area_name: "Unknown".into(),
        encounter_used: false,
        active_event: None,
    };
    *state.area.lock().unwrap() = area.clone();

    let log = vec![LogEntry {
        timestamp: mock::now_iso(),
        message: format!("Started run #{run_number} ({:?}).", setup.mode),
        kind: LogKind::Info,
    }];
    *state.log.lock().unwrap() = log.clone();

    *driver.open_draft.lock().unwrap() = None;
    driver
        .warning_active
        .store(false, std::sync::atomic::Ordering::SeqCst);

    Ok(RunStartResult {
        run,
        setup,
        rules,
        area,
        log,
    })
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
    let _ = app.emit(
        "draft:resolved",
        DraftResolved {
            picked_card_id: picked.id.clone(),
        },
    );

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
    driver
        .warning_active
        .store(false, std::sync::atomic::Ordering::SeqCst);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn connected_state(started: bool) -> AppState {
        let state = AppState::default();
        state.run.lock().unwrap().connected = true;
        let mut persistence = state.persistence.lock().unwrap();
        let key = "50600-4772".to_string();
        persistence.current_save_key = Some(key.clone());
        persistence.store.saves.insert(
            key,
            crate::persistence::SaveRunRecord {
                run_number: 4,
                timer_seconds: 900,
                first_seen_unix: 1,
                started,
                setup: RunSetup::default(),
            },
        );
        drop(persistence);
        state
    }

    #[test]
    fn starting_run_persists_setup_and_resets_run_scoped_state() {
        let state = connected_state(false);
        let driver = mock::MockDriver::default();
        state.run.lock().unwrap().currency = 120;
        state.run.lock().unwrap().is_golden_run = true;
        state.rules.lock().unwrap().strikes = 2;
        state.area.lock().unwrap().area_name = "Route 19".into();
        state.log.lock().unwrap().push(LogEntry {
            timestamp: "old".into(),
            message: "old run entry".into(),
            kind: LogKind::Info,
        });

        let setup = RunSetup {
            mode: RunMode::Custom,
            custom_rules: CustomRunRules {
                one_encounter_per_area: false,
                permadeath: true,
                level_cap: false,
            },
        };
        let result = start_run_state(&state, &driver, setup.clone()).unwrap();

        assert_eq!(result.run.run_number, 4);
        assert_eq!(result.run.mode, RunMode::Custom);
        assert!(result.run.started);
        assert_eq!(result.run.timer_seconds, 0);
        assert_eq!(result.run.currency, 0);
        assert!(!result.run.is_golden_run);
        assert_eq!(result.setup, setup);
        assert_eq!(result.rules.strikes, 0);
        assert_eq!(result.area.area_name, "Unknown");
        assert_eq!(result.log.len(), 1);

        let persistence = state.persistence.lock().unwrap();
        let record = persistence.store.saves.values().next().unwrap();
        assert!(record.started);
        assert_eq!(record.timer_seconds, 0);
        assert_eq!(record.setup, setup);
    }

    #[test]
    fn starting_another_run_increments_this_save_only() {
        let state = connected_state(true);
        let driver = mock::MockDriver::default();

        let result = start_run_state(&state, &driver, RunSetup::default()).unwrap();

        assert_eq!(result.run.run_number, 5);
        assert_eq!(
            state
                .persistence
                .lock()
                .unwrap()
                .store
                .saves
                .values()
                .next()
                .unwrap()
                .run_number,
            5
        );
    }

    #[test]
    fn starting_run_requires_a_connected_save() {
        let state = AppState::default();
        let driver = mock::MockDriver::default();

        let error = start_run_state(&state, &driver, RunSetup::default()).unwrap_err();

        assert!(error.contains("Connect to a White 2 game"));
    }
}
