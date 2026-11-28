//! Ticks once a second and reads the active White 2 session: the embedded
//! melonDS core when a ROM is loaded, otherwise RetroArch over UDP. The same
//! `white2_addresses` + `gen5_party` decoding and wild-battle variant path is
//! used for both sources.
//!
//! The run timer advances only after a run is started and a live read
//! succeeds. `RunState.connected` is emitted every tick regardless, letting
//! the UI show "waiting for game" before a run or during a connection loss.
//!
//! If the active source can't be read for a tick, the previous team state is
//! left alone - no flicker to an all-empty team just because of a transient
//! hiccup. RetroArch uses one fresh UDP socket per tick; embedded RAM reads
//! are batched through the emulator-owning thread.
//!
//! The run number/timer are also tied to *which save file* is loaded (by
//! Trainer ID + Secret ID, see `white2_addresses::TRAINER_IDS`) via
//! `persistence` - so reopening the app (or RetroArch) against the same
//! save resumes the same run instead of resetting the clock to zero. See
//! `persistence.rs` for the on-disk format.

use tauri::{AppHandle, Emitter, Manager};

use crate::embedded::commands::EmuState;
use crate::gen5_party::{PARTY_SLOT_STRIDE, PartyPokemon, decrypt_party_pokemon};
use crate::mock;
use crate::persistence;
use crate::retroarch_bridge::RetroArchClient;
use crate::rules_engine::{self, OddsTable};
use crate::state::{AppState, LOG_CAP};
use crate::types::{
    AreaState, LiveSource, LogEntry, LogKind, SlotStatus, TeamSlot, VariantReveal, VariantTier,
};
use crate::white2_addresses::{
    CURRENT_ZONE_OFFSET, ENEMY_BASE, MAIN_POINTER_ADDR, PARENT_ZONE_OFFSET, PARTY_BASE,
    PARTY_COUNT, TRAINER_IDS,
};
use crate::white2_zones::area_name;

const RETROARCH_ADDR: &str = "127.0.0.1:55355";
const PARTY_SIZE: usize = 6;
const PARTY_REGION_LEN: u32 = 4 + (PARTY_SIZE * PARTY_SLOT_STRIDE) as u32;

struct EmbeddedTick {
    party: (Vec<TeamSlot>, (u16, u16)),
    area: Option<AreaState>,
    enemy: Option<(u32, PartyPokemon)>,
}

fn read_embedded_tick(emu: &EmuState) -> Option<EmbeddedTick> {
    let regions = [
        (PARTY_COUNT, PARTY_REGION_LEN),
        (TRAINER_IDS, 4),
        (MAIN_POINTER_ADDR, 4),
        (ENEMY_BASE, PARTY_SLOT_STRIDE as u32),
    ];
    let mut blocks = emu.read_main_ram_batch(&regions).ok()?.into_iter();
    let party_region = blocks.next()?;
    let ids = blocks.next()?;
    let pointer = blocks.next()?;
    let enemy_bytes = blocks.next()?;

    let count = *party_region.first()? as usize;
    let party_bytes = party_region.get(4..)?;
    let party = assemble_live_team(count, &ids, |slot| {
        let start = slot.checked_mul(PARTY_SLOT_STRIDE)?;
        let end = start.checked_add(PARTY_SLOT_STRIDE)?;
        Some(party_bytes.get(start..end)?.to_vec())
    })?;

    let area = read_embedded_area(emu, &pointer);
    let enemy = decode_enemy_slot_0(&enemy_bytes);
    Some(EmbeddedTick { party, area, enemy })
}

fn read_embedded_area(emu: &EmuState, pointer_bytes: &[u8]) -> Option<AreaState> {
    let main_ptr = u32::from_le_bytes(pointer_bytes.try_into().ok()?);
    let base = 0x0200_0000u32.wrapping_add(main_ptr & 0x00FF_FFFF);
    let regions = [
        (base.wrapping_add(CURRENT_ZONE_OFFSET), 2),
        (base.wrapping_add(PARENT_ZONE_OFFSET), 2),
    ];
    let mut blocks = emu.read_main_ram_batch(&regions).ok()?.into_iter();
    decode_live_area(&blocks.next()?, &blocks.next()?)
}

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
            let emu = app.state::<EmuState>();
            let embedded_active = emu.is_rom_loaded();
            let embedded_tick = embedded_active.then(|| read_embedded_tick(&emu)).flatten();
            let client = (!embedded_active)
                .then(|| RetroArchClient::connect(RETROARCH_ADDR).ok())
                .flatten();
            let read = if embedded_active {
                embedded_tick.as_ref().map(|tick| tick.party.clone())
            } else {
                client.as_ref().and_then(read_live_team)
            };
            let connected = read.is_some();
            let source = if embedded_active {
                LiveSource::Embedded
            } else if connected {
                LiveSource::RetroArch
            } else {
                LiveSource::None
            };

            let mut persisted = state.persistence.lock().unwrap();
            let mut run = state.run.lock().unwrap();
            run.connected = connected;
            run.source = source;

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
                    run.started = record.started;
                    persisted.current_save_key = Some(key.clone());
                }

                if let Some(record) = persisted.store.saves.get_mut(&key) {
                    tick_run_timer(&mut run, record);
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

            if embedded_active {
                if let Some(snapshot) = embedded_tick {
                    if let Some(area) = snapshot.area {
                        *state.area.lock().unwrap() = area.clone();
                        let _ = app.emit("area:update", area);
                    }
                    check_wild_encounter_data(&app, &state, snapshot.enemy, &mut last_enemy_pid);
                } else {
                    last_enemy_pid = 0;
                }
            } else if let Some(client) = &client {
                if let Some(area) = read_live_area(client) {
                    *state.area.lock().unwrap() = area.clone();
                    let _ = app.emit("area:update", area);
                }
                let enemy = read_enemy_slot_0(client);
                check_wild_encounter_data(&app, &state, enemy, &mut last_enemy_pid);
            } else {
                last_enemy_pid = 0;
            }
        }
    });
}

