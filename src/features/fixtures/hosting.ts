// Chief's Special Placement for library objects (Symbol Specification >
// Options panel):
//
// - 'sits'    Sits on Cabinet or Table: placed or moved onto a cabinet,
//             countertop, table, shelf or other furniture, the object lands
//             on its top (table lamps, vases, books). Its height above that
//             top is its Offset from Surface (0 unless the user edits the
//             elevation). Where nothing is under it, it keeps the library
//             elevation.
// - 'counter' Inserts into Countertop: a sink or cooktop dropped on a base
//             cabinet, vanity or island is inserted into it: turned and
//             centred on the cabinet, its rim at the countertop (the
//             Vertical Offset), and the countertop is cut for it
//             (features/cabinets/runs.ts insertedCutouts).
//
// Both remember the object they rest on (PlacedObject.host) and their pose
// relative to it, so they move, rotate and follow height changes with it;
// inserted fixtures are also copied and deleted with their cabinet [M
// p.648]. `syncHosted` (a normalizer) keeps this true after every edit,
// whichever tool made it; `wrapObjectEntity` makes them follow live while
// their cabinet or table is dragged and draws them above it.

import type { App } from '../../core/app';
import { frame } from '../../core/drawing';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlacedObject, type PlanData } from '../../core/model';
import { catalog, entityTypes, registerEntityType, type DragSession, type EntityType, type Handle } from '../../core/registry';
import { hasCountertop, isCabinet, kindOf, opt, seatingOf, type CabinetProps } from '../cabinets/spec';
import { planCounterFootprint } from '../cabinets/shapes';
import { defOf } from './defs';
import { COUNTER } from './sinks';

export type SpecialPlacement = 'sits' | 'counter';

declare module '../../core/registry' {
  interface CatalogItem {
    /** Chief's Special Placement: Sits on Cabinet or Table, or Inserts into Countertop (features/fixtures/hosting.ts). */
    special?: SpecialPlacement;
    /**
     * Height of the top other objects sit on, above this object's bottom
     * (default: its full height for tables, desks, dressers, shelves and
     * cabinets), or a function of the placed object; false: nothing sits on it.
     */
    surface?: number | false | ((o: PlacedObject) => number | false);
  }
}

/** What a 'sits' or 'counter' object rests on, and where it was when last synchronised. */
export interface ObjectHost {
  /** Id of the cabinet, table... it rests on or is inserted into ('' = nothing: it stands on its own). */
  id: string;
  /** Pose relative to the host: offset in the host's local frame, rotation difference. */
  lx: number;
  ly: number;
  lr: number;
  /** Height of the object's bottom above the host's top (Offset from Surface); without a host, above the floor. */
  dz: number;
  /** The object's own pose when last synchronised, to tell its own moves from its host's. */
  x: number;
  y: number;
  r: number;
  z: number;
}

declare module '../../core/model' {
  interface PlacedObject {
    /** Sits on / inserted into another object (features/fixtures/hosting.ts). */
    host?: ObjectHost;
  }
}

/** Clipboard key carrying a cabinet's inserted fixtures. */
const INSERTED = '__insertedFixtures';
const EPS = 1e-4;
/** Supports whose bottom is at least this high are "raised" (wall cabinets, wall shelves). */
const RAISED = 12;

const r3 = (v: number): number => Math.round(v * 1000) / 1000;
const near = (a: number, b: number): boolean => Math.abs(a - b) < EPS;

function normAngle(a: number): number {
  const TAU = Math.PI * 2;
  let r = a % TAU;
  if (r > Math.PI) r -= TAU;
  if (r <= -Math.PI) r += TAU;
  return Math.abs(r) < 1e-9 ? 0 : r;
}
const nearAngle = (a: number, b: number): boolean => Math.abs(normAngle(a - b)) < EPS;

/** The Special Placement of a placed object's library item. */
export function specialOf(o: Pick<PlacedObject, 'catalogId'>): SpecialPlacement | undefined {
  return catalog.get(o.catalogId)?.special;
}

// Furniture whose top things sit on (by name: everything named like a table,
// desk, dresser, shelf...). Seating, beds, lamps and rugs are not surfaces.
const SURFACE_NAME =
  /\b(tables?|desks?|dressers?|night ?stands?|nightstands?|chests?|consoles?|sideboards?|buffets?|credenzas?|cabinets?|bookcases?|bookshel(f|ves)|shel(f|ves)|shelving|hutch|vanity|counters?|islands?|workbench|benches|bench|ottomans?|piano|files?|filing|carts?|armoires?|wardrobes?|stands?)\b/i;
