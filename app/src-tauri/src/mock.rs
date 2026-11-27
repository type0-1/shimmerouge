//! The mock-data driver. Stands in for the real game adapter + rules engine while
//! the memory bridge is built separately. Seeds plausible starting state, ticks
//! `run:update` once a second, and exposes debug commands the frontend (or devtools
//! console) can call to fire every "big moment" on demand for visual testing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rand::seq::IndexedRandom;
use rand::Rng;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{AppState, LOG_CAP};
use crate::types::*;

const SPECIES_POOL: &[&str] = &[
    "Tepig", "Oshawott", "Snivy", "Pidove", "Lillipup", "Patrat", "Purrloin", "Sandile",
    "Darumaka", "Scraggy", "Zorua", "Vanillite", "Deerling", "Audino", "Timburr", "Tympole",
    "Venipede", "Foongus", "Solosis", "Gothita", "Ducklett", "Minccino", "Cubchoo", "Golett",
];

const AREAS: &[&str] = &[
    "Route 4", "Virbank Complex", "Castelia Sewers", "Pinwheel Forest", "Route 6",
    "Chargestone Cave", "Mistralton Cave", "Celestial Tower", "Route 9", "Relic Castle",
    "Undella Bay", "Giant Chasm", "Route 23", "Victory Road",
];

const ROUTE_EVENTS: &[(&str, &str)] = &[
    ("Wandering merchant", "Rare items for sale with banked currency"),
    ("Cursed shrine", "Sacrifice a teammate to upgrade another's variant tier"),
    ("Fog of war", "Encounter hidden until caught, can't run"),
    ("Bounty", "Catch something here within 3 minutes for a reward card"),
    ("Double encounter", "A second catch here, randomly blessed or cursed"),
    ("Haunted grass", "Variant odds x3, wild Pokemon are +5 levels"),
    ("Gift egg", "A random egg that hatches after N steps"),
    ("Variant storm", "Every encounter on this route rolls twice"),
];

const LOG_FLAVOR: &[(LogKind, &str)] = &[
    (LogKind::Info, "Entered tall grass. Stay sharp."),
    (LogKind::Event, "A strange shimmer passes over the route."),
    (LogKind::Info, "Bag reorganized: 3 Pokeballs, 2 Potions."),
    (LogKind::Event, "The referee is watching this encounter closely."),
    (LogKind::Info, "Saved the game near the Pokemon Center."),
];

const BLESSINGS: &[(&str, &str)] = &[
    ("Re-roll", "Re-roll your next encounter"),
    ("Second Wind", "One free revive this split"),
    ("Lucky Route", "Boosted variant odds on the next route"),
];
const CURSES: &[(&str, &str)] = &[
    ("No Rest", "No Pokemon Centers until the next badge"),
    ("Locked In", "Your lead can't switch out"),
    ("Overgrown", "Wild Pokemon are +3 levels"),
];
const GAMBLES: &[(&str, &str)] = &[
    ("Flawless Gym", "Beat the next gym with zero faints for triple loot"),
    ("High Roller", "Fail the next gym and lose a random team member"),
    ("Double or Nothing", "Next wild catch rolls twice, keep the better tier"),
];

pub fn now_iso() -> String {
    // Lightweight ISO 8601 stamp without pulling in a datetime crate; good enough
    // for a mock log feed where only relative recency/display matters.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs();
    let millis = now.subsec_millis();
    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Not calendar-accurate; purely a monotonic-looking timestamp for mock data.
    format!("1970-01-{:02}T{:02}:{:02}:{:02}.{:03}Z", 1 + days.min(27), h, m, s, millis)
}

pub fn seed_run_state() -> RunState {
    RunState {
        run_number: 42,
        mode: RunMode::Classic,
        heat_level: 1,
        timer_seconds: 0,
        currency: 230,
        is_golden_run: false,
    }
}

pub fn seed_team() -> Vec<TeamSlot> {
    vec![
        TeamSlot {
            slot_index: 0,
            species: Some("Oshawott".into()),
            nickname: Some("Finn".into()),
            level: 17,
            hp_current: 48,
            hp_max: 52,
            status: SlotStatus::Alive,
            variant_tier: VariantTier::None,
        },
        TeamSlot {
            slot_index: 1,
            species: Some("Pidove".into()),
            nickname: None,
            level: 15,
            hp_current: 30,
            hp_max: 38,
            status: SlotStatus::Alive,
            variant_tier: VariantTier::Dewkissed,
        },
        TeamSlot {
            slot_index: 2,
            species: Some("Sandile".into()),
            nickname: Some("Crunch".into()),
            level: 16,
            hp_current: 0,
            hp_max: 40,
            status: SlotStatus::Dead,
            variant_tier: VariantTier::None,
        },
        TeamSlot {
            slot_index: 3,
            species: Some("Timburr".into()),
            nickname: None,
            level: 14,
            hp_current: 36,
            hp_max: 44,
            status: SlotStatus::Alive,
            variant_tier: VariantTier::Stormborn,
        },
        TeamSlot {
            slot_index: 4,
            species: Some("Zorua".into()),
            nickname: Some("Whisper".into()),
            level: 13,
            hp_current: 29,
            hp_max: 34,
            status: SlotStatus::Alive,
            variant_tier: VariantTier::Eclipsed,
        },
        TeamSlot {
            slot_index: 5,
            species: None,
            nickname: None,
            level: 0,
            hp_current: 0,
            hp_max: 0,
            status: SlotStatus::Empty,
            variant_tier: VariantTier::None,
        },
    ]
}

