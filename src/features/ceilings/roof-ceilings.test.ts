// Sloped ceilings under a real automatic roof (the roofs feature's hip roof):
// a cathedral follows the roof's underside, a vault is held under it, and
// neither raises a wall through the roof or the floor above.

import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addWall, emptyPlan, type PlanData } from '../../core/model';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import '../walls/index';
import '../rooms/index';
import '../roofs/normalize';
import './index';
import { buildCeilings } from './build';
import { applyCeilingType, editRoomTag, setHeight } from './props';
import { ceilingLimit, resolveCeiling } from './resolve';
import { fakeApp, fakeCtx } from './test-kit';
import { ceilingWallProfile } from './walls';

/** The audit's L-shaped house: (0,0)-(480,0)-(480,240)-(288,240)-(288,480)-(0,480), 6" walls, 8' plates. */
function lHouse(): PlanData {
  const d = emptyPlan();
  const P = (x: number, y: number) => ({ x, y });
  const pts = [P(0, 0), P(480, 0), P(480, 240), P(288, 240), P(288, 480), P(0, 480)];
  for (let i = 0; i < pts.length; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % pts.length], 6, 96);
  return d;
}

/** Lowest roof underside (absolute) over a plan point, or Infinity. */
function roofUnderside(app: App, p: { x: number; y: number }): number {
  let best = Infinity;
  for (const pl of (app.store.data.roofPlanes ?? []) as RoofPlane[]) {
    const inside = (() => {
      let c = false;
      const o = pl.outline;
      for (let i = 0, j = o.length - 1; i < o.length; j = i++) {
        if (o[i].y > p.y !== o[j].y > p.y && p.x < ((o[j].x - o[i].x) * (p.y - o[i].y)) / (o[j].y - o[i].y) + o[i].x) c = !c;
      }
      return c;
    })();
    if (inside) best = Math.min(best, roofHeightAt(pl, p) - pl.thickness);
  }
  return best;
}

function setType(app: App, type: 'cathedral' | 'vaulted'): void {
  const room = app.store.rooms('L1')[0];
  app.select({ type: 'room', id: room.id });
  expect(applyCeilingType(app, type)).toBe(1);
}

describe('sloped ceilings under an automatic hip roof', () => {
  it('a cathedral follows the roof by default and keeps every wall under it', () => {
    const app = fakeApp(lHouse());
    expect((app.store.data.roofPlanes ?? []).length).toBeGreaterThan(3);
    setType(app, 'cathedral');
    const r = resolveCeiling(app, app.store.rooms('L1')[0]);
    expect(r.followsRoof).toBe(true);
    // The ceiling is the roof's underside: a 6/12 hip over a 240" wing peaks about 6" per foot of half-width above the plates.
    expect(r.peak).toBeGreaterThan(140);
    expect(r.peak).toBeLessThan(180);
    for (const p of [
      { x: 120, y: 120 },
      { x: 240, y: 100 },
      { x: 144, y: 400 },
    ]) {
      expect(r.field!.at(p)).toBeLessThanOrEqual(roofUnderside(app, p) + 1e-6);
    }
    const ctx = fakeCtx(app);
    for (const w of app.store.data.walls) {
      const prof = ceilingWallProfile(ctx, w.id);
      if (!prof) continue;
      const u = { x: (w.b.x - w.a.x) / Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y), y: (w.b.y - w.a.y) / Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y) };
      for (const pt of prof) {
        // Exterior walls: no point of the top is above the roof's top surface over the wall line.
        const at = { x: w.a.x + u.x * Math.max(0, pt.s), y: w.a.y + u.y * Math.max(0, pt.s) };
        expect(pt.y).toBeLessThanOrEqual(roofUnderside(app, at) + 12);
      }
    }
    // The 3D ceiling builds.
    buildCeilings(ctx);
    expect(ctx.meshes.length).toBeGreaterThan(0);
  });

  it('a vault is held under the roof instead of rising to its own 27-foot peak', () => {
    const app = fakeApp(lHouse());
    setType(app, 'vaulted');
    const r = resolveCeiling(app, app.store.rooms('L1')[0]);
    expect(r.ownPeak).toBeGreaterThan(300);
    expect(r.capped).toBe('roof');
    expect(r.peak).toBeLessThan(180);
    for (const p of [
      { x: 60, y: 60 },
      { x: 420, y: 200 },
      { x: 200, y: 440 },
    ]) {
      expect(r.field!.at(p)).toBeLessThanOrEqual(roofUnderside(app, p) + 1e-6);
      expect(r.field!.at(p)).toBeGreaterThanOrEqual(96);
    }
    // Wall heights are unchanged (the roof is not rebuilt on raised plates).
    expect(app.store.data.walls.every((w) => w.height === 96)).toBe(true);
  });

  it('a cathedral without roof planes uses its own pitch, and following can be turned off', () => {
    const d = lHouse();
    (d.settings as unknown as Record<string, unknown>).autoRoof = false;
    d.roofPlanes = [];
    const app = fakeApp(d);
    setType(app, 'cathedral');
    const r = resolveCeiling(app, app.store.rooms('L1')[0]);
    expect(r.hasRoof).toBe(false);
    expect(r.followsRoof).toBeFalsy();
    expect(r.peak).toBeCloseTo(r.ownPeak);
  });

  it('Roof Over This Room unchecked keeps the automatic roof off the room', () => {
    const d = lHouse();
    const P = (x: number, y: number) => ({ x, y });
    // Split off the east wing (x > 288) with an interior wall.
    addWall(d, 'L1', P(288, 0), P(288, 240), 4.5, 96);
    const app = fakeApp(d);
    const east = app.store.roomAt('L1', P(400, 120))!;
    const covered = (p: { x: number; y: number }): boolean => roofUnderside(app, p) < Infinity;
    expect(covered(P(400, 120))).toBe(true);
    editRoomTag(app, east.id, (t) => (t.roofOver = false));
    expect(covered(P(400, 120))).toBe(false);
    expect(covered(P(140, 300))).toBe(true);
    // Back on: the roof returns.
    editRoomTag(app, app.store.roomAt('L1', P(400, 120))!.id, (t) => delete t.roofOver);
    expect(covered(P(400, 120))).toBe(true);
  });

  it('a vault under a floor above stops at the floor structure', () => {
    const d = lHouse();
    (d.settings as unknown as Record<string, unknown>).autoRoof = false;
    d.roofPlanes = [];
    d.levels.push({ id: 'L2', name: 'Floor 2', height: 96, floorThickness: 12, kind: 'floor', elevation: 0 });
    const P = (x: number, y: number) => ({ x, y });
    const pts = [P(0, 0), P(480, 0), P(480, 240), P(0, 240)];
    for (let i = 0; i < pts.length; i++) addWall(d, 'L2', pts[i], pts[(i + 1) % pts.length], 6, 96);
    const app = fakeApp(d);
    setType(app, 'vaulted');
    const r = resolveCeiling(app, app.store.rooms('L1')[0]);
    expect(r.floorAbove).toBe(true);
    // Floor 2's structure is 96" above Floor 1 (its 12" structure sits on Floor 1's 96" ceiling).
    expect(r.field!.at({ x: 200, y: 120 })).toBeLessThanOrEqual(96 + 1e-6);
    expect(r.field!.at({ x: 100, y: 400 })).toBeGreaterThan(96);
  });
});

