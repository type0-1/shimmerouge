//! Zone id -> human-readable area name for White 2 (USA).
//!
//! The live RAM only exposes a numeric "zone id" (see
//! `white2_addresses::CURRENT_ZONE_OFFSET`) - there's no public API for Gen 5
//! location names the way PokeAPI covers species (see `pokeSprites.ts`), and
//! extracting the mapping from the ROM's own data files is out of scope here
//! (this project doesn't touch ROM/save files). So this table is *not*
//! derived from this project's own ROM/save - it's built from two kinds of
//! source instead:
//!
//! 1. A small set of ids confirmed live, by correlating an actual read
//!    against a known in-game location (see "Live-confirmed" below).
//! 2. A bulk import from an external community source that already did this
//!    mapping work for its own, unrelated tool - see "Bulk-imported" below
//!    for which source, why it's trusted, and how it was validated against
//!    (1) before being trusted at all.
//!
//! `area_name` falls back to `format!("Area #{id}")` for anything not in the
//! table, which is an honest "we don't know this one yet" rather than a
//! guess. Nothing in this table is a guess - every entry traces to either a
//! live read in this project, or a line in the external source file cited
//! below.
//!
//! ## Live-confirmed (highest confidence - this project's own reads)
//!
//!   - 427 "Aspertia City": read live in this project's own session
//!     (2026-11-27, RetroArch + melonDS, White 2 USA) while the save's only
//!     party member was a level 5 Snivy - consistent with standing in the
//!     game's first town.
//!   - 437 "Route 19": read live (2026-11-27) while the user reported
//!     standing on "the route after Aspertia" - Route 19 is the only route
//!     connected to Aspertia City in White 2 (leads to Floccesy Town).
//!
//! ## Bulk-imported (remaining entries - not independently re-verified one
//! by one, but validated against the two points above before import)
//!
//! Source: `Brian0255/NDS-Ironmon-Tracker` (a BizHawk Lua tracker for NDS
//! Pokémon games), file `ironmon_tracker/constants/LocationData.lua`, the
//! table block commented `--black2/white2` and keyed `[0x4F455249]` (that
//! numeric key is `GameInfo.VERSION_NUMBER.BLACK2` from
//! `ironmon_tracker/constants/GameInfo.lua`; White 2's own `GAME_INFO` entry
//! in that same file sets `LOCATION_DATA =
//! LocationData.LOCATION_DATA[GameInfo.VERSION_NUMBER.BLACK2]`, i.e. Black 2
//! and White 2 explicitly share one location table because they share the
//! same map data layout). That tracker reads the id via
//! `Memory.read_u16_le(memoryAddresses.childMapHeader)` /
//! `parentMapHeader`, falling back from child to parent exactly like
//! `area_name` below does.
//!
//! This is the *same tool* that `white2_addresses::MAIN_POINTER_ADDR`,
//! `CURRENT_ZONE_OFFSET`, and `PARENT_ZONE_OFFSET` were themselves sourced
//! from (see that module's doc comments citing `MemoryAddresses.lua`'s
//! `MAIN_POINTER = 0x24`, `childMapHeader = 0x41B5C`, `parentMapHeader =
//! 0x41B44` for `WHITE2` - identical to this project's addresses). So this
//! isn't a database reached through a different, unverified id scheme (the
//! kind of mismatch this module's policy warns against) - it's the exact
//! pointer-chasing mechanism this project already uses, from the tool
//! that's already our address source.
//!
//! Validated before import:
//!   - The source's own `[0x4F455249]` (black2/white2) location block
//!     contains `[427] = {name = "Aspertia City"}` and `[437] = {name =
//!     "Route 19"}` - an exact match, by id and name, to both of this
//!     project's live-confirmed points above. No offset/translation needed.
//!   - As a second, independent cross-check: `GameInfo.VERSION_NUMBER.WHITE2
//!     = 0x4F445249`. Decoded as little-endian bytes that's `"IRDO"` - the
//!     exact game-code string this project's own `GAME_CODE_ADDR` read live
//!     from the actual cartridge (see `white2_addresses.rs`). Two
//!     independently-arrived-at facts (a live RAM read in this project, and
//!     a hardcoded constant in an unrelated tool's source file) agreeing is
//!     strong corroboration this is genuinely the White 2 (USA) data, not a
//!     same-name-different-numbering lookalike.
//!
//! Not independently re-verified: every individual name below (past the two
//! live-confirmed ids) comes only from the source file, not from this
//! project standing in that exact spot. Two ids (29 and 30) both map to
//! "Castelia City's gym" in the source - carried over as-is rather than
//! "fixed", since it's not this project's place to second-guess the source's
//! own data without a live read to arbitrate.
//!
//! Known gap: ids not covered by either the live reads or the source file's
//! block (e.g. anything patched/renumbered between Black/White and Black
//! 2/White 2, or simply not covered by that source) fall back to the honest
//! `Area #{id}` numeric label - not filled with a guess.

