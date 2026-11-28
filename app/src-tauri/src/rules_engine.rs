//! The variant-roll rules engine: weighted probability rolls for wild
//! encounters, per PROJECT_BRIEF.md §3.1's variant tier table and §5's V1
//! guidance. Pure logic - no RAM/live-game dependency, fully unit-testable
//! without RetroArch running at all.
//!
//! This is distinct from `mock::weighted_tier()`, which drives only the
//! debug-trigger preview button and uses made-up percentages for quick UI
//! iteration. This module is the real thing: actual documented odds, used by
//! `live_driver` once a real wild encounter is detected.
//!
//! ## The math
//! Each tier has an independent "1 in N" chance, taken directly from the
//! brief (and kept consistent with `VariantTier::odds_label()` in
//! `types.rs` - see the `odds_match_display_labels` test, which fails loudly
//! if the two ever diverge). A roll draws one uniform `f64` in `[0, 1)` and
//! walks the table from rarest to most common tier, each claiming its own
//! non-overlapping `1/N` slice of the number line:
//!
//! ```text
//! 0                                                                        1
//! |--Void--|--Fossil-touched--|--Prismatic--|--Eclipsed--|--Stormborn--|--Dewkissed--|-------- None (everything else) --------|
//! ```
//!
//! Checking rarest-first means each tier keeps its own exact `1/N`
//! probability (no band "steals" width from a rarer one further down the
//! line) - landing in the first slice you reach wins outright.
//!
//! ## Test odds
//! The brief's V1 steps call for "test odds, e.g. 1 in 3, so it's quick to
//! see" during development. Rather than hand-rolling a second, divergent
//! copy of this logic with arbitrary percentages, `OddsTable` is a plain
//! parameter: `OddsTable::production()` carries the real rare odds,
//! `OddsTable::fast_test()` is the exact same ratios scaled down by a
//! constant factor so Dewkissed lands at 1-in-3 and everything rarer is
//! still proportionally rarer. Both run through the identical `roll_tier`.

use rand::Rng;

use crate::types::VariantTier;

/// A swappable odds table: `(tier, one_in_n)` pairs. `VariantTier::None` is
/// never an entry here - it's simply what you get when the roll falls
/// through every tier's slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OddsTable {
    entries: Vec<(VariantTier, u64)>,
}

impl OddsTable {
    /// Build a custom table, e.g. for a route event that boosts odds
    /// ("Haunted grass", golden runs) without touching the production table.
    pub fn new(entries: Vec<(VariantTier, u64)>) -> Self {
        OddsTable { entries }
    }

    /// The baseline production odds from PROJECT_BRIEF.md §3.1, matching
    /// `VariantTier::odds_label()` exactly.
    pub fn production() -> Self {
        OddsTable::new(vec![
            (VariantTier::Dewkissed, 125),
            (VariantTier::Stormborn, 625),
            (VariantTier::Eclipsed, 3_125),
            (VariantTier::Prismatic, 6_250),
            (VariantTier::FossilTouched, 12_500),
            (VariantTier::Void, 62_500),
        ])
    }

    /// Dev-testing odds per the brief's V1 step 4 ("e.g. 1 in 3, so it's
    /// quick to see"). Every tier's denominator is `production()`'s divided
    /// by the same factor (here, roughly 66.67, chosen so Dewkissed lands
    /// exactly on "1 in 3"), so relative rarity ordering is preserved -
    /// Void is still 500x rarer than Dewkissed, just fast enough to actually
    /// observe in a dev session instead of waiting on a 1-in-100,000 grind.
    pub fn fast_test() -> Self {
        OddsTable::new(vec![
            (VariantTier::Dewkissed, 3),
            (VariantTier::Stormborn, 15),
            (VariantTier::Eclipsed, 75),
            (VariantTier::Prismatic, 150),
            (VariantTier::FossilTouched, 300),
            (VariantTier::Void, 1_500),
        ])
    }

    /// Entries sorted rarest-first (largest N = smallest probability), which
    /// is the order `roll_tier`/`pick_tier` need to carve non-overlapping
    /// slices starting from the thinnest one.
    fn rarest_first(&self) -> Vec<(VariantTier, u64)> {
        let mut sorted = self.entries.clone();
        sorted.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        sorted
    }
}

/// Resolves a single draw value in `[0, 1)` against the odds table. Pure and
/// deterministic given its inputs - no RNG involved - so exact boundary
/// behaviour (e.g. "does a draw of precisely 0.0 hit the rarest tier") is
/// directly testable without hunting for a lucky seed.
pub fn pick_tier(draw: f64, table: &OddsTable) -> VariantTier {
    let mut cumulative = 0.0_f64;
    for (tier, n) in table.rarest_first() {
        if n == 0 {
            continue; // guard against a malformed custom table (division by zero)
        }
        cumulative += 1.0 / n as f64;
        if draw < cumulative {
            return tier;
        }
    }
    VariantTier::None
}

