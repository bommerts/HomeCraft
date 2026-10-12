// Ceiling Planes: drawing one with the tool, the room following it, editing
// and deleting planes, and their data upkeep.

import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addWall, emptyPlan, type PlanData } from '../../core/model';
import { commands, entityTypes, tools, type ToolPointer } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import './index';
import { ceilingPlaneHeightAt, ceilingPlaneOutline, ceilingPlanePiece, draftCeilingPlane, sanitizeCeilingPlane, type CeilingPlane } from './planes';
import { resolveCeiling } from './resolve';
import { fakeApp, fakeCtx } from './test-kit';
import { ceilingWallProfile } from './walls';

/** A 20' x 12' room, 6" walls, 8' plates (inner faces at 3..237 x 3..141). */
function plan(): PlanData {
  const d = emptyPlan();
  const P = (x: number, y: number) => ({ x, y });
  const pts = [P(0, 0), P(240, 0), P(240, 144), P(0, 144)];
  for (let i = 0; i < pts.length; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % pts.length], 6, 96);
  return d;
}

const ptr = (x: number, y: number): ToolPointer => ({ p: { x, y }, screen: { x: 0, y: 0 }, button: 0, shift: false, ctrl: false, alt: false, snap: () => ({ point: { x, y }, kind: 'none' }) });

function drawPlane(app: App, pitch: number): CeilingPlane {
  const tool = tools.get('roof.ceilingPlane')!;
  const idle = tool.idleProps!(app)![0];
  (idle.fields[0] as { set(v: number): void }).set(pitch);
  // Baseline along the inside of the north wall, then a click near the south wall.
  tool.pointerDown!(app, ptr(3, 3));
  tool.pointerUp!(app, ptr(3, 3));
  tool.pointerDown!(app, ptr(237, 3));
  tool.pointerDown!(app, ptr(120, 141));
  const planes = app.store.data.ceilingPlanes ?? [];
  return planes[planes.length - 1];
}