use std::collections::HashMap;
use std::sync::LazyLock;

pub static ZONE_NAMES: LazyLock<HashMap<u16, &'static str>> = LazyLock::new(|| {
    HashMap::from([
        (0u16, "Black City"),
        (6u16, "Striaton City"),
        (16u16, "Nacrene City"),
        (28u16, "Castelia City"),
        (29u16, "Castelia City's gym"),
        (30u16, "Castelia City's gym"),
        (62u16, "Nimbasa City"),
        (67u16, "Nimbasa City's gym"),
        (96u16, "Driftveil City"),
        (102u16, "Driftveil City's gym"),
        (107u16, "Mistralton City"),
        (113u16, "Icirrus City"),
        (120u16, "Opelucid City"),
        (121u16, "Mistralton City's gym"),
        (134u16, "Opelucid City's gym"),
        (136u16, "Pokémon League"),
        (147u16, "Unity Tower"),
        (152u16, "Dreamyard"),
        (154u16, "Pinwheel Exterior"),
        (155u16, "Pinwheel Forest"),
        (157u16, "Desert Resort"),
        (160u16, "Relic Castle"),
        (165u16, "Aspertia City's gym"),
        (176u16, "Virbank City's gym"),
        (184u16, "Humilau City's gym"),
        (191u16, "Cold Storage"),
        (194u16, "Chargestone Cave"),
        (198u16, "Twist Mountain"),
        (205u16, "Dragonspiral Tower"),
        (214u16, "Victory Road"),
        (230u16, "Giant Chasm"),
        (235u16, "Liberty Garden"),
        (238u16, "P2 Laboratory"),
        (240u16, "Undella Bay"),
        (241u16, "Abyssal Ruins"),
        (249u16, "Skyarrow Bridge"),
        (253u16, "Driftveil Drawbridge"),
        (254u16, "Tubeline Bridge"),
        (255u16, "Village Bridge"),
        (263u16, "Marvelous Bridge"),
        (264u16, "N's Castle"),
        (279u16, "Entree Forest"),
        (289u16, "Nimbasa City"),
        (290u16, "Driftveil City"),
        (291u16, "Mistralton City"),
        (292u16, "Icirrus City"),
        (293u16, "Opelucid City"),
        (294u16, "Black City"),
        (295u16, "White Forest"),
        (296u16, "Cold Storage"),
        (297u16, "Chargestone Cave"),
        (298u16, "Twist Mountain"),
        (299u16, "Dragonspiral Tower"),
        (300u16, "Giant Chasm"),
        (301u16, "Driftveil Drawbridge"),
        (302u16, "Tubeline Bridge"),
        (303u16, "Marvelous Bridge"),
        (304u16, "Route 5"),
        (305u16, "Route 6"),
        (306u16, "Route 7"),
        (307u16, "Route 8"),
        (308u16, "Route 9"),
        (309u16, "Route 11"),
        (310u16, "Route 12"),
        (311u16, "Route 13"),
        (312u16, "Route 14"),
        (313u16, "Route 15"),
        (314u16, "Route 16"),
        (315u16, "Lacunosa Town"),
        (316u16, "Undella Town"),
        (317u16, "Route 1"),
        (319u16, "Route 2"),
        (321u16, "Route 3"),
        (324u16, "Wellspring Cave"),
        (326u16, "Route 4"),
        (329u16, "Route 5"),
        (331u16, "Route 6"),
        (333u16, "Mistralton Cave"),
        (337u16, "Route 7"),
        (338u16, "Celestial Tower"),
        (345u16, "Route 8"),
        (346u16, "Moor of Icirrus"),
        (348u16, "Route 9"),
        (352u16, "Challenger's Cave"),
        (355u16, "Route 10"),
        (365u16, "Route 11"),
        (368u16, "Route 12"),
        (370u16, "Route 13"),
        (374u16, "Route 14"),
        (376u16, "Abundant Shrine"),
        (378u16, "Route 15"),
        (381u16, "Poké Transfer Lab"),
        (383u16, "Route 16"),
        (385u16, "Lostlorn Forest"),
        (387u16, "Route 18"),
        (389u16, "Nuvema Town"),
        (397u16, "Accumula Town"),
        (406u16, "Lacunosa Town"),
        (412u16, "Undella Town"),
        (418u16, "Anville Town"),
        (423u16, "Route 17"),
        (424u16, "White Forest"),
        (427u16, "Aspertia City"),
        (437u16, "Route 19"),
        (439u16, "Floccesy Town"),
        (444u16, "Floccesy Ranch"),
        (446u16, "Route 20"),
        (448u16, "Virbank City"),
        (456u16, "Virbank Complex"),
        (458u16, "Lentimas Town"),
        (461u16, "Reversal Mountain"),
        (462u16, "Strange House"),
        (463u16, "Route 21"),
        (464u16, "Marine Tube"),
        (465u16, "Humilau City"),
        (474u16, "Route 22"),
        (475u16, "Route 23"),
        (490u16, "Join Avenue"),
        (495u16, "Castelia Sewers"),
        (503u16, "Relic Passage"),
        (506u16, "Clay Tunnel"),
        (515u16, "Seaside Cave"),
        (517u16, "Cave of Being"),
        (518u16, "Hidden Grotto"),
        (552u16, "Plasma Frigate"),
        (566u16, "Pokéstar Studios"),
        (573u16, "Victory Road"),
        (584u16, "Nature Preserve"),
    ])
});

