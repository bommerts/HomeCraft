// Run lookups against the app's store, heights in context, and the snapping
// used by the Pipe/Duct tools and run editing (run vertices and segments,
// fixture connection points, square or 45° legs).

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import { catalog, type ToolPointer } from '../../core/registry';
import { isHvacCategory, isPlumbingCategory } from './catalog';
import { fixtureUnits, gasUnit } from './fixtures';
import { diagPoint, kindInfo, orthoPoint, runBaseHeight, type MepRun, type RunSystem } from './model';

export function allRuns(app: App): MepRun[] {
  return app.store.data.mepRuns ?? [];
}

export function runsOn(app: App, levelId: string): MepRun[] {
  return allRuns(app).filter((r) => r.levelId === levelId);
}

export function runById(app: App, id: string): MepRun | undefined {
  return allRuns(app).find((r) => r.id === id);
}

/** The plan's run list (created if missing). Call inside a commit. */
export function ensureRuns(d: PlanData): MepRun[] {
  if (!Array.isArray(d.mepRuns)) d.mepRuns = [];
  return d.mepRuns;
}

export function findRun(d: PlanData, id: string): MepRun | undefined {
  return (d.mepRuns ?? []).find((r) => r.id === id);
}

/** Absolute height of a run's centerline at its first point. */
export function baseHeightOf(app: App, run: Pick<MepRun, 'levelId' | 'elevation' | 'z'>): number {
  const level = app.store.level(run.levelId) ?? app.level();
  return runBaseHeight(run, level, app.store.levelAbove(level.id), app.store.data.settings.floorThickness);
}

/** Height of a run's centerline above its level's floor. */
export function heightAboveFloor(app: App, run: Pick<MepRun, 'levelId' | 'elevation' | 'z'>): number {
  return baseHeightOf(app, run) - app.store.elevation(run.levelId);
}

// ---------------------------------------------------------------------------
// Snapping

export type MepSnapKind = 'vertex' | 'run' | 'fixture' | 'ortho' | 'diag' | 'align' | 'grid';

/** How legs are drawn: square (default), 45° and 90° (Shift held), any angle (Ctrl held). */
export type AngleMode = 'ortho' | 'diag' | 'free';

/** Chief's hold keys while drawing: Ctrl = any angle, Shift = 45°/90°, else square legs. */
export function angleModeOf(e: Pick<ToolPointer, 'shift' | 'ctrl'>): AngleMode {
  return e.ctrl ? 'free' : e.shift ? 'diag' : 'ortho';
}

export interface MepSnap {
  point: Vec2;
  kind: MepSnapKind;
}

interface Targets {
  points: { p: Vec2; kind: 'vertex' | 'fixture' }[];
  segments: [Vec2, Vec2][];
}

function targets(app: App, levelId: string, system: RunSystem | undefined, exceptRunId?: string): Targets {
  const points: Targets['points'] = [];
  const segments: [Vec2, Vec2][] = [];
  for (const r of runsOn(app, levelId)) {
    // Pipes connect only to their own system (hot to hot, drains to drains and vents...).
    if (r.id === exceptRunId || (system && kindInfo(r.kind).system !== system)) continue;
    for (const p of r.pts) points.push({ p, kind: 'vertex' });
    for (let i = 1; i < r.pts.length; i++) segments.push([r.pts[i - 1], r.pts[i]]);
  }
  for (const o of app.store.objectsOn(levelId)) {
    const item = catalog.get(o.catalogId);
    if (!item) continue;
    const units = fixtureUnits(o);
    const gas = gasUnit(o);
    if (units.length || gas) {
      // Only the connections that match the system being drawn.
      for (const u of units) {
        const want = system === 'hot' ? [u.ports.hot] : system === 'cold' ? [u.ports.cold] : system === 'dwv' ? [u.ports.drain, u.vent] : system ? [] : [u.ports.hot, u.ports.cold, u.ports.drain];
        for (const p of want) if (p) points.push({ p, kind: 'fixture' });
      }
      if (gas && (!system || system === 'gas')) points.push({ p: gas.port, kind: 'fixture' });
    } else if (isPlumbingCategory(item.category) || isHvacCategory(item.category)) {
      points.push({ p: { x: o.x, y: o.y }, kind: 'fixture' });
    }
  }
  return { points, segments };
}

