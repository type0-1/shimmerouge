//! Standalone sanity check for the RetroArch memory bridge + Gen 5 party
//! decryption, against a *real* running RetroArch + melonDS session.
//!
//! Usage (with RetroArch running, melondsds_libretro core loaded, White 2,
//! and Network Commands enabled on the default port):
//!   cargo run --example read_party -- 127.0.0.1:55355
//!
//! This exists because the addresses in `white2_addresses.rs` are documented
//! and address-math live-confirmed (game-code read), but NOT yet confirmed to
//! contain real party bytes - no save file with an active party existed
//! during that research pass. Run this against a save that actually has a
//! party to find out.

use app_lib::gen5_party::{PARTY_SLOT_STRIDE, decrypt_party_pokemon};
use app_lib::retroarch_bridge::RetroArchClient;
use app_lib::white2_addresses::{GAME_CODE_ADDR, PARTY_BASE, PARTY_COUNT};

fn main() {
    let addr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:55355".to_string());
    let client = RetroArchClient::connect(&addr).expect("failed to open UDP socket");

    match client.read_core_memory(GAME_CODE_ADDR, 4) {
        Ok(bytes) => {
            let code = String::from_utf8_lossy(&bytes);
            println!("Game code @ {GAME_CODE_ADDR:#x}: {code:?} (expect \"IRDO\" for White 2 USA)");
        }
        Err(e) => {
            eprintln!(
                "Couldn't read game code ({e}). Is RetroArch running with Network Commands on?"
            );
            std::process::exit(1);
        }
    }

    let count = match client.read_core_memory(PARTY_COUNT, 1) {
        Ok(bytes) => bytes[0],
        Err(e) => {
            eprintln!("Couldn't read party count: {e}");
            std::process::exit(1);
        }
    };
    println!("Party count @ {PARTY_COUNT:#x}: {count}");

    for slot in 0..6u32 {
        let slot_addr = PARTY_BASE + slot * PARTY_SLOT_STRIDE as u32;
        match client.read_core_memory(slot_addr, PARTY_SLOT_STRIDE) {
            Ok(raw) => match decrypt_party_pokemon(&raw) {
                Some(mon) => println!(
                    "  slot {slot} @ {slot_addr:#x}: species={} level={} hp={}",
                    mon.species,
                    mon.level,
                    mon.hp
                        .map(|(c, m)| format!("{c}/{m}"))
                        .unwrap_or_else(|| "unknown".into())
                ),
                None => println!("  slot {slot} @ {slot_addr:#x}: empty"),
            },
            Err(e) => println!("  slot {slot} @ {slot_addr:#x}: read failed ({e})"),
        }
    }
}
