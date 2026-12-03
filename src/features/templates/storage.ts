// User templates and "My Defaults", plus the pure plan transformations
// behind them.
//
// Templates are whole plans (like Chief Architect's template .plan files).
// They live in IndexedDB (no localStorage quota worries), are cached in
// memory for the dialogs, and can be exported to / imported from ordinary
// .house plan files, so they can be shared and backed up. Templates saved
// by older versions in localStorage move to IndexedDB on first start.
// My Defaults are small (settings and wall types), one set per unit system,
// kept in localStorage.

import { clone, emptyPlan, migrate, type Level, type PlanData, type PlanSettings } from '../../core/model';
import type { WallType } from '../../core/shared';
import { inferUnits, type PlanUnits } from './plan-units';

export const TEMPLATES_KEY = 'house-designer:templates';
export const MY_DEFAULTS_KEY = 'house-designer:my-defaults';

export interface UserTemplate {
  id: string;
  name: string;
  description: string;
  /** ISO time it was saved. */
  created: string;
  units: PlanUnits;
  plan: PlanData;
}

export interface SavedDefaults {
  /** The plan's settings, including feature-added ones. */
  settings: PlanSettings;
  wallTypes?: WallType[];
  /** ISO time they were saved. */
  saved: string;
  /** The unit system they were saved from. */
  units?: PlanUnits;
}

/** The subset of the Storage API used here (injectable for tests). */
export interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

/** An asynchronous key-value store (IndexedDB, or a fallback). */
export interface AsyncStore {
  get(key: string): Promise<string | null>;
  set(key: string, value: string): Promise<void>;
  remove(key: string): Promise<void>;
  /** What backs it, for messages ("IndexedDB", "localStorage", "memory"). */
  readonly kind: string;
}

export function defaultStore(): KeyValueStore | null {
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
// Stores

export function memoryAsyncStore(): AsyncStore & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return {
    kind: 'memory',
    data,
    get: async (k) => data.get(k) ?? null,
    set: async (k, v) => void data.set(k, v),
    remove: async (k) => void data.delete(k),
  };
}

function localAsyncStore(ls: KeyValueStore, prefix: string): AsyncStore {
  return {
    kind: 'localStorage',
    get: async (k) => ls.getItem(prefix + k),
    set: async (k, v) => ls.setItem(prefix + k, v),
    remove: async (k) => ls.removeItem(prefix + k),
  };
}

const DB_NAME = 'house-designer';
const DB_STORE = 'kv';

function request<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error ?? new Error('IndexedDB request failed'));
  });
}

/** IndexedDB key-value store; null when IndexedDB is unavailable. */
async function idbStore(): Promise<AsyncStore | null> {
  if (typeof indexedDB === 'undefined') return null;
  try {
    const open = indexedDB.open(DB_NAME, 1);
    open.onupgradeneeded = () => {
      if (!open.result.objectStoreNames.contains(DB_STORE)) open.result.createObjectStore(DB_STORE);
    };
    const db = await request(open);
    const tx = (mode: IDBTransactionMode): IDBObjectStore => db.transaction(DB_STORE, mode).objectStore(DB_STORE);
    const done = (t: IDBObjectStore): Promise<void> =>
      new Promise((resolve, reject) => {
        t.transaction.oncomplete = () => resolve();
        t.transaction.onerror = () => reject(t.transaction.error ?? new Error('IndexedDB write failed'));
        t.transaction.onabort = () => reject(t.transaction.error ?? new Error('IndexedDB write aborted (storage full?)'));
      });
    return {
      kind: 'IndexedDB',
      get: async (k) => {
        const v = await request(tx('readonly').get(k));
        return typeof v === 'string' ? v : null;
      },
      set: async (k, v) => {
        const t = tx('readwrite');
        t.put(v, k);
        await done(t);
      },
      remove: async (k) => {
        const t = tx('readwrite');
        t.delete(k);
        await done(t);
      },
    };
  } catch (err) {
    console.warn('IndexedDB is not available; templates are kept in localStorage.', err);
    return null;
  }
}

/** The best store available: IndexedDB, else localStorage, else memory. */
export async function openTemplateStore(): Promise<AsyncStore> {
  const idb = await idbStore();
  if (idb) return idb;
  const ls = defaultStore();
  return ls ? localAsyncStore(ls, 'house-designer:idb:') : memoryAsyncStore();
}

// ---------------------------------------------------------------------------
// User templates

const validTemplate = (t: unknown): t is UserTemplate => {
  const x = t as Partial<UserTemplate> | null;
  return !!x && typeof x.id === 'string' && typeof x.name === 'string' && !!x.plan && typeof x.plan === 'object';
};

