//! Decryption for Generation 4/5 party Pokémon data. White 2's *live* in-RAM
//! struct does NOT match the save-file layout PKHeX documents (PK5.cs/
//! PokeCrypto.cs describe how the struct is *serialized to disk*, not how
//! it's laid out while the game is running) - this was corrected empirically
//! against a real live party (2026-11-27, a level 5 Snivy) after the
//! save-file-derived offsets produced nonsense (level 219).
//!
//! Layout of the 220-byte (0xDC) Gen 5 live party structure:
//!   0x00..0x04  Personality Value (PID, u32 LE)
//!   0x04..0x06  unused/padding
//!   0x06..0x08  Checksum (u16 LE) - seeds the block decryption
//!   0x08..0x88  4 encrypted blocks of 32 bytes, physically stored in an
//!               order permuted by `(PID >> 0xD) % 24`. After un-shuffling,
//!               empirically confirmed against the live Snivy (cross-checked
//!               against expected game constants - exp-for-level formula,
//!               Snivy's real ability/base friendship, `Real96/PokeLua`'s
//!               B2W2 field-offset logic for nature/IVs):
//!                 logical block 0 (`Growth`):
//!                   0x00 species (u16), 0x04 OT Trainer ID (u16),
//!                   0x06 OT Secret ID (u16), 0x08 experience (u32),
//!                   0x0C friendship (u8), 0x0D ability (u8, real ability
//!                   ID, not a slot index)
//!                 logical block 1 (`Attacks`):
//!                   0x00/0x02/0x04/0x06 moves 1-4 (u16 each),
//!                   0x08/0x09/0x0A/0x0B PP 1-4 (u8 each),
//!                   0x10 packed IVs (u32: 5 bits each HP/Atk/Def/Spe/SpA/SpD,
//!                   bit30 isEgg, bit31 isNicknamed), 0x18 nature (u8, byte
//!                   1 of the word at this offset), 0x1A hidden-ability flag
//!                   (bit 0)
//!                 logical block 2: nickname (Gen 5 text encoding, UTF16-ish,
//!                   0xFFFF-terminated) - NOT where PK5's save-file format
//!                   puts EVs/contest stats; live RAM differs from save
//!                   format here too.
//!                 logical block 3 (`Misc`): 0x00 OT name (text, 0xFFFF
//!                   terminated), 0x18 friendship(?)/unidentified, 0x1C
//!                   level (u8, confirmed) - only `species` and `level` are
//!                   actually wired into `PartyPokemon` below; the rest of
//!                   this map is recorded here so future field-hunting
//!                   (HP/stats) doesn't have to re-derive it from scratch.
//!   0x88..0xDC  Still unidentified. Empirically NOT a clean plaintext
//!               footer (looked like more encrypted noise), and NOT simply
//!               more of the same block keystream continued past 128 bytes,
//!               and NOT re-seeded with the checksum/PID and decrypted the
//!               same way as the main blocks either - all three were tried
//!               against the real captured sample below and all three
//!               produced noise, not plausible small stat-sized values.
//!
//! HP/stats: NOT found this pass. ~12 minutes of live polling (see
//! `examples/watch_party_diff.rs`) against this exact live Snivy - which
//! never left slot 0 the whole time - showed zero byte-level changes
//! anywhere in its 220-byte struct, including the 0x88..0xDC tail. Either
//! no battle/damage/item-use happened during that window, or (more likely
//! given the tail's behavior above) current/max HP for Gen 5 live party
//! Pokémon aren't cached in this struct at all outside of battle, and
//! instead live in a separate battle-session structure elsewhere in RAM
//! that this module doesn't know the address of yet. Re-run
//! `watch_party_diff` while actually watching a battle happen, or dump RAM
//! during a battle and diff against `dump_logical_blocks`' output, to make
//! progress here.