pub fn seed_rules() -> ActiveRules {
    ActiveRules {
        drafted_cards: vec![
            Card {
                id: "re-roll".into(),
                name: "Re-roll".into(),
                description: "Re-roll your next encounter".into(),
                rarity: CardRarity::Common,
                kind: CardKind::Blessing,
            },
            Card {
                id: "overgrown".into(),
                name: "Overgrown".into(),
                description: "Wild Pokemon are +3 levels".into(),
                rarity: CardRarity::Rare,
                kind: CardKind::Curse,
            },
        ],
        level_cap: 22,
        strikes: 1,
    }
}

pub fn seed_area() -> AreaState {
    AreaState {
        area_name: "Pinwheel Forest".into(),
        encounter_used: false,
        active_event: Some(RouteEvent {
            name: "Haunted grass".into(),
            description: "Variant odds x3, wild Pokemon are +5 levels".into(),
        }),
    }
}

pub fn seed_log() -> Vec<LogEntry> {
    vec![
        LogEntry {
            timestamp: now_iso(),
            message: "Entered Pinwheel Forest.".into(),
            kind: LogKind::Info,
        },
        LogEntry {
            timestamp: now_iso(),
            message: "Sandile fainted against a wild Scraggy.".into(),
            kind: LogKind::Death,
        },
        LogEntry {
            timestamp: now_iso(),
            message: "Caught a Dewkissed Pidove!".into(),
            kind: LogKind::Catch,
        },
        LogEntry {
            timestamp: now_iso(),
            message: "Defeated Burgh. Badge #3 earned.".into(),
            kind: LogKind::Badge,
        },
    ]
}

pub fn seed_vault() -> VaultData {
    VaultData {
        variants_found: vec![
            VariantFound {
                tier: VariantTier::Dewkissed,
                species: "Pidove".into(),
                found_at: now_iso(),
            },
            VariantFound {
                tier: VariantTier::Stormborn,
                species: "Timburr".into(),
                found_at: now_iso(),
            },
            VariantFound {
                tier: VariantTier::Eclipsed,
                species: "Zorua".into(),
                found_at: now_iso(),
            },
        ],
        run_cards: vec![
            VaultCard { run_number: 40, bordered: VaultCardBorder::Normal },
            VaultCard { run_number: 41, bordered: VaultCardBorder::Cracked },
        ],
        unlocks: vec![
            Unlock { id: "revive-token".into(), name: "Revive Token".into(), cost: 100, unlocked: true },
            Unlock { id: "starter-reroll".into(), name: "Starter Re-roll".into(), cost: 150, unlocked: true },
            Unlock { id: "route-peek".into(), name: "Route Peek".into(), cost: 250, unlocked: false },
            Unlock { id: "golden-ticket".into(), name: "Golden Ticket".into(), cost: 500, unlocked: false },
            Unlock { id: "void-ward".into(), name: "Void Ward".into(), cost: 1000, unlocked: false },
        ],
        records: Records {
            rarest_find: "Eclipsed Zorua (1 in 5,000)".into(),
            luckiest_run: "Run #37 - 2 variants before the first badge".into(),
            longest_dry_streak: "58 encounters without a variant (Run #39)".into(),
        },
    }
}

/// Shared mutable bits the debug commands need beyond `AppState`'s snapshot data:
/// the draft offer currently on the table (so `pick_draft_card` can validate its
/// pick), and whether a golden run is in effect (drives the 4-card golden draft).
pub struct MockDriver {
    pub open_draft: std::sync::Mutex<Option<DraftChoice>>,
    pub warning_active: AtomicBool,
}

impl Default for MockDriver {
    fn default() -> Self {
        MockDriver {
            open_draft: std::sync::Mutex::new(None),
            warning_active: AtomicBool::new(false),
        }
    }
}

