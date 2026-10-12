// Where a stair starts and how far it rises. By default a stair starts on
// its level's floor and rises to the next level's floor (Chief's Automatic
// Heights). A stair that starts on a landing starts at the landing's height;
// a straight stair or ramp that runs into a landing stops there, with its
// treads stretched to meet the landing's edge. A custom total rise overrides
// the top (sunken rooms, deck steps). Pure: works on PlanData.

import { dot, type Vec2 } from '../../core/geometry';
import type { Level, PlanData } from '../../core/model';
import { gradeOf } from '../../core/shared';
import { layoutStair, lockedTread, stairFrame, toLocal, toPlan, walklineRadius, type Frame, type StairLayout } from './layout';
import {
  RAMP_MAX_RISE,
  RAMP_SLOPE,
  defaultLandingHeight,
  isArc,
  riserCount,
  stairDefaults,
  treadCount,
  type Stair,
} from './model';

export interface StairHeights {
  /** Absolute height of the stair's bottom. */
  base: number;
  /** Elevation of the floor of the stair's level. */
  floor: number;
  /** Total rise (landings: their height above the base). */
  rise: number;
  /** The rise is automatic (not a custom value). */
  auto: boolean;
  /** Floor-to-floor height from the stair's level to the next. */
  floorToFloor: number;
  above: Level | null;
  /** The top meets the floor of the level above. */
  reachesAbove: boolean;
  /** The run is fixed by a landing at the top. */
  runLock?: number;
  baseLanding?: string;
  topLanding?: string;
  /** Drawn down from the floor: the top is at the floor, the base below it. */
  down?: boolean;
}

export function stairsOf(d: PlanData): Stair[] {
  return Array.isArray(d.stairs) ? d.stairs : [];
}

export function stairsOn(d: PlanData, levelId: string): Stair[] {
  return stairsOf(d).filter((s) => s.levelId === levelId);
}

export function findStair(d: PlanData, id: string): Stair | undefined {
  return stairsOf(d).find((s) => s.id === id);
}

function levelInfo(d: PlanData, levelId: string): { level: Level | undefined; above: Level | null; floorToFloor: number } {
  const i = d.levels.findIndex((l) => l.id === levelId);
  const level = d.levels[i];
  const above = i >= 0 && i < d.levels.length - 1 ? d.levels[i + 1] : null;
  const floorToFloor = level ? (above ? above.elevation - level.elevation : level.height + d.settings.floorThickness) : 108;
  return { level, above, floorToFloor };
}

/** Height of a landing's platform above its level's floor. */
export function landingHeight(d: PlanData, landing: Stair): number {
  if (landing.rise !== undefined) return landing.rise;
  return defaultLandingHeight(levelInfo(d, landing.levelId).floorToFloor, stairDefaults(d));
}

/** Is local point p (of the landing's frame) on the landing, within tol? */
function onLanding(l: Stair, p: Vec2, tol: number): boolean {
  const q = toLocal(stairFrame(l), p);
  const len = l.length ?? l.width;
  return Math.abs(q.x) <= l.width / 2 + tol && Math.abs(q.y) <= len / 2 + tol;
}

/** Distance along a ray (from p in direction dir) to where it enters a landing, or null. */
function rayIntoLanding(l: Stair, p: Vec2, dir: Vec2): number | null {
  const f = stairFrame(l);
  const o = toLocal(f, p);
  const dl = { x: dot(dir, f.right), y: dot(dir, f.fwd) };
  const len = l.length ?? l.width;
  let t0 = -Infinity;
  let t1 = Infinity;
  for (const [o1, d1, half] of [
    [o.x, dl.x, l.width / 2],
    [o.y, dl.y, len / 2],
  ] as const) {
    if (Math.abs(d1) < 1e-9) {
      if (Math.abs(o1) > half) return null;
      continue;
    }
    const a = (-half - o1) / d1;
    const b = (half - o1) / d1;
    t0 = Math.max(t0, Math.min(a, b));
    t1 = Math.min(t1, Math.max(a, b));
  }
  if (t1 < t0 || t1 < 0) return null;
  return t0;
}

/** The point where a stair starts climbing (centre of its first riser line), in plan. */
export function startPoint(s: Stair): Vec2 {
  const f = stairFrame(s);
  if (isArc(s)) {
    const rw = walklineRadius(s);
    return toPlan(f, { x: s.turn === 'left' ? rw : -rw, y: 0 });
  }
  return { x: s.x, y: s.y };
}

/**
 * How far a stair drawn down from a level drops: to the floor below when
 * there is a living floor there, else to the terrain when it is lower
 * (Chief: porch and deck steps), else 30".
 */
export function downDrop(d: PlanData, levelId: string): number {
  const i = d.levels.findIndex((l) => l.id === levelId);
  const floor = d.levels[i]?.elevation ?? 0;
  const below = i > 0 ? d.levels[i - 1] : null;
  // A crawl space or stem-wall foundation is no floor to walk down to.
  if (below && (below.kind === 'floor' || below.height >= 72) && floor - below.elevation >= 6) return floor - below.elevation;
  const toGrade = floor - gradeOf(d.settings);
  if (toGrade >= 6) return toGrade;
  return 30;
}

