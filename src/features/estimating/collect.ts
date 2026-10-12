// Collects materials-list lines from every registered estimator.
//
// This feature's own estimators tag each line with its floor, room and source
// entities. Other features' estimators return plain EstimateLines for the
// whole plan, so to scope them the collector runs them again on filtered
// copies of the plan (a floor's items only, the selection only, a room's
// contents only) and takes differences against a copy with no floor items
// at all: plan-wide items (site, settings, terrain...) cancel out, and what
// is left is the floor's / selection's / room's share. Over all floors, any
// part that no single floor accounts for is listed without a floor.

import type { App } from '../../core/app';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import { PlanStore, type PlanData, type Wall } from '../../core/model';
import { catalog, entityTypes, estimators, materialDefs, type EntityRef, type EstimateLine, type EstimateUnit, type Estimator } from '../../core/registry';
import { unitSystem } from '../../core/units';
import { OWN_ESTIMATOR_IDS } from './takeoff';
import type { TakeoffLine } from './types';

export type Scope =
  | { kind: 'all' }
  | { kind: 'level'; levelId: string }
  | { kind: 'selection'; refs: EntityRef[] }
  | { kind: 'room'; roomId: string };

// ---------------------------------------------------------------------------
// Plan filtering (pure)

type El = Record<string, unknown>;
const isObj = (x: unknown): x is El => !!x && typeof x === 'object' && !Array.isArray(x);
const str = (x: unknown): x is string => typeof x === 'string';

/** A plan array whose items live on a floor (`levelId`) or in a wall (`wallId`). */
export function isLevelBound(arr: unknown[]): boolean {
  return arr.some((el) => isObj(el) && (str(el.levelId) || str(el.wallId)));
}

export interface PlanFilter {
  wall(w: Wall): boolean;
  /** Floor- or wall-bound items other than walls; `walls` holds the ids of the walls kept. */
  item(el: El, key: string, walls: Set<string>): boolean;
}

/**
 * A shallow copy of the plan keeping the walls and floor/wall-bound items the
 * filter accepts. Items without a floor or wall (plan-wide data), levels,
 * settings and definitions (wall types...) are always kept.
 */
export function filterPlan(data: PlanData, f: PlanFilter): PlanData {
  const walls = data.walls.filter((w) => f.wall(w));
  const ids = new Set(walls.map((w) => w.id));
  const out: Record<string, unknown> = { ...data, walls };
  for (const [key, val] of Object.entries(data)) {
    if (key === 'walls' || key === 'levels' || !Array.isArray(val) || !isLevelBound(val)) continue;
    out[key] = val.filter((el) => !isObj(el) || (!str(el.levelId) && !str(el.wallId)) || f.item(el, key, ids));
  }
  return out as unknown as PlanData;
}

/** Everything on one floor. */
export function levelFilter(levelId: string): PlanFilter {
  return {
    wall: (w) => w.levelId === levelId,
    item: (el, _key, walls) => (str(el.wallId) ? walls.has(el.wallId) : el.levelId === levelId),
  };
}

/** Nothing that lives on a floor (the plan-wide baseline). */
export const NO_FLOOR_ITEMS: PlanFilter = { wall: () => false, item: () => false };

/**
 * The selection (plus the doors/windows in selected walls), and the context
 * it needs that must not be counted: the walls hosting selected doors and
 * windows. Its share is E(withSelection) - E(context).
 */
export function selectionFilters(data: PlanData, ids: Set<string>): { selection: PlanFilter; context: PlanFilter } {
  const hosts = new Set<string>();
  for (const [key, val] of Object.entries(data)) {
    if (key === 'walls' || !Array.isArray(val)) continue;
    for (const el of val) {
      if (isObj(el) && str(el.wallId) && ids.has(String(el.id)) && !ids.has(el.wallId)) hosts.add(el.wallId);
    }
  }
  return {
    selection: {
      wall: (w) => ids.has(w.id) || hosts.has(w.id),
      item: (el) => ids.has(String(el.id)) || (str(el.wallId) && ids.has(el.wallId)),
    },
    context: { wall: (w) => hosts.has(w.id), item: () => false },
  };
}