describe('ceiling planes', () => {
  it('draws a plane from its baseline and extent, and the room under it follows it', () => {
    const app = fakeApp(plan());
    const p = drawPlane(app, 4);
    expect(p).toBeDefined();
    expect(p.up).toEqual({ x: 0, y: 1 });
    expect(p.depth).toBeCloseTo(138);
    expect(p.height).toBe(96);
    expect(p.pitch).toBe(4);
    // The flat ceiling under it was turned off (one undo step with the plane).
    const r = resolveCeiling(app, app.store.rooms('L1')[0]);
    expect(r.type).toBe('cathedral');
    expect(r.followsRoof).toBe(true);
    expect(r.ceilingPlanes).toBe(1);
    expect(r.field!.at({ x: 100, y: 3 })).toBeCloseTo(96);
    expect(r.field!.at({ x: 100, y: 75 })).toBeCloseTo(96 + (4 / 12) * 72);
    expect(r.peak).toBeCloseTo(96 + (4 / 12) * 138);
    // The high wall rises to meet it; the low wall stays at its plates.
    const ctx = fakeCtx(app);
    const south = app.store.data.walls.find((w) => w.a.y === 144 && w.b.y === 144)!;
    const north = app.store.data.walls.find((w) => w.a.y === 0 && w.b.y === 0)!;
    expect(Math.max(...ceilingWallProfile(ctx, south.id)!.map((q) => q.y))).toBeGreaterThan(96 + (4 / 12) * 138 - 0.01);
    const n = ceilingWallProfile(ctx, north.id);
    expect(n === null || Math.max(...n.map((q) => q.y)) < 97.1).toBe(true);
    app.store.undo();
    expect(app.store.data.ceilingPlanes ?? []).toHaveLength(0);
    expect(resolveCeiling(app, app.store.rooms('L1')[0]).type).toBe('flat');
  });

  it('is an entity: move, rotate, copy/paste, delete; Delete Ceiling Planes removes them all', () => {
    const app = fakeApp(plan());
    const p = drawPlane(app, 3);
    const t = entityTypes.get('ceilingPlane')!;
    expect(t.title(app, p.id)).toBe('Ceiling Plane');
    app.store.commit((d) => t.translate!(d, p.id, { x: 10, y: 0 }, []));
    expect(app.store.data.ceilingPlanes![0].a).toEqual({ x: 13, y: 3 });
    app.store.commit((d) => t.rotate!(d, p.id, Math.PI, { x: 120, y: 72 }));
    const q = app.store.data.ceilingPlanes![0];
    expect(q.up.y).toBeCloseTo(-1);
    const clip = JSON.parse(JSON.stringify(t.copy!(app, p.id)));
    app.store.commit((d) => t.paste!(d, clip, 'L1', { x: 0, y: 0 }));
    expect(app.store.data.ceilingPlanes).toHaveLength(2);
    expect(t.handles!(app, p.id)).toHaveLength(3);
    commands.get('roof.deleteCeilingPlanes')!.run(app);
    expect(app.store.data.ceilingPlanes).toBeUndefined();
  });

  it('describes its outline, heights and height piece', () => {
    const p: CeilingPlane = { id: 'c', levelId: 'L1', a: { x: 0, y: 0 }, b: { x: 100, y: 0 }, up: { x: 0, y: 1 }, depth: 60, height: 96, pitch: 6 };
    expect(ceilingPlaneOutline(p)).toEqual([
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 60 },
      { x: 0, y: 60 },
    ]);
    expect(ceilingPlaneHeightAt(p, { x: 50, y: 30 })).toBe(111);
    const piece = ceilingPlanePiece(p);
    expect(piece.c + piece.g.x * 50 + piece.g.y * 30).toBeCloseTo(111);
    // Grown 12" on every side so the walls it butts to are covered.
    expect(Math.min(...piece.outline!.map((q) => q.x))).toBeCloseTo(-12);
    expect(Math.max(...piece.outline!.map((q) => q.y))).toBeCloseTo(72);
    expect(draftCeilingPlane({ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 40, y: -50 })).toEqual({ up: { x: 0, y: -1 }, depth: 50 });
    expect(draftCeilingPlane({ x: 0, y: 0 }, { x: 3, y: 0 }, { x: 40, y: -50 })).toBeNull();
  });

  it('survives a save/load round trip with the room structure settings', () => {
    const app = fakeApp(plan());
    drawPlane(app, 5);
    const room = app.store.rooms('L1')[0];
    app.store.commit((d) => {
      const tag = d.roomTags.find((t) => t.id === room.tag!.id)!;
      tag.structure = { floorOffset: -6, floorFinish: 1.5 };
      tag.roofOver = false;
      tag.ceiling!.finish = 4;
    });
    const app2 = fakeApp(JSON.parse(JSON.stringify(app.store.data)));
    const t2 = app2.store.rooms('L1')[0].tag!;
    expect(t2.structure).toEqual({ floorOffset: -6, floorFinish: 1.5 });
    expect(t2.roofOver).toBe(false);
    expect(t2.ceiling?.finish).toBe(4);
    expect(app2.store.data.ceilingPlanes).toEqual(app.store.data.ceilingPlanes);
    const r = resolveCeiling(app2, app2.store.rooms('L1')[0]);
    expect(r.ceilingPlanes).toBe(1);
    expect(r.spec.finish).toBe(4);
  });

  it('validates loaded planes', () => {
    const ids = new Set(['L1']);
    expect(sanitizeCeilingPlane({ id: 'x', levelId: 'L1', a: { x: 0, y: 0 }, b: { x: 50, y: 0 }, up: { x: 0, y: 2 }, depth: -4, height: 'h', pitch: 99 }, ids)).toEqual({
      id: 'x',
      levelId: 'L1',
      a: { x: 0, y: 0 },
      b: { x: 50, y: 0 },
      up: { x: 0, y: 1 },
      depth: 1,
      height: 96,
      pitch: 24,
    });
    expect(sanitizeCeilingPlane({ id: 'y', levelId: 'L9', a: { x: 0, y: 0 }, b: { x: 50, y: 0 }, up: { x: 0, y: 1 } }, ids)).toBeNull();
    const d = plan();
    d.ceilingPlanes = [{ nope: true } as unknown as CeilingPlane];
    const app = fakeApp(d);
    expect(app.store.data.ceilingPlanes).toBeUndefined();
  });
});
