//! Known live-RAM addresses for Pokémon White 2 (USA/English revision).
//!
//! Source/confidence: cross-corroborated from two independent community Lua
//! RNG-tool scripts (`Real96/PokeLua`, `Killklli/PokemonBWAutoPokedex`) and
//! struct-size/offsets cross-checked against PKHeX. Live-verified: reading
//! the NDS cartridge game-code mirror at `0x02FFFE0C` against this project's
//! actual ROM in RetroArch returned `"IRDO"`, confirming the White 2 (USA)
//! version/region branch these addresses assume is the right one.
//!
//! NOT yet verified: that `PARTY_BASE` actually contains real party bytes -
//! the research pass had no save file with an active party to check against.
//! `PARTY_COUNT` reading `0` and an all-zero slot 0 is consistent with "no
//! party yet" on a fresh cartridge, not proof the address is wrong, but also
//! not proof it's right. Validate this against a save with a real party
//! before relying on it for anything user-facing.

/// u8: number of Pokémon currently in the party (0-6).
pub const PARTY_COUNT: u32 = 0x0221E428;

/// Base address of party slot 0's encrypted Pokémon struct. Slot N starts at
/// `PARTY_BASE + N * gen5_party::PARTY_SLOT_STRIDE` for N in 0..6.
pub const PARTY_BASE: u32 = 0x0221E42C;

/// NDS cartridge game-code mirror - "IRDO" for White 2 (USA). Handy as a
/// quick live sanity check that you're actually connected to this game.
pub const GAME_CODE_ADDR: u32 = 0x02FFFE0C;

/// NitroSDK "module params" word for this build. Masking its low 24 bits and
/// adding `0x02000000` gives the base of the current save/field-data heap
/// allocation - the same pointer mechanism used below for the current zone,
/// and cross-checked against `PARTY_BASE` above: `(read(MAIN_POINTER_ADDR) &
/// 0xFFFFFF) + 0x02000000 + 0x19728` landed on exactly `0x0221E42C` in this
/// project's live session (2026-11-27), matching `PARTY_BASE` byte for byte.
/// Source: NDS-Ironmon-Tracker `MemoryAddresses.lua`, `MAIN_POINTER = 0x24`
/// (an offset read via the emulator's "Memory" API, whose default domain for
/// this engine starts at `0x02000000` - i.e. the same as this absolute
/// address). `& 0xFFFFFF` matches their `bit.band(ptr, 0xFFFFFF)`.
pub const MAIN_POINTER_ADDR: u32 = 0x02000024;

/// Offset from the dereferenced-and-masked `MAIN_POINTER_ADDR` value to the
/// current zone id (u16) - the area the player is standing in right now.
/// Source: NDS-Ironmon-Tracker `childMapHeader = 0x41B5C`. Live-verified
/// 2026-11-27: read `427` while standing in Aspertia City (a level 5 Snivy
/// party - the game's very first town) - matches this same source's own
/// independent live B2W2 session, which recorded zone 427 as Aspertia City.
///
/// NOT reliable every single tick: a one-off read during this research pass
/// landed on an implausible, clearly-garbage value (a suspiciously regular
/// incrementing byte pattern, not game data) immediately after connecting -
/// most likely caught mid-menu/mid-transition, when this scratch region can
/// hold something else. Re-reads moments later were consistently sane again.
/// Treat an isolated wild jump (e.g. a value far outside any known zone's
/// range) as a bad read to discard, not a real area change.
pub const CURRENT_ZONE_OFFSET: u32 = 0x41B5C;

/// Offset to the "parent" zone id (u16) - the zone you came from (e.g. the
/// outdoor town, when `CURRENT_ZONE_OFFSET` is one of its buildings). Equal
/// to the current zone when you're not inside a sub-area of it. Source:
/// NDS-Ironmon-Tracker `parentMapHeader = 0x41B44`. Live-verified alongside
/// `CURRENT_ZONE_OFFSET` above (both read `427` while standing in Aspertia
/// City itself, i.e. no parent/child distinction outdoors).
pub const PARENT_ZONE_OFFSET: u32 = 0x41B44;