const pt = (v: unknown): Vec2 | undefined => (isObj(v) && typeof v.x === 'number' && typeof v.y === 'number' ? { x: v.x, y: v.y } : undefined);

/** A representative plan point of a plan item (its x/y, `at`, centre of a/b, or the average of its outline). */
export function positionOf(el: El): Vec2 | undefined {
  if (typeof el.x === 'number' && typeof el.y === 'number') return { x: el.x, y: el.y };
  for (const k of ['at', 'p', 'position', 'center', 'centre']) {
    const p = pt(el[k]);
    if (p) return p;
  }
  const a = pt(el.a);
  const b = pt(el.b);
  if (a && b) return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  for (const k of ['points', 'outline', 'pts', 'polygon', 'poly', 'path']) {
    const arr = el[k];
    if (!Array.isArray(arr)) continue;
    const ps = arr.map(pt).filter((p): p is Vec2 => !!p);
    if (ps.length) return { x: ps.reduce((s, p) => s + p.x, 0) / ps.length, y: ps.reduce((s, p) => s + p.y, 0) / ps.length };
  }
  return undefined;
}

/** Items on a floor located inside a room polygon (no walls, doors or windows). */
export function roomContentsFilter(levelId: string, poly: Vec2[]): PlanFilter {
  return {
    wall: () => false,
    item: (el) => {
      if (str(el.wallId) || el.levelId !== levelId) return false;
      const p = positionOf(el);
      return !!p && pointInPolygon(p, poly);
    },
  };
}

// ---------------------------------------------------------------------------
// Aggregation and differences (pure)

export interface Agg {
  category: string;
  item: string;
  code: string;
  unit: EstimateUnit;
  unitCost?: number;
  /** Labor per unit the estimator supplied (0 = an installed price). */
  labor?: number;
  qty: number;
  extra: number;
  notes: string[];
}

export function lineKey(l: Pick<EstimateLine, 'category' | 'code' | 'item' | 'unit'>): string {
  return `${l.category}\u0001${l.code}\u0001${l.item}\u0001${l.unit}`;
}

const finite = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n);

/** Sum lines with the same category, code, item and unit. Invalid quantities are ignored. */
export function aggregate(lines: EstimateLine[]): Map<string, Agg> {
  const out = new Map<string, Agg>();
  for (const l of lines) {
    if (!l || !finite(l.qty) || !str(l.code) || !str(l.category)) continue;
    const k = lineKey(l);
    let a = out.get(k);
    if (!a) {
      a = { category: l.category, item: String(l.item ?? l.code), code: l.code, unit: l.unit, unitCost: finite(l.unitCost) ? l.unitCost : undefined, qty: 0, extra: 0, notes: [] };
      const labor = (l as TakeoffLine).labor;
      if (finite(labor)) a.labor = labor;
      out.set(k, a);
    }
    a.qty += l.qty;
    const extra = (l as TakeoffLine).extra;
    if (finite(extra)) a.extra += extra;
    if (l.notes && !a.notes.includes(l.notes)) a.notes.push(l.notes);
  }
  return out;
}

const EPS = 1e-6;

/** Quantities in `a` beyond those in `b` (per key; only positive differences are kept). */
export function difference(a: Map<string, Agg>, b: Map<string, Agg>): Agg[] {
  const out: Agg[] = [];
  for (const [k, x] of a) {
    const y = b.get(k);
    const qty = x.qty - (y?.qty ?? 0);
    if (qty <= EPS * Math.max(1, Math.abs(x.qty))) continue;
    out.push({ ...x, qty, extra: Math.max(0, x.extra - (y?.extra ?? 0)), notes: [...x.notes] });
  }
  return out;
}

function toLine(a: Agg, qty: number, extra: number, extraFields: Partial<TakeoffLine>): TakeoffLine {
  const l: TakeoffLine = { category: a.category, item: a.item, code: a.code, qty, unit: a.unit, ...extraFields };
  if (a.unitCost !== undefined) l.unitCost = a.unitCost;
  if (a.labor !== undefined) l.labor = a.labor;
  if (extra > EPS) l.extra = extra;
  if (a.notes.length) l.notes = a.notes.join('; ');
  return l;
}

