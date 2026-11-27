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
