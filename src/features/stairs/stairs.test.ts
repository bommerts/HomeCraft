// Stairs: riser/tread arithmetic, layouts, walk-through heights, automatic
// heights with landings, per-section railings, stairwell openings and
// guards, the specification's sections, railing walls, and the 3D builder
// running headless.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { dist, pointInPolygon, polygonArea, type Vec2, type WallOutline } from '../../core/geometry';
import { PlanStore, addLevel, addWall, emptyPlan, nonExteriorWallKinds, nonRoomWallKinds, type PlanData } from '../../core/model';
import { wallKinds, type Blocker, type Build3DContext, type WalkSurface } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import './index';
import { autoStairwellProblem, makeStairwell, stairOpening } from './autostairwell';
import { buildStair } from './build3d';
import { fitRun, resolveHeights, stairInfo } from './heights';
import { breakDistance, layoutStair, pathLength, toLocal, toPlan, walkHeightAt } from './layout';
import { editToolApplies, editTools } from '../../core/edit-tools';
import { bestFitRisers, makeStair, riserCount, sanitizeStair, stairDefaults, type Stair, type StairType } from './model';
import { railingGaps, stairDoors } from './railgaps';
import { stairRails, wallCover } from './railsides';
import { bestFit, reachComment, sectionRows, setFlightLength, setFlightTreads, stairWarnings } from './spec';
import { openParts, stairwellFor, unionRects } from './stairwell';

/** A plan with two 96" floors (12" floor structure): floor 2 is 108" above floor 1. */
function twoStorey(): PlanData {
  const d = emptyPlan();
  addLevel(d, 'above');
  return d;
}

function withStair(d: PlanData, s: Stair): PlanData {
  d.stairs = [...(d.stairs ?? []), s];
  return d;
}

const stair = (d: PlanData, type: StairType, x = 0, y = 0, rotation = 0, id = 's1'): Stair => makeStair(d, type, id, d.levels[0].id, x, y, rotation);

/** A 6" wall box on a level. */
function box(d: PlanData, levelId: string, x0: number, y0: number, x1: number, y1: number): void {
  const pts = [
    { x: x0, y: y0 },
    { x: x1, y: y0 },
    { x: x1, y: y1 },
    { x: x0, y: y1 },
  ];
  for (let i = 0; i < 4; i++) addWall(d, levelId, pts[i], pts[(i + 1) % 4], 6, 96);
}

/** A Build3DContext that only counts what the builder makes. */
function headless(d: PlanData): { ctx: Build3DContext; surfaces: WalkSurface[]; blockers: Blocker[]; meshes: () => number } {
  const surfaces: WalkSurface[] = [];
  const blockers: Blocker[] = [];
  let meshes = 0;
  const mat = new THREE.MeshBasicMaterial();
  const ctx = {
    plan: d,
    mat: () => mat,
    add: (o: THREE.Object3D) => o.traverse((m) => ((m as THREE.Mesh).isMesh ? (meshes += 1) : 0)),
    addWalkSurface: (w: WalkSurface) => surfaces.push(w),
    addBlocker: (b: Blocker) => blockers.push(b),
  } as unknown as Build3DContext;
  return { ctx, surfaces, blockers, meshes: () => meshes };
}

describe('riser and tread arithmetic', () => {
  it('picks the riser closest to 6 3/4" (Chief\'s Best Fit) without exceeding 7 3/4"', () => {
    expect(bestFitRisers(108)).toBe(16); // 6.75" exactly
    expect(bestFitRisers(105)).toBe(16); // 6.56" beats 7.0"
    expect(bestFitRisers(96)).toBe(14); // 6.86" beats 6.4"
    expect(bestFitRisers(31)).toBe(5); // 6.2" beats 7.75"
    expect(bestFitRisers(32)).toBe(5); // 6.4"
    for (const rise of [20, 54, 87.5, 108, 121.25, 140]) {
      const n = bestFitRisers(rise);
      expect(rise / n).toBeLessThanOrEqual(7.75 + 1e-9);
    }
    // The old 7" target is still available as a plan default.
    expect(bestFitRisers(108, 7)).toBe(15);
  });

  it('honours a fixed riser count and lays out treads at 10 1/2"', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    expect(riserCount(s, 108)).toBe(16);
    const L = layoutStair(s, 108);
    expect(L.n).toBe(16);
    expect(L.rH).toBeCloseTo(6.75, 6);
    expect(L.treads.length).toBe(15);
    expect(L.top[0].y).toBeCloseTo(157.5, 6);
    expect(L.treads[14].top).toBeCloseTo(101.25, 6);
    s.risers = 15;
    expect(layoutStair(s, 108).rH).toBeCloseTo(7.2, 6);
  });

  it('rises to the next floor by default, or a custom rise', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    withStair(d, s);
    const h = resolveHeights(d, s);
    expect(h.rise).toBeCloseTo(108, 6);
    expect(h.reachesAbove).toBe(true);
    s.rise = 21;
    const h2 = resolveHeights(d, s);
    expect(h2.rise).toBe(21);
    expect(h2.reachesAbove).toBe(false);
    expect(layoutStair(s, h2.rise).n).toBe(3);
  });

  it('balances L and U stairs around the landing and fits three winders', () => {
    const d = twoStorey();
    const l = layoutStair(stair(d, 'l'), 108);
    expect(l.n).toBe(16);
    expect(l.treads.filter((t) => t.landing)).toHaveLength(1);
    expect(l.treads.filter((t) => !t.landing)).toHaveLength(14);
    const u = layoutStair(stair(d, 'u'), 108);
    expect(u.treads.filter((t) => !t.landing)).toHaveLength(14);
    const w = layoutStair(stair(d, 'winder'), 108);
    expect(w.treads).toHaveLength(15);
    expect(w.treads.filter((t) => t.poly.length === 3)).toHaveLength(2);
  });

  it('splits a U landing in two, the second one riser higher', () => {
    const d = twoStorey();
    const s = stair(d, 'u');
    s.splitLanding = true;
    const L = layoutStair(s, 108);
    const landings = L.treads.filter((t) => t.landing);
    expect(landings).toHaveLength(2);
    expect(landings[1].top - landings[0].top).toBeCloseTo(L.rH, 6);
    expect(L.treads.filter((t) => !t.landing)).toHaveLength(L.n - 3);
    // The walk climbs one riser from the first landing to the second.
    const inside = (p: Vec2, poly: Vec2[]): boolean => pointInPolygon(p, poly);
    const c0 = landings[0].poly.reduce((m, p) => ({ x: m.x + p.x / 4, y: m.y + p.y / 4 }), { x: 0, y: 0 });
    const c1 = landings[1].poly.reduce((m, p) => ({ x: m.x + p.x / 4, y: m.y + p.y / 4 }), { x: 0, y: 0 });
    expect(walkHeightAt(L, c1, inside)! - walkHeightAt(L, c0, inside)!).toBeCloseTo(L.rH, 6);
  });
});