function closestOnSegment(p: Vec2, a: Vec2, b: Vec2): { point: Vec2; d: number } {
  const abx = b.x - a.x;
  const aby = b.y - a.y;
  const l2 = abx * abx + aby * aby;
  const t = l2 < 1e-9 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * abx + (p.y - a.y) * aby) / l2));
  const point = { x: a.x + abx * t, y: a.y + aby * t };
  return { point, d: Math.hypot(p.x - point.x, p.y - point.y) };
}

/**
 * Snap the cursor for drawing or editing runs: run vertices and fixture
 * connections first, then (relative to `from`) a square or 45° leg — onto a
 * run it crosses, or (square legs) lined up with a nearby target — else a
 * point on a run, else the editor's grid/wall snapping.
 */
export function snapMep(app: App, e: ToolPointer, opts: { from?: Vec2 | null; angles: AngleMode; exceptRunId?: string; system?: RunSystem }): MepSnap {
  const zoom = Math.max(app.editor.zoom, 0.01);
  const tol = 8 / zoom;
  const p = e.p;
  const t = targets(app, app.levelId, opts.system, opts.exceptRunId);
  let best: MepSnap | null = null;
  let bestD = tol;
  for (const q of t.points) {
    const d = Math.hypot(q.p.x - p.x, q.p.y - p.y);
    if (d < bestD) {
      bestD = d;
      best = { point: { x: q.p.x, y: q.p.y }, kind: q.kind };
    }
  }
  if (best) return best;
  const grid = Number(app.prefs.get('grid')) || 1;
  const from = opts.from;
  if (from && opts.angles !== 'free') {
    const q = opts.angles === 'diag' ? diagPoint(from, p, grid) : orthoPoint(from, p, grid);
    const len = Math.hypot(q.x - from.x, q.y - from.y);
    const kind: MepSnapKind = opts.angles === 'diag' && Math.abs(q.x - from.x) > 1e-6 && Math.abs(q.y - from.y) > 1e-6 ? 'diag' : 'ortho';
    if (len < 1e-6) return { point: q, kind };
    const u = { x: (q.x - from.x) / len, y: (q.y - from.y) / len };
    // Onto a run the leg crosses.
    let hit: Vec2 | null = null;
    let hitD = tol;
    for (const [a, b] of t.segments) {
      const sx = b.x - a.x;
      const sy = b.y - a.y;
      const den = u.x * sy - u.y * sx;
      if (Math.abs(den) < 1e-9) continue;
      const tt = ((a.x - from.x) * sy - (a.y - from.y) * sx) / den;
      const ss = ((a.x - from.x) * u.y - (a.y - from.y) * u.x) / den;
      if (ss < -1e-9 || ss > 1 + 1e-9 || tt < 0.5) continue;
      if (Math.abs(tt - len) < hitD) {
        hitD = Math.abs(tt - len);
        hit = { x: Math.round((from.x + u.x * tt) * 100) / 100, y: Math.round((from.y + u.y * tt) * 100) / 100 };
      }
    }
    if (hit) return { point: hit, kind: 'run' };
    if (kind === 'ortho') {
      // Line up with a target's x (vertical legs: y).
      const horizontal = Math.abs(q.y - from.y) < 1e-9;
      let al: number | null = null;
      let alD = tol;
      for (const tp of t.points) {
        const dd = horizontal ? Math.abs(tp.p.x - q.x) : Math.abs(tp.p.y - q.y);
        if (dd < alD) {
          alD = dd;
          al = horizontal ? tp.p.x : tp.p.y;
        }
      }
      if (al !== null) return { point: horizontal ? { x: al, y: from.y } : { x: from.x, y: al }, kind: 'align' };
    }
    return { point: q, kind };
  }
  let seg: Vec2 | null = null;
  let segD = tol;
  for (const [a, b] of t.segments) {
    const c = closestOnSegment(p, a, b);
    if (c.d < segD) {
      segD = c.d;
      seg = c.point;
    }
  }
  if (seg) return { point: { x: Math.round(seg.x * 100) / 100, y: Math.round(seg.y * 100) / 100 }, kind: 'run' };
  const s = e.snap({ from: from ?? null, free: true, joints: true, points: false });
  return { point: s.point, kind: 'grid' };
}
