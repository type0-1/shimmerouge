//! Live diagnostic for wild-battle detection research (Task 2). Polls the
//! candidate "enemy battle Pokemon" address (sourced from `Real96/PokeLua`'s
//! B2W2 RNG script - its `enemyAddr`, used there for "Capture" RNG
//! manipulation while an encounter is active) and prints a line every time
//! its contents change, so running this while naturally playing through a
//! wild encounter (and ideally a trainer battle too, for contrast) shows
//! exactly when/how it flips.
//!
//! Usage: cargo run --example scan_battle_state -- 127.0.0.1:55355
//! Leave it running, play normally, Ctrl-C when done. Read the printed
//! transitions against what you were actually doing in-game at that
//! timestamp.

use std::time::{Duration, Instant};

use app_lib::gen5_party::decrypt_party_pokemon;
use app_lib::retroarch_bridge::RetroArchClient;
use app_lib::white2_addresses::{ENEMY_BASE, PARTY_BASE, PARTY_COUNT};

const SLOT_LEN: usize = 0xDC;

fn main() {
    let addr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:55355".to_string());
    let client = RetroArchClient::connect(&addr).expect("failed to open UDP socket");

    let start = Instant::now();
    let mut last_enemy: Option<Vec<u8>> = None;
    let mut last_party_count: Option<u8> = None;

    println!("Polling ENEMY_BASE={ENEMY_BASE:#x} and PARTY_BASE={PARTY_BASE:#x}. Ctrl-C to stop.");

    loop {
        let t = start.elapsed().as_secs_f32();

        if let Ok(enemy_raw) = client.read_core_memory(ENEMY_BASE, SLOT_LEN)
            && last_enemy.as_deref() != Some(&enemy_raw)
        {
            let nonzero = enemy_raw.iter().any(|&b| b != 0);
            let decoded = decrypt_party_pokemon(&enemy_raw);
            println!("[{t:7.1}s] ENEMY_BASE changed - nonzero={nonzero} decoded={decoded:?}");
            last_enemy = Some(enemy_raw);
        }

        if let Ok(count_raw) = client.read_core_memory(PARTY_COUNT, 1) {
            let count = count_raw[0];
            if last_party_count != Some(count) {
                println!("[{t:7.1}s] PARTY_COUNT changed - {count}");
                last_party_count = Some(count);
            }
        }

        std::thread::sleep(Duration::from_millis(500));
    }
}
