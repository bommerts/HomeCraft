// Stairs: riser/tread arithmetic, layouts, walk-through heights, automatic
// heights with landings, stairwell openings and guards, railing walls, and
// the 3D builder running headless.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { pointInPolygon, polygonArea, type Vec2 } from '../../core/geometry';
import { PlanStore, addLevel, addWall, emptyPlan, nonExteriorWallKinds, nonRoomWallKinds, type PlanData } from '../../core/model';
import { wallKinds, type Blocker, type Build3DContext, type WalkSurface } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import './index';
import { buildStair } from './build3d';
import { resolveHeights, stairInfo } from './heights';
import { layoutStair, toLocal, toPlan, walkHeightAt } from './layout';
import { bestFitRisers, makeStair, riserCount, type Stair, type StairType } from './model';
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

describe('riser and tread arithmetic', () => {
  it('picks the riser closest to 7" without exceeding 7 3/4"', () => {
    expect(bestFitRisers(108)).toBe(15); // 7.2"
    expect(bestFitRisers(105)).toBe(15); // 7.0"
    expect(bestFitRisers(96)).toBe(14); // 6.86" beats 7.38"
    expect(bestFitRisers(31)).toBe(4); // 7.75" is allowed
    expect(bestFitRisers(32)).toBe(5); // 8" is not
    for (const rise of [20, 54, 87.5, 108, 121.25, 140]) {
      const n = bestFitRisers(rise);
      expect(rise / n).toBeLessThanOrEqual(7.75 + 1e-9);
    }
  });

  it('honours a fixed riser count and lays out treads at 10 1/2"', () => {
    const d = twoStorey();
    const s = stair(d, 'straight');
    expect(riserCount(s, 108)).toBe(15);
    const L = layoutStair(s, 108);
    expect(L.n).toBe(15);
    expect(L.rH).toBeCloseTo(7.2, 6);
    expect(L.treads.length).toBe(14);
    expect(L.top[0].y).toBeCloseTo(147, 6);
    expect(L.treads[13].top).toBeCloseTo(100.8, 6);
    s.risers = 16;
    expect(layoutStair(s, 108).rH).toBeCloseTo(6.75, 6);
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
    expect(l.n).toBe(15);
    expect(l.treads.filter((t) => t.landing)).toHaveLength(1);
    expect(l.treads.filter((t) => !t.landing)).toHaveLength(13);
    const u = layoutStair(stair(d, 'u'), 108);
    expect(u.treads.filter((t) => !t.landing)).toHaveLength(13);
    const w = layoutStair(stair(d, 'winder'), 108);
    expect(w.treads).toHaveLength(14);
    expect(w.treads.filter((t) => t.poly.length === 3)).toHaveLength(2);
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
    expect(at(0.01)).toBeCloseTo(3.6, 1);
    expect(at(146.99)).toBeCloseTo(104.4, 1);
    let prev = -1;
    for (let u = 0.5; u < 147; u += 3) {
      const h = at(u);
      expect(h).toBeGreaterThan(prev);
      prev = h;
    }
    // Mid-tread heights equal the tread tops.
    for (let k = 0; k < 14; k++) expect(at((k + 0.5) * 10.5)).toBeCloseTo((k + 1) * 7.2, 6);
    expect(walkHeightAt(info.L, { x: 30, y: 50 }, inside)).toBeNull();
  });

  it('follows an L stair up the first flight, across the landing and up the second', () => {
    const d = twoStorey();
    const s = stair(d, 'l');
    withStair(d, s);
    const { L } = stairInfo(d, s);
    const h = (x: number, y: number): number => walkHeightAt(L, { x, y }, inside)!;
    // 15 risers: 8 to the landing (7 treads), landing at 57.6", then 6 treads.
    const Y1 = 7 * 10.5;
    expect(h(0, 5)).toBeCloseTo(7.2 * (0.5 + 5 / 10.5), 6);
    expect(h(0, Y1 + 18)).toBeCloseTo(57.6, 6);
    expect(h(17, Y1 + 30)).toBeCloseTo(57.6, 6);
    const along = [5, 20, 40, 60].map((u) => h(18 + u, Y1 + 18));
    for (let i = 1; i < along.length; i++) expect(along[i]).toBeGreaterThan(along[i - 1]);
    expect(h(18 + 6 * 10.5 - 0.01, Y1 + 18)).toBeCloseTo(108 - 3.6, 1);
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
    buildStair(ctx, stairInfo(d, s));
    expect(meshes).toBeGreaterThanOrEqual(5);
    expect(surfaces.length).toBe(3);
    expect(blockers.length).toBeGreaterThan(10);
    const plan = toPlan(stairInfo(d, s).f, { x: 0, y: 30 });
    const hit = surfaces.filter((w) => w.contains(plan)).map((w) => w.heightAt(plan));
    expect(hit[0]).toBeCloseTo(7.2 * (0.5 + 30 / 10.5), 6);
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
});

describe('stairwell openings', () => {
  it('opens the floor above where headroom over the nosing is under 80"', () => {
    const d = twoStorey();
    const s = stair(d, 'straight', 0, 0, 0);
    withStair(d, s);
    const upper = d.levels[1];
    // A room on the floor above around the stair.
    for (const [a, b] of [
      [{ x: -120, y: -240 }, { x: 120, y: -240 }],
      [{ x: 120, y: -240 }, { x: 120, y: 60 }],
      [{ x: 120, y: 60 }, { x: -120, y: 60 }],
      [{ x: -120, y: 60 }, { x: -120, y: -240 }],
    ])
      addWall(d, upper.id, a, b, 6, 96);
    const store = new PlanStore();
    store.load(d);
    const rooms = store.rooms(upper.id).map((r) => r.center);
    const well = stairwellFor(store.data, store.data.levels[1], rooms);
    expect(well.outlines).toHaveLength(1);
    const o = well.outlines[0];
    const xs = o.map((p) => p.x);
    const ys = o.map((p) => p.y);
    // Climbing toward -y: 147" run; underside at 96", so the opening starts
    // where the nosing line passes 16" (12.83" in) and runs to the top.
    expect(Math.min(...xs)).toBeCloseTo(-18, 6);
    expect(Math.max(...xs)).toBeCloseTo(18, 6);
    expect(Math.min(...ys)).toBeCloseTo(-147, 6);
    expect(Math.max(...ys)).toBeCloseTo(-10.5 * (16 / 7.2 - 1), 6);
    // The cut hole is inset a hair from the outline.
    expect(Math.abs(polygonArea(well.holes[0]))).toBeLessThan(Math.abs(polygonArea(o)));
    // Guards on three sides; none along the arrival edge at the top.
    expect(well.guards).toHaveLength(3);
    expect(well.guards.every((g) => !(Math.abs(g.a.y + 147) < 0.5 && Math.abs(g.b.y + 147) < 0.5))).toBe(true);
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
    const u0 = 10.5 * (16 / 7.2 - 1);
    const expected = 36 * (7 * 10.5 - u0) + 36 * 36 + 36 * 6 * 10.5;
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
    for (const [a, b] of [
      [{ x: 0, y: 0 }, { x: 240, y: 0 }],
      [{ x: 240, y: 0 }, { x: 240, y: 240 }],
      [{ x: 240, y: 240 }, { x: 0, y: 240 }],
      [{ x: 0, y: 240 }, { x: 0, y: 0 }],
    ])
      addWall(d, upper.id, a, b, 6, 96);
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

describe('railing walls', () => {
  it('registers a railing wall kind that bounds rooms but is never exterior', () => {
    const k = wallKinds.get('railing');
    expect(k?.label).toBe('Railing');
    expect(k?.defaults).toEqual({ thickness: 3.5, height: 36 });
    expect(nonRoomWallKinds.has('railing')).toBe(false);
    expect(nonExteriorWallKinds.has('railing')).toBe(true);
    expect(k?.hostsOpenings).toBe(false);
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
