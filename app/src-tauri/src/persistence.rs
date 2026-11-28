//! Small local persistence layer that keys run-number/timer state off the
//! save file's identity (Trainer ID + Secret ID - see `white2_addresses::TRAINER_IDS`),
//! so closing/reopening Shimmerogue (or RetroArch) resumes the same run
//! instead of resetting `RunState.timerSeconds` back to zero.
//!
//! This is intentionally tiny: one JSON file in Tauri's app-data directory,
//! loaded once when `live_driver` starts and shared with run-start commands.
//! Timer records advance once per second only after a run is explicitly
//! started and a live save is connected. Not a database, no migrations.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::types::RunSetup;
use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "runs_by_save.json";

/// Per-save record. `first_seen_unix` is informational only (debugging/future
/// display) - nothing currently reads it back out besides round-tripping.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRunRecord {
    pub run_number: u32,
    pub timer_seconds: u64,
    pub first_seen_unix: u64,
    #[serde(default = "legacy_run_started")]
    pub started: bool,
    #[serde(default)]
    pub setup: RunSetup,
}

fn legacy_run_started() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SaveStore {
    /// Keyed by `save_key(trainer_id, secret_id)` - stable per save file,
    /// independent of OT name (which a player could in principle reuse).
    pub saves: HashMap<String, SaveRunRecord>,
}

#[derive(Debug, Default)]
pub struct DriverPersistence {
    pub store: SaveStore,
    pub store_path: Option<PathBuf>,
    pub current_save_key: Option<String>,
}

/// Stable identity key for a save file. TID+SID is the standard unique
/// identifier for a Gen 5 save - two different save files sharing both is
/// astronomically unlikely (1 in 2^32), same assumption PKHeX-adjacent tools
/// rely on.
pub fn save_key(trainer_id: u16, secret_id: u16) -> String {
    format!("{trainer_id}-{secret_id}")
}

pub fn load(path: &Path) -> SaveStore {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, store: &SaveStore) {
    if let Ok(json) = serde_json::to_string_pretty(store) {
        let _ = std::fs::write(path, json);
    }
}

/// Resolves (and creates, if missing) the directory the store file lives in,
/// returning the full file path. `None` if Tauri can't resolve an app-data
/// dir at all (unexpected, but shouldn't crash the driver over it).
pub fn store_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    let dir = app.path().app_data_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join(FILE_NAME))
}

/// Looks up `key`'s record in `store`, creating a fresh one (next sequential
/// run number, zero timer) if this save has never been seen before. Returns
/// a clone so callers don't have to fight the borrow checker over `store`
/// while also touching `RunState`.
pub fn resolve_record(store: &mut SaveStore, key: &str) -> SaveRunRecord {
    if let Some(existing) = store.saves.get(key) {
        return existing.clone();
    }
    let record = SaveRunRecord {
        run_number: store.saves.len() as u32 + 1,
        timer_seconds: 0,
        first_seen_unix: unix_now(),
        started: false,
        setup: RunSetup::default(),
    };
    store.saves.insert(key.to_string(), record.clone());
    record
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_key_is_stable_and_distinguishes_different_saves() {
        assert_eq!(save_key(50600, 4772), "50600-4772");
        assert_ne!(save_key(50600, 4772), save_key(4772, 50600));
    }

    #[test]
    fn round_trips_through_a_real_file() {
        let dir = std::env::temp_dir().join(format!("shimmerogue_test_{}", unix_now()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE_NAME);

        let mut store = SaveStore::default();
        store.saves.insert(
            save_key(50600, 4772),
            SaveRunRecord {
                run_number: 1,
                timer_seconds: 42,
                first_seen_unix: 1_700_000_000,
                started: true,
                setup: RunSetup::default(),
            },
        );
        save(&path, &store);

        let loaded = load(&path);
        let record = loaded
            .saves
            .get(&save_key(50600, 4772))
            .expect("record should round-trip");
        assert_eq!(record.run_number, 1);
        assert_eq!(record.timer_seconds, 42);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loading_a_missing_file_returns_an_empty_store() {
        let store = load(Path::new("/nonexistent/shimmerogue/path/runs_by_save.json"));
        assert!(store.saves.is_empty());
    }

    #[test]
    fn resolve_record_assigns_sequential_run_numbers_to_new_saves() {
        let mut store = SaveStore::default();
        let first = resolve_record(&mut store, &save_key(1, 1));
        let second = resolve_record(&mut store, &save_key(2, 2));
        assert_eq!(first.run_number, 1);
        assert_eq!(second.run_number, 2);
        assert_eq!(first.timer_seconds, 0);
        assert!(!first.started);
    }

    #[test]
    fn resolve_record_resumes_an_existing_save_instead_of_resetting_it() {
        let mut store = SaveStore::default();
        let key = save_key(50600, 4772);
        let first = resolve_record(&mut store, &key);
        store.saves.get_mut(&key).unwrap().timer_seconds = 999;

        // Simulates reconnecting (app restart) to the same save later.
        let resumed = resolve_record(&mut store, &key);
        assert_eq!(resumed.run_number, first.run_number);
        assert_eq!(
            resumed.timer_seconds, 999,
            "should resume, not reset, the timer"
        );
    }

    #[test]
    fn resolve_record_gives_a_different_save_its_own_independent_counter() {
        let mut store = SaveStore::default();
        let key_a = save_key(1, 1);
        let key_b = save_key(2, 2);
        resolve_record(&mut store, &key_a);
        store.saves.get_mut(&key_a).unwrap().timer_seconds = 500;

        let b = resolve_record(&mut store, &key_b);
        assert_eq!(
            b.timer_seconds, 0,
            "a different save must not inherit another save's timer"
        );
        assert_ne!(b.run_number, store.saves.get(&key_a).unwrap().run_number);
    }

    #[test]
    fn old_records_load_as_started_runs_with_default_setup() {
        let record: SaveRunRecord = serde_json::from_str(
            r#"{"run_number":3,"timer_seconds":420,"first_seen_unix":1700000000}"#,
        )
        .unwrap();
        assert!(record.started);
        assert_eq!(record.setup, RunSetup::default());
    }
}