function cleanList(list: unknown): UserTemplate[] {
  return Array.isArray(list)
    ? list.filter(validTemplate).map((t) => ({
        ...t,
        description: typeof t.description === 'string' ? t.description : '',
        created: typeof t.created === 'string' ? t.created : new Date(0).toISOString(),
        units: t.units === 'metric' ? 'metric' : 'imperial',
      }))
    : [];
}

/** Templates saved by older versions in localStorage. */
export function loadLegacyTemplates(store = defaultStore()): UserTemplate[] {
  return cleanList(readJson<unknown>(store, TEMPLATES_KEY));
}

/**
 * The user's templates: kept in memory for the dialogs, written through to
 * an AsyncStore. Writes throw (and leave the list unchanged) when the store
 * refuses them.
 */
export class TemplateLibrary {
  private list: UserTemplate[] = [];
  private listeners: (() => void)[] = [];
  private loaded: Promise<void> | null = null;
  private store: AsyncStore | null = null;

  constructor(
    private readonly openStore: () => Promise<AsyncStore> = openTemplateStore,
    private readonly legacy: KeyValueStore | null = defaultStore(),
  ) {}

  /** Load once (later calls wait for the same load). */
  ready(): Promise<void> {
    this.loaded ??= this.load();
    return this.loaded;
  }

  private async load(): Promise<void> {
    try {
      this.store = await this.openStore();
      const raw = await this.store.get('templates');
      let list = raw ? cleanList(JSON.parse(raw)) : [];
      const old = loadLegacyTemplates(this.legacy);
      if (old.length) {
        // Move templates from localStorage (free its quota for autosave).
        const ids = new Set(list.map((t) => t.id));
        list = [...list, ...old.filter((t) => !ids.has(t.id))];
        await this.store.set('templates', JSON.stringify(list));
        this.legacy?.removeItem(TEMPLATES_KEY);
      }
      this.list = list;
    } catch (err) {
      console.error('User templates could not be loaded', err);
      this.list = loadLegacyTemplates(this.legacy);
    }
    this.emit();
  }

  /** Where templates are kept ("IndexedDB"...). */
  get storeKind(): string {
    return this.store?.kind ?? 'memory';
  }

  all(): UserTemplate[] {
    return this.list;
  }

  get(id: string): UserTemplate | undefined {
    return this.list.find((t) => t.id === id);
  }

  onChange(fn: () => void): () => void {
    this.listeners.push(fn);
    return () => {
      const i = this.listeners.indexOf(fn);
      if (i >= 0) this.listeners.splice(i, 1);
    };
  }

  private emit(): void {
    for (const fn of [...this.listeners]) {
      try {
        fn();
      } catch (err) {
        console.error(err);
      }
    }
  }

  private async write(next: UserTemplate[]): Promise<void> {
    await this.ready();
    if (!this.store) throw new Error('Templates cannot be saved: no storage is available.');
    await this.store.set('templates', JSON.stringify(next));
    this.list = next;
    this.emit();
  }

  private opQueue: Promise<void> = Promise.resolve();

  private enqueue(fn: () => Promise<void>): Promise<void> {
    const run = this.opQueue.then(fn, fn);
    this.opQueue = run.then(
      () => undefined,
      () => undefined,
    );
    return run;
  }

  /** Add a template, or replace the one with the same id. */
  put(t: UserTemplate): Promise<void> {
    return this.enqueue(async () => {
      await this.ready();
      const has = this.list.some((x) => x.id === t.id);
      await this.write(has ? this.list.map((x) => (x.id === t.id ? t : x)) : [...this.list, t]);
    });
  }

  remove(id: string): Promise<void> {
    return this.enqueue(async () => {
      await this.ready();
      await this.write(this.list.filter((t) => t.id !== id));
    });
  }

  update(id: string, fn: (t: UserTemplate) => void): Promise<void> {
    return this.enqueue(async () => {
      await this.ready();
      const next = this.list.map((t) => {
        if (t.id !== id) return t;
        const copy = { ...t };
        fn(copy);
        return copy;
      });
      await this.write(next);
    });
  }
}

// ---------------------------------------------------------------------------
// Template files (.house plans with a little template information)

export interface TemplateInfo {
  name: string;
  description?: string;
  units?: PlanUnits;
  created?: string;
  /** 'template' (default) or 'defaults' (an exported My Defaults). */
  kind?: 'template' | 'defaults';
}

/** The text of a template file: the plan plus its name and description. */
export function templateFileText(t: Pick<UserTemplate, 'name' | 'description' | 'units' | 'created' | 'plan'>, kind: TemplateInfo['kind'] = 'template'): string {
  const info: TemplateInfo = { name: t.name, description: t.description, units: t.units, created: t.created, kind };
  return JSON.stringify({ ...t.plan, units: t.units, templateInfo: info });
}

