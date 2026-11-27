//! One-off diagnostic: dumps the raw bytes of a live party slot as hex with
//! offsets, so field offsets (level/HP/etc.) can be found empirically against
//! known expected values instead of trusting documentation that may describe
//! a different (save-file) struct layout than the live in-RAM one.
//!
//! Usage: cargo run --example dump_party_raw -- [slot] [host:port]

use app_lib::gen5_party::PARTY_SLOT_STRIDE;
use app_lib::retroarch_bridge::RetroArchClient;
use app_lib::white2_addresses::PARTY_BASE;

fn main() {
    let mut args = std::env::args().skip(1);
    let slot: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:55355".to_string());

    let client = RetroArchClient::connect(&addr).expect("failed to open UDP socket");
    let slot_addr = PARTY_BASE + slot * PARTY_SLOT_STRIDE as u32;
    let raw = client
        .read_core_memory(slot_addr, PARTY_SLOT_STRIDE)
        .unwrap_or_else(|e| panic!("read failed at {slot_addr:#x}: {e}"));

    println!("slot {slot} @ {slot_addr:#x}, {} bytes:", raw.len());
    for (i, chunk) in raw.chunks(16).enumerate() {
        let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
        println!("  +0x{:02x}: {}", i * 16, hex.join(" "));
    }

    println!("\nFooter region (0x88 onward, unencrypted in the save-file format):");
    if raw.len() > 0x88 {
        for (i, chunk) in raw[0x88..].chunks(16).enumerate() {
            let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
            println!("  +0x{:02x}: {}", 0x88 + i * 16, hex.join(" "));
        }
    }
}
