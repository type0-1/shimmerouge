//! One-off diagnostic: polls a live party slot repeatedly and prints which
//! *logical* (unshuffled) byte offsets change between reads. Run this while
//! the game is actually being played (walking, menus, battling) - whatever
//! offset changes only during battle/damage, and only decreases then, is a
//! strong HP signal. Doesn't require any player interaction/guidance - just
//! observes natural play.
//!
//! Usage: cargo run --example watch_party_diff -- [slot] [seconds] [host:port]

use std::time::Duration;

use app_lib::retroarch_bridge::RetroArchClient;
use app_lib::white2_addresses::PARTY_BASE;

const ENCRYPTED_LEN: usize = 128;
const PARTY_LEN: usize = 0xDC;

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

/// Flattened logical view: [0..4) = pid bytes, [4..6) = unused, [6..8) =
/// checksum, [8..136) = logical blocks 0..3 concatenated (32 bytes each),
/// [136..220) = tail (whatever's at 0x88 onward in the raw struct).
fn logical_snapshot(raw: &[u8; PARTY_LEN]) -> [u8; PARTY_LEN] {
    let pid = u32::from_le_bytes(raw[0x00..0x04].try_into().unwrap());
    let checksum = u16::from_le_bytes(raw[0x06..0x08].try_into().unwrap());
    let mut encrypted: [u8; ENCRYPTED_LEN] = raw[0x08..0x08 + ENCRYPTED_LEN].try_into().unwrap();
    decrypt_blocks(checksum, &mut encrypted);
    let blocks = unshuffle_blocks(pid, &encrypted);

    let mut out = [0u8; PARTY_LEN];
    out[0x00..0x08].copy_from_slice(&raw[0x00..0x08]);
    for (i, block) in blocks.iter().enumerate() {
        out[0x08 + i * 32..0x08 + i * 32 + 32].copy_from_slice(block);
    }
    out[0x88..PARTY_LEN].copy_from_slice(&raw[0x88..PARTY_LEN]);
    out
}

fn label(offset: usize) -> String {
    match offset {
        0x00..=0x03 => "pid".into(),
        0x04..=0x05 => "unused".into(),
        0x06..=0x07 => "checksum".into(),
        0x08..=0x27 => format!("logical block 0 +0x{:02x}", offset - 0x08),
        0x28..=0x47 => format!("logical block 1 +0x{:02x}", offset - 0x28),
        0x48..=0x67 => format!("logical block 2 +0x{:02x}", offset - 0x48),
        0x68..=0x87 => format!("logical block 3 +0x{:02x}", offset - 0x68),
        _ => format!("tail +0x{:02x}", offset - 0x88),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let slot: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(90);
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:55355".to_string());

    const PARTY_SLOT_STRIDE: usize = PARTY_LEN;
    let slot_addr = PARTY_BASE + slot * PARTY_SLOT_STRIDE as u32;

    let client = RetroArchClient::connect(&addr).expect("failed to open UDP socket");
    println!("watching slot {slot} @ {slot_addr:#x} for {seconds}s (poll every 1s)...");

    let mut prev: Option<[u8; PARTY_LEN]> = None;
    let start = std::time::Instant::now();
    let mut tick = 0u64;

    while start.elapsed().as_secs() < seconds {
        tick += 1;
        match client.read_core_memory(slot_addr, PARTY_SLOT_STRIDE) {
            Ok(raw) => {
                let raw: [u8; PARTY_LEN] = raw.try_into().unwrap_or([0u8; PARTY_LEN]);
                let snap = logical_snapshot(&raw);
                if let Some(p) = prev {
                    let mut changed = Vec::new();
                    for i in 0..PARTY_LEN {
                        if p[i] != snap[i] {
                            changed.push((i, p[i], snap[i]));
                        }
                    }
                    if !changed.is_empty() {
                        println!("[t={tick}s] {} byte(s) changed:", changed.len());
                        for (off, old, new) in changed {
                            println!(
                                "    {}: {:#04x} -> {:#04x}  (as u16 LE context available via dump_logical_blocks)",
                                label(off),
                                old,
                                new
                            );
                        }
                    }
                }
                prev = Some(snap);
            }
            Err(e) => eprintln!("[t={tick}s] read failed: {e}"),
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    println!("done.");
}
