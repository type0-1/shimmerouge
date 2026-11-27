import type { VariantTier } from "$lib/types";

export interface TierInfo {
  label: string;
  cssClass: string; // matches `.tier-<x>` in theme.css
  color: string; // representative hex, for one-off inline use (charts, text)
  blurb: string; // short flavor text for reveal cards / vault
}

export const TIER_INFO: Record<VariantTier, TierInfo> = {
  none: {
    label: "Normal",
    cssClass: "",
    color: "#8a8a99",
    blurb: "No variant roll.",
  },
  dewkissed: {
    label: "Dewkissed",
    cssClass: "tier-dewkissed",
    color: "#ffc9e8",
    blurb: "Soft pastel colours, still dew-damp.",
  },
  stormborn: {
    label: "Stormborn",
    cssClass: "tier-stormborn",
    color: "#4fd2ff",
    blurb: "Electric blues, crackling with static.",
  },
  eclipsed: {
    label: "Eclipsed",
    cssClass: "tier-eclipsed",
    color: "#d9b45a",
    blurb: "Near-black, rimmed in gold.",
  },
  prismatic: {
    label: "Prismatic",
    cssClass: "tier-prismatic",
    color: "#ff6ad5",
    blurb: "Every colour at once, endlessly cycling.",
  },
  fossil_touched: {
    label: "Fossil-touched",
    cssClass: "tier-fossil_touched",
    color: "#b6a383",
    blurb: "Sepia and stone. Impossibly still.",
  },
  void: {
    label: "Void",
    cssClass: "tier-void",
    color: "#8b5cf6",
    blurb: "A tear in the palette. Barely there.",
  },
};

export function tierInfo(tier: VariantTier): TierInfo {
  return TIER_INFO[tier] ?? TIER_INFO.none;
}