const ENCRYPTED_LEN: usize = 128; // 4 blocks x 32 bytes
const PARTY_LEN: usize = 0xDC; // 220 bytes - PKHeX's SIZE_5PARTY
/// Byte stride between consecutive party slots in White 2's live RAM.
pub const PARTY_SLOT_STRIDE: usize = PARTY_LEN;

/// Which logical block (0=Growth, 1=Attacks, 2=EVs&Condition, 3=Misc) sits at
/// each physical position, indexed by `(PID >> 0xD) % 24`. Standard table used
/// identically across essentially every Gen 4/5 save/RAM tool.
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyPokemon {
    pub species: u16,
    pub level: u8,
    /// Not yet located - see module docs. `None` rather than a guessed
    /// number, so callers don't mistake a placeholder for a real reading.
    pub hp: Option<(u16, u16)>,
}

/// Decrypts the checksum-seeded XOR keystream over a 128-byte encrypted
/// section, in place. The keystream only depends on `seed`, not on the data,
/// so applying this twice with the same seed is an identity transform -
/// exercised by the round-trip test below.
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

/// Un-shuffles the 4 physical 32-byte blocks back into logical order
/// (Growth, Attacks, EVs&Condition, Misc) based on the PID-derived shift.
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

/// Decrypts a 220-byte party-only Pokémon structure. Returns `None` if `raw`
/// is the wrong length or looks like an empty slot (PID and species both 0).
pub fn decrypt_party_pokemon(raw: &[u8]) -> Option<PartyPokemon> {
    if raw.len() != PARTY_LEN {
        return None;
    }

    let pid = u32::from_le_bytes(raw[0x00..0x04].try_into().unwrap());
    let checksum = u16::from_le_bytes(raw[0x06..0x08].try_into().unwrap());

    let mut encrypted: [u8; ENCRYPTED_LEN] = raw[0x08..0x08 + ENCRYPTED_LEN].try_into().unwrap();
    decrypt_blocks(checksum, &mut encrypted);
    let blocks = unshuffle_blocks(pid, &encrypted);

    let species = u16::from_le_bytes([blocks[0][0], blocks[0][1]]); // logical block 0, offset 0x00
    if pid == 0 && species == 0 {
        return None; // empty party slot
    }
    let level = blocks[3][0x1C]; // logical block 3, offset 0x1C - empirically confirmed live

    Some(PartyPokemon {
        species,
        level,
        hp: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decrypt_blocks_is_an_involution() {
        let mut data = [0u8; ENCRYPTED_LEN];
        for (i, b) in data.iter_mut().enumerate() {
            *b = (i * 37 + 11) as u8; // arbitrary non-trivial pattern
        }
        let original = data;
        decrypt_blocks(0xBEEF, &mut data);
        assert_ne!(data, original, "keystream should actually change the bytes");
        decrypt_blocks(0xBEEF, &mut data);
        assert_eq!(
            data, original,
            "applying the same keystream twice must restore the original"
        );
    }

    #[test]
    fn unshuffle_is_reversible_for_every_shift_value() {
        let mut physical = [0u8; ENCRYPTED_LEN];
        for (i, b) in physical.iter_mut().enumerate() {
            *b = i as u8;
        }
        for shift in 0..24u32 {
            let pid = shift << 0xD; // isolates this shift value
            let logical = unshuffle_blocks(pid, &physical);
            // Re-apply the same permutation to logical blocks and confirm we
            // can reconstruct the original physical layout.
            let order = BLOCK_ORDER[shift as usize];
            let mut rebuilt = [0u8; ENCRYPTED_LEN];
            for (physical_pos, &logical_idx) in order.iter().enumerate() {
                rebuilt[physical_pos * 32..physical_pos * 32 + 32]
                    .copy_from_slice(&logical[logical_idx as usize]);
            }
            assert_eq!(rebuilt, physical, "shift value {shift} did not round-trip");
        }
    }

    #[test]
    fn empty_slot_decodes_to_none() {
        let raw = [0u8; PARTY_LEN];
        assert_eq!(decrypt_party_pokemon(&raw), None);
    }

    #[test]
    fn wrong_length_returns_none() {
        assert_eq!(decrypt_party_pokemon(&[0u8; 10]), None);
    }

    #[test]
    fn decodes_a_real_captured_party_slot() {
        // Raw bytes captured live (2026-11-27) from White 2's actual party
        // RAM at 0x0221E42C: a level 5 Snivy, nicknamed "Snivy", OT "SAM".
        // This is ground truth, not a synthetic fixture - if this test ever
        // breaks, the decoder broke, not the data.
        #[rustfmt::skip]
        let raw: [u8; PARTY_LEN] = [
            0x99, 0x21, 0xa4, 0xb2, 0x00, 0x00, 0x5b, 0x2e, 0x7a, 0x02, 0x0a, 0x51, 0xa3, 0x52, 0x71, 0xea,
            0x16, 0x4b, 0xee, 0xc9, 0xe2, 0x31, 0xd1, 0x2b, 0xcb, 0x98, 0x3f, 0x07, 0xd9, 0x16, 0xa0, 0x27,
            0xc3, 0x81, 0xc5, 0xfa, 0x99, 0x50, 0x79, 0xa9, 0x83, 0xdc, 0x97, 0x3a, 0xb3, 0x4d, 0xb3, 0x44,
            0x15, 0xab, 0x7f, 0xf9, 0x78, 0xf6, 0x9d, 0x4d, 0xdb, 0x13, 0x05, 0xd4, 0x9e, 0x91, 0x8e, 0xf1,
            0xda, 0xea, 0x85, 0x3e, 0x66, 0xe4, 0x3a, 0xde, 0x24, 0x71, 0x46, 0x49, 0x4c, 0x31, 0xb9, 0xf5,
            0xa6, 0x28, 0xf7, 0x50, 0x2f, 0xb7, 0x1f, 0x73, 0x7e, 0x79, 0xb1, 0xa8, 0x22, 0x80, 0x07, 0xe4,
            0x66, 0x26, 0x27, 0x6d, 0xc5, 0x56, 0x70, 0x1a, 0x6e, 0x57, 0x30, 0x7c, 0xaf, 0x18, 0xfa, 0xdb,
            0xe4, 0xe4, 0xe3, 0x1c, 0xac, 0xb6, 0x24, 0xcf, 0xe1, 0x18, 0xdf, 0xcb, 0x93, 0xeb, 0xa9, 0x25,
            0x46, 0x76, 0x10, 0x81, 0xa8, 0x26, 0x88, 0xbf, 0x75, 0xe7, 0xd8, 0x1f, 0xdb, 0x10, 0xcb, 0x82,
            0x19, 0xdd, 0x51, 0x66, 0x81, 0xfb, 0x57, 0x20, 0xe3, 0x72, 0x1f, 0x51, 0xb2, 0x27, 0xf8, 0xfb,
            0xde, 0x1a, 0x23, 0x96, 0xf1, 0xa4, 0x48, 0x7f, 0xcb, 0xc1, 0xc1, 0x5a, 0x70, 0x2a, 0x96, 0x72,
            0xd1, 0x9f, 0x5a, 0xfe, 0x3d, 0x14, 0x31, 0x3f, 0xff, 0x9a, 0x5b, 0xf1, 0xe4, 0xb6, 0x15, 0xc0,
            0x38, 0x61, 0xaf, 0x78, 0x90, 0x32, 0xee, 0xc1, 0x6e, 0xcb, 0x16, 0xba, 0x3d, 0x45, 0xaf, 0x50,
            0x26, 0x56, 0x8b, 0xd6, 0x43, 0x46, 0x40, 0x32, 0x23, 0xd4, 0x87, 0xc0,
        ];
        let mon = decrypt_party_pokemon(&raw).expect("should decode a real Pokemon");
        assert_eq!(mon.species, 495, "495 is Snivy's national dex number");
        assert_eq!(mon.level, 5);
    }

    #[test]
    fn decodes_a_real_captured_enemy_slot_during_a_wild_battle() {
        // Raw bytes captured live (2026-11-27) from White 2's enemy-battle
        // struct (`white2_addresses::ENEMY_BASE`) partway through a real
        // wild encounter - a level 5 Nidorino, matching the player's own
        // level 5 lead. Same 220-byte format as a party slot (confirmed by
        // this decoding cleanly), captured a couple of poll ticks into the
        // battle rather than on the very first tick - the instant a battle
        // starts, this address briefly holds transient/leftover bytes that
        // are NOT yet the real struct (also tested below).
        #[rustfmt::skip]
        let raw: [u8; PARTY_LEN] = [
            0x88, 0xfd, 0xe1, 0x00, 0x00, 0x00, 0x50, 0x83, 0x4e, 0x08, 0x37, 0xf1, 0x3c, 0xd1, 0xd7, 0xe6,
            0xc7, 0xb8, 0x53, 0x27, 0xeb, 0x79, 0x5f, 0xe6, 0x0b, 0xf0, 0x6a, 0x2c, 0xfc, 0x18, 0x6e, 0x9a,
            0xc1, 0x74, 0x77, 0x82, 0xdf, 0xa0, 0xb7, 0x3e, 0xfd, 0xd0, 0x4d, 0x7e, 0x9e, 0xfd, 0x2d, 0x1d,
            0x1c, 0xe6, 0x0b, 0xa0, 0x6c, 0x47, 0x0d, 0x1e, 0xe9, 0x3b, 0x16, 0x76, 0xf2, 0x11, 0x44, 0xc8,
            0x8d, 0x1d, 0x3e, 0x39, 0x0f, 0x73, 0x0e, 0x30, 0x61, 0xde, 0x74, 0x13, 0xc7, 0x12, 0xdf, 0x19,
            0x35, 0xc8, 0x68, 0x97, 0x7b, 0x46, 0x85, 0x67, 0xc8, 0xa7, 0x4f, 0x2c, 0x5a, 0xab, 0x8d, 0x33,
            0x56, 0xe9, 0xe7, 0x75, 0x12, 0xf4, 0xe6, 0x3e, 0x87, 0x41, 0xb7, 0xe0, 0x4b, 0x20, 0x25, 0x94,
            0xa6, 0xe8, 0x9b, 0x2a, 0x82, 0xc2, 0xc7, 0x8a, 0x15, 0xd0, 0x7f, 0x1f, 0xf0, 0x6d, 0x5b, 0x73,
            0x5b, 0x4b, 0x6a, 0x1a, 0xfc, 0x54, 0x61, 0xd0, 0xa8, 0xda, 0xc3, 0xb8, 0xd4, 0xb3, 0xbc, 0xbe,
            0xe4, 0x9d, 0xa9, 0x84, 0x83, 0xce, 0x37, 0x37, 0x50, 0xd4, 0x1c, 0x16, 0x2c, 0x3e, 0xa8, 0x17,
            0xd5, 0x4e, 0xb0, 0xc8, 0xad, 0x00, 0x98, 0xde, 0x0f, 0xb2, 0x72, 0xdb, 0xfb, 0x6f, 0x26, 0x68,
            0xac, 0x5e, 0x54, 0x71, 0x11, 0xc3, 0xbf, 0x31, 0xf9, 0xc4, 0x34, 0xff, 0x26, 0xeb, 0x32, 0x25,
            0x92, 0xac, 0xd8, 0xde, 0x30, 0x56, 0x26, 0x30, 0x2e, 0x01, 0xcf, 0x67, 0x5f, 0x2c, 0x2c, 0xce,
            0x45, 0x5a, 0x71, 0x60, 0x0e, 0x68, 0xf2, 0xae, 0xe3, 0x62, 0x66, 0x7d,
        ];
        let mon = decrypt_party_pokemon(&raw).expect("should decode a real enemy Pokemon");
        assert_eq!(mon.species, 33, "33 is Nidorino's national dex number");
        assert_eq!(mon.level, 5);
    }

    #[test]
    fn transient_battle_start_garbage_does_not_false_positive() {
        // Raw bytes captured live (2026-11-27) at the exact poll tick a
        // *different* wild battle's ENEMY_BASE first read nonzero - not yet
        // the settled encrypted struct (confirmed by the pattern: the same
        // ~107-byte chunk repeated twice back-to-back, which real encrypted
        // data wouldn't do). A battle-detection poll loop will see bytes
        // like this on whatever tick it happens to land on the transition,
        // so decrypt_party_pokemon must not mistake it for a real Pokemon.
        #[rustfmt::skip]
        let raw: [u8; PARTY_LEN] = [
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7e, 0xe9, 0x71, 0x52, 0xb0, 0x31,
            0x42, 0x8e, 0xcc, 0xe2, 0xc5, 0xaf, 0xdb, 0x67, 0x33, 0xfc, 0x2c, 0xef, 0x5e, 0xfc, 0xc5, 0xca,
            0xd6, 0xeb, 0x3d, 0x99, 0xbc, 0x7a, 0xa7, 0xcb, 0xd6, 0x5d, 0x78, 0x91, 0xa6, 0x27, 0x8d, 0x61,
            0x92, 0x16, 0xb8, 0xcf, 0x5d, 0x37, 0x80, 0x30, 0x7c, 0x40, 0xfb, 0x48, 0x13, 0x32, 0xe7, 0xfe,
            0xa3, 0xdf, 0x69, 0x3d, 0x9e, 0x63, 0x29, 0x1d, 0x8d, 0xea, 0x96, 0x62, 0x68, 0x92, 0x97, 0xa3,
            0x49, 0x1c, 0x03, 0x6e, 0xaa, 0x31, 0x89, 0xaa, 0xc5, 0xd3, 0xea, 0xc3, 0xd9, 0x82, 0xc6, 0xe0,
            0x5c, 0x94, 0x3b, 0x4e, 0x5f, 0x5a, 0x28, 0x24, 0xb3, 0xfb, 0xe1, 0xbf, 0x8e, 0x7b, 0x7f, 0x00,
            0xc4, 0x40, 0x48, 0xc8, 0xd1, 0xbf, 0xb6, 0x38, 0x3b, 0x90, 0x23, 0xfb, 0x23, 0x7d, 0x34, 0xbe,
            0x00, 0xda, 0x6a, 0x70, 0xc5, 0xdf, 0x84, 0xba, 0x00, 0x00, 0x7e, 0xe9, 0x71, 0x52, 0xb0, 0x31,
            0x42, 0x8e, 0xcc, 0xe2, 0xc5, 0xaf, 0xdb, 0x67, 0x33, 0xfc, 0x2c, 0xef, 0x5e, 0xfc, 0xc5, 0xca,
            0xd6, 0xeb, 0x3d, 0x99, 0xbc, 0x7a, 0xa7, 0xcb, 0xd6, 0x5d, 0x78, 0x91, 0xa6, 0x27, 0x8d, 0x61,
            0x92, 0x16, 0xb8, 0xcf, 0x5d, 0x37, 0x80, 0x30, 0x7c, 0x40, 0xfb, 0x48, 0x13, 0x32, 0xe7, 0xfe,
            0xa3, 0xdf, 0x69, 0x3d, 0x9e, 0x63, 0x29, 0x1d, 0x8d, 0xea, 0x96, 0x62, 0x68, 0x92, 0x97, 0xa3,
            0x49, 0x1c, 0x03, 0x6e, 0xaa, 0x31, 0x89, 0xaa, 0xc5, 0xd3, 0xea, 0xc3,
        ];
        assert_eq!(decrypt_party_pokemon(&raw), None);
    }
}
