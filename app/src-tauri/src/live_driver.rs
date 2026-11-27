//! Replaces the mock ticker with real reads from a running RetroArch +
//! melonDS session. Ticks once a second and attempts a live party read via
//! `retroarch_bridge` + `white2_addresses` + `gen5_party`.
//!
//! The run timer only advances while a live read actually succeeds - a
//! stopped clock would be ambiguous ("is this frozen because nothing's
//! playing, or because something broke?"), so `RunState.connected` is
//! emitted every tick regardless, letting the UI show "waiting for game"
//! instead of a timer that silently does nothing.
//!
//! If RetroArch isn't running or isn't reachable, the read simply fails for
//! that tick and the previous team state is left alone - no flicker to an
//! all-empty team just because of a transient hiccup. There is no retained
//! connection: each tick opens a fresh UDP "connection" (cheap - UDP has no
//! handshake), which sidesteps having to detect/recover a stale socket.
//!
//! The run number/timer are also tied to *which save file* is loaded (by
//! Trainer ID + Secret ID, see `white2_addresses::TRAINER_IDS`) via
//! `persistence` - so reopening the app (or RetroArch) against the same
//! save resumes the same run instead of resetting the clock to zero. See
//! `persistence.rs` for the on-disk format.

use tauri::{AppHandle, Emitter, Manager};

use crate::gen5_party::{decrypt_party_pokemon, PARTY_SLOT_STRIDE};
use crate::persistence;
use crate::retroarch_bridge::RetroArchClient;
use crate::state::AppState;
use crate::types::{AreaState, SlotStatus, TeamSlot, VariantTier};
use crate::white2_addresses::{
    CURRENT_ZONE_OFFSET, MAIN_POINTER_ADDR, PARENT_ZONE_OFFSET, PARTY_BASE, PARTY_COUNT,
    TRAINER_IDS,
};
use crate::white2_zones::area_name;

const RETROARCH_ADDR: &str = "127.0.0.1:55355";
const PARTY_SIZE: usize = 6;

pub fn start_driver(app: AppHandle) {
    let store_path = persistence::store_path(&app);
    let mut store = store_path.as_deref().map(persistence::load).unwrap_or_default();
    let mut current_save_key: Option<String> = None;

    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));

        let state = app.state::<AppState>();
        let read = read_live_state();
        let connected = read.is_some();

        let mut run = state.run.lock().unwrap();
        run.connected = connected;

        if let Some((team, (trainer_id, secret_id))) = read {
            let key = persistence::save_key(trainer_id, secret_id);
            if current_save_key.as_deref() != Some(key.as_str()) {
                // First tick ever, or the loaded save changed underneath us
                // (RetroArch loaded a different save file) - (re)seed
                // run_number/timer_seconds from whatever's on disk for this
                // save's identity, creating a fresh record if it's new.
                let record = persistence::resolve_record(&mut store, &key);
                run.run_number = record.run_number;
                run.timer_seconds = record.timer_seconds;
                current_save_key = Some(key);
            }

            run.timer_seconds += 1;
            if let Some(key) = &current_save_key {
                if let Some(record) = store.saves.get_mut(key) {
                    record.timer_seconds = run.timer_seconds;
                }
            }
            if let Some(path) = &store_path {
                persistence::save(path, &store);
            }

            *state.team.lock().unwrap() = team.clone();
            let run_snapshot = run.clone();
            drop(run);
            let _ = app.emit("run:update", run_snapshot);
            let _ = app.emit("team:update", team);
        } else {
            let run_snapshot = run.clone();
            drop(run);
            let _ = app.emit("run:update", run_snapshot);
        }

        if let Some(area) = read_live_area() {
            *state.area.lock().unwrap() = area.clone();
            let _ = app.emit("area:update", area);
        }
    });
}

/// Reads the live team and the current save's Trainer ID/Secret ID in one
/// RetroArch "connection" (cheap - just reuses the same UDP socket for both
/// reads). Both have to succeed for this to count as a usable live read.
fn read_live_state() -> Option<(Vec<TeamSlot>, (u16, u16))> {
    let client = RetroArchClient::connect(RETROARCH_ADDR).ok()?;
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
                    variant_tier: VariantTier::None, // No real variant system yet.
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
fn read_live_area() -> Option<AreaState> {
    let client = RetroArchClient::connect(RETROARCH_ADDR).ok()?;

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