fn tick_run_timer(run: &mut crate::types::RunState, record: &mut persistence::SaveRunRecord) {
    run.started = record.started;
    if record.started {
        run.timer_seconds += 1;
        record.timer_seconds = run.timer_seconds;
    }
}

/// Reads the live team and the current save's Trainer ID/Secret ID using an
/// already-open connection. Both have to succeed for this to count as a
/// usable live read.
fn read_live_team(client: &RetroArchClient) -> Option<(Vec<TeamSlot>, (u16, u16))> {
    let count = *client.read_core_memory(PARTY_COUNT, 1).ok()?.first()? as usize;
    let ids_raw = client.read_core_memory(TRAINER_IDS, 4).ok()?;
    assemble_live_team(count, &ids_raw, |slot| {
        if slot >= count {
            return None;
        }
        let addr = PARTY_BASE + (slot * PARTY_SLOT_STRIDE) as u32;
        client.read_core_memory(addr, PARTY_SLOT_STRIDE).ok()
    })
}

fn assemble_live_team(
    count: usize,
    ids_raw: &[u8],
    mut read_slot: impl FnMut(usize) -> Option<Vec<u8>>,
) -> Option<(Vec<TeamSlot>, (u16, u16))> {
    if count > PARTY_SIZE || ids_raw.len() < 4 {
        return None;
    }
    let mut team = Vec::with_capacity(PARTY_SIZE);
    for slot in 0..PARTY_SIZE {
        let decoded = if slot < count {
            read_slot(slot).and_then(|raw| decrypt_party_pokemon(&raw))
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
    decode_live_area(&current_bytes, &parent_bytes)
}

fn decode_live_area(current_bytes: &[u8], parent_bytes: &[u8]) -> Option<AreaState> {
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
    decode_enemy_slot_0(&raw)
}

fn decode_enemy_slot_0(raw: &[u8]) -> Option<(u32, PartyPokemon)> {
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
fn check_wild_encounter_data(
    app: &AppHandle,
    state: &AppState,
    enemy: Option<(u32, PartyPokemon)>,
    last_enemy_pid: &mut u32,
) {
    let Some((pid, mon)) = enemy else {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_party_snapshot_keeps_trainer_identity_and_six_slots() {
        let ids = [0x48, 0xC5, 0xA4, 0x12];
        let (team, trainer) = assemble_live_team(0, &ids, |_| {
            panic!("empty party must not request a party slot")
        })
        .unwrap();

        assert_eq!(trainer, (0xC548, 0x12A4));
        assert_eq!(team.len(), PARTY_SIZE);
        assert!(team.iter().all(|slot| slot.status == SlotStatus::Empty));
    }

    #[test]
    fn invalid_party_count_or_trainer_id_length_is_rejected() {
        assert!(assemble_live_team(7, &[0; 4], |_| None).is_none());
        assert!(assemble_live_team(0, &[0; 3], |_| None).is_none());
    }

    #[test]
    fn embedded_and_retroarch_area_bytes_share_the_same_decoder() {
        let area = decode_live_area(&427u16.to_le_bytes(), &427u16.to_le_bytes()).unwrap();
        assert_eq!(area.area_name, "Aspertia City");
        assert!(decode_live_area(&2001u16.to_le_bytes(), &427u16.to_le_bytes()).is_none());
    }

    #[test]
    fn timer_waits_for_start_then_advances_and_persists_each_live_tick() {
        let mut run = crate::state::AppState::default().run.into_inner().unwrap();
        let mut record = persistence::SaveRunRecord {
            run_number: 1,
            timer_seconds: 0,
            first_seen_unix: 1,
            started: false,
            setup: crate::types::RunSetup::default(),
        };

        tick_run_timer(&mut run, &mut record);
        assert!(!run.started);
        assert_eq!(run.timer_seconds, 0);

        record.started = true;
        tick_run_timer(&mut run, &mut record);
        assert!(run.started);
        assert_eq!(run.timer_seconds, 1);
        assert_eq!(record.timer_seconds, 1);
    }
}