const NOT_SURFACE = /\b(chairs?|stools?|sofas?|loveseats?|sectional|beds?|cribs?|lamps?|lights?|rugs?|mats?|plants?|trees?|tubs?|showers?|toilets?|sinks?|mirrors?|tv|television|umbrellas?|curtains?|drapes?)\b/i;

/** Top of `c` that things sit on, above the level floor, or null when nothing sits on it. */
export function surfaceTop(plan: PlanData, c: PlacedObject): number | null {
  if (specialOf(c)) return null;
  if (isCabinet(c)) return c.elevation + c.height + (hasCountertop(plan, c) ? Math.max(0, opt(plan, c, 'counterThickness')) : 0);
  const item = catalog.get(c.catalogId);
  if (!item || item.mount === 'ceiling') return null;
  const own = typeof item.surface === 'function' ? item.surface(c) : item.surface;
  if (own === false) return null;
  if (typeof own === 'number' && Number.isFinite(own)) return c.elevation + Math.max(0, Math.min(own, c.height));
  if (!SURFACE_NAME.test(item.name) || NOT_SURFACE.test(item.name)) return null;
  return c.elevation + c.height;
}

/** Countertop surface of a base cabinet, vanity or island (things are inserted into it), or null. */
export function counterTop(plan: PlanData, c: PlacedObject): number | null {
  if (!isCabinet(c) || !hasCountertop(plan, c)) return null;
  return c.elevation + c.height + Math.max(0, opt(plan, c, 'counterThickness'));
}

function topFor(plan: PlanData, c: PlacedObject, sp: SpecialPlacement): number | null {
  return sp === 'counter' ? counterTop(plan, c) : surfaceTop(plan, c);
}

/** Is plan point p over the object's footprint (a cabinet's countertop footprint)? */
function over(c: PlacedObject, p: Vec2): boolean {
  if (isCabinet(c)) {
    try {
      if (pointInPolygon(p, planCounterFootprint(c).pts)) return true;
    } catch {
      // fall back to the box
    }
  }
  const cos = Math.cos(c.rotation);
  const sin = Math.sin(c.rotation);
  const dx = p.x - c.x;
  const dy = p.y - c.y;
  const lx = dx * cos + dy * sin;
  const ly = -dx * sin + dy * cos;
  return Math.abs(lx) <= c.width / 2 + 1e-6 && Math.abs(ly) <= c.depth / 2 + 1e-6;
}

/**
 * What an object at plan point p would rest on: for 'counter', the highest
 * countertop under it; for 'sits', the highest top among floor-standing
 * furniture under it, else the lowest raised one (a wall cabinet or shelf).
 */
export function supportAt(plan: PlanData, o: PlacedObject, p: Vec2, sp: SpecialPlacement = specialOf(o) ?? 'sits'): { host: PlacedObject; top: number } | null {
  let floor: { host: PlacedObject; top: number } | null = null;
  let raised: { host: PlacedObject; top: number } | null = null;
  for (const c of plan.objects) {
    if (c.id === o.id || c.levelId !== o.levelId || c.host?.id === o.id) continue;
    const top = topFor(plan, c, sp);
    if (top === null || !over(c, p)) continue;
    if (sp === 'counter' || c.elevation < RAISED) {
      if (!floor || top > floor.top) floor = { host: c, top };
    } else if (!raised || top < raised.top) raised = { host: c, top };
  }
  return floor ?? raised;
}

/** Vertical offset of a newly landed object above its host's top: counter sinks hang 1/2" below the countertop surface. */
function defaultDz(o: PlacedObject, sp: SpecialPlacement): number {
  if (sp !== 'counter') return 0;
  return defOf(o)?.fx.counter === 'in' ? -COUNTER : 0;
}

function snapshot(o: PlacedObject, host: PlacedObject | null, dz: number): void {
  let lx = 0;
  let ly = 0;
  let lr = 0;
  if (host) {
    const c = Math.cos(host.rotation);
    const s = Math.sin(host.rotation);
    const dx = o.x - host.x;
    const dy = o.y - host.y;
    lx = dx * c + dy * s;
    ly = -dx * s + dy * c;
    lr = normAngle(o.rotation - host.rotation);
  }
  o.host = { id: host?.id ?? '', lx: r3(lx), ly: r3(ly), lr, dz: r3(dz), x: o.x, y: o.y, r: o.rotation, z: o.elevation };
}

