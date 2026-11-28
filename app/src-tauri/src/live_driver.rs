//! Replaces the mock ticker with real reads from a running RetroArch +
//! melonDS session. Ticks once a second and attempts a live party read via
//! `retroarch_bridge` + `white2_addresses` + `gen5_party`, plus a wild-battle
//! check that rolls a real variant (`rules_engine`) the moment a new wild
//! encounter's enemy Pokemon shows up.
//!
//! The run timer advances only after a run is started and a live read
//! succeeds. `RunState.connected` is emitted every tick regardless, letting
//! the UI show "waiting for game" before a run or during a connection loss.
//!
//! If RetroArch isn't running or isn't reachable, the read simply fails for
//! that tick and the previous team state is left alone - no flicker to an
//! all-empty team just because of a transient hiccup. There is no retained
//! connection: each tick opens a fresh UDP "connection" (cheap - UDP has no
//! handshake), which sidesteps having to detect/recover a stale socket. The
//! party read, area read, and wild-battle check all share that one
//! connection per tick rather than each opening their own.
//!
//! The run number/timer are also tied to *which save file* is loaded (by
//! Trainer ID + Secret ID, see `white2_addresses::TRAINER_IDS`) via
//! `persistence` - so reopening the app (or RetroArch) against the same
//! save resumes the same run instead of resetting the clock to zero. See
//! `persistence.rs` for the on-disk format.

use tauri::{AppHandle, Emitter, Manager};

use crate::gen5_party::{PARTY_SLOT_STRIDE, PartyPokemon, decrypt_party_pokemon};
use crate::mock;
use crate::persistence;
use crate::retroarch_bridge::RetroArchClient;
use crate::rules_engine::{self, OddsTable};
use crate::state::{AppState, LOG_CAP};
use crate::types::{
    AreaState, LogEntry, LogKind, SlotStatus, TeamSlot, VariantReveal, VariantTier,
};
use crate::white2_addresses::{
    CURRENT_ZONE_OFFSET, ENEMY_BASE, MAIN_POINTER_ADDR, PARENT_ZONE_OFFSET, PARTY_BASE,
    PARTY_COUNT, TRAINER_IDS,
};
use crate::white2_zones::area_name;

const RETROARCH_ADDR: &str = "127.0.0.1:55355";
const PARTY_SIZE: usize = 6;

pub fn start_driver(app: AppHandle) {
    let store_path = persistence::store_path(&app);
    let store = store_path
        .as_deref()
        .map(persistence::load)
        .unwrap_or_default();
    {
        let state = app.state::<AppState>();
        let mut persisted = state.persistence.lock().unwrap();
        persisted.store = store;
        persisted.store_path = store_path;
    }

    std::thread::spawn(move || {
        // PID of the enemy Pokemon last seen at `ENEMY_BASE`, so a wild
        // encounter rolls exactly once (on the tick it first appears)
        // instead of every tick for as long as the battle lasts. Reset to 0
        // whenever the slot reads empty (no battle, or RetroArch
        // unreachable), which re-arms detection for the next encounter.
        let mut last_enemy_pid: u32 = 0;

        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));

            let state = app.state::<AppState>();
            let client = RetroArchClient::connect(RETROARCH_ADDR).ok();
            let read = client.as_ref().and_then(read_live_team);
            let connected = read.is_some();

            let mut persisted = state.persistence.lock().unwrap();
            let mut run = state.run.lock().unwrap();
            run.connected = connected;

            if let Some((team, (trainer_id, secret_id))) = read {
                let key = persistence::save_key(trainer_id, secret_id);
                if persisted.current_save_key.as_deref() != Some(key.as_str()) {
                    // First tick ever, or the loaded save changed underneath
                    // us (RetroArch loaded a different save file) - (re)seed
                    // run_number/timer_seconds from whatever's on disk for
                    // this save's identity, creating a fresh record if new.
                    let record = persistence::resolve_record(&mut persisted.store, &key);
                    run.run_number = record.run_number;
                    run.timer_seconds = record.timer_seconds;
                    run.mode = record.setup.mode;
                    persisted.current_save_key = Some(key.clone());
                }

                if let Some(record) = persisted.store.saves.get_mut(&key) {
                    if record.started {
                        run.timer_seconds += 1;
                        record.timer_seconds = run.timer_seconds;
                    }
                }
                if let Some(path) = &persisted.store_path {
                    persistence::save(path, &persisted.store);
                }

                *state.team.lock().unwrap() = team.clone();
                let run_snapshot = run.clone();
                drop(run);
                drop(persisted);
                let _ = app.emit("run:update", run_snapshot);
                let _ = app.emit("team:update", team);
            } else {
                let run_snapshot = run.clone();
                drop(run);
                drop(persisted);
                let _ = app.emit("run:update", run_snapshot);
            }

            match &client {
                Some(client) => {
                    if let Some(area) = read_live_area(client) {
                        *state.area.lock().unwrap() = area.clone();
                        let _ = app.emit("area:update", area);
                    }
                    check_wild_encounter(&app, &state, client, &mut last_enemy_pid);
                }
                None => last_enemy_pid = 0,
            }
        }
    });
}