/**
 * Split an estimator's plan-wide quantities across floors. `full` is its
 * result for the whole plan, `base` for the plan without floor items, and
 * `perLevel` for each floor alone. A floor's share is its result minus the
 * baseline; shares are scaled down if they add up to more than the plan-wide
 * quantity, and any remainder is returned without a floor.
 */
export function attributeToLevels(full: Map<string, Agg>, base: Map<string, Agg>, perLevel: [string, Map<string, Agg>][], source?: string): TakeoffLine[] {
  const out: TakeoffLine[] = [];
  for (const [k, f] of full) {
    if (!(f.qty > EPS)) continue;
    const parts: [string, number, Agg | undefined][] = perLevel.map(([levelId, m]) => {
      const x = m.get(k);
      return [levelId, Math.max(0, (x?.qty ?? 0) - (base.get(k)?.qty ?? 0)), x];
    });
    const sum = parts.reduce((s, [, q]) => s + q, 0);
    const tol = 1e-6 * Math.max(1, f.qty);
    const scaleBy = sum > f.qty + tol ? f.qty / sum : 1;
    let placed = 0;
    for (const [levelId, q, x] of parts) {
      const qty = q * scaleBy;
      if (qty <= tol) continue;
      placed += qty;
      const share = { ...f, notes: x?.notes.length ? x.notes : f.notes };
      out.push(toLine(share, qty, (f.extra * qty) / f.qty, { levelId, source }));
    }
    const rest = f.qty - placed;
    if (rest > tol) out.push(toLine(f, rest, (f.extra * rest) / f.qty, { source }));
  }
  return out;
}

// ---------------------------------------------------------------------------
// Running estimators

let scopedRevision = 0;

/** The app with `store` swapped for a read-only store over `data` (for running estimators). */
export function appWithPlan(app: App, data: PlanData): App {
  const store = new PlanStore();
  store.data = data;
  // A unique revision, so estimators that cache by revision never mix plans up.
  scopedRevision += 1;
  store.revision = -scopedRevision;
  return new Proxy(app, { get: (target, key) => (key === 'store' ? store : Reflect.get(target, key, target)) });
}

export interface CollectError {
  id: string;
  message: string;
}

export interface Collected {
  lines: TakeoffLine[];
  errors: CollectError[];
}

const reported = new Set<string>();

function run(e: Estimator, app: App, errors: CollectError[]): EstimateLine[] | null {
  try {
    const r = e.estimate(app);
    return Array.isArray(r) ? r : [];
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    if (!errors.some((x) => x.id === e.id)) errors.push({ id: e.id, message });
    if (!reported.has(e.id)) {
      reported.add(e.id);
      console.error(`Estimator "${e.id}" failed`, err);
    }
    return null;
  }
}

/** Does an own line belong to the scope? */
export function inScope(l: TakeoffLine, scope: Scope, selected?: Set<string>): boolean {
  switch (scope.kind) {
    case 'all':
      return true;
    case 'level':
      return l.levelId === scope.levelId;
    case 'room':
      return l.roomId === scope.roomId;
    case 'selection':
      return !!l.refs?.some((r) => selected?.has(`${r.type}:${r.id}`));
  }
}

function levelOfRefs(app: App, refs: EntityRef[]): string | undefined {
  for (const r of refs) {
    try {
      const lv = entityTypes.get(r.type)?.levelOf?.(app, r.id);
      if (lv) return lv;
    } catch {
      // ignore
    }
  }
  return undefined;
}

/**
 * All lines for a scope. With `byFloor` (the default) lines from other
 * features over all floors are split by floor; without it they are listed
 * plan-wide (cheaper, for live totals).
 */
