use std::sync::Mutex;

use crate::types::*;

/// Everything the mock driver and the IPC commands read/write.
/// This stands in for the real rules-engine state that will eventually be
/// populated by the memory bridge; for now it's seeded with fake data and
/// mutated by the mock driver's timer tick + debug commands.
pub struct AppState {
    pub run: Mutex<RunState>,
    pub team: Mutex<Vec<TeamSlot>>,
    pub rules: Mutex<ActiveRules>,
    pub area: Mutex<AreaState>,
    /// Most recent first. Capped so it doesn't grow forever.
    pub log: Mutex<Vec<LogEntry>>,
    pub vault: Mutex<VaultData>,
}

pub const LOG_CAP: usize = 200;

impl Default for AppState {
    fn default() -> Self {
        AppState {
            run: Mutex::new(crate::mock::seed_run_state()),
            team: Mutex::new(crate::mock::seed_team()),
            rules: Mutex::new(crate::mock::seed_rules()),
            area: Mutex::new(crate::mock::seed_area()),
            log: Mutex::new(crate::mock::seed_log()),
            vault: Mutex::new(crate::mock::seed_vault()),
        }
    }
}
