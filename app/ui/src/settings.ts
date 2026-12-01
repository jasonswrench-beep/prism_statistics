// Tools › Settings: preferences that belong to the person using this computer, not to a project. They are kept in the
// window's own storage, so they survive restarts; anything the storage can't give back falls back to the defaults.
//
// Output decimals are not a setting: tables follow APA rules for each statistic, so the window and every export always
// show the same numbers.

export interface Settings {
  /** Interface text size, in percent. */
  textSize: 100 | 115 | 130;
  /** Data View shows value labels in place of codes when it opens. */
  valueLabels: boolean;
  /** Data View opens browse-only (editing switched off). */
  browseOnly: boolean;
  /** The confidence level new dialogs start with, in percent. */
  level: number;
  /** Check for a newer version at most once a day (Help › Check for Updates). Off by default. */
  updateDaily: boolean;
  /** When the last check was made (ISO time), or '' for never. */
  updateLastCheck: string;
  /** Help › Check for Updates' channel: the newest release, or the release a course stays on for its term (TEACH-06). */
  updateChannel: 'latest' | 'teaching';
  /** The program opens on the welcome screen (FAM-01); off, it opens on Data View. */
  showWelcome: boolean;
  /** Data View shows one case at a time, as a form (ACC-03), rather than the grid. */
  oneCase: boolean;
}

export const DEFAULTS: Settings = { textSize: 100, valueLabels: false, browseOnly: true, level: 95, updateDaily: false, updateLastCheck: '', updateChannel: 'latest', showWelcome: true, oneCase: false };

const KEY = 'prismstatistics.settings';

/** Settings from stored text: unknown keys are dropped and bad values replaced by the defaults. */
export function parseSettings(text: string | null): Settings {
  let raw: Record<string, unknown> = {};
  try {
    const v = text ? JSON.parse(text) : {};
    if (v && typeof v === 'object' && !Array.isArray(v)) raw = v;
  } catch {
    // Damaged settings: start from the defaults.
  }
  const size = raw.textSize === 115 || raw.textSize === 130 ? raw.textSize : 100;
  const level = typeof raw.level === 'number' && raw.level >= 50 && raw.level < 100 ? raw.level : DEFAULTS.level;
  return {
    textSize: size,
    valueLabels: typeof raw.valueLabels === 'boolean' ? raw.valueLabels : DEFAULTS.valueLabels,
    browseOnly: typeof raw.browseOnly === 'boolean' ? raw.browseOnly : DEFAULTS.browseOnly,
    level,
    updateDaily: raw.updateDaily === true,
    updateLastCheck: typeof raw.updateLastCheck === 'string' && !Number.isNaN(Date.parse(raw.updateLastCheck)) ? raw.updateLastCheck : '',
    updateChannel: raw.updateChannel === 'teaching' ? 'teaching' : 'latest',
    showWelcome: raw.showWelcome !== false,
    oneCase: raw.oneCase === true,
  };
}

let current: Settings | null = null;
const listeners = new Set<(s: Settings) => void>();

export function getSettings(): Settings {
  if (!current) {
    let text: string | null = null;
    try {
      text = globalThis.localStorage?.getItem(KEY) ?? null;
    } catch {
      text = null;
    }
    current = parseSettings(text);
  }
  return current;
}

export function saveSettings(s: Settings) {
  current = parseSettings(JSON.stringify(s));
  try {
    globalThis.localStorage?.setItem(KEY, JSON.stringify(current));
  } catch {
    // Storage refused: the settings last until the window closes.
  }
  listeners.forEach((f) => f(current!));
}

export function onSettings(f: (s: Settings) => void): () => void {
  listeners.add(f);
  return () => listeners.delete(f);
}