describe('breaklines', () => {
  it('puts the break where the treads pass 4\' unless a Distance from Start is set', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    // 16 risers at 6 3/4": the 8th tread (index 7) is the first at or above 48"; its middle is 7.5 treads up.
    expect(breakDistance(stairInfo(d, s).L)).toBeCloseTo(7.5 * 10.5, 6);
    s.breakAt = 60;
    const L = stairInfo(d, s).L;
    expect(L.brk?.piece).toBe(0);
    expect(breakDistance(L)).toBeCloseTo(60, 6);
    // Past the top: no break.
    s.breakAt = 400;
    expect(stairInfo(d, s).L.brk).toBeNull();
    // On a U stair the distance runs along the centre line, past the landing into the second flight.
    const u = stair(d, 'u', 0, 0, 0, 'u');
    const Lu = layoutStair({ ...u, breakAt: pathLength(stairInfo(d, u).L) - 20 }, 108);
    const second = Lu.pieces.length - 1;
    expect(Lu.brk?.piece).toBe(second);
  });

  it('Add Breakline / Remove Breakline edit buttons toggle Has Breakline', () => {
    const d = twoStorey();
    withStair(d, stair(d, 'straight'));
    const store = new PlanStore();
    store.load(d);
    const app = { store } as unknown as App;
    const refs = [{ type: 'stair', id: 's1' }];
    const add = editTools.get('stairs.addBreakline')!;
    const remove = editTools.get('stairs.removeBreakline')!;
    expect(editToolApplies(app, add, refs, 'plan')).toBe(false);
    expect(editToolApplies(app, remove, refs, 'plan')).toBe(true);
    remove.run!(app, refs);
    expect(store.data.stairs![0].breakline).toBe(false);
    expect(editToolApplies(app, add, refs, 'plan')).toBe(true);
    add.run!(app, refs);
    expect(store.data.stairs![0].breakline).toBeUndefined();
  });
});

describe('drawing stairs', () => {
  it('keeps a code-sized tread when the drag is short (the run grows instead)', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    withStair(d, s);
    // 10'5" for 16 risers would be 8 5/16" treads at 39°.
    fitRun(d, s, 125, { minTread: 10 });
    expect(s.tread).toBe(10);
    const info = stairInfo(d, s);
    expect(info.L.top[0].y).toBeCloseTo(150, 6);
    expect(stairWarnings(d, info)).toHaveLength(0);
    // A longer drag stretches the treads.
    fitRun(d, s, 180, { minTread: 10 });
    expect(s.tread).toBe(12);
  });

  it('warns about treads under 10" and risers over 7 3/4"', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    withStair(d, s);
    s.tread = 9;
    s.risers = 13;
    const w = stairWarnings(d, stairInfo(d, s));
    expect(w.some((x) => /Treads/.test(x))).toBe(true);
    expect(w.some((x) => /Risers/.test(x))).toBe(true);
  });

  it('Lock Tread Depth changes the number of treads instead of their depth', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    withStair(d, s);
    s.treadLock = 'depth';
    fitRun(d, s, 12 * 10.5);
    expect(s.tread).toBe(10.5);
    expect(s.risers).toBe(13);
    expect(stairInfo(d, s).L.top[0].y).toBeCloseTo(126, 6);
  });

  it('draws stairs down from a floor to the floor below, opening that floor', () => {
    const d = twoStorey();
    const s = makeStair(d, 'straight', 'dn', d.levels[1].id, 0, 0, 0);
    s.down = true;
    withStair(d, s);
    const h = resolveHeights(d, s);
    expect(h.down).toBe(true);
    expect(h.base + h.rise).toBeCloseTo(d.levels[1].elevation, 6);
    expect(h.base).toBeCloseTo(d.levels[0].elevation, 6);
    // The stair passes down through its own floor: the opening is cut there, open at the top where one steps on.
    const well = stairwellFor(d, d.levels[1]);
    expect(well.outlines).toHaveLength(1);
    expect(Math.min(...well.outlines[0].map((p) => p.y))).toBeCloseTo(-157.5, 6);
    expect(well.guards.some((g) => Math.abs(g.a.y + 157.5) < 0.5 && Math.abs(g.b.y + 157.5) < 0.5)).toBe(false);
  });

  it('drops stairs drawn down from the first floor to the terrain', () => {
    const d = twoStorey();
    d.settings.grade = -24;
    const s = stair(d, 'straight');
    s.down = true;
    withStair(d, s);
    const h = resolveHeights(d, s);
    expect(h.rise).toBeCloseTo(24, 6);
    expect(h.base).toBeCloseTo(-24, 6);
  });
});

