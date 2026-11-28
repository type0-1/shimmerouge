// Mirrors docs/EVENT_CONTRACT.md exactly. Do not invent new shapes here -
// if something is missing, it belongs in the contract first.

export type VariantTier =
  | "none"
  | "dewkissed"
  | "stormborn"
  | "eclipsed"
  | "prismatic"
  | "fossil_touched"
  | "void";

export interface RunState {
  runNumber: number;
  mode: "classic" | "chaos" | "custom";
  source: "none" | "retroarch" | "embedded";
  started: boolean;
  heatLevel: number;
  timerSeconds: number;
  currency: number;
  isGoldenRun: boolean;
  /** Whether the current source can read the game. `source` identifies it;
   * the timer advances only for a started run while this is true. */
  connected: boolean;
}

export interface TeamSlot {
  slotIndex: number; // 0-5
  species: string | null; // null = empty slot
  nickname?: string;
  level: number;
  hpCurrent: number;
  hpMax: number;
  status: "alive" | "dead" | "empty";
  variantTier: VariantTier;
}

export interface Card {
  id: string;
  name: string;
  description: string;
  rarity: "common" | "rare" | "legendary" | "golden";
  kind: "blessing" | "curse" | "gamble";
}

export interface ActiveRules {
  draftedCards: Card[];
  levelCap: number;
  strikes: number;
}

export interface RouteEvent {
  name: string; // e.g. "Haunted grass"
  description: string; // e.g. "variant odds x3, wild +5 levels"
}

export interface AreaState {
  areaName: string;
  encounterUsed: boolean;
  activeEvent: RouteEvent | null;
}

export interface LogEntry {
  timestamp: string; // ISO 8601
  message: string;
  kind: "catch" | "badge" | "death" | "event" | "info";
}

export interface VariantReveal {
  tier: VariantTier;
  odds: string; // e.g. "1 in 10,000"
  species: string;
  slotIndex: number; // which team slot it's headed for, if caught
}

export interface DraftChoice {
  cards: [Card, Card, Card] | [Card, Card, Card, Card]; // 4 on golden runs
}

export interface RuleWarning {
  message: string;
  severity: "notice" | "freeze";
}

export interface RunSummary {
  finalTeam: TeamSlot[];
  highlights: LogEntry[];
  currencyEarned: number;
  vaultCard: {
    runNumber: number;
    bordered: "normal" | "gold" | "cracked";
  };
}

export interface VaultData {
  variantsFound: { tier: VariantTier; species: string; foundAt: string }[];
  runCards: RunSummary["vaultCard"][];
  unlocks: { id: string; name: string; cost: number; unlocked: boolean }[];
  records: { rarestFind: string; luckiestRun: string; longestDryStreak: string };
}

export const VARIANT_TIERS: VariantTier[] = [
  "dewkissed",
  "stormborn",
  "eclipsed",
  "prismatic",
  "fossil_touched",
  "void",
];

export const TIER_LABELS: Record<VariantTier, string> = {
  none: "Normal",
  dewkissed: "Dewkissed",
  stormborn: "Stormborn",
  eclipsed: "Eclipsed",
  prismatic: "Prismatic",
  fossil_touched: "Fossil-touched",
  void: "Void",
};