/** Rest `o` on `host` (null: on nothing) with the given offset above its top. */
export function attach(plan: PlanData, o: PlacedObject, host: PlacedObject | null, dz?: number): void {
  const sp = specialOf(o) ?? 'sits';
  const top = host ? topFor(plan, host, sp) : null;
  if (host && top !== null) {
    const off = dz ?? defaultDz(o, sp);
    o.elevation = r3(top + off);
    snapshot(o, host, off);
  } else snapshot(o, null, o.elevation);
}

/**
 * Insert a counter fixture into a cabinet the way Chief does: square to the
 * cabinet (the quarter turn nearest the fixture's own) and centred on its
 * box, half the front overhang forward; on a double vanity, centred on the
 * half it was dropped on.
 */
function centreIn(plan: PlanData, o: PlacedObject, cab: PlacedObject): void {
  const quarter = Math.round(normAngle(o.rotation - cab.rotation) / (Math.PI / 2)) * (Math.PI / 2);
  const c = Math.cos(cab.rotation);
  const s = Math.sin(cab.rotation);
  const kind = kindOf(cab);
  let lx = 0;
  if (kind?.type === 'vanity-double') {
    const at = (o.x - cab.x) * c + (o.y - cab.y) * s;
    lx = (at < 0 ? -1 : 1) * (cab.width / 4 + 1);
  }
  // An island's seating overhang is at its back: centre on the cabinet box in front of it.
  const seating = kind?.type === 'island' ? seatingOf(cab) : 0;
  const ly = seating / 2 + Math.max(0, opt(plan, cab, 'overhang')) / 2;
  o.rotation = normAngle(cab.rotation + quarter);
  o.x = r3(cab.x + lx * c - ly * s);
  o.y = r3(cab.y + lx * s + ly * c);
}

/** A sink inserted into a cabinet replaces the cabinet's own built-in sink; a cooktop an island's built-in cooktop. */
function replaceBuiltIn(o: PlacedObject, cab: PlacedObject): void {
  const k = kindOf(cab);
  if (!k) return;
  const fam = defOf(o)?.fx.family ?? '';
  const p = (cab.props ??= {}) as CabinetProps;
  if (/sink/.test(fam)) {
    if (k.type === 'sink') p.sink = 'none';
    else if (k.family === 'vanity') p.vanitySink = 'none';
    else if (k.type === 'island' && p.fixture === 'sink') p.fixture = 'none';
  } else if (fam === 'cooktop' && k.type === 'island' && p.fixture === 'cooktop') p.fixture = 'none';
}

/** Land a newly placed object: on what is under it (inserting counter fixtures), else where it is. */
function land(plan: PlanData, o: PlacedObject, sp: SpecialPlacement, at?: Vec2): void {
  let s = supportAt(plan, o, { x: o.x, y: o.y }, sp);
  if (!s && at) {
    // Dropped on a table near a wall: the place tool backed it onto the wall; it belongs where it was clicked.
    s = supportAt(plan, o, at, sp);
    if (s) {
      o.x = r3(at.x);
      o.y = r3(at.y);
    }
  }
  if (!s) {
    snapshot(o, null, o.elevation);
    return;
  }
  if (sp === 'counter') {
    centreIn(plan, o, s.host);
    replaceBuiltIn(o, s.host);
  }
  attach(plan, o, s.host);
}

/** The object moved by itself: rest it on whatever is under its new position. */
function reland(plan: PlanData, o: PlacedObject, sp: SpecialPlacement, wasOn: PlacedObject | null): void {
  const prev = o.host;
  const s = supportAt(plan, o, { x: o.x, y: o.y }, sp);
  if (s) {
    // Moving from one surface to another keeps the Offset from Surface.
    const dz = prev?.id && wasOn ? prev.dz : defaultDz(o, sp);
    attach(plan, o, s.host, dz);
    return;
  }
  // Moved off its table onto the floor: back to the library elevation (counter fixtures keep theirs).
  if (sp === 'sits' && prev?.id && wasOn) o.elevation = catalog.get(o.catalogId)?.elevation ?? o.elevation;
  snapshot(o, null, o.elevation);
}

/** Pointer position of a fresh library placement (set by the feature while the place tool is active). */
let placingAt: (() => Vec2 | null) | null = null;
export function setPlacingPointer(fn: (() => Vec2 | null) | null): void {
  placingAt = fn;
}

