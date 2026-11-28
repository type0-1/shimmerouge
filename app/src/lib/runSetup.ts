import type { ActiveRules, AreaState, LogEntry, RunState } from "$lib/types";

export type RunMode = RunState["mode"];

export type CustomRunRules = {
  oneEncounterPerArea: boolean;
  permadeath: boolean;
  levelCap: boolean;
};

export type RunSetup = {
  mode: RunMode;
  customRules: CustomRunRules;
};

export type RunStartResult = {
  run: RunState;
  setup: RunSetup;
  rules: ActiveRules;
  area: AreaState;
  log: LogEntry[];
};

const STORAGE_KEY = "shimmerogue.runSetup";

const defaultRules: CustomRunRules = {
  oneEncounterPerArea: true,
  permadeath: true,
  levelCap: true,
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isRunMode(value: unknown): value is RunMode {
  return value === "classic" || value === "chaos" || value === "custom";
}

export function loadRunSetup(): RunSetup | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;

    const saved: unknown = JSON.parse(raw);
    if (!isRecord(saved) || !isRunMode(saved.mode)) return null;

    const custom = isRecord(saved.customRules) ? saved.customRules : {};
    return {
      mode: saved.mode,
      customRules: {
        oneEncounterPerArea:
          typeof custom.oneEncounterPerArea === "boolean"
            ? custom.oneEncounterPerArea
            : defaultRules.oneEncounterPerArea,
        permadeath:
          typeof custom.permadeath === "boolean" ? custom.permadeath : defaultRules.permadeath,
        levelCap:
          typeof custom.levelCap === "boolean" ? custom.levelCap : defaultRules.levelCap,
      },
    };
  } catch {
    return null;
  }
}

export function saveRunSetup(setup: RunSetup): boolean {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(setup));
    return true;
  } catch {
    return false;
  }
}