const baseName = (fileName: string): string => fileName.replace(/^.*[\\/]/, '').replace(/\.(house|json|plan)$/i, '').trim();

/** Read a plan or template file as a template; throws a readable Error if it is not a plan. */
export function parseTemplateFile(text: string, fileName: string, now = new Date()): UserTemplate & { kind: 'template' | 'defaults' } {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    throw new Error(`"${fileName}" is not an Open Architect plan or template.`);
  }
  // Validates the plan (throws on anything that is not one).
  migrate(raw);
  const d = clone(raw) as PlanData & { templateInfo?: TemplateInfo };
  const info = d.templateInfo && typeof d.templateInfo === 'object' ? d.templateInfo : null;
  delete d.templateInfo;
  for (const k of PLAN_IDENTITY_KEYS) delete (d as unknown as Record<string, unknown>)[k];
  const units = info?.units === 'metric' || info?.units === 'imperial' ? info.units : inferUnits(d, 'imperial');
  return {
    id: newTemplateId(),
    name: (info?.name && String(info.name).trim()) || baseName(fileName) || 'Imported Template',
    description: info?.description ? String(info.description) : '',
    created: now.toISOString(),
    units,
    plan: { ...d, units },
    kind: info?.kind === 'defaults' ? 'defaults' : 'template',
  };
}

/** A file name for a template. */
export const templateFileName = (name: string): string => `${name.replace(/[\\/:*?"<>|]+/g, '-').trim() || 'Template'}.house`;

// ---------------------------------------------------------------------------
// My Defaults (one set per unit system)

type DefaultsRecord = Partial<Record<PlanUnits, SavedDefaults>>;

function readDefaults(store: KeyValueStore | null): DefaultsRecord {
  const v = readJson<Record<string, unknown>>(store, MY_DEFAULTS_KEY);
  if (!v || typeof v !== 'object') return {};
  const ok = (x: unknown): x is SavedDefaults => !!x && typeof x === 'object' && !!(x as SavedDefaults).settings && typeof (x as SavedDefaults).settings === 'object';
  // Older versions stored one set; it belongs to the system its display (if any) says.
  if (ok(v)) return { [inferUnits({ settings: v.settings as PlanSettings }, 'imperial')]: v };
  const out: DefaultsRecord = {};
  if (ok(v.imperial)) out.imperial = v.imperial;
  if (ok(v.metric)) out.metric = v.metric;
  return out;
}

export function loadMyDefaults(units: PlanUnits, store = defaultStore()): SavedDefaults | null {
  return readDefaults(store)[units] ?? null;
}

export function saveMyDefaults(plan: PlanData, store = defaultStore(), now = new Date()): SavedDefaults {
  if (!store) throw new Error('Defaults cannot be saved: browser storage is not available.');
  const units = inferUnits(plan, 'imperial');
  const saved: SavedDefaults = { settings: clone(plan.settings), saved: now.toISOString(), units };
  if (plan.wallTypes?.length) saved.wallTypes = clone(plan.wallTypes);
  store.setItem(MY_DEFAULTS_KEY, JSON.stringify({ ...readDefaults(store), [units]: saved }));
  return saved;
}

export function forgetMyDefaults(units: PlanUnits, store = defaultStore()): void {
  if (!store) return;
  const rec = readDefaults(store);
  delete rec[units];
  if (rec.imperial || rec.metric) store.setItem(MY_DEFAULTS_KEY, JSON.stringify(rec));
  else store.removeItem(MY_DEFAULTS_KEY);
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
const PLAN_IDENTITY_KEYS = ['ifcProjectId', 'templateInfo'];

/**
 * A plan to store as a template. Without the drawing it keeps only defaults:
 * settings, units, wall types, layer sets, 3D layer visibility, plan-wide
 * materials and the first floor (its height and floor thickness), like Chief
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
  if (d.units) out.units = d.units;
  if (d.wallTypes?.length) out.wallTypes = d.wallTypes;
  if (!out.layerSets.some((s) => s.id === out.activeLayerSet)) out.activeLayerSet = out.layerSets[0].id;
  return out;
}

/** A fresh copy of a stored template's plan, ready to load as a new document. */
export function planFromTemplate(t: Pick<UserTemplate, 'plan' | 'units'>): PlanData {
  const d = clone(t.plan) as PlanData & Record<string, unknown>;
  for (const k of PLAN_IDENTITY_KEYS) delete d[k];
  d.units = t.units;
  return d;
}

export function newTemplateId(): string {
  return `user:${Date.now().toString(36)}${Math.floor(Math.random() * 1e6).toString(36)}`;
}