describe('walk-through surfaces', () => {
  const inside = (p: Vec2, poly: Vec2[]): boolean => pointInPolygon(p, poly);

  it('climbs a straight stair smoothly from floor to floor', () => {
    const d = twoStorey();
    const s = stair(d, 'straight', 100, 200, Math.PI / 2); // climbing toward +x
    withStair(d, s);
    const info = stairInfo(d, s);
    const at = (u: number): number => walkHeightAt(info.L, toLocal(info.f, toPlan(info.f, { x: 0, y: u })), inside)!;
    expect(at(0.01)).toBeCloseTo(3.375, 1);
    expect(at(157.49)).toBeCloseTo(104.625, 1);
    let prev = -1;
    for (let u = 0.5; u < 157.5; u += 3) {
      const h = at(u);
      expect(h).toBeGreaterThan(prev);
      prev = h;
    }
    // Mid-tread heights equal the tread tops.
    for (let k = 0; k < 15; k++) expect(at((k + 0.5) * 10.5)).toBeCloseTo((k + 1) * 6.75, 6);
    expect(walkHeightAt(info.L, { x: 30, y: 50 }, inside)).toBeNull();
  });

  it('follows an L stair up the first flight, across the landing and up the second', () => {
    const d = twoStorey();
    const s = stair(d, 'l');
    withStair(d, s);
    const { L } = stairInfo(d, s);
    const h = (x: number, y: number): number => walkHeightAt(L, { x, y }, inside)!;
    // 16 risers: 8 to the landing (7 treads), landing at 54", then 7 treads.
    const Y1 = 7 * 10.5;
    expect(h(0, 5)).toBeCloseTo(6.75 * (0.5 + 5 / 10.5), 6);
    expect(h(0, Y1 + 18)).toBeCloseTo(54, 6);
    expect(h(17, Y1 + 30)).toBeCloseTo(54, 6);
    const along = [5, 20, 40, 60].map((u) => h(18 + u, Y1 + 18));
    for (let i = 1; i < along.length; i++) expect(along[i]).toBeGreaterThan(along[i - 1]);
    expect(h(18 + 7 * 10.5 - 0.01, Y1 + 18)).toBeCloseTo(108 - 3.375, 1);
    // Walking the walkline 1" at a time, no step exceeds the walker's 14" step-up.
    let prev = 0;
    let steps = 0;
    for (const part of L.path) {
      for (let i = 1; i < part.pts.length; i++) {
        const a = part.pts[i - 1];
        const b = part.pts[i];
        const n = Math.ceil(Math.hypot(b.x - a.x, b.y - a.y));
        for (let k = 0; k <= n; k++) {
          const q = walkHeightAt(L, { x: a.x + ((b.x - a.x) * k) / n + 0.01, y: a.y + ((b.y - a.y) * k) / n + 0.01 }, inside);
          if (q === null) continue;
          expect(Math.abs(q - prev)).toBeLessThan(14);
          prev = q;
          steps += 1;
        }
      }
    }
    expect(steps).toBeGreaterThan(150);
    expect(prev).toBeGreaterThan(100);
  });

  it('registers walk surfaces and blockers from the 3D builder (headless)', () => {
    const d = twoStorey();
    const s = stair(d, 'l', 0, 0, 0);
    withStair(d, s);
    const { ctx, surfaces, blockers, meshes } = headless(d);
    buildStair(ctx, stairInfo(d, s));
    expect(meshes()).toBeGreaterThanOrEqual(5);
    expect(surfaces.length).toBe(3);
    expect(blockers.length).toBeGreaterThan(10);
    const plan = toPlan(stairInfo(d, s).f, { x: 0, y: 30 });
    const hit = surfaces.filter((w) => w.contains(plan)).map((w) => w.heightAt(plan));
    expect(hit[0]).toBeCloseTo(6.75 * (0.5 + 30 / 10.5), 6);
  });

  it('builds every style option without failing', () => {
    const d = twoStorey();
    const styles = ['balusters', 'open', 'middle', 'solid', 'glass', 'cable'] as const;
    styles.forEach((railStyle, i) => {
      for (const type of ['straight', 'l', 'u', 'winder', 'curved', 'spiral', 'ramp', 'landing'] as const) {
        const s = stair(d, type, i * 400, 0, 0, `${type}${i}`);
        Object.assign(s, { railStyle, runnerWidth: 27, openUnderneath: false, newels: i % 2 === 0, splitLanding: true, showWalkline: true, stringers: (['closed', 'open', 'center'] as const)[i % 3] });
        withStair(d, s);
        const { ctx, meshes } = headless(d);
        buildStair(ctx, stairInfo(d, s));
        expect(meshes()).toBeGreaterThan(0);
      }
    });
  });
});

