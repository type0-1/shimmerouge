//! One-off diagnostic: reads a live party slot, decrypts+unshuffles it into
//! its 4 *logical* blocks (Growth/Attacks/EVs&Condition/Misc), and dumps each
//! as hex with offsets. Unlike `dump_party_raw`, this undoes the PID-derived
//! physical shuffle first, so an offset found here (e.g. "logical block 3,
//! offset 0x1C") generalizes across different PIDs/shift values, matching
//! how `level` was located in `gen5_party.rs`.
//!
//! Usage: cargo run --example dump_logical_blocks -- [slot] [host:port]

use app_lib::gen5_party::PARTY_SLOT_STRIDE;
use app_lib::retroarch_bridge::RetroArchClient;
use app_lib::white2_addresses::PARTY_BASE;

// Mirrors the private helpers in gen5_party.rs so we can expose logical
// blocks without changing that module's public API for a throwaway tool.
const ENCRYPTED_LEN: usize = 128;

const BLOCK_ORDER: [[u8; 4]; 24] = [
    [0, 1, 2, 3],
    [0, 1, 3, 2],
    [0, 2, 1, 3],
    [0, 2, 3, 1],
    [0, 3, 1, 2],
    [0, 3, 2, 1],
    [1, 0, 2, 3],
    [1, 0, 3, 2],
    [1, 2, 0, 3],
    [1, 2, 3, 0],
    [1, 3, 0, 2],
    [1, 3, 2, 0],
    [2, 0, 1, 3],
    [2, 0, 3, 1],
    [2, 1, 0, 3],
    [2, 1, 3, 0],
    [2, 3, 0, 1],
    [2, 3, 1, 0],
    [3, 0, 1, 2],
    [3, 0, 2, 1],
    [3, 1, 0, 2],
    [3, 1, 2, 0],
    [3, 2, 0, 1],
    [3, 2, 1, 0],
];

fn decrypt_blocks(seed: u16, data: &mut [u8; ENCRYPTED_LEN]) {
    let mut state = seed as u32;
    for i in 0..ENCRYPTED_LEN / 2 {
        state = state.wrapping_mul(0x41C6_4E6D).wrapping_add(0x6073);
        let key = (state >> 16) as u16;
        let idx = i * 2;
        let word = u16::from_le_bytes([data[idx], data[idx + 1]]);
        let bytes = (word ^ key).to_le_bytes();
        data[idx] = bytes[0];
        data[idx + 1] = bytes[1];
    }
}

fn unshuffle_blocks(pid: u32, physical: &[u8; ENCRYPTED_LEN]) -> [[u8; 32]; 4] {
    let shift = ((pid >> 0xD) % 24) as usize;
    let order = BLOCK_ORDER[shift];
    let mut logical = [[0u8; 32]; 4];
    for (physical_pos, &logical_idx) in order.iter().enumerate() {
        let start = physical_pos * 32;
        logical[logical_idx as usize].copy_from_slice(&physical[start..start + 32]);
    }
    logical
}

fn main() {
    let mut args = std::env::args().skip(1);
    let slot: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:55355".to_string());

    let client = RetroArchClient::connect(&addr).expect("failed to open UDP socket");
    let slot_addr = PARTY_BASE + slot * PARTY_SLOT_STRIDE as u32;
    let raw = client
        .read_core_memory(slot_addr, PARTY_SLOT_STRIDE)
        .unwrap_or_else(|e| panic!("read failed at {slot_addr:#x}: {e}"));

    let pid = u32::from_le_bytes(raw[0x00..0x04].try_into().unwrap());
    let checksum = u16::from_le_bytes(raw[0x06..0x08].try_into().unwrap());
    let shift = (pid >> 0xD) % 24;
    println!(
        "slot {slot} @ {slot_addr:#x}: pid={pid:#010x} checksum={checksum:#06x} shift={shift}"
    );

    let mut encrypted: [u8; ENCRYPTED_LEN] = raw[0x08..0x08 + ENCRYPTED_LEN].try_into().unwrap();
    decrypt_blocks(checksum, &mut encrypted);
    let blocks = unshuffle_blocks(pid, &encrypted);

    let names = ["Growth(0)", "Attacks(1)", "EVs&Condition(2)", "Misc(3)"];
    for (i, block) in blocks.iter().enumerate() {
        println!("  logical block {} [{}]:", i, names[i]);
        for (j, chunk) in block.chunks(16).enumerate() {
            let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
            println!("    +0x{:02x}: {}", j * 16, hex.join(" "));
        }
    }

    if raw.len() > 0x88 {
        println!("  tail (0x88 onward, {} bytes):", raw.len() - 0x88);
        for (i, chunk) in raw[0x88..].chunks(16).enumerate() {
            let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
            println!("    +0x{:02x}: {}", 0x88 + i * 16, hex.join(" "));
        }
    }
}
