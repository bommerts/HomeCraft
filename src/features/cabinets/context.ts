// Plan-derived cabinet data shared by the drawers, builders, catalog items
// and dialogs: countertop runs, automatic fillers, blind corners, exposed
// ends and custom countertops, cached per plan revision and level.

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject, PlanData } from '../../core/model';
import { catalog } from '../../core/registry';
import { autoFillers, blindOf, type AutoFiller } from './fillers';
import { computeRuns, runEnv, type CounterRun } from './runs';
import { sideContacts, type SnapEnv } from './snap';
import { isCabinet, kindOf, type CounterEdge } from './spec';

/** The running app (set in init); undefined before start-up, e.g. for early library thumbnails. */
let appRef: App | null = null;

export function setApp(app: App): void {
  appRef = app;
}

export function getAppRef(): App | null {
  return appRef;
}

export function planOrUndefined(): PlanData | undefined {
  return appRef?.store.data;
}

/** A custom countertop or counter hole (Build > Cabinet > Custom Countertop / Custom Counter Hole). */
export interface CustomCountertop {
  id: string;
  levelId: string;
  /** Outline (plan inches). */
  pts: Vec2[];
  /** A Custom Counter Hole (cut from the countertop around it). */
  hole?: boolean;
  /** Material id (unset: the base cabinet default countertop material). */
  material?: string;
  /** Thickness; unset = from the cabinet below (Set Thickness From Cabinet). */
  thickness?: number;
  /** Height of the bottom above the floor; unset = from the cabinet below (Set Height from Cabinet). */
  bottom?: number;
  /** Edge indices (pts[i] -> pts[i+1]) with a waterfall to the floor. */
  waterfall?: number[];
  /** Edge profile (unset: the base cabinet default). */
  edge?: CounterEdge;
  label?: string;
}

/** A custom backsplash panel on a wall face (Build > Cabinet > Custom Backsplash). */
export interface CustomBacksplash {
  id: string;
  levelId: string;
  /** Ends along the wall face (plan). */
  a: Vec2;
  b: Vec2;
  /** Unit normal from the wall into the room. */
  n: Vec2;
  /** Bottom and top above the floor. */
  bottom: number;
  top: number;
  thickness: number;
  material?: string;
  wallId?: string;
}

declare module '../../core/model' {
  interface PlanData {
    /** Custom countertops and counter holes (features/cabinets). */
    countertops?: CustomCountertop[];
    /** Custom backsplashes (features/cabinets). */
    backsplashes?: CustomBacksplash[];
  }
}

export const findObj = (d: PlanData, id: string): PlacedObject | undefined => d.objects.find((o) => o.id === id);

function catalogHay(o: PlacedObject): { hay: string; category: string } | null {
  const it = catalog.get(o.catalogId);
  if (!it) return null;
  return { hay: `${it.id} ${it.name} ${(it.keywords ?? []).join(' ')}`.toLowerCase(), category: it.category.toLowerCase() };
}

/** Undercounter appliances (dishwashers, beverage fridges...) get a countertop beside a run. */
export function isUndercounter(o: PlacedObject): boolean {
  if (isCabinet(o) || o.height > 36) return false;
  const c = catalogHay(o);
  return !!c && /dishwasher|under-?counter|under counter|wine (fridge|cooler)|beverage (center|fridge|cooler)|trash compactor|ice maker/.test(c.hay);
}

/** Appliances clip countertop overhangs (ranges, refrigerators) and bump against cabinets. */
export function isAppliance(o: Pick<PlacedObject, 'catalogId'>): boolean {
  const it = catalog.get(o.catalogId);
  return !!it && it.category.toLowerCase().startsWith('appliances');
}

// ---------------------------------------------------------------------------
// Per-revision caches

interface LevelCache {
  walls?: Vec2[][];
  fillers?: AutoFiller[];
  runs?: CounterRun[];
  tops?: Vec2[][];
  blind: Map<string, { left: number; right: number }>;
  exposure: Map<string, { left: boolean; right: boolean; back: boolean }>;
}

let cache: { data: PlanData; rev: number; levels: Map<string, LevelCache> } | null = null;

/** Drop the per-revision cabinet environment cache (e.g. after in-place normalizer edits). */
export function clearCabinetCache(): void {
  cache = null;
}

function levelCache(plan: PlanData, levelId: string): LevelCache {
  const rev = appRef && appRef.store.data === plan ? appRef.store.revision : -1;
  // Plans other than the live one (tests, exports) are not cached across calls.
  if (!cache || cache.data !== plan || cache.rev !== rev || rev < 0) cache = { data: plan, rev, levels: new Map() };
  let c = cache.levels.get(levelId);
  if (!c) cache.levels.set(levelId, (c = { blind: new Map(), exposure: new Map() }));
  return c;
}

