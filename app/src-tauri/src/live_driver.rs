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

use tauri::{AppHandle, Emitter, Manager};

use crate::gen5_party::{decrypt_party_pokemon, PARTY_SLOT_STRIDE};
use crate::retroarch_bridge::RetroArchClient;
use crate::state::AppState;
use crate::types::{AreaState, SlotStatus, TeamSlot, VariantTier};
use crate::white2_addresses::{
    CURRENT_ZONE_OFFSET, MAIN_POINTER_ADDR, PARENT_ZONE_OFFSET, PARTY_BASE, PARTY_COUNT,
};
use crate::white2_zones::area_name;

const RETROARCH_ADDR: &str = "127.0.0.1:55355";
const PARTY_SIZE: usize = 6;

pub fn start_driver(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));

        let state = app.state::<AppState>();
        let team = read_live_team();
        let connected = team.is_some();

        let mut run = state.run.lock().unwrap();
        run.connected = connected;
        if connected {
            run.timer_seconds += 1;
        }
        let run_snapshot = run.clone();
        drop(run);
        let _ = app.emit("run:update", run_snapshot);

        if let Some(team) = team {
            *state.team.lock().unwrap() = team.clone();
            let _ = app.emit("team:update", team);
        }

        if let Some(area) = read_live_area() {
            *state.area.lock().unwrap() = area.clone();
            let _ = app.emit("area:update", area);
        }
    });
}

fn read_live_team() -> Option<Vec<TeamSlot>> {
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
                // HP isn't located yet (see gen5_party.rs) - show 0/0 rather
                // than a guess, but don't let that masquerade as "fainted":
                // we know this Pokemon exists and has a level, that's enough
                // to call it Alive until HP is found.
                let (hp_current, hp_max) = mon.hp.unwrap_or((0, 0));
                TeamSlot {
                    slot_index: slot as u8,
                    species: Some(mon.species.to_string()),
                    nickname: None, // Gen 5's custom text encoding isn't decoded yet.
                    level: mon.level as u32,
                    hp_current: hp_current as i32,
                    hp_max: hp_max as i32,
                    status: SlotStatus::Alive,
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

    Some(team)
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