fn push_log(app: &AppHandle, state: &AppState, entry: LogEntry) {
    let mut log = state.log.lock().unwrap();
    log.insert(0, entry.clone());
    if log.len() > LOG_CAP {
        log.truncate(LOG_CAP);
    }
    drop(log);
    let _ = app.emit("log:append", entry);
}

/// Starts the once-per-second `run:update` ticker. Called once from `setup`.
pub fn start_driver(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let state = app.state::<AppState>();
        let mut run = state.run.lock().unwrap();
        run.timer_seconds += 1;
        // Trickle a little currency in, like passive run progress.
        if run.timer_seconds % 7 == 0 {
            let mut rng = rand::rng();
            run.currency += rng.random_range(1..=5);
        }
        let snapshot = run.clone();
        drop(run);
        let _ = app.emit("run:update", snapshot);
    });
}

fn weighted_tier(rng: &mut impl Rng) -> VariantTier {
    // Rough inverse-odds weighting so rarer tiers are rarer in the mock too,
    // while still being easy to trigger on demand for visual testing.
    let roll: f64 = rng.random();
    if roll < 0.40 {
        VariantTier::Dewkissed
    } else if roll < 0.65 {
        VariantTier::Stormborn
    } else if roll < 0.82 {
        VariantTier::Eclipsed
    } else if roll < 0.93 {
        VariantTier::Prismatic
    } else if roll < 0.98 {
        VariantTier::FossilTouched
    } else {
        VariantTier::Void
    }
}

pub fn trigger_variant_reveal(app: &AppHandle, state: &AppState) -> VariantReveal {
    let mut rng = rand::rng();
    let tier = weighted_tier(&mut rng);
    let species = SPECIES_POOL.choose(&mut rng).unwrap().to_string();

    // Aim the reveal at a currently-alive slot so the team panel can reflect
    // the catch, same as a real wild encounter resolving into the party.
    let mut team = state.team.lock().unwrap();
    let alive_idx = team
        .iter()
        .position(|s| matches!(s.status, SlotStatus::Alive))
        .unwrap_or(0);
    let slot_index = team[alive_idx].slot_index;
    team[alive_idx].variant_tier = tier;
    team[alive_idx].species = Some(species.clone());
    let team_snapshot = team.clone();
    drop(team);
    let _ = app.emit("team:update", team_snapshot);

    let reveal = VariantReveal {
        tier,
        odds: tier.odds_label().to_string(),
        species: species.clone(),
        slot_index,
    };
    let _ = app.emit("variant:reveal", reveal.clone());
    push_log(
        app,
        state,
        LogEntry {
            timestamp: now_iso(),
            message: format!("A {} {} appeared!", tier.display_name(), species),
            kind: LogKind::Catch,
        },
    );
    reveal
}

fn draft_pool() -> Vec<Card> {
    let mut rng = rand::rng();
    let mut cards = Vec::new();
    let (name, desc) = BLESSINGS.choose(&mut rng).unwrap();
    cards.push(Card {
        id: slug(name),
        name: name.to_string(),
        description: desc.to_string(),
        rarity: CardRarity::Common,
        kind: CardKind::Blessing,
    });
    let (name, desc) = CURSES.choose(&mut rng).unwrap();
    cards.push(Card {
        id: slug(name),
        name: name.to_string(),
        description: desc.to_string(),
        rarity: CardRarity::Rare,
        kind: CardKind::Curse,
    });
    let (name, desc) = GAMBLES.choose(&mut rng).unwrap();
    cards.push(Card {
        id: slug(name),
        name: name.to_string(),
        description: desc.to_string(),
        rarity: CardRarity::Legendary,
        kind: CardKind::Gamble,
    });
    cards
}

fn slug(s: &str) -> String {
    s.to_lowercase().replace(' ', "-")
}

pub fn trigger_draft(app: &AppHandle, state: &AppState, driver: &MockDriver) -> DraftChoice {
    let is_golden = state.run.lock().unwrap().is_golden_run;
    let mut cards = draft_pool();
    if is_golden {
        cards.push(Card {
            id: "golden-card".into(),
            name: "Golden Opportunity".into(),
            description: "Every encounter this split rolls twice for variants".into(),
            rarity: CardRarity::Golden,
            kind: CardKind::Blessing,
        });
    }
    let choice = DraftChoice { cards };
    *driver.open_draft.lock().unwrap() = Some(choice.clone());
    let _ = app.emit("draft:open", choice.clone());
    push_log(
        app,
        state,
        LogEntry {
            timestamp: now_iso(),
            message: "Badge earned! Draft open.".into(),
            kind: LogKind::Badge,
        },
    );
    choice
}