describe('landings and automatic heights', () => {
  it('starts a stair on a landing and stops one that runs into it', () => {
    const d = twoStorey();
    const landing = makeStair(d, 'landing', 'land', d.levels[0].id, 0, -120, 0);
    landing.rise = 57.6;
    const up = stair(d, 'straight', 0, -120 - 19.5, 0, 'up'); // starts on the landing's far edge
    const low = stair(d, 'straight', 0, 0, 0, 'low'); // runs north into the landing
    withStair(d, landing);
    withStair(d, up);
    withStair(d, low);
    const hu = resolveHeights(d, up);
    expect(hu.base).toBeCloseTo(57.6, 6);
    expect(hu.rise).toBeCloseTo(108 - 57.6, 6);
    expect(hu.reachesAbove).toBe(true);
    const hl = resolveHeights(d, low);
    expect(hl.topLanding).toBe('land');
    expect(hl.rise).toBeCloseTo(57.6, 6);
    expect(hl.runLock).toBeCloseTo(120 - 19.5, 6);
    const L = stairInfo(d, low).L;
    expect(L.top[0].y).toBeCloseTo(100.5, 6);
  });

  it('defaults ramps to 1:12 up to 30"', () => {
    const d = twoStorey();
    const r = stair(d, 'ramp');
    withStair(d, r);
    expect(resolveHeights(d, r).rise).toBeCloseTo(30, 6);
    r.length = 120;
    expect(resolveHeights(d, r).rise).toBeCloseTo(10, 6);
  });

  it('takes both heights as given when Automatic Heights is off', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    s.bottom = 12;
    s.rise = 84;
    withStair(d, s);
    const h = resolveHeights(d, s);
    expect(h.base).toBe(12);
    expect(h.rise).toBe(84);
    expect(reachComment(d, stairInfo(d, s))).toMatch(/set manually/);
  });
});

describe('railings per section', () => {
  it('a U stair backed onto a wall keeps the railings on its open flights', () => {
    const d = twoStorey();
    const f1 = d.levels[0].id;
    box(d, f1, 0, 0, 480, 360);
    // Climbing north from y=200, moved so the landing's back is against the north wall's inner face (y=3).
    const s = stair(d, 'u', 330, 200, 0, 'u1');
    withStair(d, s);
    const info0 = stairInfo(d, s);
    // Move it so the landing's back sits on the wall face.
    const backY = Math.min(...info0.L.left.segs.filter((g) => g.key === 'land-back').flatMap((g) => [toPlan(info0.f, g.a).y, toPlan(info0.f, g.b).y]));
    s.y += 3 - backY;
    const rails = stairRails(d, stairInfo(d, s));
    const keys = (side: 'left' | 'right'): string[] => rails[side].segs.map((g) => g.key);
    // Turning right: the outer (left) side is flight 1, the landing's side, back and far side, then flight 2.
    expect(keys('left')).toContain('f1');
    expect(keys('left')).toContain('f2');
    expect(keys('left')).toContain('land-side');
    expect(keys('left')).not.toContain('land-back');
    expect(rails.sections.find((x) => x.id === 'left:land-back')?.atWall).toBe(true);
    expect(rails.sections.find((x) => x.id === 'left:f1')?.atWall).toBe(false);
    // A section forced on keeps its railing at the wall; one forced off loses it.
    s.railEdges = { 'left:land-back': 'on', 'left:f1': 'off' };
    const forced = stairRails(d, stairInfo(d, s));
    expect(forced.left.segs.map((g) => g.key)).toContain('land-back');
    expect(forced.left.segs.map((g) => g.key)).not.toContain('f1');
  });

  it('cuts a side railing only where a wall runs beside it', () => {
    const d = twoStorey();
    const f1 = d.levels[0].id;
    // A wall along the stair's left side for its first 60".
    addWall(d, f1, { x: -21, y: 0 }, { x: -21, y: -60 }, 6, 96);
    const s = stair(d, 'straight');
    withStair(d, s);
    const rails = stairRails(d, stairInfo(d, s));
    expect(rails.left.segs).toHaveLength(1);
    expect(rails.left.segs[0].a.y).toBeCloseTo(60, 6);
    expect(rails.left.segs[0].cutA).toBe(true);
    expect(rails.right.segs[0].a.y).toBeCloseTo(0, 6);
    // The new start post stands on the tread there, not on the floor.
    expect(rails.left.posts[0].bottom).toBeGreaterThan(30);
    expect(wallCover({ x: -18, y: 0 }, { x: -18, y: -157.5 }, { x: -1, y: 0 }, d.walls)[0]).toEqual([0, 60]);
  });

  it('Railing at Wall puts a handrail on the wall where the railing was dropped', () => {
    const d = twoStorey();
    const f1 = d.levels[0].id;
    addWall(d, f1, { x: -21, y: 0 }, { x: -21, y: -60 }, 6, 96);
    const s = stair(d, 'straight');
    withStair(d, s);
    expect(stairRails(d, stairInfo(d, s)).wall).toHaveLength(0);
    s.wallRailLeft = true;
    const rails = stairRails(d, stairInfo(d, s));
    expect(rails.wall).toHaveLength(1);
    const w = rails.wall[0];
    expect([w.a.y, w.b.y]).toEqual([expect.closeTo(0, 6), expect.closeTo(60, 6)]);
    expect(w.hb).toBeGreaterThan(w.ha);
    // The guard railing still starts where the wall ends.
    expect(rails.left.segs[0].a.y).toBeCloseTo(60, 6);
    // Builds: a rail and its brackets.
    const { ctx, meshes } = headless(d);
    buildStair(ctx, stairInfo(d, s));
    expect(meshes()).toBeGreaterThan(0);
    // Ramps have no Railing at Wall.
    expect(stairRails(d, stairInfo(d, { ...s, type: 'ramp' })).wall).toHaveLength(0);
  });

  it('keeps old per-side settings and repairs bad section values on load', () => {
    const raw = { id: 'a', type: 'u', levelId: 'L1', x: 0, y: 0, rotation: 0, width: 36, tread: 10.5, nosing: 1, railLeft: false, railEdges: { 'left:f1': 'on', 'right:f2': 'maybe', 7: 'off' } };
    const s = sanitizeStair(raw, new Set(['L1']), 'L1')!;
    expect(s.railLeft).toBe(false);
    expect(s.railEdges).toEqual({ 'left:f1': 'on', 7: 'off' });
  });
});

