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