pub fn trigger_warning(app: &AppHandle, state: &AppState, driver: &MockDriver) -> RuleWarning {
    let mut rng = rand::rng();
    let messages: &[(&str, WarningSeverity)] = &[
        ("Second encounter attempted on this route. That breaks the one-encounter rule.", WarningSeverity::Freeze),
        ("Approaching the level cap for the next gym leader's ace.", WarningSeverity::Notice),
        ("A dead team member can't be sent out. Pick again.", WarningSeverity::Freeze),
    ];
    let (message, severity) = messages.choose(&mut rng).unwrap().clone();
    let warning = RuleWarning { message: message.to_string(), severity };
    driver.warning_active.store(true, Ordering::SeqCst);
    let _ = app.emit("warning:show", warning.clone());
    push_log(
        app,
        state,
        LogEntry {
            timestamp: now_iso(),
            message: format!("Referee warning: {}", message),
            kind: LogKind::Event,
        },
    );
    warning
}

pub fn trigger_run_over(app: &AppHandle, state: &AppState) -> RunSummary {
    let team = state.team.lock().unwrap().clone();
    let log = state.log.lock().unwrap();
    let highlights: Vec<LogEntry> = log
        .iter()
        .filter(|e| matches!(e.kind, LogKind::Catch | LogKind::Badge | LogKind::Death))
        .take(5)
        .cloned()
        .collect();
    drop(log);
    let run = state.run.lock().unwrap();
    let currency_earned = 50 + run.heat_level as u64 * 25;
    let bordered = if run.is_golden_run {
        VaultCardBorder::Gold
    } else if team.iter().all(|s| !matches!(s.status, SlotStatus::Alive)) {
        VaultCardBorder::Cracked
    } else {
        VaultCardBorder::Normal
    };
    let summary = RunSummary {
        final_team: team,
        highlights,
        currency_earned,
        vault_card: VaultCard { run_number: run.run_number, bordered },
    };
    drop(run);
    let _ = app.emit("run:over", summary.clone());
    push_log(
        app,
        state,
        LogEntry {
            timestamp: now_iso(),
            message: "The run has ended.".into(),
            kind: LogKind::Info,
        },
    );
    summary
}

pub fn damage_random_slot(app: &AppHandle, state: &AppState) -> Vec<TeamSlot> {
    let mut rng = rand::rng();
    let mut team = state.team.lock().unwrap();
    let alive_indices: Vec<usize> = team
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.status, SlotStatus::Alive))
        .map(|(i, _)| i)
        .collect();
    if let Some(&idx) = alive_indices.choose(&mut rng) {
        let dmg = rng.random_range(5..=18);
        let slot = &mut team[idx];
        slot.hp_current = (slot.hp_current - dmg).max(0);
        let died = slot.hp_current == 0;
        if died {
            slot.status = SlotStatus::Dead;
        }
        let species = slot.species.clone().unwrap_or_default();
        let snapshot = team.clone();
        drop(team);
        let _ = app.emit("team:update", snapshot.clone());
        if died {
            push_log(
                app,
                state,
                LogEntry {
                    timestamp: now_iso(),
                    message: format!("{} fainted!", species),
                    kind: LogKind::Death,
                },
            );
            let mut rules = state.rules.lock().unwrap();
            rules.strikes += 1;
            let rules_snapshot = rules.clone();
            drop(rules);
            let _ = app.emit("rules:update", rules_snapshot);
        }
        snapshot
    } else {
        team.clone()
    }
}

pub fn add_random_log_entry(app: &AppHandle, state: &AppState) -> LogEntry {
    let mut rng = rand::rng();
    let (kind, message) = LOG_FLAVOR.choose(&mut rng).unwrap().clone();
    let entry = LogEntry {
        timestamp: now_iso(),
        message: message.to_string(),
        kind,
    };
    push_log(app, state, entry.clone());
    entry
}

pub fn advance_area(app: &AppHandle, state: &AppState) -> AreaState {
    let mut rng = rand::rng();
    let area_name = AREAS.choose(&mut rng).unwrap().to_string();
    let active_event = if rng.random_bool(0.4) {
        let (name, description) = ROUTE_EVENTS.choose(&mut rng).unwrap();
        Some(RouteEvent { name: name.to_string(), description: description.to_string() })
    } else {
        None
    };
    let area = AreaState {
        area_name: area_name.clone(),
        encounter_used: false,
        active_event: active_event.clone(),
    };
    *state.area.lock().unwrap() = area.clone();
    let _ = app.emit("area:update", area.clone());
    let message = match &active_event {
        Some(ev) => format!("Entered {} - {}", area_name, ev.name),
        None => format!("Entered {}.", area_name),
    };
    push_log(
        app,
        state,
        LogEntry { timestamp: now_iso(), message, kind: LogKind::Info },
    );
    area
}
