// User preferences (not part of a plan), kept in localStorage. Setting the
// units preference also switches core/units.ts so every displayed length
// follows it.

import type { Prefs, PrefsData } from './app';
import { setUnitSystem } from './units';

export const PREFS_KEY = 'house-designer:prefs';

export const DEFAULT_PREFS: PrefsData = {
  units: 'ft-in',
  fraction: 8,
  grid: 1,
  showGrid: true,
  autosave: true,
  recentFiles: [],
  defaultTemplate: 'blank',
};

const UNIT_SYSTEMS = ['ft-in', 'in', 'mm', 'cm', 'm'];

/** Preference keys saved under an older name: [old, new]. */
const RENAMED_KEYS: [string, string][] = [
  ['chiefShowStatusBar', 'showStatusBar'],
  ['chiefShowToolbars', 'showToolbars'],
];

export class LocalPrefs implements Prefs {
  readonly data: PrefsData;
  private listeners: (() => void)[] = [];

  constructor(private storageKey = PREFS_KEY) {
    let stored: Partial<PrefsData> = {};
    try {
      const raw = localStorage.getItem(storageKey);
      if (raw) stored = JSON.parse(raw) as Partial<PrefsData>;
    } catch {
      stored = {};
    }
    const raw = stored as Record<string, unknown>;
    for (const [from, to] of RENAMED_KEYS) {
      if (from in raw && !(to in raw)) raw[to] = raw[from];
      delete raw[from];
    }
    this.data = { ...DEFAULT_PREFS, ...stored, recentFiles: [...(stored.recentFiles ?? [])] };
    if (!UNIT_SYSTEMS.includes(this.data.units)) this.data.units = 'ft-in';
    if (![2, 4, 8, 16, 32].includes(this.data.fraction)) this.data.fraction = 8;
    if (!(this.data.grid > 0)) this.data.grid = 1;
    this.applyUnits();
  }

  get<K extends keyof PrefsData>(key: K): PrefsData[K] {
    return this.data[key];
  }

  set<K extends keyof PrefsData>(key: K, value: PrefsData[K]): void {
    if (JSON.stringify(this.data[key]) === JSON.stringify(value)) return;
    this.data[key] = value;
    this.save();
    this.applyUnits();
    for (const fn of [...this.listeners]) {
      try {
        fn();
      } catch (err) {
        console.error(err);
      }
    }
  }

  onChange(fn: () => void): () => void {
    this.listeners.push(fn);
    return () => {
      const i = this.listeners.indexOf(fn);
      if (i >= 0) this.listeners.splice(i, 1);
    };
  }

  /** Remember a recently opened/saved file path (most recent first, max 10). */
  addRecent(path: string): void {
    const list = [path, ...this.data.recentFiles.filter((p) => p !== path)].slice(0, 10);
    this.set('recentFiles', list);
  }

  private applyUnits(): void {
    setUnitSystem(this.data.units, this.data.fraction);
  }

  private save(): void {
    try {
      localStorage.setItem(this.storageKey, JSON.stringify(this.data));
    } catch {
      // Storage unavailable (private mode); preferences last for this session only.
    }
  }
}
