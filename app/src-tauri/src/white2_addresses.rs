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

/// Base address of the enemy/opponent battle Pokémon's encrypted struct -
/// same 220-byte (`gen5_party::PARTY_SLOT_STRIDE`) layout as a party slot.
///
/// Source: `Real96/PokeLua`'s B2W2 RNG script (`enemyAddr`, USA revision:
/// `0x2258834 + 0x40`), where it backs that tool's "Capture" RNG-manipulation
/// mode - i.e. it's read while a wild encounter is actually in progress, to
/// show the Pokémon about to be caught.
///
/// Live-verified (2026-11-27, three real wild encounters in this session):
/// reads all-zero while not in any battle, flips nonzero the moment a battle
/// starts, decodes via `gen5_party::decrypt_party_pokemon` to a real,
/// sensible species and level (a level 5 Nidorino, matching the player's own
/// level 5 lead - see `gen5_party`'s
/// `decodes_a_real_captured_enemy_slot_during_a_wild_battle` test, which
/// pins this exact capture down permanently), holds a stable PID for the
/// whole battle, and zeroes back out the instant the battle ends. This is
/// the real address.
///
/// Two caveats, both confirmed live and both handled in `live_driver`:
/// - On the exact poll tick a battle starts, this can briefly hold
///   transient/leftover bytes that are not yet the real struct (see
///   `gen5_party`'s `transient_battle_start_garbage_does_not_false_positive`
///   test for a captured example) - `decrypt_party_pokemon` safely returns
///   `None` for it rather than a bogus species, and the real struct is
///   picked up as a "new" encounter one tick later.
/// - Wild vs. trainer battles are NOT distinguished. A second slot at
///   `ENEMY_BASE + gen5_party::PARTY_SLOT_STRIDE` (for reading a multi-
///   Pokémon opponent, per PokeLua's UI) exists, but live testing showed it
///   holds stale, non-battle-specific bytes rather than a reliable "is there
///   a second Pokémon" signal (in one capture it was byte-for-byte identical
///   to slot 0), so no heuristic built on it would be trustworthy. No other
///   distinguishing address was found. See `live_driver::check_wild_encounter`'s
///   doc comment for the resulting, honestly-documented limitation.
pub const ENEMY_BASE: u32 = 0x02258874;