describe('ceilings under a floor above', () => {
  /** The L house with a Floor 2 over its north wing (0..480 x 0..240) and no roof. */
  function twoStorey(): PlanData {
    const d = lHouse();
    (d.settings as unknown as Record<string, unknown>).autoRoof = false;
    d.roofPlanes = [];
    d.levels.push({ id: 'L2', name: 'Floor 2', height: 96, floorThickness: 12, kind: 'floor', elevation: 0 });
    const P = (x: number, y: number) => ({ x, y });
    const pts = [P(0, 0), P(480, 0), P(480, 240), P(0, 240)];
    for (let i = 0; i < pts.length; i++) addWall(d, 'L2', pts[i], pts[(i + 1) % pts.length], 6, 96);
    return d;
  }

  it('an edit stops the ceiling under the floor above, with a toast, and leaves the walls under it', () => {
    const app = fakeApp(twoStorey());
    const toasts: string[] = [];
    (app.ui as unknown as { toast(m: string): void }).toast = (m) => toasts.push(m);
    const room = app.store.rooms('L1')[0];
    expect(ceilingLimit(app, room)).toBe(96);
    setHeight(app, room.id, 120);
    const r = resolveCeiling(app, app.store.rooms('L1')[0]);
    expect(r.base).toBe(96);
    expect(r.capped).toBeUndefined();
    expect(app.store.data.walls.filter((w) => w.levelId === 'L1').every((w) => w.height === 96)).toBe(true);
    expect(toasts).toHaveLength(1);
    // The height stays on one line (a no-break space).
    expect(toasts[0]).toMatch(/Floor 2 is over this room.*8' 0".*Floor Defaults/);
    // Lower ceilings are unaffected.
    setHeight(app, app.store.rooms('L1')[0].id, 90);
    expect(resolveCeiling(app, app.store.rooms('L1')[0]).base).toBe(90);
    expect(toasts).toHaveLength(1);
  });

  it('a ceiling already above the floor over it is held under that floor, stepped where the floor above ends', () => {
    const d = twoStorey();
    // A 10' ceiling from before Floor 2 was built.
    for (const w of d.walls) if (w.levelId === 'L1') w.height = 120;
    const app = fakeApp(d);
    const room = app.store.rooms('L1')[0];
    editRoomTag(app, room.id, (t) => (t.ceiling = { type: 'flat', height: 120 }));
    const r = resolveCeiling(app, app.store.rooms('L1')[0]);
    expect(r.capped).toBe('floor');
    expect(r.field!.at({ x: 240, y: 120 })).toBe(96);
    expect(r.field!.at({ x: 140, y: 400 })).toBe(120);
    expect(r.peak).toBe(120);
    // Trays and coffers drop as a whole.
    editRoomTag(app, app.store.rooms('L1')[0].id, (t) => (t.ceiling = { type: 'coffered', height: 120 }));
    const c = resolveCeiling(app, app.store.rooms('L1')[0]);
    expect(c.base).toBe(96);
    expect(c.capped).toBe('floor');
    // The 3D ceiling builds.
    const ctx = fakeCtx(app);
    buildCeilings(ctx);
    expect(ctx.meshes.length).toBeGreaterThan(0);
  });
});
