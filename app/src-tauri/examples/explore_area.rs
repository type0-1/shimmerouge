//! Live-verification probe for a candidate "current area/zone id" address in
//! White 2 (USA), run against a *real* running RetroArch + melonDS session.
//!
//! Candidate formula (from community research - NDS-Ironmon-Tracker's
//! `MemoryAddresses.lua` constants `MAIN_POINTER = 0x24`, `childMapHeader =
//! 0x41B5C`, `parentMapHeader = 0x41B44`, cross-checked against an unrelated
//! open-source emulator-companion project's research notes that claim a live
//! check against Black 2 and White 2 (US) on 2026-11-16):
//!
//!   main_ptr      = read_u32(0x02000024)
//!   base          = 0x02000000 + (main_ptr & 0xFFFFFF)
//!   current_zone  = read_u16(base + 0x41B5C)   // "child" - the zone just entered
//!   parent_zone   = read_u16(base + 0x41B44)   // the zone you came from (e.g. a building's town)
//!
//! Usage: with RetroArch running, melondsds_libretro core loaded, White 2,
//! and Network Commands on (default port), run this and walk around in-game:
//!   cargo run --example explore_area -- 127.0.0.1:55355
//!
//! It polls once a second and only prints a line when `current_zone` or
//! `parent_zone` actually changes, so a transition is easy to see against
//! real in-game movement.

use app_lib::retroarch_bridge::RetroArchClient;

const MAIN_POINTER_ADDR: u32 = 0x02000024;
const ZONE_HEADER_OFFSET: u32 = 0x41B2C;
const PARENT_OFFSET: u32 = 0x18; // relative to the zone header copy
const CHILD_OFFSET: u32 = 0x30; // relative to the zone header copy

fn main() {
    let addr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:55355".to_string());
    let client = RetroArchClient::connect(&addr).expect("failed to open UDP socket");

    println!("Polling current/parent zone id once a second. Walk between areas now.");
    println!("Ctrl-C to stop.\n");

    let mut last: Option<(u16, u16)> = None;

    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));

        let reading = read_zones(&client);
        match reading {
            Some((current, parent)) => {
                if last != Some((current, parent)) {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_secs();
                    println!("[{now}] current_zone={current} parent_zone={parent}");
                    last = Some((current, parent));
                }
            }
            None => {
                if last.is_some() {
                    println!("(read failed - RetroArch unreachable or pointer not set up yet)");
                    last = None;
                }
            }
        }
    }
}

fn read_zones(client: &RetroArchClient) -> Option<(u16, u16)> {
    let ptr_bytes = client.read_core_memory(MAIN_POINTER_ADDR, 4).ok()?;
    let main_ptr = u32::from_le_bytes(ptr_bytes.try_into().ok()?);
    let base = 0x0200_0000u32.wrapping_add(main_ptr & 0x00FF_FFFF);
    let header_addr = base.wrapping_add(ZONE_HEADER_OFFSET);

    if std::env::var("DEBUG_DUMP").is_ok() {
        eprintln!(
            "main_ptr raw = {main_ptr:#010x}, masked base = {base:#010x}, header_addr = {header_addr:#010x}"
        );
        if let Ok(dump) = client.read_core_memory(header_addr, 0x32) {
            let hex: Vec<String> = dump.iter().map(|b| format!("{b:02x}")).collect();
            eprintln!("header bytes: {}", hex.join(" "));
        }
    }

    let child_addr = header_addr.wrapping_add(CHILD_OFFSET);
    let parent_addr = header_addr.wrapping_add(PARENT_OFFSET);

    let current = client.read_core_memory(child_addr, 2).ok()?;
    let parent = client.read_core_memory(parent_addr, 2).ok()?;

    Some((
        u16::from_le_bytes(current.try_into().ok()?),
        u16::from_le_bytes(parent.try_into().ok()?),
    ))
}
