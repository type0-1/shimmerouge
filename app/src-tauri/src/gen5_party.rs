//! Decryption for Generation 4/5 party Pokémon data (White 2 reuses the same
//! structure as Gen 4). This is well-documented by the ROM-hacking community
//! (Bulbapedia "Pokémon data structure in Generation IV", PKHeX, and many
//! other independent tools agree on this layout) but has NOT yet been
//! validated against a real live dump from this project - do that once the
//! memory-bridge pointer-hunt finds an address to read actual party bytes
//! from, and fix any field offset that turns out to be wrong.
//!
//! Layout of the 236-byte party-only structure:
//!   0x00..0x04  Personality Value (PID, u32 LE)
//!   0x04..0x06  unused/padding
//!   0x06..0x08  Checksum (u16 LE) - seeds the block decryption
//!   0x08..0x88  4 encrypted blocks of 32 bytes (A/B/C/D), physically stored
//!               in an order permuted by `(PID >> 0xD) % 24`
//!   0x88..0xEC  Unencrypted party-only stats (status, level, current/max HP,
//!               stats) - confidence on the *exact* sub-offsets here is lower
//!               than the encrypted-block algorithm; flagged per-field below.

const ENCRYPTED_LEN: usize = 128; // 4 blocks x 32 bytes
const PARTY_LEN: usize = 236;

/// Which logical block (0=Growth, 1=Attacks, 2=EVs&Condition, 3=Misc) sits at
/// each physical position, indexed by `(PID >> 0xD) % 24`. Standard table used
/// identically across essentially every Gen 4/5 save/RAM tool.
const BLOCK_ORDER: [[u8; 4]; 24] = [
    [0, 1, 2, 3], [0, 1, 3, 2], [0, 2, 1, 3], [0, 2, 3, 1], [0, 3, 1, 2], [0, 3, 2, 1],
    [1, 0, 2, 3], [1, 0, 3, 2], [1, 2, 0, 3], [1, 2, 3, 0], [1, 3, 0, 2], [1, 3, 2, 0],
    [2, 0, 1, 3], [2, 0, 3, 1], [2, 1, 0, 3], [2, 1, 3, 0], [2, 3, 0, 1], [2, 3, 1, 0],
    [3, 0, 1, 2], [3, 0, 2, 1], [3, 1, 0, 2], [3, 1, 2, 0], [3, 2, 0, 1], [3, 2, 1, 0],
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyPokemon {
    pub species: u16,
    pub level: u8,
    pub hp_current: u16,
    pub hp_max: u16,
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

/// Decrypts a 236-byte party-only Pokémon structure. Returns `None` if `raw`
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

    let species = u16::from_le_bytes([blocks[0][0], blocks[0][1]]); // Growth block, offset 0x00
    if pid == 0 && species == 0 {
        return None; // empty party slot
    }

    // Unencrypted party-only footer, starting at 0x88. Field offsets here
    // (status 0x88, level 0x8C, current/max HP 0x8E/0x90) are carried over
    // from Gen 4 documentation - verify against a real dump before trusting
    // them for White 2 specifically.
    let footer = &raw[0x88..PARTY_LEN];
    let level = footer[0x8C - 0x88];
    let hp_current = u16::from_le_bytes([footer[0x8E - 0x88], footer[0x8F - 0x88]]);
    let hp_max = u16::from_le_bytes([footer[0x90 - 0x88], footer[0x91 - 0x88]]);

    Some(PartyPokemon { species, level, hp_current, hp_max })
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
        assert_eq!(data, original, "applying the same keystream twice must restore the original");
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
}
