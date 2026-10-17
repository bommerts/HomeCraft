// Collects materials-list lines from every registered estimator.
//
// This feature's own estimators tag each line with its floor, room and source
// entities. Other features' estimators return plain EstimateLines for the
// whole plan, so to scope them the collector runs them again on filtered
// copies of the plan and takes differences:
//
// - All floors: a line the plan without any floor items still produces
//   (terrain, paving, fences, permits) is whole-plan work and goes, undivided,
//   to the site's floor. Other lines are split by running each floor alone;
//   what no single floor accounts for comes from floors working together
//   (floor joists need the walls below) and goes to the upper floor of the
//   pair that produces it. An estimator that knows the floor of each line
//   (estimateByLevel: framing members know theirs) has those lines listed on
//   that floor as they are. "Current floor" is the all-floors list restricted
//   to that floor, like Chief's Restrict to Floor.
// - Selection: the selected items alone (and the walls hosting selected doors
//   and windows as context that is not counted). Site items (paving, fences)
//   are isolated the same way; a selected terrain is the plan with it less
//   the plan without it. A selected room adds its finishes (below).
// - Room: the objects whose centre is in the room, the room's floor and
//   ceiling finishes, moldings and subflooring (the plan less the plan
//   without that room), and the wallboard of the wall faces facing it (the
//   parts of its walls along it: a wall others tee into is cut at its T's).
//
// Every line's category is mapped onto Chief's fixed categories.

import type { App } from '../../core/app';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import { PlanStore, type Opening, type PlanData, type Room, type Wall } from '../../core/model';
import { catalog, entityTypes, estimators, materialDefs, type EntityRef, type EstimateLine, type EstimateUnit, type Estimator } from '../../core/registry';
import { unitSystem } from '../../core/units';
import { wallTopAt } from '../rooms/faces';
import { estimateCategory, ROOM_FINISH_CATEGORIES, STRUCTURAL_SOURCE_CATEGORIES } from './categories';
import { OWN_ESTIMATOR_IDS, wallFaces } from './takeoff';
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

/** Selectable plan-wide entities that are a single object rather than a collection: ref type -> plan key. */
export const SINGLETON_ENTITIES: Record<string, string> = { terrain: 'terrain' };
const SINGLETON_KEYS = new Set(Object.values(SINGLETON_ENTITIES));

/** The floor site work belongs to: the first floor (not a basement), like the site feature's objects. */
export function siteLevelId(data: PlanData): string | undefined {
  return (data.levels.find((l) => l.kind === 'floor') ?? data.levels[0])?.id;
}

/** A plan array whose items live on a floor (`levelId`) or in a wall (`wallId`). */
export function isLevelBound(arr: unknown[]): boolean {
  return arr.some((el) => isObj(el) && (str(el.levelId) || str(el.wallId)));
}

export interface PlanFilter {
  wall(w: Wall): boolean;
  /** Floor- or wall-bound items other than walls; `walls` holds the ids of the walls kept. */
  item(el: El, key: string, walls: Set<string>): boolean;
  /** Items of plan-wide collections (paving, fences, property lines...); all kept when absent. */
  siteItem?(el: El, key: string): boolean;
  /** Plan-wide singleton entities by plan key (the terrain); kept when absent. */
  singleton?(key: string): boolean;
}

/**
 * A shallow copy of the plan keeping the walls and floor/wall-bound items the
 * filter accepts, and the plan-wide items and singletons it accepts. Levels,
 * settings and definitions (wall types...) are always kept.
 */
export function filterPlan(data: PlanData, f: PlanFilter): PlanData {
  const walls = data.walls.filter((w) => f.wall(w));
  const ids = new Set(walls.map((w) => w.id));
  const out: Record<string, unknown> = { ...data, walls };
  for (const [key, val] of Object.entries(data)) {
    if (key === 'walls' || key === 'levels') continue;
    if (Array.isArray(val)) {
      if (isLevelBound(val)) out[key] = val.filter((el) => !isObj(el) || (!str(el.levelId) && !str(el.wallId)) || f.item(el, key, ids));
      else if (f.siteItem && val.some(isObj)) out[key] = val.filter((el) => !isObj(el) || f.siteItem!(el, key));
    } else if (f.singleton && SINGLETON_KEYS.has(key) && val !== undefined && !f.singleton(key)) delete out[key];
  }
  return out as unknown as PlanData;
}