/**
 * Keep every 'sits'/'counter' object on what it rests on (the normalizer):
 * new objects land; objects whose host moved, turned or changed height
 * follow it; objects moved by themselves land on whatever is under them;
 * an edited elevation becomes the Offset from Surface. Inserted fixtures
 * are kept after their cabinet in the object list so they draw over it.
 */
export function syncHosted(plan: PlanData): void {
  const objs = plan.objects;
  if (!Array.isArray(objs)) return;
  const byId = new Map(objs.map((o) => [o.id, o]));
  for (const o of objs) {
    const sp = specialOf(o);
    if (!sp) {
      if (o.host) delete o.host;
      continue;
    }
    const h = o.host;
    if (!h || typeof h !== 'object') {
      land(plan, o, sp, placingAt?.() ?? undefined);
      continue;
    }
    const cand = h.id ? byId.get(h.id) : undefined;
    const host = cand && cand.levelId === o.levelId && cand.id !== o.id && topFor(plan, cand, sp) !== null ? cand : null;
    const moved = !near(o.x, h.x) || !near(o.y, h.y) || !nearAngle(o.rotation, h.r);
    if (moved) {
      reland(plan, o, sp, host);
      continue;
    }
    if (!host) {
      if (h.id) reland(plan, o, sp, null);
      else if (!near(o.elevation, h.z)) snapshot(o, null, o.elevation);
      continue;
    }
    const top = topFor(plan, host, sp)!;
    const dz = near(o.elevation, h.z) ? h.dz : o.elevation - top;
    const c = Math.cos(host.rotation);
    const s = Math.sin(host.rotation);
    o.x = r3(host.x + h.lx * c - h.ly * s);
    o.y = r3(host.y + h.lx * s + h.ly * c);
    o.rotation = normAngle(host.rotation + h.lr);
    o.elevation = r3(top + dz);
    o.host = { ...h, dz: r3(dz), x: o.x, y: o.y, r: o.rotation, z: o.elevation };
  }
  drawAboveHosts(plan);
}

/** Put hosted objects right after their host in the list (objects draw in list order). */
export function drawAboveHosts(plan: PlanData): void {
  const objs = plan.objects;
  const index = new Map(objs.map((o, i) => [o.id, i]));
  let needed = false;
  for (let i = 0; i < objs.length && !needed; i++) {
    const hid = objs[i].host?.id;
    if (hid && (index.get(hid) ?? -1) > i) needed = true;
  }
  if (!needed) return;
  const kids = new Map<string, PlacedObject[]>();
  const rest: PlacedObject[] = [];
  for (const o of objs) {
    const hid = o.host?.id;
    if (hid && index.has(hid) && !objs[index.get(hid)!].host?.id) {
      const list = kids.get(hid) ?? [];
      list.push(o);
      kids.set(hid, list);
    } else rest.push(o);
  }
  const out: PlacedObject[] = [];
  for (const o of rest) out.push(o, ...(kids.get(o.id) ?? []));
  plan.objects = out;
}

/**
 * On load, plans from before Special Placement keep their elevations: an
 * object already standing on a top (within 1") is attached to it, others
 * are marked as standing on their own.
 */
export function migrateHosted(plan: PlanData): void {
  if (!Array.isArray(plan.objects)) return;
  for (const o of plan.objects) {
    const sp = specialOf(o);
    if (!sp) {
      if (o.host) delete o.host;
      continue;
    }
    if (o.host && typeof o.host === 'object' && typeof o.host.id === 'string') continue;
    const s = supportAt(plan, o, { x: o.x, y: o.y }, sp);
    const dz = s ? o.elevation - s.top : 0;
    if (s && Math.abs(dz - defaultDz(o, sp)) <= 1) snapshot(o, s.host, dz);
    else snapshot(o, null, o.elevation);
  }
}

/** Objects resting on `id` (inserted only: just the counter fixtures). */
export function hostedOn(plan: PlanData, id: string, insertedOnly = false): PlacedObject[] {
  return plan.objects.filter((o) => o.host?.id === id && (!insertedOnly || specialOf(o) === 'counter'));
}

// ---------------------------------------------------------------------------
// The 'object' entity: followers, live follow while dragging, copy/delete with the cabinet

function followSession(app: App, s: DragSession): DragSession {
  return {
    move(p, e) {
      s.move(p, e);
      syncHosted(app.store.data);
    },
    end() {
      s.end?.();
    },
  };
}