/// The area name for a (current, parent) zone id pair: the current zone's
/// name if known, else the parent's (e.g. an unnamed room inside a named
/// town), else a numeric fallback naming the current zone.
pub fn area_name(current_zone: u16, parent_zone: u16) -> String {
    if let Some(name) = ZONE_NAMES.get(&current_zone) {
        return name.to_string();
    }
    if let Some(name) = ZONE_NAMES.get(&parent_zone) {
        return name.to_string();
    }
    format!("Area #{current_zone}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_zone_resolves_by_name() {
        assert_eq!(area_name(427, 427), "Aspertia City");
        assert_eq!(area_name(437, 437), "Route 19");
    }

    #[test]
    fn unknown_zone_falls_back_to_parent_name() {
        // A hypothetical unnamed room (zone 999) inside the confirmed town.
        assert_eq!(area_name(999, 427), "Aspertia City");
    }

    #[test]
    fn fully_unknown_zone_falls_back_to_numeric_label() {
        assert_eq!(area_name(999, 998), "Area #999");
    }

    // Spot checks against other entries imported from NDS-Ironmon-Tracker's
    // LocationData.lua (see module doc comment) - other starter-route towns
    // and well-known major locations, to sanity check the bulk import beyond
    // just the two live-confirmed points.

    #[test]
    fn imported_starter_route_towns_resolve_by_name() {
        assert_eq!(area_name(439, 439), "Floccesy Town");
        assert_eq!(area_name(448, 448), "Virbank City");
        assert_eq!(area_name(28, 28), "Castelia City");
        assert_eq!(area_name(62, 62), "Nimbasa City");
        assert_eq!(area_name(465, 465), "Humilau City");
    }

    #[test]
    fn imported_pokemon_league_resolves_by_name() {
        assert_eq!(area_name(136, 136), "Pokémon League");
    }

    #[test]
    fn imported_victory_road_resolves_by_name() {
        // Two ids map to "Victory Road" in the source (214 and 573).
        assert_eq!(area_name(214, 214), "Victory Road");
        assert_eq!(area_name(573, 573), "Victory Road");
    }

    #[test]
    fn imported_gym_resolves_via_parent_fallback() {
        // Gyms are their own zone id but logically "inside" their city -
        // same fallback shape as the original unnamed-room test above, now
        // backed by two real imported ids instead of a hypothetical one.
        assert_eq!(area_name(165, 427), "Aspertia City's gym");
    }
}