describe('stairwell openings', () => {
  it('opens the floor above where headroom over the nosing is under 80"', () => {
    const d = twoStorey();
    const s = stair(d, 'straight', 0, 0, 0);
    withStair(d, s);
    const upper = d.levels[1];
    // A room on the floor above around the stair.
    box(d, upper.id, -120, -240, 120, 60);
    const store = new PlanStore();
    store.load(d);
    const rooms = store.rooms(upper.id).map((r) => r.center);
    const well = stairwellFor(store.data, store.data.levels[1], rooms);
    expect(well.outlines).toHaveLength(1);
    const o = well.outlines[0];
    const xs = o.map((p) => p.x);
    const ys = o.map((p) => p.y);
    // Climbing toward -y: 157.5" run; underside at 96", so the opening starts
    // where the nosing line passes 16" and runs to the top.
    expect(Math.min(...xs)).toBeCloseTo(-18, 6);
    expect(Math.max(...xs)).toBeCloseTo(18, 6);
    expect(Math.min(...ys)).toBeCloseTo(-157.5, 6);
    expect(Math.max(...ys)).toBeCloseTo(-10.5 * (16 / 6.75 - 1), 6);
    // The cut hole is inset a hair from the outline.
    expect(Math.abs(polygonArea(well.holes[0]))).toBeLessThan(Math.abs(polygonArea(o)));
    // Guards on three sides; none along the arrival edge at the top.
    expect(well.guards).toHaveLength(3);
    expect(well.guards.every((g) => !(Math.abs(g.a.y + 157.5) < 0.5 && Math.abs(g.b.y + 157.5) < 0.5))).toBe(true);
  });

  it('lines the guards up with the stair\'s own railings instead of doubling them', () => {
    const d = twoStorey();
    const s = stair(d, 'straight', 0, 0, 0);
    withStair(d, s);
    const upper = d.levels[1];
    box(d, upper.id, -120, -240, 120, 60);
    const store = new PlanStore();
    store.load(d);
    const well = stairwellFor(store.data, store.data.levels[1], store.rooms(upper.id).map((r) => r.center));
    const sides = well.guards.filter((g) => Math.abs(g.a.x - g.b.x) < 0.01);
    expect(sides).toHaveLength(2);
    for (const g of sides) {
      // Over the stair's railed edge, on its rail line (1 3/4" in from the edge)...
      expect(g.follow).toBeDefined();
      expect(Math.abs(g.ra.x)).toBeCloseTo(18 - 1.75, 6);
      // ...with no newel of its own where the stair's top newel stands.
      const top = g.ra.y < g.rb.y ? 'postA' : 'postB';
      expect(g[top]).toBe(false);
      // The stair's handrail reaches the guard's rail top at the arrival edge.
      expect(Math.max(g.follow!.ya, g.follow!.yb)).toBeCloseTo(108 + 36, 6);
    }
    // Runs meet at the corners of the opening.
    const end = well.guards.find((g) => Math.abs(g.a.y - g.b.y) < 0.01)!;
    for (const p of [end.ra, end.rb]) expect(sides.some((g) => dist(g.ra, p) < 1e-6 || dist(g.rb, p) < 1e-6)).toBe(true);
    // Without the stair's railings the guards stand on the floor as before.
    s.railLeft = false;
    s.railRight = false;
    store.load(d);
    const plain = stairwellFor(store.data, store.data.levels[1], store.rooms(upper.id).map((r) => r.center));
    expect(plain.guards.every((g) => !g.follow && g.postA && g.postB)).toBe(true);
  });

  it('stands guards only on floor (none over Open Below)', () => {
    const d = twoStorey();
    withStair(d, stair(d, 'straight', 0, 0, 0));
    // Floor only beside the upper part of the opening (y < -100), on both sides of it.
    const strip = (x0: number, x1: number): Vec2[] => [
      { x: x0, y: -240 },
      { x: x1, y: -240 },
      { x: x1, y: -100 },
      { x: x0, y: -100 },
    ];
    const well = stairwellFor(d, d.levels[1], [strip(-120, -18), strip(18, 120)]);
    expect(well.guards).toHaveLength(2);
    for (const g of well.guards) {
      expect(Math.abs(g.a.x)).toBeCloseTo(18, 6);
      expect(Math.min(g.a.y, g.b.y)).toBeCloseTo(-157.5, 6);
      expect(Math.max(g.a.y, g.b.y)).toBeGreaterThan(-104);
      expect(Math.max(g.a.y, g.b.y)).toBeLessThan(-98);
      // A newel where the guard stops at the edge of the floor.
      expect(g.a.y > g.b.y ? g.postA : g.postB).toBe(true);
    }
    // All open below: no guards, but the floor is still opened.
    const open = stairwellFor(d, d.levels[1], []);
    expect(open.guards).toHaveLength(0);
    expect(open.holes).toHaveLength(1);
  });

  it('gives each stair its own opening\'s guards', () => {
    const d = twoStorey();
    const a = stair(d, 'straight', 0, 0, 0, 'a');
    const b = stair(d, 'straight', 200, 0, 0, 'b');
    withStair(d, a);
    withStair(d, b);
    const well = stairwellFor(d, d.levels[1]);
    expect(well.outlines).toHaveLength(2);
    for (const g of well.guards) expect(g.stairId).toBe(g.a.x > 100 ? 'b' : 'a');
  });

  it('Auto Stairwell makes an Open Below room enclosed by railings', () => {
    const d = twoStorey();
    const f1 = d.levels[0].id;
    const f2 = d.levels[1].id;
    box(d, f1, 0, 0, 480, 360);
    box(d, f2, 0, 0, 480, 360);
    // Against the west wall's inner face (x = 3), climbing north to the north wall.
    const s = stair(d, 'straight', 21, 340, 0, 'st');
    withStair(d, s);
    expect(autoStairwellProblem(d, s)).toBeNull();
    const store = new PlanStore();
    store.load(d);
    let tagId: string | null = null;
    store.commit((x) => {
      tagId = makeStairwell(x, 'st');
    });
    expect(tagId).not.toBeNull();
    const rails = store.data.walls.filter((w) => w.levelId === f2 && w.kind === 'railing');
    // Railings on the open east and south sides; the west wall bounds the room; the arrival edge is an invisible divider.
    expect(rails.length).toBeGreaterThanOrEqual(2);
    expect(rails.every((w) => Math.min(w.a.x, w.b.x) >= 39 || Math.abs(w.a.y - w.b.y) < 1e-6)).toBe(true);
    expect(store.data.walls.some((w) => w.levelId === f2 && w.kind === 'divider')).toBe(true);
    const room = store.rooms(f2).find((r) => r.tag?.id === tagId);
    expect(room?.tag?.name).toBe('Stairwell');
    expect(room?.tag?.type).toBe('open-below');
    // The room is about the size of the opening, and the derived hole is gone.
    expect(Math.abs(polygonArea(room!.inner))).toBeGreaterThan(30 * 100);
    expect(store.data.stairs![0].autoStairwell).toBe(false);
    expect(stairwellFor(store.data, store.data.levels[1]).holes).toHaveLength(0);
  });

  it('Auto Stairwell under a room tag leaves that room alone and makes its own Stairwell room', () => {
    const d = twoStorey();
    const f1 = d.levels[0].id;
    const f2 = d.levels[1].id;
    box(d, f1, 0, 0, 300, 480);
    box(d, f2, 0, 0, 300, 480);
    // A straight stair in the middle of the floor, clear of every wall.
    const s = stair(d, 'straight', 150, 326, 0, 'st');
    withStair(d, s);
    const open = stairOpening(d, s)!;
    expect(open).not.toBeNull();
    // The hallway's tag (at its centre) sits inside the stair's opening.
    const at = { x: open.poly.reduce((m, p) => m + p.x, 0) / open.poly.length, y: open.poly.reduce((m, p) => m + p.y, 0) / open.poly.length };
    d.roomTags.push({ id: 'hall', levelId: f2, at, name: 'Hall', type: 'hall' });
    const store = new PlanStore();
    store.load(d);
    let tagId: string | null = null;
    store.commit((x) => {
      tagId = makeStairwell(x, 'st');
    });
    expect(tagId).not.toBeNull();
    expect(tagId).not.toBe('hall');
    const hall = store.data.roomTags.find((t) => t.id === 'hall')!;
    expect(hall.name).toBe('Hall');
    expect(hall.type).toBe('hall');
    // The hall's tag left the opening and still names the big room.
    expect(pointInPolygon(hall.at, open.poly)).toBe(false);
    const hallRoom = store.rooms(f2).find((r) => r.tag?.id === 'hall');
    expect(hallRoom).toBeDefined();
    expect(hallRoom!.area).toBeGreaterThan(200 * 400);
    // Chief: the stairwell is joined to a wall by an invisible wall, so the hall goes around it.
    expect(store.data.walls.filter((w) => w.levelId === f2 && w.kind === 'divider').length).toBeGreaterThan(0);
    expect(hallRoom!.area).toBeLessThan(294 * 474 - Math.abs(polygonArea(open.poly)));
    expect(pointInPolygon(at, hallRoom!.center)).toBe(false);
    const well = store.rooms(f2).find((r) => r.tag?.id === tagId)!;
    expect(well.tag?.type).toBe('open-below');
    expect(well.area).toBeLessThan(Math.abs(polygonArea(open.poly)) * 1.5);
    // Settled: another edit keeps both tags where they are.
    store.commit((x) => {
      x.settings.northAngle = 10;
    });
    expect(store.rooms(f2).find((r) => r.tag?.id === 'hall')!.area).toBeGreaterThan(200 * 400);
    expect(store.rooms(f2).find((r) => r.tag?.id === tagId)!.tag?.type).toBe('open-below');
  });

  it('merges an L stair into one opening and skips guards against walls', () => {
    const d = twoStorey();
    const s = stair(d, 'l', 0, 0, 0);
    withStair(d, s);
    const L = stairInfo(d, s).L;
    const parts = openParts(L, 16);
    const loops = unionRects(parts.rects);
    expect(loops).toHaveLength(1);
    // Flight 1 from the 16" point, the landing, and all of flight 2.
    const u0 = 10.5 * (16 / 6.75 - 1);
    const expected = 36 * (7 * 10.5 - u0) + 36 * 36 + 36 * 7 * 10.5;
    expect(Math.abs(polygonArea(loops[0]))).toBeCloseTo(expected, 3);
    // A wall on the floor above along the stair's left side (local x = -18 -> plan x = -18).
    const upper = d.levels[1];
    addWall(d, upper.id, { x: -21, y: 20 }, { x: -21, y: -200 }, 6, 96);
    const well = stairwellFor(d, upper);
    expect(well.guards.some((g) => Math.abs(g.a.x + 18) < 0.5 && Math.abs(g.b.x + 18) < 0.5)).toBe(false);
  });

  it('gives a spiral a square opening with a top landing to step off onto', () => {
    const d = twoStorey();
    const s = stair(d, 'spiral', 100, 100, 0);
    withStair(d, s);
    const info = stairInfo(d, s);
    const { L } = info;
    expect(L.n).toBe(13); // 8.31" risers for a spiral
    const landing = L.treads.find((t) => t.landing)!;
    expect(landing.top).toBeCloseTo(108, 6);
    expect(L.exits?.length).toBeGreaterThan(0);
    // Walking off the last tread reaches the landing at floor height.
    const inside = (p: Vec2, poly: Vec2[]): boolean => pointInPolygon(p, poly);
    const c = landing.poly.reduce((m, p) => ({ x: m.x + p.x / landing.poly.length, y: m.y + p.y / landing.poly.length }), { x: 0, y: 0 });
    expect(walkHeightAt(L, c, inside)).toBeCloseTo(108, 6);
    const upper = d.levels[1];
    box(d, upper.id, 0, 0, 240, 240);
    const store = new PlanStore();
    store.load(d);
    const well = stairwellFor(store.data, store.data.levels[1], store.rooms(upper.id).map((r) => r.center));
    expect(well.outlines).toHaveLength(1);
    // Guards run around the square except where the landing meets the floor.
    const guardLen = well.guards.reduce((sum, g) => sum + Math.hypot(g.b.x - g.a.x, g.b.y - g.a.y), 0);
    const side = 2 * (2.25 + 27.75 + 1);
    // (two half sides are open; the cut is padded by 1/2" at each end)
    expect(guardLen).toBeGreaterThan(3 * side - 2);
    expect(guardLen).toBeLessThanOrEqual(3 * side + 1e-6);
  });

  it('cuts nothing for a stair that stays well below the floor above', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    s.rise = 14;
    withStair(d, s);
    expect(stairwellFor(d, d.levels[1]).holes).toHaveLength(0);
  });

  it('unions adjacent rectangles into a single outline', () => {
    const loops = unionRects([
      { x0: 0, y0: 0, x1: 10, y1: 10 },
      { x0: 10, y0: 0, x1: 20, y1: 5 },
    ]);
    expect(loops).toHaveLength(1);
    expect(loops[0]).toHaveLength(6);
    expect(polygonArea(loops[0])).toBeCloseTo(150, 6);
  });
});

