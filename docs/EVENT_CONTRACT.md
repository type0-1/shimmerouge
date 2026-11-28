# Shimmerogue Event Contract (draft v0.1)

Status: **draft; run setup/start state is connected, gameplay rule enforcement is still in progress**. This is the interface between the Rust backend (game adapter + rules engine, running inside the Tauri app) and the web frontend (docked panel + Vault window). See `PROJECT_BRIEF.md` §4 for the lower-level adapter events (`battle_started`, `wild_encounter(species)`, `fainted(slot)`, `badge_earned(n)`, `area_changed(id)`, `whiteout`) that the rules engine consumes to produce the higher-level UI events below.

Transport: Tauri's event system. Rust → frontend is `emit`/`listen` (push). Frontend → Rust is `invoke` (request/response).

---

## Push events (Rust → frontend, `emit`)

| Event | Payload | Fires when |
|---|---|---|
| `run:update` | `RunState` | Run header info changes (timer tick, currency change, heat level, golden flag) |
| `team:update` | `TeamSlot[6]` | Any team slot changes (HP, level, status, variant) |
| `rules:update` | `ActiveRules` | Cards drafted, level cap changes, strike count changes |
| `area:update` | `AreaState` | Entering a new area, encounter-used flag changes, route event starts/ends |
| `log:append` | `LogEntry` | Any loggable moment (catch, faint, badge, event) |
| `log:reset` | `LogEntry[]` | A new run starts and its log replaces the previous run's log |
| `variant:reveal` | `VariantReveal` | A variant roll resolves on a wild encounter |
| `draft:open` | `DraftChoice` | Badge earned, draft starts (game pauses) |
| `draft:resolved` | `{ pickedCardId: string }` | Player picks a card (game unpauses) |
| `warning:show` | `RuleWarning` | A rule is about to break; shown in both dashboard and Emulator windows |
| `warning:cleared` | `{}` | Warning acknowledged in either window and dismissed in both |
| `run:over` | `RunSummary` | Team wipe, too many strikes, or Champion beaten |

## Pull commands (frontend → Rust, `invoke`)

| Command | Args | Returns | Purpose |
|---|---|---|---|
| `get_run_state` | — | `RunState` | Initial load / reconnect |
| `get_team` | — | `TeamSlot[6]` | Initial load / reconnect |
| `get_rules` | — | `ActiveRules` | Initial load / reconnect |
| `get_area` | — | `AreaState` | Initial load / reconnect |
| `get_log` | — | `LogEntry[]` | Initial load / reconnect |
| `start_run` | `{ setup: RunSetup }` | `RunStartResult` | Starts a run for the connected save, resets run-scoped state, and persists the setup |
| `get_vault` | — | `VaultData` | Open Vault window |
| `pick_draft_card` | `{ cardId: string }` | `{}` | Player picks a draft card |
| `acknowledge_warning` | — | `{}` | Player dismisses a rule warning |
| `open_vault_window` | — | `{}` | Opens the separate Vault window |

---

## Data types

```ts
type VariantTier =
  | "none" | "dewkissed" | "stormborn" | "eclipsed"
  | "prismatic" | "fossil_touched" | "void";

interface RunState {
  runNumber: number;
  mode: "classic" | "chaos" | "custom";
  source: "none" | "retroarch" | "embedded";
  started: boolean;
  heatLevel: number;
  timerSeconds: number;
  currency: number;
  isGoldenRun: boolean;
  connected: boolean; // true iff the active source can read the game; source identifies embedded melonDS or RetroArch; timerSeconds advances only for a started run while true
}

interface RunSetup {
  mode: "classic" | "chaos" | "custom";
  customRules: {
    oneEncounterPerArea: boolean;
    permadeath: boolean;
    levelCap: boolean;
  };
}

interface RunStartResult {
  run: RunState;
  setup: RunSetup;
  rules: ActiveRules;
  area: AreaState;
  log: LogEntry[];
}

interface TeamSlot {
  slotIndex: number;        // 0-5
  species: string | null;   // null = empty slot
  nickname?: string;
  level: number;
  hpCurrent: number;
  hpMax: number;
  status: "alive" | "dead" | "empty";
  variantTier: VariantTier;
}

interface Card {
  id: string;
  name: string;
  description: string;
  rarity: "common" | "rare" | "legendary" | "golden";
  kind: "blessing" | "curse" | "gamble";
}

interface ActiveRules {
  draftedCards: Card[];
  levelCap: number;
  strikes: number;
}

interface RouteEvent {
  name: string;          // e.g. "Haunted grass"
  description: string;   // e.g. "variant odds ×3, wild +5 levels"
}

interface AreaState {
  areaName: string;
  encounterUsed: boolean;
  activeEvent: RouteEvent | null;
}

interface LogEntry {
  timestamp: string;      // ISO 8601
  message: string;
  kind: "catch" | "badge" | "death" | "event" | "info";
}

interface VariantReveal {
  tier: VariantTier;
  odds: string;           // e.g. "1 in 10,000"
  species: string;
  slotIndex: number;      // which team slot it's headed for, if caught
}

interface DraftChoice {
  cards: [Card, Card, Card] | [Card, Card, Card, Card]; // 4 on golden runs
}

interface RuleWarning {
  message: string;        // e.g. "Second encounter on Route 4. Run!"
  severity: "notice" | "freeze";
}

interface RunSummary {
  finalTeam: TeamSlot[];
  highlights: LogEntry[];
  currencyEarned: number;
  vaultCard: {
    runNumber: number;
    bordered: "normal" | "gold" | "cracked";
  };
}

interface VaultData {
  variantsFound: { tier: VariantTier; species: string; foundAt: string }[];
  runCards: RunSummary["vaultCard"][];
  unlocks: { id: string; name: string; cost: number; unlocked: boolean }[];
  records: { rarestFind: string; luckiestRun: string; longestDryStreak: string };
}
```

---

## Open items
- Whether freeze-severity warnings should also pause embedded emulation is still open; the shared UI currently displays and acknowledges the warning but does not control emulator pause state.

## Resolved decisions
- The backend owns the run timer and emits `run:update` once per second; the frontend does not maintain an independent authoritative clock.
- The exact same `RuleWarning.message` is shown in both windows. Acknowledging either overlay emits `warning:cleared` app-wide, dismissing both.