/** Wrap the current 'object' entity type (call from a feature's init, after other wrappers). */
export function wrapObjectEntity(): void {
  const base = entityTypes.get('object');
  if (!base) return;
  const wrapped: EntityType = {
    ...base,
    remove(d, id) {
      base.remove?.(d, id);
      // Inserted fixtures go with their cabinet.
      d.objects = d.objects.filter((o) => !(o.host?.id === id && specialOf(o) === 'counter'));
    },
    followers(app, moving) {
      const own = base.followers?.(app, moving) ?? [];
      const ids = new Set(moving.filter((r) => r.type === 'object').map((r) => r.id));
      if (!ids.size) return own;
      const out = [...own];
      for (const o of app.store.data.objects) {
        if (o.host?.id && ids.has(o.host.id) && !ids.has(o.id)) out.push({ type: 'object', id: o.id });
      }
      return out;
    },
    drag(app, id, start) {
      const s = base.drag?.(app, id, start) ?? null;
      if (!s || !hostedOn(app.store.data, id).length) return s;
      return followSession(app, s);
    },
    handles(app, id) {
      const hs: Handle[] = base.handles?.(app, id) ?? [];
      if (!hostedOn(app.store.data, id).length) return hs;
      return hs.map((h) => ({ ...h, drag: (a: App, start: Vec2) => followSession(a, h.drag(a, start)) }));
    },
    copy(app, id, selection) {
      const o = app.store.object(id);
      // A fixture copied with its cabinet comes along inside the cabinet's copy.
      if (o?.host?.id && specialOf(o) === 'counter' && selection?.some((r) => r.type === 'object' && r.id === o.host!.id)) return null;
      const data = base.copy?.(app, id, selection);
      if (!data || typeof data !== 'object' || !o) return data;
      const kids = hostedOn(app.store.data, id, true);
      if (!kids.length) return data;
      return { ...(data as object), [INSERTED]: kids.map((k) => clone(k)) };
    },
    paste(d, data, levelId, delta) {
      let kids: PlacedObject[] | null = null;
      if (data && typeof data === 'object' && INSERTED in (data as object)) {
        const raw = { ...(data as Record<string, unknown>) };
        kids = Array.isArray(raw[INSERTED]) ? (raw[INSERTED] as PlacedObject[]) : null;
        delete raw[INSERTED];
        data = raw;
      }
      const id = base.paste?.(d, data, levelId, delta) ?? null;
      if (!id || !kids?.length) return id;
      const host = d.objects.find((o) => o.id === id) ?? null;
      for (const k of kids) {
        if (!k || typeof k !== 'object' || !k.catalogId) continue;
        const copy: PlacedObject = { ...clone(k), id: newId('obj'), levelId, x: k.x + delta.x, y: k.y + delta.y };
        d.objects.push(copy);
        attach(d, copy, host, k.host?.dz);
      }
      return id;
    },
  };
  registerEntityType(wrapped);
}

// ---------------------------------------------------------------------------
// Countertop cut-outs of inserted fixtures

/** The plan outline a fixture needs cut in a countertop, or null. */
export function cutoutOf(o: PlacedObject): Vec2[] | null {
  const local = defOf(o)?.cutout?.(o);
  if (!local || local.length < 3) return null;
  const f = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  return local.map(([x, z]) => f({ x, y: z }));
}

/** Plan outlines a cabinet's inserted fixtures cut in its countertop. */
export function insertedCutouts(plan: PlanData, cab: PlacedObject): Vec2[][] {
  const out: Vec2[][] = [];
  for (const o of plan.objects) {
    if (o.host?.id !== cab.id || o.levelId !== cab.levelId) continue;
    const poly = cutoutOf(o);
    if (poly) out.push(poly);
  }
  return out;
}

/** Did the countertop runs really cut the fixture's hole (it is not cut where it would run off the counter)? */
export function counterIsCut(runs: { shapes: { holes: Vec2[][] }[] }[], o: PlacedObject): boolean {
  const poly = o.host?.id ? cutoutOf(o) : null;
  if (!poly) return false;
  const same = (h: Vec2[]): boolean => h.length === poly.length && h.every((p, i) => Math.abs(p.x - poly[i].x) < 1e-6 && Math.abs(p.y - poly[i].y) < 1e-6);
  return runs.some((r) => r.shapes.some((s) => s.holes.some(same)));
}