describe('staircase specification', () => {
  it('lists an L stair as two sections and a landing, and edits them', () => {
    const d = twoStorey();
    const s = stair(d, 'l');
    withStair(d, s);
    const rows = sectionRows(stairInfo(d, s));
    expect(rows.map((r) => r.label)).toEqual(['1', 'Landing', '2']);
    expect(rows[0].treads).toBe(7);
    expect(rows[1].bottom).toBeCloseTo(54, 6);
    expect(rows[2].top).toBeCloseTo(108, 6);
    // Two more treads in the upper flight: two more risers, the lower flight unchanged.
    setFlightTreads(d, s, 2, 9);
    const L = stairInfo(d, s).L;
    expect(L.n).toBe(18);
    expect(sectionRows(stairInfo(d, s))[0].treads).toBe(7);
    expect(s.treadLock).toBe('count');
    // Lengthening the lower flight with Lock Number of Treads deepens its treads.
    setFlightLength(d, s, 1, 7 * 11);
    expect(s.tread).toBe(11);
  });

  it('reports the best fit', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    s.risers = 15;
    withStair(d, s);
    const info = stairInfo(d, s);
    expect(bestFit(d, info)).toEqual({ n: 16, riser: 6.75 });
    expect(reachComment(d, info)).toMatch(/reach the next level.*steeper than the Best Fit/);
  });
});