/// Reads the live team and the current save's Trainer ID/Secret ID using an
/// already-open connection. Both have to succeed for this to count as a
/// usable live read.
fn read_live_team(client: &RetroArchClient) -> Option<(Vec<TeamSlot>, (u16, u16))> {
    let count = client.read_core_memory(PARTY_COUNT, 1).ok()?[0] as usize;

    let mut team = Vec::with_capacity(PARTY_SIZE);
    for slot in 0..PARTY_SIZE {
        let in_party = slot < count;
        let decoded = if in_party {
            let addr = PARTY_BASE + (slot * PARTY_SLOT_STRIDE) as u32;
            client
                .read_core_memory(addr, PARTY_SLOT_STRIDE)
                .ok()
                .and_then(|raw| decrypt_party_pokemon(&raw))
        } else {
            None
        };

        team.push(match decoded {
            Some(mon) => {
                let (hp_current, hp_max) = mon.hp.unwrap_or((0, 0));
                // Once HP is real, a Pokemon with 0 current HP is fainted;
                // until then (hp is None), fall back to "we know it exists
                // and has a level, so call it Alive" rather than guessing.
                let status = match mon.hp {
                    Some((current, _)) if current == 0 => SlotStatus::Dead,
                    _ => SlotStatus::Alive,
                };
                TeamSlot {
                    slot_index: slot as u8,
                    species: Some(mon.species.to_string()),
                    nickname: None, // Gen 5's custom text encoding isn't decoded yet.
                    level: mon.level as u32,
                    hp_current: hp_current as i32,
                    hp_max: hp_max as i32,
                    status,
                    // Party mons aren't variant-rolled (that only happens on
                    // the wild encounter that caught them, not re-derived
                    // from party reads).
                    variant_tier: VariantTier::None,
                }
            }
            None => TeamSlot {
                slot_index: slot as u8,
                species: None,
                nickname: None,
                level: 0,
                hp_current: 0,
                hp_max: 0,
                status: SlotStatus::Empty,
                variant_tier: VariantTier::None,
            },
        });
    }

    let ids_raw = client.read_core_memory(TRAINER_IDS, 4).ok()?;
    let trainer_id = u16::from_le_bytes([ids_raw[0], ids_raw[1]]);
    let secret_id = u16::from_le_bytes([ids_raw[2], ids_raw[3]]);

    Some((team, (trainer_id, secret_id)))
}

/// Reads the current (and parent) zone id behind the live main-pointer and
/// resolves it to a name via `white2_zones::area_name`. `encounter_used` and
/// `active_event` have no real data source yet (no Nuzlocke-rules/route-event
/// system exists) - they're left at their honest defaults rather than
/// fabricated, same as the rest of `AreaState` before this.
fn read_live_area(client: &RetroArchClient) -> Option<AreaState> {
    let ptr_bytes = client.read_core_memory(MAIN_POINTER_ADDR, 4).ok()?;
    let main_ptr = u32::from_le_bytes(ptr_bytes.try_into().ok()?);
    let base = 0x0200_0000u32.wrapping_add(main_ptr & 0x00FF_FFFF);

    let current_bytes = client
        .read_core_memory(base.wrapping_add(CURRENT_ZONE_OFFSET), 2)
        .ok()?;
    let parent_bytes = client
        .read_core_memory(base.wrapping_add(PARENT_ZONE_OFFSET), 2)
        .ok()?;
    let current_zone = u16::from_le_bytes(current_bytes.try_into().ok()?);
    let parent_zone = u16::from_le_bytes(parent_bytes.try_into().ok()?);

    // A stray read during research landed on an implausible, clearly-garbage
    // value (not a real zone id - see white2_addresses.rs) right after
    // connecting, most likely mid-menu/mid-transition. Discard anything far
    // outside any zone id this game is known to have, rather than show it.
    const MAX_PLAUSIBLE_ZONE_ID: u16 = 2000;
    if current_zone > MAX_PLAUSIBLE_ZONE_ID || parent_zone > MAX_PLAUSIBLE_ZONE_ID {
        return None;
    }

    Some(AreaState {
        area_name: area_name(current_zone, parent_zone),
        encounter_used: false,
        active_event: None,
    })
}