/** Everything on one floor (or several). */
export function levelFilter(...levelIds: string[]): PlanFilter {
  const set = new Set(levelIds);
  return {
    wall: (w) => set.has(w.levelId),
    item: (el, _key, walls) => (str(el.wallId) ? walls.has(el.wallId) : set.has(el.levelId as string)),
  };
}

/** Nothing that lives on a floor (the plan-wide baseline). */
export const NO_FLOOR_ITEMS: PlanFilter = { wall: () => false, item: () => false };

/** Only the walls named (and the doors and windows in them). */
export function wallsFilter(wallIds: Set<string>): PlanFilter {
  return { wall: (w) => wallIds.has(w.id), item: (el) => str(el.wallId) && wallIds.has(el.wallId) };
}

/**
 * The selection (plus the doors/windows in selected walls), and the context
 * it needs that must not be counted: the walls hosting selected doors and
 * windows. Its share is E(withSelection) - E(context). Plan-wide collections
 * holding a selected item (paving, fences) keep only the selection; singletons
 * (the terrain) are left out of both (a selected terrain is handled apart).
 */
export function selectionFilters(data: PlanData, ids: Set<string>): { selection: PlanFilter; context: PlanFilter } {
  const hosts = new Set<string>();
  const isolated = new Set<string>();
  for (const [key, val] of Object.entries(data)) {
    if (key === 'walls' || key === 'levels' || !Array.isArray(val)) continue;
    const bound = isLevelBound(val);
    for (const el of val) {
      if (!isObj(el)) continue;
      if (str(el.wallId) && ids.has(String(el.id)) && !ids.has(el.wallId)) hosts.add(el.wallId);
      if (!bound && ids.has(String(el.id))) isolated.add(key);
    }
  }
  const singleton = (): boolean => false;
  return {
    selection: {
      wall: (w) => ids.has(w.id) || hosts.has(w.id),
      item: (el) => ids.has(String(el.id)) || (str(el.wallId) && ids.has(el.wallId)),
      siteItem: (el, key) => !isolated.has(key) || ids.has(String(el.id)),
      singleton,
    },
    context: { wall: (w) => hosts.has(w.id), item: () => false, siteItem: (_el, key) => !isolated.has(key), singleton },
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

export interface AttributeOptions {
  /** Estimator id, stored on the lines. */
  source?: string;
  /** Floor whole-plan lines (and anything no floor accounts for) go to. */
  siteLevel?: string;
  /**
   * Results for adjacent floors together, bottom to top (`perLevel[i]` with
   * `perLevel[i + 1]`), asked for only when single floors leave something out.
   */
  pairs?: () => (Map<string, Agg> | null)[];
}

/**
 * Split an estimator's plan-wide quantities across floors. `full` is its
 * result for the whole plan, `base` for the plan without floor items, and
 * `perLevel` for each floor alone (bottom to top).
 *
 * - A line the baseline produces is whole-plan work (site, permits): it goes
 *   to the site floor undivided.
 * - Otherwise each floor's own quantity is its share (scaled down if the
 *   shares add up to more than the whole). What is left comes from floors
 *   working together: the part a pair of adjacent floors adds over the two
 *   alone goes to the upper floor (its floor system rests on the walls
 *   below). Anything still unaccounted for goes to the floor with the
 *   largest share, else the site floor, so every line has one floor.
 * - Counted pieces ('ea') stay whole on every floor.
 */
export function attributeToLevels(full: Map<string, Agg>, base: Map<string, Agg>, perLevel: [string, Map<string, Agg>][], opts: AttributeOptions = {}): TakeoffLine[] {
  const out: TakeoffLine[] = [];
  const { source, siteLevel } = opts;
  let pairs: (Map<string, Agg> | null)[] | undefined;
  for (const [k, f] of full) {
    if (!(f.qty > EPS)) continue;
    const tol = 1e-6 * Math.max(1, f.qty);
    if ((base.get(k)?.qty ?? 0) > tol) {
      out.push(toLine(f, f.qty, f.extra, { levelId: siteLevel, source, planWide: true }));
      continue;
    }
    const shares = new Map<string, { qty: number; notes?: string[] }>();
    const add = (levelId: string, qty: number, notes?: string[]): void => {
      if (!(qty > tol)) return;
      const s = shares.get(levelId);
      if (s) s.qty += qty;
      else shares.set(levelId, { qty, notes });
    };
    const singles = perLevel.map(([, m]) => Math.max(0, m.get(k)?.qty ?? 0));
    const sum = singles.reduce((s, q) => s + q, 0);
    const scaleBy = sum > f.qty + tol ? f.qty / sum : 1;
    perLevel.forEach(([levelId, m], i) => add(levelId, singles[i] * scaleBy, m.get(k)?.notes));
    let placed = Math.min(f.qty, sum * scaleBy);
    let rest = f.qty - placed;
    if (rest > tol && perLevel.length > 1 && opts.pairs) {
      pairs ??= opts.pairs();
      const inter = perLevel.slice(1).map((_, i) => Math.max(0, (pairs![i]?.get(k)?.qty ?? 0) - singles[i] - singles[i + 1]));
      const total = inter.reduce((s, q) => s + q, 0);
      if (total > tol) {
        const sc = Math.min(1, rest / total);
        inter.forEach((q, i) => add(perLevel[i + 1][0], q * sc, pairs![i]?.get(k)?.notes));
        placed += total * sc;
        rest = f.qty - placed;
      }
    }
    if (rest > tol) {
      const largest = [...shares.entries()].sort((a, b) => b[1].qty - a[1].qty)[0]?.[0];
      const to = largest ?? siteLevel;
      if (to) add(to, rest);
      else out.push(toLine(f, rest, (f.extra * rest) / f.qty, { source }));
    }
    // Pieces are counted whole on each floor (largest remainders get the leftover pieces).
    if (f.unit === 'ea' && Math.abs(f.qty - Math.round(f.qty)) < 1e-6 && shares.size > 1) {
      const list = [...shares.entries()];
      const whole = list.map(([, s]) => Math.floor(s.qty + 1e-6));
      let left = Math.round(f.qty) - whole.reduce((a, b) => a + b, 0);
      const order = list.map((_, i) => i).sort((i, j) => list[j][1].qty - whole[j] - (list[i][1].qty - whole[i]));
      for (const i of order) {
        if (left <= 0) break;
        whole[i] += 1;
        left -= 1;
      }
      list.forEach(([levelId, s], i) => {
        if (whole[i] > 0) s.qty = whole[i];
        else shares.delete(levelId);
      });
    }
    for (const [levelId, s] of shares) {
      const share = { ...f, notes: s.notes?.length ? s.notes : f.notes };
      out.push(toLine(share, s.qty, (f.extra * s.qty) / f.qty, { levelId, source }));
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Running estimators

let scopedRevision = 0;

function nextRevision(): number {
  scopedRevision += 1;
  return -scopedRevision;
}

/** The app with `store` swapped for a read-only store over `data` (for running estimators). */
export function appWithPlan(app: App, data: PlanData): App {
  const store = new PlanStore();
  store.data = data;
  // A unique revision, so estimators that cache by revision never mix plans up.
  store.revision = nextRevision();
  return new Proxy(app, { get: (target, key) => (key === 'store' ? store : Reflect.get(target, key, target)) });
}

/**
 * The app with a store whose rooms (rooms, allRooms, room, roomAt) are only
 * those `keep` accepts. The store's own derived data (outlines, footprints,
 * exterior walls) still sees every room.
 */
export function withRooms(app: App, keep: (r: Room) => boolean): App {
  const real = app.store;
  const rev = nextRevision();
  const store = new Proxy(real, {
    get(t, k) {
      if (k === 'revision') return rev;
      if (k === 'rooms') return (levelId: string) => t.rooms(levelId).filter(keep);
      if (k === 'allRooms') return () => t.allRooms().filter(keep);
      if (k === 'room') return (id: string) => {
        const r = t.room(id);
        return r && keep(r) ? r : undefined;
      };
      if (k === 'roomAt') return (levelId: string, p: Vec2) => t.rooms(levelId).filter(keep).find((r) => pointInPolygon(p, r.center));
      const v = Reflect.get(t, k, t) as unknown;
      return typeof v === 'function' ? (v as (...a: unknown[]) => unknown).bind(t) : v;
    },
  });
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

function run(e: Estimator, app: App, errors: CollectError[], byLevel = false): (EstimateLine & { levelId?: string })[] | null {
  try {
    const r = byLevel && e.estimateByLevel ? e.estimateByLevel(app) : e.estimate(app);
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

/** Map a line's category onto Chief's (the estimator's own becomes the subcategory). */
export function normalizeLine(l: TakeoffLine): TakeoffLine {
  if (l.sourceCategory !== undefined) return l;
  const m = estimateCategory(l.category, { source: l.source, code: l.code, item: l.item });
  const out: TakeoffLine = { ...l, category: m.category, sourceCategory: l.category };
  if (out.subcategory === undefined && m.subcategory) out.subcategory = m.subcategory;
  return out;
}

/** Estimators of doors and windows: a room's list leaves them (and their casings) out, as Chief does. */
const OPENING_ESTIMATORS = new Set(['door-window-library', 'openings']);

/** A room's finish line (Chief's room list): floor/ceiling finishes, wallboard, moldings, subflooring, but no structure, doors or windows. */
export function isRoomFinish(l: TakeoffLine): boolean {
  if (l.source && OPENING_ESTIMATORS.has(l.source)) return false;
  const n = normalizeLine(l);
  return ROOM_FINISH_CATEGORIES.has(n.category) && !STRUCTURAL_SOURCE_CATEGORIES.has((n.sourceCategory ?? '').trim().toLowerCase());
}

/**
 * The walls with a face toward any of the rooms, the parts of them along
 * those faces (their stretches, along each wall from end a: a wall others tee
 * into also runs past other rooms), and the share of those parts' interior
 * face area that faces the rooms.
 */
export function roomWalls(app: App, roomIds: Set<string>): { walls: Set<string>; spans: Map<string, [number, number][]>; ratio: number } {
  const faces = wallFaces(app, { perStretch: true });
  const spans = new Map<string, [number, number][]>();
  for (const f of faces) {
    if (!f.room || !roomIds.has(f.room.id)) continue;
    const list = spans.get(f.wall.id) ?? [];
    if (!list.some(([a, b]) => a === f.stretch.s0 && b === f.stretch.s1)) list.push([f.stretch.s0, f.stretch.s1]);
    spans.set(f.wall.id, list.sort((a, b) => a[0] - b[0]));
  }
  let facing = 0;
  let interior = 0;
  for (const f of faces) {
    if (f.exterior || !f.room || !spans.get(f.wall.id)?.some(([a, b]) => f.stretch.s0 >= a - 1e-6 && f.stretch.s1 <= b + 1e-6)) continue;
    interior += f.area;
    if (roomIds.has(f.room.id)) facing += f.area;
  }
  return { walls: new Set(spans.keys()), spans, ratio: interior > 0 ? facing / interior : 0 };
}

/**
 * The plan with the walls named in `spans` cut to those parts of them (a
 * wall with several parts becomes several walls, as if split at its T's),
 * their doors and windows moved along, and the ids of the parts; for the
 * wallboard of the walls around a room.
 */
export function cutWalls(data: PlanData, spans: Map<string, [number, number][]>): { plan: PlanData; walls: Set<string> } {
  const walls: Wall[] = [];
  const ids = new Set<string>();
  /** Doors and windows of cut walls: moved onto their part, or null outside every part. */
  const moved = new Map<Opening, Opening | null>();
  for (const w of data.walls) {
    const parts = spans.get(w.id);
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
    if (parts) ids.add(w.id);
    if (!parts || L < 1e-9 || (parts.length === 1 && parts[0][0] <= 1e-6 && parts[0][1] >= L - 1e-6)) {
      walls.push(w);
      continue;
    }
    const u = { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L };
    const at = (s: number): Vec2 => ({ x: w.a.x + u.x * s, y: w.a.y + u.y * s });
    const idOf = (i: number): string => (i === 0 ? w.id : `${w.id}~${i}`);
    parts.forEach(([s0, s1], i) => {
      const piece: Wall & { heightB?: number } = { ...w, id: idOf(i), a: at(s0), b: at(s1), height: wallTopAt(w, s0) };
      const topB = wallTopAt(w, s1);
      if (Math.abs(topB - piece.height) > 0.01) piece.heightB = topB;
      else delete piece.heightB;
      walls.push(piece);
      ids.add(piece.id);
    });
    for (const o of data.openings) {
      if (o.wallId !== w.id) continue;
      const i = parts.findIndex(([s0, s1]) => o.offset >= s0 - 1e-6 && o.offset <= s1 + 1e-6);
      moved.set(o, i < 0 ? null : { ...o, wallId: idOf(i), offset: o.offset - parts[i][0] });
    }
  }
  const openings = data.openings.flatMap((o) => {
    const m = moved.get(o);
    return m === undefined ? [o] : m ? [m] : [];
  });
  return { plan: { ...data, walls, openings }, walls: ids };
}

/**
 * All lines for a scope. With `byFloor` (the default) lines from other
 * features over all floors are split by floor; without it they are listed
 * plan-wide (cheaper, for live totals).
 */
export function collectLines(app: App, scope: Scope, opts: { byFloor?: boolean } = {}): Collected {
  if (scope.kind === 'level') {
    // Chief's Restrict to Floor: the all-floors list, that floor's lines.
    const all = collectCached(app, { kind: 'all' });
    return { lines: all.lines.filter((l) => l.levelId === scope.levelId), errors: all.errors };
  }
  const errors: CollectError[] = [];
  const lines: TakeoffLine[] = [];
  const data = app.store.data;
  const siteLevel = siteLevelId(data);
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
  const selLevel = scope.kind === 'selection' ? (levelOfRefs(app, scope.refs) ?? siteLevel) : undefined;
  const selRooms = scope.kind === 'selection' ? scope.refs.filter((r) => r.type === 'room').map((r) => app.store.room(r.id)).filter((r): r is Room => !!r) : [];
  const selSingletons = scope.kind === 'selection' ? scope.refs.filter((r) => SINGLETON_ENTITIES[r.type] && (data as unknown as El)[SINGLETON_ENTITIES[r.type]] !== undefined) : [];
  // Rooms whose finishes are listed: the room of a room list, or selected rooms.
  const finishRooms = room ? [room] : selRooms;
  const finishIds = new Set(finishRooms.map((r) => r.id));
  const faces = finishRooms.length ? roomWalls(app, finishIds) : undefined;
  const noRooms = (a: App): App => withRooms(a, () => false);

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
    let fullAgg: Map<string, Agg> | null | undefined;
    const full = (): Map<string, Agg> | null => (fullAgg === undefined ? (fullAgg = agg(app)) : fullAgg);

    if (scope.kind === 'all') {
      let f: Map<string, Agg> | null;
      // What is left to split floor by floor (all of it, unless the estimator names floors).
      let unplaced = agg;
      if (opts.byFloor !== false && e.estimateByLevel) {
        // The estimator knows the floor of each line: list it there.
        const levelIds = new Set(data.levels.map((l) => l.id));
        const placed = (l: { levelId?: string }): boolean => !!l.levelId && levelIds.has(l.levelId);
        const r = run(e, app, errors, true);
        if (!r) continue;
        const byLevel = new Map<string, EstimateLine[]>();
        for (const l of r) {
          if (!placed(l)) continue;
          const list = byLevel.get(l.levelId!);
          if (list) list.push(l);
          else byLevel.set(l.levelId!, [l]);
        }
        for (const [levelId, ls] of byLevel) for (const a of aggregate(ls).values()) if (a.qty > EPS) lines.push(toLine(a, a.qty, a.extra, { levelId, source: e.id }));
        unplaced = (a: App): Map<string, Agg> | null => {
          const rr = run(e, a, errors, true);
          return rr ? aggregate(rr.filter((l) => !placed(l))) : null;
        };
        f = aggregate(r.filter((l) => !placed(l)));
        if (!f.size) continue;
      } else {
        f = full();
      }
      if (!f) continue;
      if (opts.byFloor === false || !f.size) {
        for (const a of f.values()) if (a.qty > EPS) lines.push(toLine(a, a.qty, a.extra, { source: e.id }));
        continue;
      }
      const base = unplaced(baseline());
      if (!base) continue;
      const per: [string, Map<string, Agg>][] = [];
      let ok = true;
      for (const level of data.levels) {
        const m = unplaced(scoped(`level:${level.id}`, () => filterPlan(data, levelFilter(level.id))));
        if (!m) {
          ok = false;
          break;
        }
        per.push([level.id, m]);
      }
      if (!ok) continue;
      const pairs = (): (Map<string, Agg> | null)[] =>
        data.levels.slice(1).map((upper, i) => unplaced(scoped(`pair:${data.levels[i].id}:${upper.id}`, () => filterPlan(data, levelFilter(data.levels[i].id, upper.id)))));
      lines.push(...attributeToLevels(f, base, per, { source: e.id, siteLevel, pairs }));
      continue;
    }

    if (scope.kind === 'selection') {
      const f = selectionFilters(data, selIds!);
      const withSel = agg(scoped('sel', () => filterPlan(data, f.selection)));
      const ctx = withSel && agg(scoped('sel-context', () => filterPlan(data, f.context)));
      if (withSel && ctx) for (const a of difference(withSel, ctx)) lines.push(toLine(a, a.qty, a.extra, { levelId: selLevel, refs: scope.refs, source: e.id }));
      if (selSingletons.length) {
        // A selected terrain: the plan with it less the plan without it.
        const all = full();
        const without = all && agg(scoped('sel-no-singletons', () => {
          const c = { ...data } as unknown as El;
          for (const r of selSingletons) delete c[SINGLETON_ENTITIES[r.type]];
          return c as unknown as PlanData;
        }));
        if (all && without) for (const a of difference(all, without)) lines.push(toLine(a, a.qty, a.extra, { levelId: siteLevel, refs: selSingletons, source: e.id, planWide: true }));
      }
    } else if (room) {
      // The objects in the room.
      const m = agg(scoped('room', () => filterPlan(data, roomContentsFilter(room.levelId, room.inner))));
      const base = m && agg(baseline());
      if (m && base) for (const a of difference(m, base)) lines.push(toLine(a, a.qty, a.extra, { levelId: room.levelId, roomId: room.id, source: e.id }));
    }

    if (finishRooms.length && faces) {
      const fields: Partial<TakeoffLine> = {
        levelId: finishRooms[0].levelId,
        roomId: room?.id,
        refs: finishRooms.map((r) => ({ type: 'room', id: r.id })),
        source: e.id,
      };
      // The rooms' own finishes, moldings and subflooring: the plan less the plan without those rooms.
      const all = full();
      const without = all && agg(withRooms(app, (r) => !finishIds.has(r.id)));
      if (all && without) {
        for (const a of difference(all, without)) {
          const l = toLine(a, a.qty, a.extra, fields);
          if (isRoomFinish(l)) lines.push(l);
        }
      }
      // Wallboard on the wall faces facing the rooms: that share of the wallboard of the parts of the walls around them.
      if (faces.walls.size && faces.ratio > 0) {
        const key = [...faces.spans].map(([id, parts]) => `${id}@${parts.map((p) => p.join('-')).join('+')}`).sort().join(',');
        const w = agg(noRooms(scoped(`walls:${key}`, () => {
          const cut = cutWalls(data, faces.spans);
          return filterPlan(cut.plan, wallsFilter(cut.walls));
        })));
        const b = w && agg(noRooms(baseline()));
        if (w && b) {
          for (const a of difference(w, b)) {
            const l = normalizeLine(toLine(a, a.qty * faces.ratio, a.extra * faces.ratio, fields));
            if (l.category === 'Wallboard') lines.push(l);
          }
        }
      }
    }
  }
  return { lines: lines.map(normalizeLine), errors };
}

// ---------------------------------------------------------------------------
// A small cache: the side panel and the Materials List ask often.

const caches = new WeakMap<object, Map<string, Collected>>();

/** collectLines, reused while the plan, scope, units and registries are unchanged. */
export function collectCached(app: App, scope: Scope, opts: { byFloor?: boolean } = {}): Collected {
  let cache = caches.get(app.store);
  if (!cache) caches.set(app.store, (cache = new Map()));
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
  while (cache.size > 8) cache.delete(cache.keys().next().value as string);
  return r;
}
