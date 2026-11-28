use std::sync::Mutex;

use crate::types::*;

/// Everything the IPC commands read/write. `team` is kept live by
/// `live_driver` polling the active emulator source. The rest (rules/area/log/vault) has no
/// real data source yet - no rules engine, badge/area detection, or vault
/// persistence exists - so it starts genuinely empty rather than seeded with
/// placeholder narrative. The `debug_*` commands (see `commands.rs`,
/// `mock.rs`) can still mutate any of this on demand to preview UI moments
/// the real systems don't produce yet.
pub struct AppState {
    pub persistence: Mutex<crate::persistence::DriverPersistence>,
    pub run: Mutex<RunState>,
    pub team: Mutex<Vec<TeamSlot>>,
    pub rules: Mutex<ActiveRules>,
    pub area: Mutex<AreaState>,
    /// Most recent first. Capped so it doesn't grow forever.
    pub log: Mutex<Vec<LogEntry>>,
    pub vault: Mutex<VaultData>,
}

pub const LOG_CAP: usize = 200;

fn empty_team() -> Vec<TeamSlot> {
    (0..6u8)
        .map(|slot_index| TeamSlot {
            slot_index,
            species: None,
            nickname: None,
            level: 0,
            hp_current: 0,
            hp_max: 0,
            status: SlotStatus::Empty,
            variant_tier: VariantTier::None,
        })
        .collect()
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            persistence: Mutex::new(crate::persistence::DriverPersistence::default()),
            run: Mutex::new(RunState {
                run_number: 1,
                mode: RunMode::Classic,
                source: LiveSource::None,
                started: false,
                heat_level: 1,
                timer_seconds: 0,
                currency: 0,
                is_golden_run: false,
                connected: false,
            }),
            team: Mutex::new(empty_team()),
            rules: Mutex::new(ActiveRules {
                drafted_cards: vec![],
                level_cap: 0,
                strikes: 0,
            }),
            area: Mutex::new(AreaState {
                area_name: "Unknown".into(),
                encounter_used: false,
                active_event: None,
            }),
            log: Mutex::new(vec![]),
            vault: Mutex::new(VaultData {
                variants_found: vec![],
                run_cards: vec![],
                unlocks: vec![],
                records: Records {
                    rarest_find: "—".into(),
                    luckiest_run: "—".into(),
                    longest_dry_streak: "—".into(),
                },
            }),
        }
    }
}
