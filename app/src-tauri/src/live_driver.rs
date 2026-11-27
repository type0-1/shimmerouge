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
use crate::types::{SlotStatus, TeamSlot, VariantTier};
use crate::white2_addresses::{PARTY_BASE, PARTY_COUNT};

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