export function resolveHeights(d: PlanData, s: Stair): StairHeights {
  const { level, above, floorToFloor } = levelInfo(d, s.levelId);
  const floor = level?.elevation ?? 0;
  const out: StairHeights = { base: floor, floor, rise: 0, auto: s.rise === undefined && s.bottom === undefined, floorToFloor, above, reachesAbove: false };
  if (s.type === 'landing') {
    out.rise = landingHeight(d, s);
    return out;
  }
  // Automatic Heights off: both ends where the user put them.
  if (s.bottom !== undefined) {
    out.base = s.bottom;
    out.rise = Math.max(1, s.rise ?? floorToFloor);
    out.reachesAbove = !!above && Math.abs(out.base + out.rise - above.elevation) < 1;
    return out;
  }
  // Drawn down (DN): the top meets this floor.
  if (s.down) {
    out.down = true;
    out.rise = Math.max(1, s.rise ?? (s.type === 'ramp' ? Math.min(RAMP_MAX_RISE, (s.length ?? RAMP_MAX_RISE / RAMP_SLOPE) * RAMP_SLOPE) : downDrop(d, s.levelId)));
    out.base = floor - out.rise;
    return out;
  }
  const landings = stairsOn(d, s.levelId).filter((l) => l.type === 'landing' && l.id !== s.id);
  // Bottom: on a landing?
  const start = startPoint(s);
  let baseRel = 0;
  for (const l of landings) {
    if (!onLanding(l, start, 2)) continue;
    const h = landingHeight(d, l);
    if (h > baseRel) {
      baseRel = h;
      out.baseLanding = l.id;
    }
  }
  out.base = floor + baseRel;
  if (s.rise !== undefined) {
    out.rise = s.rise;
  } else {
    let rise = floorToFloor - baseRel;
    if (s.type === 'ramp') rise = Math.min(RAMP_MAX_RISE, (s.length ?? RAMP_MAX_RISE / RAMP_SLOPE) * RAMP_SLOPE);
    // Top: a straight stair or ramp running into a landing stops on it.
    if (s.type === 'straight' || s.type === 'ramp') {
      const def = stairDefaults(d);
      const n = riserCount(s, Math.max(1, floorToFloor - baseRel), def);
      const nominalRun = s.type === 'ramp' ? s.length ?? RAMP_MAX_RISE / RAMP_SLOPE : Math.max(1, n - 1) * s.tread;
      const f = stairFrame(s);
      let best: { D: number; h: number; id: string } | null = null;
      for (const l of landings) {
        if (l.id === out.baseLanding) continue;
        const D = rayIntoLanding(l, start, f.fwd);
        if (D === null || D < 6 || D > nominalRun + 24) continue;
        const h = landingHeight(d, l);
        if (h <= baseRel + 3) continue;
        if (!best || D < best.D) best = { D, h, id: l.id };
      }
      if (best) {
        rise = best.h - baseRel;
        out.runLock = best.D;
        out.topLanding = best.id;
      }
    }
    out.rise = Math.max(1, rise);
  }
  out.reachesAbove = !!above && Math.abs(out.base + out.rise - above.elevation) < 1;
  return out;
}

export interface StairInfo {
  s: Stair;
  h: StairHeights;
  L: StairLayout;
  f: Frame;
}

/** Heights, layout and frame of a stair in a plan. */
export function stairInfo(d: PlanData, s: Stair): StairInfo {
  const h = resolveHeights(d, s);
  const L = layoutStair(s, h.rise, { defaults: stairDefaults(d), runLock: h.runLock });
  return { s, h, L, f: stairFrame(s) };
}

/** Rise and run problems: risers over the maximum, treads under the minimum (spirals, ramps and landings have none). */
export function riseRunIssues(d: PlanData, info: StairInfo): { riser: boolean; tread: boolean } {
  const { s, L } = info;
  if (s.type === 'landing' || s.type === 'ramp' || s.type === 'spiral') return { riser: false, tread: false };
  const def = stairDefaults(d);
  return { riser: L.rH > def.maxRiser + 1e-6, tread: L.t < def.minTread - 1e-6 };
}

/** Tread depth a drawn run gives a straight stair of a known rise (best-fit risers). */
export function treadForRun(d: PlanData, s: Stair, rise: number, run: number): number {
  const n = Math.max(2, riserCount(s, rise, stairDefaults(d)));
  const treads = treadCount(s.type, n, s.splitLanding);
  return Math.round(lockedTread(run, treads, s.tread) * 16) / 16;
}

/**
 * Make a straight stair's run `run` long (in place), the way its tread
 * setting says: Automatic Treads and Lock Number of Treads change the tread
 * depth; Lock Tread Depth changes the number of treads (and so the risers).
 * With `minTread`, automatic treads never get shallower than that: the run
 * grows past `run` instead (Draw Stairs keeps a code-sized tread).
 */
export function fitRun(d: PlanData, s: Stair, run: number, opts: { minTread?: number } = {}): void {
  const rise = resolveHeights(d, s).rise;
  if (s.treadLock === 'depth') {
    const treads = Math.max(1, Math.round(run / Math.max(1, s.tread)));
    s.risers = treads + 1;
    return;
  }
  let t = treadForRun(d, s, rise, run);
  if (opts.minTread && !s.treadLock) t = Math.max(t, opts.minTread);
  s.tread = t;
}
