// User templates and "My Defaults", kept in localStorage (per user, not per
// plan), plus the pure plan transformations behind them.

import { clone, emptyPlan, type Level, type PlanData, type PlanSettings } from '../../core/model';
import type { WallType } from '../../core/shared';

export const TEMPLATES_KEY = 'house-designer:templates';
export const MY_DEFAULTS_KEY = 'house-designer:my-defaults';

export interface UserTemplate {
  id: string;
  name: string;
  description: string;
  /** ISO time it was saved. */
  created: string;
  units: 'imperial' | 'metric';
  plan: PlanData;
}

export interface SavedDefaults {
  /** The plan's settings, including feature-added ones. */
  settings: PlanSettings;
  wallTypes?: WallType[];
  /** ISO time they were saved. */
  saved: string;
}

/** The subset of the Storage API used here (injectable for tests). */
export interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

function defaultStore(): KeyValueStore | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

function readJson<T>(store: KeyValueStore | null, key: string): T | null {
  if (!store) return null;
  try {
    const raw = store.getItem(key);
    return raw ? (JSON.parse(raw) as T) : null;
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------
// User templates

export function loadUserTemplates(store = defaultStore()): UserTemplate[] {
  const list = readJson<UserTemplate[]>(store, TEMPLATES_KEY);
  return Array.isArray(list) ? list.filter((t) => t && typeof t.id === 'string' && typeof t.name === 'string' && t.plan && typeof t.plan === 'object') : [];
}

/** Save the list; throws (e.g. a quota error) if storage refuses it. */
export function saveUserTemplates(list: UserTemplate[], store = defaultStore()): void {
  if (!store) throw new Error('Templates cannot be saved: browser storage is not available.');
  store.setItem(TEMPLATES_KEY, JSON.stringify(list));
}

// ---------------------------------------------------------------------------
// My Defaults

export function loadMyDefaults(store = defaultStore()): SavedDefaults | null {
  const v = readJson<SavedDefaults>(store, MY_DEFAULTS_KEY);
  return v && v.settings && typeof v.settings === 'object' ? v : null;
}

export function saveMyDefaults(plan: PlanData, store = defaultStore(), now = new Date()): SavedDefaults {
  if (!store) throw new Error('Defaults cannot be saved: browser storage is not available.');
  const saved: SavedDefaults = { settings: clone(plan.settings), saved: now.toISOString() };
  if (plan.wallTypes?.length) saved.wallTypes = clone(plan.wallTypes);
  store.setItem(MY_DEFAULTS_KEY, JSON.stringify(saved));
  return saved;
}

export function forgetMyDefaults(store = defaultStore()): void {
  store?.removeItem(MY_DEFAULTS_KEY);
}

// ---------------------------------------------------------------------------
// Plan transformations

const isPlain = (x: unknown): x is Record<string, unknown> => !!x && typeof x === 'object' && !Array.isArray(x);

/** `over` merged onto `base`: nested objects merge, everything else (arrays too) is replaced. */
export function deepMerge<T>(base: T, over: unknown): T {
  if (!isPlain(base) || !isPlain(over)) return (over === undefined ? base : clone(over)) as T;
  const out: Record<string, unknown> = { ...base };
  for (const [k, v] of Object.entries(over)) {
    if (v === undefined) continue;
    out[k] = isPlain(v) && isPlain(out[k]) ? deepMerge(out[k], v) : clone(v);
  }
  return out as T;
}

/** Add wall types to a plan, replacing those with the same id. */
export function mergeWallTypes(plan: PlanData, types: WallType[] | undefined): void {
  if (!types?.length) return;
  const list = [...(plan.wallTypes ?? [])];
  for (const t of types) {
    const i = list.findIndex((x) => x.id === t.id);
    if (i >= 0) list[i] = clone(t);
    else list.push(clone(t));
  }
  plan.wallTypes = list;
}

/**
 * Apply saved defaults to a new plan: settings (and wall types) take the saved
 * values. In a plan with nothing drawn, the floors also take the saved
 * ceiling height and floor thickness.
 */
export function applyDefaults(plan: PlanData, defaults: Pick<SavedDefaults, 'settings' | 'wallTypes'>): PlanData {
  plan.settings = deepMerge(plan.settings, defaults.settings);
  mergeWallTypes(plan, defaults.wallTypes);
  if (!plan.walls.length) {
    for (const l of plan.levels) {
      l.height = plan.settings.ceilingHeight;
      l.floorThickness = plan.settings.floorThickness;
    }
  }
  return plan;
}

/** Feature data that must never travel with a template (it identifies one particular plan). */
const PLAN_IDENTITY_KEYS = ['ifcProjectId'];

/**
 * A plan to store as a template. Without the drawing it keeps only defaults:
 * settings, wall types, layer sets, 3D layer visibility, plan-wide materials
 * and the first floor (its height and floor thickness), like Chief
 * Architect's "Save as Template" with every category purged.
 */
export function templateFromPlan(plan: PlanData, keepDrawing: boolean): PlanData {
  const d = clone(plan) as PlanData & Record<string, unknown>;
  for (const k of PLAN_IDENTITY_KEYS) delete d[k];
  if (keepDrawing) return d;
  const base = emptyPlan();
  const first = d.levels.find((l) => l.kind === 'floor') ?? d.levels[0];
  const level: Level = { id: base.levels[0].id, name: first?.name || base.levels[0].name, height: first?.height ?? d.settings.ceilingHeight, floorThickness: first?.floorThickness ?? d.settings.floorThickness, kind: 'floor', elevation: 0 };
  const out: PlanData = {
    ...base,
    settings: d.settings,
    levels: [level],
    layerSets: d.layerSets?.length ? d.layerSets : base.layerSets,
    activeLayerSet: d.activeLayerSet,
    layers3d: d.layers3d ?? {},
    // Surface overrides belong to drawn entities ("w12:left"); plan-wide ones ("ground") stay.
    materials: Object.fromEntries(Object.entries(d.materials ?? {}).filter(([k]) => !k.includes(':'))),
  };
  if (d.wallTypes?.length) out.wallTypes = d.wallTypes;
  if (!out.layerSets.some((s) => s.id === out.activeLayerSet)) out.activeLayerSet = out.layerSets[0].id;
  return out;
}

/** A fresh copy of a stored template's plan, ready to load as a new document. */
export function planFromTemplate(t: UserTemplate): PlanData {
  const d = clone(t.plan) as PlanData & Record<string, unknown>;
  for (const k of PLAN_IDENTITY_KEYS) delete d[k];
  return d;
}

export function newTemplateId(): string {
  return `user:${Date.now().toString(36)}${Math.floor(Math.random() * 1e6).toString(36)}`;
}