/// Rolls a variant tier using the given RNG and odds table. `rng` is any
/// `rand::Rng` implementor, so production code can pass `rand::rng()` while
/// tests pass a seeded `rand::rngs::StdRng` for reproducibility.
pub fn roll_tier<R: Rng + ?Sized>(rng: &mut R, table: &OddsTable) -> VariantTier {
    let draw: f64 = rng.random();
    pick_tier(draw, table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    /// Cross-checks this module's production odds against
    /// `VariantTier::odds_label()` so the two can never silently diverge -
    /// per the task brief, these numbers must stay in sync.
    #[test]
    fn production_odds_match_display_labels() {
        let table = OddsTable::production();
        for (tier, n) in table.entries {
            let expected = format!("1 in {}", format_with_commas(n));
            assert_eq!(
                tier.odds_label(),
                expected,
                "production odds for {:?} diverge from its odds_label()",
                tier
            );
        }
    }

    #[test]
    fn production_odds_are_about_one_percent_overall() {
        let total: f64 = OddsTable::production()
            .entries
            .iter()
            .map(|(_, n)| 1.0 / *n as f64)
            .sum();
        assert!((total - 0.01).abs() < 0.0002, "got {total:.6}");
    }

    fn format_with_commas(n: u64) -> String {
        let digits = n.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        out.chars().rev().collect()
    }

    /// Pure boundary test: a draw of exactly 0.0 must land in the very first
    /// (rarest) slice, Void - this is the "a roll that should definitely hit
    /// the rarest tier" edge case, made deterministic by using an explicit
    /// draw value instead of searching for a lucky seed.
    #[test]
    fn draw_of_zero_hits_the_rarest_tier() {
        let table = OddsTable::production();
        assert_eq!(pick_tier(0.0, &table), VariantTier::Void);
    }

    /// Pure boundary test: a draw comfortably above the sum of every tier's
    /// slice (the total variant chance is about 1.02%) must fall through to
    /// no variant at all - "a roll that should definitely miss everything."
    #[test]
    fn draw_above_every_slice_misses_everything() {
        let table = OddsTable::production();
        let total: f64 = table.entries.iter().map(|&(_, n)| 1.0 / n as f64).sum();
        assert!(
            total < 0.02,
            "sanity check: total variant chance should be under 2%"
        );
        assert_eq!(pick_tier(0.5, &table), VariantTier::None);
    }

    /// A draw landing exactly on a slice boundary belongs to the next
    /// (more common) slice, since `pick_tier` uses a strict `<` comparison -
    /// guards against an off-by-one in the cumulative sum.
    #[test]
    fn draw_on_a_boundary_belongs_to_the_next_slice() {
        let table = OddsTable::new(vec![(VariantTier::Void, 100), (VariantTier::Dewkissed, 10)]);
        // Void's slice is [0, 0.01); exactly 0.01 should miss it and fall
        // into Dewkissed's [0.01, 0.11) instead.
        assert_eq!(pick_tier(0.01, &table), VariantTier::Dewkissed);
    }

    /// Same seed, same sequence of rolls, every time - the whole point of
    /// taking an injectable RNG instead of calling `rand::rng()` directly.
    #[test]
    fn seeded_rolls_are_reproducible() {
        let table = OddsTable::fast_test();
        let roll_sequence = |seed: u64| -> Vec<VariantTier> {
            let mut rng = StdRng::seed_from_u64(seed);
            (0..500).map(|_| roll_tier(&mut rng, &table)).collect()
        };
        assert_eq!(roll_sequence(42), roll_sequence(42));
        // Different seeds are not required to differ, but in practice a
        // 500-roll sequence matching by chance is astronomically unlikely,
        // which is a useful sanity check that the seed is actually wired in.
        assert_ne!(roll_sequence(42), roll_sequence(1337));
    }

    /// Rarer tiers must roll less often than more common ones over many
    /// trials, for both the production odds and the fast-test odds (which
    /// are the same ratios, just scaled). Uses a fixed seed so the test
    /// itself is not flaky - the same seed always produces the same tally.
    #[test]
    fn rarer_tiers_roll_less_often_over_many_trials_production() {
        assert_relative_ordering_holds(&OddsTable::production(), 2_000_000, 7);
    }

    #[test]
    fn rarer_tiers_roll_less_often_over_many_trials_fast_test() {
        assert_relative_ordering_holds(&OddsTable::fast_test(), 200_000, 99);
    }

    fn assert_relative_ordering_holds(table: &OddsTable, trials: u32, seed: u64) {
        use std::collections::HashMap;
        let mut rng = StdRng::seed_from_u64(seed);
        let mut counts: HashMap<VariantTier, u32> = HashMap::new();
        for _ in 0..trials {
            *counts.entry(roll_tier(&mut rng, table)).or_insert(0) += 1;
        }

        // Rarest-first order from the table; each should have a count <=
        // the next tier up (more common). None is excluded - it's expected
        // to dominate every other tier by a wide margin.
        let ordered_rarest_first = table.rarest_first();
        let mut previous_count: Option<u32> = None;
        for (tier, _) in ordered_rarest_first {
            let count = *counts.get(&tier).unwrap_or(&0);
            if let Some(prev) = previous_count {
                assert!(
                    count >= prev,
                    "expected {:?} (count {}) to roll at least as often as the next-rarer tier (count {}) over {} trials",
                    tier,
                    count,
                    prev,
                    trials
                );
            }
            previous_count = Some(count);
        }
    }

    /// An odds table with a zero denominator must not panic (division by
    /// zero) - it should simply be skipped as if that tier weren't present.
    #[test]
    fn zero_denominator_entry_does_not_panic() {
        let table = OddsTable::new(vec![(VariantTier::Void, 0), (VariantTier::Dewkissed, 2)]);
        // Should just behave as if only Dewkissed (1-in-2) were present.
        assert_eq!(pick_tier(0.0, &table), VariantTier::Dewkissed);
        assert_eq!(pick_tier(0.9, &table), VariantTier::None);
    }
}