/// Reads the enemy/opponent Pokemon at `ENEMY_BASE` (battle slot 0). Returns
/// the raw PID alongside the decoded struct - the PID is used by the caller
/// purely as a cheap "is this the same encounter as last tick" identity
/// check, not as game data.
///
/// An earlier version of this also read slot 1 (`ENEMY_BASE + STRIDE`) as a
/// "does the opponent have a second Pokemon" heuristic for excluding trainer
/// battles. Live testing on 2026-11-27 across three real wild encounters
/// disproved that: slot 1 consistently held the *same* stale, non-empty
/// bytes regardless of what was actually happening in slot 0 (including
/// byte-for-byte identical content to slot 0 in one capture) - it isn't a
/// real second-opponent slot that's reliably empty for wild battles, it's
/// unrelated/uninitialized memory this project doesn't understand yet. A
/// heuristic built on it would misfire unpredictably, which is worse than
/// having no wild/trainer distinction at all, so it was removed. See
/// `check_wild_encounter`'s doc comment for the resulting limitation.
fn read_enemy_slot_0(client: &RetroArchClient) -> Option<(u32, PartyPokemon)> {
    let raw = client
        .read_core_memory(ENEMY_BASE, PARTY_SLOT_STRIDE)
        .ok()?;
    if raw.len() != PARTY_SLOT_STRIDE {
        return None;
    }
    let pid = u32::from_le_bytes(raw[0..4].try_into().ok()?);
    let mon = decrypt_party_pokemon(&raw)?;
    Some((pid, mon))
}

/// Edge-triggers a real variant roll the moment a new wild encounter's enemy
/// Pokemon appears at `ENEMY_BASE`. Fires `variant:reveal` (the same event
/// the frontend already handles via the debug-trigger button, now driven by
/// a real encounter instead) whenever the roll lands on an actual tier -
/// which is most of the time *not* the case, by design: these are rare-tier
/// odds, so no event at all is the overwhelmingly common outcome.
///
/// Known limitation - wild vs. trainer battles are NOT distinguished: no
/// documented or live-discoverable RAM signal was found for White 2 that
/// reliably tells the two apart (see `white2_addresses::ENEMY_BASE` and
/// `read_enemy_slot_0`'s doc comments for the research trail, including a
/// disproved slot-1 heuristic). This fires on *any* single-opponent battle,
/// wild or trainer. Finding a real distinguishing signal is follow-up work,
/// not something to fake with an unreliable heuristic.
///
/// Also worth knowing: on the exact poll tick a battle starts, `ENEMY_BASE`
/// can briefly hold transient/leftover bytes that are not yet the real
/// struct (confirmed live - see `gen5_party`'s
/// `transient_battle_start_garbage_does_not_false_positive` test). This is
/// harmless here: `decrypt_party_pokemon` correctly returns `None` for that
/// garbage, so `read_enemy_slot_0` returns `None`, `last_enemy_pid` resets to
/// 0, and the real struct (present a tick later) is picked up as a "new"
/// encounter on the very next poll instead.
fn check_wild_encounter(
    app: &AppHandle,
    state: &AppState,
    client: &RetroArchClient,
    last_enemy_pid: &mut u32,
) {
    let Some((pid, mon)) = read_enemy_slot_0(client) else {
        *last_enemy_pid = 0;
        return;
    };
    if pid == *last_enemy_pid {
        return; // same encounter as last tick - already handled
    }
    *last_enemy_pid = pid;

    let mut rng = rand::rng();
    let tier = rules_engine::roll_tier(&mut rng, &OddsTable::production());
    if tier == VariantTier::None {
        return; // the common case at these odds - nothing to reveal
    }

    let species = mon.species.to_string();
    let reveal = VariantReveal {
        tier,
        odds: tier.odds_label().to_string(),
        species: species.clone(),
        // V1 has no catch/party-assignment logic yet - this is a reveal
        // only, not a real slot assignment, so there's no meaningful slot
        // to point at. 0 matches the mock's placeholder convention.
        slot_index: 0,
    };
    let _ = app.emit("variant:reveal", reveal);

    let mut log = state.log.lock().unwrap();
    let entry = LogEntry {
        timestamp: mock::now_iso(),
        message: format!(
            "A {} {} appeared in the wild!",
            tier.display_name(),
            species
        ),
        kind: LogKind::Catch,
    };
    log.insert(0, entry.clone());
    if log.len() > LOG_CAP {
        log.truncate(LOG_CAP);
    }
    drop(log);
    let _ = app.emit("log:append", entry);
}