describe('railing walls', () => {
  it('registers a railing wall kind that bounds rooms but is never exterior', () => {
    const k = wallKinds.get('railing');
    expect(k?.label).toBe('Railing');
    expect(k?.defaults).toEqual({ thickness: 3.5, height: 36 });
    expect(nonRoomWallKinds.has('railing')).toBe(false);
    expect(nonExteriorWallKinds.has('railing')).toBe(true);
    expect(k?.hostsOpenings).toBe(false);
  });

  // A straight stair at the origin climbs toward -y: 36" wide, its top edge at y = -157.5.
  const rail = (d: PlanData, levelId: string, a: Vec2, b: Vec2) => addWall(d, levelId, a, b, 3.5, 36, { kind: 'railing' });

  it('opens a railing where a stair arrives at it or starts at it (Automatic Railing Openings)', () => {
    const d = twoStorey();
    const [f1, f2] = [d.levels[0].id, d.levels[1].id];
    withStair(d, stair(d, 'straight'));
    const top = rail(d, f2, { x: -60, y: -159.25 }, { x: 60, y: -159.25 });
    const start = rail(d, f1, { x: -60, y: 1.75 }, { x: 60, y: 1.75 });
    const side = rail(d, f2, { x: 19.75, y: -157.5 }, { x: 19.75, y: -60 });
    const below = rail(d, f1, { x: -60, y: -159.25 }, { x: 60, y: -159.25 });
    const doors = stairDoors(d);
    const gaps = (w: { id: string }) => railingGaps(d, d.walls.find((x) => x.id === w.id)!, doors);
    expect(gaps(top)).toEqual([[42, 78]].map(([a, b]) => [expect.closeTo(a, 6), expect.closeTo(b, 6)]));
    expect(gaps(start)).toEqual([[42, 78]].map(([a, b]) => [expect.closeTo(a, 6), expect.closeTo(b, 6)]));
    // Along the stair's side, or at the right place but the wrong height: no opening.
    expect(gaps(side)).toEqual([]);
    expect(gaps(below)).toEqual([]);
    // Turned off in the Style panel.
    d.stairs![0].railOpenings = false;
    expect(railingGaps(d, d.walls.find((x) => x.id === top.id)!, stairDoors(d))).toEqual([]);
  });

  it('opens a loft railing at the top of stairs drawn down from it', () => {
    const d = twoStorey();
    const f2 = d.levels[1].id;
    const s = makeStair(d, 'straight', 'dn', f2, 0, 0, Math.PI);
    s.down = true;
    withStair(d, s);
    const info = stairInfo(d, s);
    const [a, b] = info.L.top.map((p) => toPlan(info.f, p));
    expect(a.y).toBeCloseTo(b.y, 6);
    const w = rail(d, f2, { x: -60, y: a.y - 1.75 }, { x: 60, y: a.y - 1.75 });
    expect(railingGaps(d, d.walls.find((x) => x.id === w.id)!, stairDoors(d))).toHaveLength(1);
  });

  it('builds the railing in pieces with newels beside the opening and lets people walk through', () => {
    const d = twoStorey();
    const f2 = d.levels[1].id;
    withStair(d, stair(d, 'straight'));
    const w = rail(d, f2, { x: -60, y: -159.25 }, { x: 60, y: -159.25 });
    const store = new PlanStore();
    store.load(d);
    const { ctx, blockers, meshes } = headless(store.data);
    Object.assign(ctx, { store, elevation: (id: string) => store.data.levels.find((l) => l.id === id)!.elevation });
    wallKinds.get('railing')!.build3d!(ctx, store.data.walls.find((x) => x.id === w.id)!, {} as WallOutline);
    expect(meshes()).toBeGreaterThan(0);
    expect(blockers).toHaveLength(2);
    const spans = blockers.map((bl) => [Math.min(bl.a.x, bl.b.x), Math.max(bl.a.x, bl.b.x)]).sort((p, q) => p[0] - q[0]);
    expect(spans[0][1]).toBeCloseTo(-18, 6);
    expect(spans[1][0]).toBeCloseTo(18, 6);
  });
});

