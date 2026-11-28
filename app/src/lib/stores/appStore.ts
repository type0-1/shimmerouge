import { writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  RunState,
  TeamSlot,
  ActiveRules,
  AreaState,
  LogEntry,
  VariantReveal,
  DraftChoice,
  RuleWarning,
  RunSummary,
  VaultData,
} from "$lib/types";
import type { RunSetup, RunStartResult } from "$lib/runSetup";

// ---- Core contract state --------------------------------------------------

export const runState = writable<RunState | null>(null);
export const team = writable<TeamSlot[]>([]);
export const rules = writable<ActiveRules>({ draftedCards: [], levelCap: 0, strikes: 0 });
export const area = writable<AreaState | null>(null);
export const logEntries = writable<LogEntry[]>([]);

// ---- Big-moment overlays ---------------------------------------------------

export const variantReveal = writable<VariantReveal | null>(null);
export const draftChoice = writable<DraftChoice | null>(null);
export const ruleWarning = writable<RuleWarning | null>(null);
export const runSummary = writable<RunSummary | null>(null);

// ---- Panel UI state ---------------------------------------------------

export const compactMode = writable(false);
export const devPanelOpen = writable(false);

const LOG_CAP = 100;

let unlisteners: UnlistenFn[] = [];

/** Wires up `listen` handlers for the push side of the contract and pulls
 * initial state via the pull commands. Call once, e.g. from the panel's
 * root component on mount. Safe to call again after teardown. */
export async function initAppListeners() {
  await teardownAppListeners();

  const [run, teamSlots, activeRules, areaState, log] = await Promise.all([
    invoke<RunState>("get_run_state"),
    invoke<TeamSlot[]>("get_team"),
    invoke<ActiveRules>("get_rules"),
    invoke<AreaState>("get_area"),
    invoke<LogEntry[]>("get_log"),
  ]);
  runState.set(run);
  team.set(teamSlots);
  rules.set(activeRules);
  area.set(areaState);
  logEntries.set(log);

  unlisteners = await Promise.all([
    listen<RunState>("run:update", (e) => runState.set(e.payload)),
    listen<TeamSlot[]>("team:update", (e) => team.set(e.payload)),
    listen<ActiveRules>("rules:update", (e) => rules.set(e.payload)),
    listen<AreaState>("area:update", (e) => area.set(e.payload)),
    listen<LogEntry>("log:append", (e) => {
      logEntries.update((entries) => {
        const next = [e.payload, ...entries];
        return next.length > LOG_CAP ? next.slice(0, LOG_CAP) : next;
      });
    }),
    listen<LogEntry[]>("log:reset", (e) => logEntries.set(e.payload)),
    listen<VariantReveal>("variant:reveal", (e) => variantReveal.set(e.payload)),
    listen<DraftChoice>("draft:open", (e) => draftChoice.set(e.payload)),
    listen<{ pickedCardId: string }>("draft:resolved", () => draftChoice.set(null)),
    listen<RuleWarning>("warning:show", (e) => ruleWarning.set(e.payload)),
    listen<Record<string, never>>("warning:cleared", () => ruleWarning.set(null)),
    listen<RunSummary>("run:over", (e) => runSummary.set(e.payload)),
  ]);
}

export async function teardownAppListeners() {
  unlisteners.forEach((fn) => fn());
  unlisteners = [];
}

// ---- Pull commands ----------------------------------------------------

export function getVault() {
  return invoke<VaultData>("get_vault");
}

export function pickDraftCard(cardId: string) {
  return invoke<void>("pick_draft_card", { cardId });
}

export function acknowledgeWarning() {
  return invoke<void>("acknowledge_warning");
}

export function openVaultWindow() {
  return invoke<void>("open_vault_window");
}

export async function startRun(setup: RunSetup) {
  const result = await invoke<RunStartResult>("start_run", { setup });
  runState.set(result.run);
  rules.set(result.rules);
  area.set(result.area);
  logEntries.set(result.log);
  variantReveal.set(null);
  draftChoice.set(null);
  ruleWarning.set(null);
  runSummary.set(null);
  return result;
}

// ---- Debug control surface (mock stage only) ---------------------------

export const debugTriggerVariantReveal = () => invoke("debug_trigger_variant_reveal");
export const debugTriggerDraft = () => invoke("debug_trigger_draft");
export const debugTriggerWarning = () => invoke("debug_trigger_warning");
export const debugTriggerRunOver = () => invoke("debug_trigger_run_over");
export const debugDamageRandomSlot = () => invoke("debug_damage_random_slot");
export const debugAddLogEntry = () => invoke("debug_add_log_entry");
export const debugAdvanceArea = () => invoke("debug_advance_area");
export const debugToggleGoldenRun = () => invoke("debug_toggle_golden_run");

/** Clears the run-over summary overlay locally (mock stage has no real
 * "start a new run" command yet - that's the rules engine's job later). */
export function dismissRunSummary() {
  runSummary.set(null);
}