export function collectLines(app: App, scope: Scope, opts: { byFloor?: boolean } = {}): Collected {
  const errors: CollectError[] = [];
  const lines: TakeoffLine[] = [];
  const data = app.store.data;
  const selected = scope.kind === 'selection' ? new Set(scope.refs.map((r) => `${r.type}:${r.id}`)) : undefined;
  const apps = new Map<string, App>();
  const scoped = (key: string, make: () => PlanData): App => {
    let a = apps.get(key);
    if (!a) apps.set(key, (a = appWithPlan(app, make())));
    return a;
  };
  const baseline = (): App => scoped('base', () => filterPlan(data, NO_FLOOR_ITEMS));
  const room = scope.kind === 'room' ? app.store.room(scope.roomId) : undefined;
  const selIds = scope.kind === 'selection' ? new Set(scope.refs.map((r) => r.id)) : undefined;
  const selLevel = scope.kind === 'selection' ? levelOfRefs(app, scope.refs) ?? app.levelId : undefined;

  for (const e of estimators.all()) {
    if (OWN_ESTIMATOR_IDS.has(e.id)) {
      const r = run(e, app, errors);
      if (r) for (const l of r as TakeoffLine[]) if (inScope(l, scope, selected)) lines.push({ ...l, source: l.source ?? e.id });
      continue;
    }
    const agg = (a: App): Map<string, Agg> | null => {
      const r = run(e, a, errors);
      return r ? aggregate(r) : null;
    };
    if (scope.kind === 'all') {
      const full = agg(app);
      if (!full) continue;
      if (opts.byFloor === false || !full.size) {
        for (const a of full.values()) if (a.qty > EPS) lines.push(toLine(a, a.qty, a.extra, { source: e.id }));
        continue;
      }
      const base = agg(baseline());
      if (!base) continue;
      const per: [string, Map<string, Agg>][] = [];
      let ok = true;
      for (const level of data.levels) {
        const m = agg(scoped(`level:${level.id}`, () => filterPlan(data, levelFilter(level.id))));
        if (!m) {
          ok = false;
          break;
        }
        per.push([level.id, m]);
      }
      if (!ok) continue;
      lines.push(...attributeToLevels(full, base, per, e.id));
    } else if (scope.kind === 'level') {
      const m = agg(scoped(`level:${scope.levelId}`, () => filterPlan(data, levelFilter(scope.levelId))));
      const base = m && agg(baseline());
      if (!m || !base) continue;
      for (const a of difference(m, base)) lines.push(toLine(a, a.qty, a.extra, { levelId: scope.levelId, source: e.id }));
    } else if (scope.kind === 'selection') {
      const f = selectionFilters(data, selIds!);
      const withSel = agg(scoped('sel', () => filterPlan(data, f.selection)));
      const ctx = withSel && agg(scoped('sel-context', () => filterPlan(data, f.context)));
      if (!withSel || !ctx) continue;
      for (const a of difference(withSel, ctx)) lines.push(toLine(a, a.qty, a.extra, { levelId: selLevel, source: e.id }));
    } else if (room) {
      const m = agg(scoped('room', () => filterPlan(data, roomContentsFilter(room.levelId, room.inner))));
      const base = m && agg(baseline());
      if (!m || !base) continue;
      for (const a of difference(m, base)) lines.push(toLine(a, a.qty, a.extra, { levelId: room.levelId, roomId: room.id, source: e.id }));
    }
  }
  return { lines, errors };
}

// ---------------------------------------------------------------------------
// A small cache: the side panel and the Materials List ask often.

const cache = new Map<string, Collected>();

/** collectLines, reused while the plan, scope, units and registries are unchanged. */
export function collectCached(app: App, scope: Scope, opts: { byFloor?: boolean } = {}): Collected {
  const key = [
    app.store.revision,
    JSON.stringify(scope),
    opts.byFloor !== false,
    unitSystem(),
    scope.kind === 'selection' ? app.levelId : '',
    estimators.all().length,
    catalog.all().length,
    materialDefs.all().length,
  ].join('|');
  const hit = cache.get(key);
  if (hit) return hit;
  const r = collectLines(app, scope, opts);
  cache.set(key, r);
  while (cache.size > 6) cache.delete(cache.keys().next().value as string);
  return r;
}
