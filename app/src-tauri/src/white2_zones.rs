//! Zone id -> human-readable area name for White 2 (USA).
//!
//! The live RAM only exposes a numeric "zone id" (see
//! `white2_addresses::CURRENT_ZONE_OFFSET`) - there's no public API for Gen 5
//! location names the way PokeAPI covers species (see `pokeSprites.ts`), and
//! extracting the mapping from the ROM's own data files is out of scope here
//! (this project doesn't touch ROM/save files). So this table is built up one
//! confirmed id at a time, by correlating a live read against a known
//! in-game location, rather than from a derived/complete source.
//!
//! Only list an id here once it's actually been confirmed - either live
//! (stood in that spot, read the id) or by exact match against an
//! independent source's own live B2W2 session. `area_name` falls back to
//! `format!("Area #{id}")` for anything not yet in the table, which is an
//! honest "we don't know this one yet" rather than a guess.
//!
//! Confirmed so far:
//!   - 427 "Aspertia City": read live in this project's own session
//!     (2026-11-27, RetroArch + melonDS, White 2 USA) while the save's only
//!     party member was a level 5 Snivy - consistent with standing in the
//!     game's first town. Cross-checked against NDS-Ironmon-Tracker-derived
//!     research (an unrelated project's live B2W2 session) that recorded the
//!     same id for the same place.
//!   - 437 "Route 19": read live (2026-11-27) while the user reported
//!     standing on "the route after Aspertia" - Route 19 is the only route
//!     connected to Aspertia City in White 2 (leads to Floccesy Town).

use std::collections::HashMap;
use std::sync::LazyLock;

pub static ZONE_NAMES: LazyLock<HashMap<u16, &'static str>> =
    LazyLock::new(|| HashMap::from([(427u16, "Aspertia City"), (437u16, "Route 19")]));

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
}