/** Wall outline polygons on a level (those objects snap to). */
export function wallPolys(plan: PlanData, levelId: string): Vec2[][] {
  const c = levelCache(plan, levelId);
  return (c.walls ??= runEnv(plan, levelId).walls.map((w) => w.poly));
}

/** Snap environment of a level. */
export function snapEnvFor(plan: PlanData, levelId: string, ignore?: Set<string>): SnapEnv {
  return { objects: plan.objects.filter((o) => o.levelId === levelId), walls: wallPolys(plan, levelId), settings: plan.settings, ignore };
}

/** Automatic fillers on a level. */
export function fillersFor(plan: PlanData, levelId: string): AutoFiller[] {
  const c = levelCache(plan, levelId);
  if (!c.fillers) {
    try {
      c.fillers = autoFillers(
        plan,
        plan.objects.filter((o) => o.levelId === levelId),
        wallPolys(plan, levelId),
      );
    } catch (err) {
      console.error('Cabinet fillers failed', err);
      c.fillers = [];
    }
  }
  return c.fillers;
}

/** Outlines of the custom countertops (not holes) on a level. */
export function customTopsFor(plan: PlanData, levelId: string): Vec2[][] {
  const c = levelCache(plan, levelId);
  return (c.tops ??= (plan.countertops ?? []).filter((t) => t.levelId === levelId && !t.hole && t.pts.length >= 3).map((t) => t.pts));
}

/** Countertop runs on a level. */
export function runsOn(plan: PlanData, levelId: string): CounterRun[] {
  const c = levelCache(plan, levelId);
  if (!c.runs) {
    try {
      c.runs = computeRuns(runEnv(plan, levelId, isUndercounter, isAppliance, { fillers: fillersFor(plan, levelId), customTops: customTopsFor(plan, levelId) }));
    } catch (err) {
      console.error('Countertop runs failed', err);
      c.runs = [];
    }
  }
  return c.runs;
}

export function runsFor(app: App, levelId: string): CounterRun[] {
  return runsOn(app.store.data, levelId);
}

/** How much of a cabinet's front is hidden by cabinets butting into it (model terms). */
export function blindFor(plan: PlanData, o: PlacedObject): { left: number; right: number } {
  const c = levelCache(plan, o.levelId);
  let b = c.blind.get(o.id);
  if (!b) {
    try {
      b = blindOf(
        plan,
        o,
        plan.objects.filter((x) => x.levelId === o.levelId),
      );
    } catch (err) {
      console.error('Blind corner check failed', err);
      b = { left: 0, right: 0 };
    }
    c.blind.set(o.id, b);
  }
  return b;
}

/** Is the cabinet a blind corner cabinet (its front partly hidden)? */
export function isBlindCorner(plan: PlanData, o: PlacedObject): boolean {
  const b = blindFor(plan, o);
  return b.left > 0.5 || b.right > 0.5;
}

/** Which ends of a cabinet are exposed (no cabinet of its tier or wall against them), in model (unmirrored) terms. */
export function exposureOf(plan: PlanData, o: PlacedObject): { left: boolean; right: boolean; back: boolean } {
  const lc = levelCache(plan, o.levelId);
  const hit = lc.exposure.get(o.id);
  if (hit) return hit;
  const env = snapEnvFor(plan, o.levelId);
  const c = sideContacts(o, env, 0.3);
  // Fillers close an end too.
  const fill = fillersFor(plan, o.levelId).filter((f) => f.owner === o.id || f.other === o.id);
  let left = !c.left;
  let right = !c.right;
  if (fill.length) {
    const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
    const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
    for (const f of fill) {
      const cx = f.poly.pts.reduce((s, p) => s + p.x, 0) / f.poly.pts.length - o.x;
      const cy = f.poly.pts.reduce((s, p) => s + p.y, 0) / f.poly.pts.length - o.y;
      const along = cx * ux.x + cy * ux.y;
      const across = cx * uy.x + cy * uy.y;
      // Only fillers beside the cabinet (not one in front of it at a corner) close an end.
      if (Math.abs(across) > o.depth / 2 || Math.abs(along) < o.width / 2 - 0.1) continue;
      if (along > 0) right = false;
      else left = false;
    }
  }
  const k = kindOf(o);
  const back = k?.family === 'island';
  const res = o.mirrored ? { left: right, right: left, back } : { left, right, back };
  lc.exposure.set(o.id, res);
  return res;
}