describe('save and load', () => {
  it('keeps stairs through a JSON round trip and repairs bad values', () => {
    const d = twoStorey();
    const s = stair(d, 'u', 10, 20, 0.5);
    s.width = 2; // too narrow: clamped
    withStair(d, s);
    (d as unknown as { stairs: unknown[] }).stairs.push({ id: 'bad', type: 'nonsense', levelId: 'nope' }, null);
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(d)));
    const loaded = store.data.stairs!;
    expect(loaded).toHaveLength(2);
    expect(loaded[0].width).toBeGreaterThanOrEqual(12);
    expect(loaded[1].type).toBe('straight');
    expect(loaded[1].levelId).toBe(store.data.levels[0].id);
    store.load(JSON.parse(JSON.stringify(store.data)));
    expect(store.data.stairs).toEqual(loaded);
  });

  it('moves plans that froze the old 7" best fit target to 6 3/4"', () => {
    const d = twoStorey();
    // The old full copy of every default (written before minTread existed).
    d.settings.stairs = { width: 40, tread: 10.5, nosing: 1, railHeight: 36, railStyle: 'balusters', stringers: 'closed', targetRiser: 7, maxRiser: 7.75, headroom: 80 } as typeof d.settings.stairs;
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(d)));
    expect(stairDefaults(store.data).targetRiser).toBe(6.75);
    expect(stairDefaults(store.data).width).toBe(40);
  });

  it('keeps a 7" best fit target the user set', () => {
    const d = twoStorey();
    d.settings.stairs = { targetRiser: 7 } as typeof d.settings.stairs;
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(d)));
    expect(stairDefaults(store.data).targetRiser).toBe(7);
    store.load(JSON.parse(JSON.stringify(store.data)));
    expect(stairDefaults(store.data).targetRiser).toBe(7);
  });

  it('drops stairs of a deleted floor', () => {
    const d = twoStorey();
    const s = makeStair(d, 'straight', 'up2', d.levels[1].id, 0, 0);
    withStair(d, s);
    const store = new PlanStore();
    store.load(d);
    store.commit((x) => {
      x.levels = x.levels.slice(0, 1);
    });
    expect(store.data.stairs).toHaveLength(0);
    void ({} as App);
  });
});
