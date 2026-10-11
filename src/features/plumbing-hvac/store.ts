// Run lookups against the app's store, heights in context, and the snapping
// used by the Pipe/Duct tools and run editing (run vertices and segments,
// fixture connection points, orthogonal legs).

import type { App } from '../../core/app';
import { frame } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject, PlanData } from '../../core/model';
import { catalog, type ToolPointer } from '../../core/registry';
import { isHvacCategory, isPlumbingCategory, MEP_ITEMS } from './catalog';
import { kindInfo, orthoPoint, runBaseHeight, type MepRun, type RunSystem } from './model';
import { fixtureProfile, type FixtureProfile } from './routing';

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
// Fixture connection points

export interface FixturePorts {
  hot?: Vec2;
  cold?: Vec2;
  drain?: Vec2;
}

const round = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 4) / 4, y: Math.round(p.y * 4) / 4 });

/** Where a fixture's hot (left), cold (right) and drain connect, in plan coordinates. */
export function fixturePorts(o: PlacedObject, prof: FixtureProfile): FixturePorts {
  const local = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const back = -o.depth / 2;
  const off = Math.min(4, o.width / 3);
  const out: FixturePorts = {};
  if (prof.hot) out.hot = round(local({ x: prof.cold ? -off : 0, y: back + Math.min(2, o.depth / 2) }));
  if (prof.cold) out.cold = round(local({ x: prof.hot ? off : 0, y: back + Math.min(2, o.depth / 2) }));
  if (prof.drain) out.drain = round(local({ x: 0, y: back + Math.min(prof.drainFromBack, o.depth / 2) }));
  return out;
}

/** The plumbing profile of a placed object (null when it has no water connections). */
export function profileOf(o: PlacedObject): FixtureProfile | null {
  const item = catalog.get(o.catalogId);
  if (!item) return null;
  const info = MEP_ITEMS.get(item.id);
  if (info && info.role !== 'plumbing-fixture') return null;
  return fixtureProfile(item);
}

// ---------------------------------------------------------------------------
// Snapping

export type MepSnapKind = 'vertex' | 'run' | 'fixture' | 'ortho' | 'align' | 'grid';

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
    const prof = profileOf(o);
    if (prof) {
      // Only the connection that matches the system being drawn.
      const ports = fixturePorts(o, prof);
      const want = system === 'hot' ? [ports.hot] : system === 'cold' ? [ports.cold] : system === 'dwv' ? [ports.drain] : system ? [] : [ports.hot, ports.cold, ports.drain];
      for (const p of want) if (p) points.push({ p, kind: 'fixture' });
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
 * connections first, then (relative to `from`) an orthogonal leg — onto a
 * run it crosses, or lined up with a nearby target — else a point on a run,
 * else the editor's grid/wall snapping.
 */
export function snapMep(app: App, e: ToolPointer, opts: { from?: Vec2 | null; ortho: boolean; exceptRunId?: string; system?: RunSystem }): MepSnap {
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
  if (from && opts.ortho) {
    const q = orthoPoint(from, p, grid);
    const horizontal = q.y === from.y;
    // Onto a run the leg crosses.
    let hit: Vec2 | null = null;
    let hitD = tol;
    for (const [a, b] of t.segments) {
      const [ua, ub, va, vb] = horizontal ? [a.y, b.y, a.x, b.x] : [a.x, b.x, a.y, b.y];
      const c = horizontal ? from.y : from.x;
      if ((ua - c) * (ub - c) > 0 || Math.abs(ub - ua) < 1e-9) continue;
      const along = va + ((vb - va) * (c - ua)) / (ub - ua);
      const cur = horizontal ? q.x : q.y;
      if (Math.abs(along - cur) < hitD) {
        hitD = Math.abs(along - cur);
        hit = horizontal ? { x: along, y: from.y } : { x: from.x, y: along };
      }
    }
    if (hit) return { point: hit, kind: 'run' };
    // Line up with a target's x (vertical legs: y).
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
    return { point: q, kind: 'ortho' };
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
