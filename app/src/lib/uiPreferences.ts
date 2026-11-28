export interface UiPreferences {
  compactMode: boolean;
  emulatorScale: 1 | 2;
}

type UiPreferenceKey = keyof UiPreferences;

const STORAGE_KEY = "shimmerogue.uiPreferences";
const DEFAULTS: UiPreferences = { compactMode: false, emulatorScale: 2 };

export function loadUiPreferences(): UiPreferences {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULTS;

    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return DEFAULTS;
    const saved = parsed as Record<string, unknown>;
    return {
      compactMode:
        typeof saved.compactMode === "boolean" ? saved.compactMode : DEFAULTS.compactMode,
      emulatorScale: saved.emulatorScale === 1 ? 1 : saved.emulatorScale === 2 ? 2 : DEFAULTS.emulatorScale,
    };
  } catch {
    return DEFAULTS;
  }
}

export function saveUiPreference<K extends UiPreferenceKey>(key: K, value: UiPreferences[K]) {
  try {
    const preferences = loadUiPreferences();
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...preferences, [key]: value }));
  } catch {
    // Preferences are optional; restricted storage should not block the UI.
  }
}