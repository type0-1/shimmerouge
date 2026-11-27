//! Known live-RAM addresses for Pokémon White 2 (USA/English revision).
//!
//! Source/confidence: cross-corroborated from two independent community Lua
//! RNG-tool scripts (`Real96/PokeLua`, `Killklli/PokemonBWAutoPokedex`) and
//! struct-size/offsets cross-checked against PKHeX. Live-verified: reading
//! the NDS cartridge game-code mirror at `0x02FFFE0C` against this project's
//! actual ROM in RetroArch returned `"IRDO"`, confirming the White 2 (USA)
//! version/region branch these addresses assume is the right one.
//!
//! `PARTY_BASE`/`PARTY_COUNT` are now live-confirmed against a real save
//! with an active party (2026-11-27, see `gen5_party.rs`) - no longer just
//! address-math-plausible, actually decoded a real Snivy correctly.

/// u8: number of Pokémon currently in the party (0-6).
pub const PARTY_COUNT: u32 = 0x0221E428;

/// Base address of party slot 0's encrypted Pokémon struct. Slot N starts at
/// `PARTY_BASE + N * gen5_party::PARTY_SLOT_STRIDE` for N in 0..6.
pub const PARTY_BASE: u32 = 0x0221E42C;

/// NDS cartridge game-code mirror - "IRDO" for White 2 (USA). Handy as a
/// quick live sanity check that you're actually connected to this game.
pub const GAME_CODE_ADDR: u32 = 0x02FFFE0C;

/// u32: Trainer ID (low 16 bits, LE) + Secret ID (high 16 bits, LE) for the
/// currently loaded save - the standard unique identifier for a Gen 5 save
/// file, used to key run/timer persistence (see `persistence.rs`).
///
/// Source: `Real96/PokeLua`'s `Gen 5/DeSmuMe/B2W2_RNG_DeSmuMe.lua` keys its
/// address table by game version + language; for language USA (code 0x4F)
/// and version White 2, it computes `trainerIDsAddr = 0x221E9F8 +
/// getGameAddrOffset(0x40) = 0x221EA38`. The same table's `partyAddr` for
/// that exact branch computes to `0x221E3EC + 0x40 = 0x221E42C` - identical
/// to this project's independently-confirmed `PARTY_BASE`, which is strong
/// cross-corroboration that the USA/White2 branch (and therefore this
/// address) is the right one for this build.
///
/// Live-verified 2026-11-27 beyond that: reading this address returned
/// TID=50600/SID=4772, byte-for-byte identical to the "OT ID" field found
/// independently by decrypting the live party Snivy's own encrypted struct
/// (logical block 0, offset 0x04-0x07) - the Snivy's OT is of course this
/// same trainer, so the two independently-derived readings agreeing is a
/// strong internal consistency check, not a coincidence.
pub const TRAINER_IDS: u32 = 0x0221EA38;
