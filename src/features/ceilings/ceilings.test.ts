// Ceilings against a real plan store (no DOM): wall heights follow ceiling
// heights, sloped ceilings raise their walls, and the 3D builder runs.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addWall, emptyPlan, PlanStore, samplePlan, type PlanData } from '../../core/model';
import type { Build3DContext, MeshMeta } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import './index';
import { buildCeilings } from './build';
import { ceilingHeightAt, resolveCeiling } from './resolve';
import { adjustWallsToCeiling, topProfileHook } from './walls';
import { applyCeilingType, editCeiling } from './props';
import { ceilingQuantities } from './estimate';

function fakeApp(data: PlanData = samplePlan()): App {
  const store = new PlanStore();
  store.load(data);
  const app = {
    store,
    levelId: store.data.levels[0].id,
    editor: { zoom: 1 },
    selection: [] as { type: string; id: string }[],
    select(sel: { type: string; id: string } | { type: string; id: string }[] | null) {
      app.selection = sel === null ? [] : Array.isArray(sel) ? sel : [sel];
    },
    ui: { toast() {} },
  };
  return app as unknown as App;
}

function fakeCtx(app: App): Build3DContext & { meshes: THREE.Mesh[] } {
  const meshes: THREE.Mesh[] = [];
  return {
    app,
    plan: app.store.data,
    store: app.store,
    shared: new Map(),
    meshes,
    add(obj: THREE.Object3D, meta: MeshMeta) {
      obj.traverse((o) => {
        if ((o as THREE.Mesh).isMesh) {
          Object.assign(o.userData, meta);
          meshes.push(o as THREE.Mesh);
        }
      });
    },
    mat: () => new THREE.MeshBasicMaterial(),
    prism: () => null,
    addBlocker() {},
    addWalkSurface() {},
    addLight() {},
    elevation: (id: string) => app.store.elevation(id),
    floorHoles: () => [],
  } as unknown as Build3DContext & { meshes: THREE.Mesh[] };
}

/** Two rooms side by side: A (0..240) and B (240..360), 120" deep, 6" walls. */
function twoRooms(): PlanData {
  const d = emptyPlan();
  const P = (x: number, y: number) => ({ x, y });
  for (const [a, b] of [
    [P(0, 0), P(240, 0)],
    [P(240, 0), P(360, 0)],
    [P(360, 0), P(360, 120)],
    [P(360, 120), P(240, 120)],
    [P(240, 120), P(0, 120)],
    [P(0, 120), P(0, 0)],
    [P(240, 0), P(240, 120)],
  ] as const)
    addWall(d, 'L1', a, b, 6, 96);
  return d;
}

const roomAt = (app: App, x: number, y: number) => app.store.roomAt('L1', { x, y })!;

describe('ceiling heights move the walls', () => {
  it('raises and lowers the walls around a room, never below a neighbour ceiling', () => {
    const app = fakeApp(twoRooms());
    const a = roomAt(app, 100, 60);
    editCeiling(app, a.id, (spec, _t, d) => {
      spec.height = 120;
      adjustWallsToCeiling(app, d, a, 120);
    });
    const A = roomAt(app, 100, 60);
    expect(resolveCeiling(app, A).base).toBe(120);
    const shared = app.store.data.walls.find((w) => w.a.x === 240 && w.b.x === 240)!;
    expect(shared.height).toBe(120);
    for (const id of A.wallIds) expect(app.store.wall(id)!.height).toBe(120);
    // B keeps its ceiling (it follows its lowest wall: still 96).
    expect(resolveCeiling(app, roomAt(app, 300, 60)).base).toBe(96);

    editCeiling(app, A.id, (spec, _t, d) => {
      spec.height = 84;
      adjustWallsToCeiling(app, d, roomAt(app, 100, 60), 84);
    });
    expect(app.store.data.walls.find((w) => w.a.x === 240 && w.b.x === 240)!.height).toBe(96);
    expect(app.store.data.walls.filter((w) => w.a.x < 240 || w.b.x < 240).filter((w) => !(w.a.x === 240 && w.b.x === 240)).every((w) => w.height === 84)).toBe(true);
    // One undo step per edit.
    app.store.undo();
    expect(resolveCeiling(app, roomAt(app, 100, 60)).base).toBe(120);
  });

  it('pins a neighbour whose ceiling followed the wall being raised', () => {
    const d = twoRooms();
    // B's outer walls are tall, so its ceiling (its lowest wall) is the shared wall.
    for (const w of d.walls) if (Math.min(w.a.x, w.b.x) >= 240 && !(w.a.x === 240 && w.b.x === 240)) w.height = 130;
    const app = fakeApp(d);
    expect(resolveCeiling(app, roomAt(app, 300, 60)).base).toBe(96);
    const a = roomAt(app, 100, 60);
    editCeiling(app, a.id, (spec, _t, dd) => {
      spec.height = 110;
      adjustWallsToCeiling(app, dd, a, 110);
    });
    const B = roomAt(app, 300, 60);
    expect(B.tag?.ceiling?.height).toBe(96);
    expect(resolveCeiling(app, B).base).toBe(96);
  });
});

describe('sloped ceilings raise their walls', () => {
  it('raises the gable walls under a cathedral ceiling', () => {
    const app = fakeApp(twoRooms());
    const a = roomAt(app, 100, 60);
    editCeiling(app, a.id, (spec) => (spec.type = 'cathedral'));
    const A = roomAt(app, 100, 60);
    const r = resolveCeiling(app, A);
    expect(r.type).toBe('cathedral');
    // Inner room 3..237 x 3..117: the ridge runs along x, 114" across, so the peak is 96 + 6/12 * 57.
    expect(r.peak).toBeCloseTo(96 + 0.5 * 57);
    const ctx = fakeCtx(app);
    const gable = app.store.data.walls.find((w) => w.a.x === 0 && w.b.x === 0)!;
    const prof = topProfileHook(ctx, gable)!;
    expect(prof).not.toBeNull();
    expect(Math.max(...prof.map((p) => p.y))).toBeCloseTo(96 + 0.5 * 57);
    // The eave walls stay flat: no profile.
    const eave = app.store.data.walls.find((w) => w.a.y === 0 && w.b.y === 0 && Math.max(w.a.x, w.b.x) <= 240)!;
    expect(topProfileHook(ctx, eave)).toBeNull();
    // Ceiling height at the ridge for objects (columns).
    expect(ceilingHeightAt(app, 'L1', { x: 100, y: 60 })).toBeCloseTo(96 + 0.5 * 57);
  });

  it('puts the low side of a shed vault on the exterior wall', () => {
    const app = fakeApp(twoRooms());
    // Room B (240..360) is square; its wall at x = 240 is interior and the one at x = 360 exterior.
    const b = roomAt(app, 300, 60);
    editCeiling(app, b.id, (spec) => {
      spec.type = 'vaulted';
      spec.direction = 'y';
    });
    const r = resolveCeiling(app, roomAt(app, 300, 60));
    // Low wall runs along y: the exterior wall at x = 360 is the low side.
    expect(r.field!.at({ x: 357, y: 60 })).toBeCloseTo(96);
    expect(r.field!.at({ x: 243, y: 60 })).toBeCloseTo(96 + 0.5 * 114);
  });
});

describe('3D ceilings', () => {
  it('builds every type on the sample house', () => {
    const app = fakeApp();
    const rooms = app.store.rooms('L1');
    const types = ['flat', 'vaulted', 'cathedral', 'tray', 'coffered', 'none'] as const;
    app.store.commit((d) => {
      rooms.forEach((room, i) => {
        const tag = d.roomTags.find((t) => t.id === room.tag?.id);
        if (tag) tag.ceiling = { type: types[i % types.length], trayCrown: true };
      });
    });
    const ctx = fakeCtx(app);
    buildCeilings(ctx);
    expect(ctx.meshes.length).toBeGreaterThan(5);
    for (const m of ctx.meshes) {
      expect(m.userData.layer).toBe('ceilings');
      expect(m.userData.ref.type).toBe('room');
      expect(String(m.userData.surface)).toMatch(/:(ceiling|beams|crown)$/);
      const pos = m.geometry.getAttribute('position');
      expect(pos.count % 3).toBe(0);
      for (let i = 0; i < pos.count * 3; i++) expect(Number.isFinite((pos.array as Float32Array)[i])).toBe(true);
    }
    const q = ceilingQuantities(app);
    expect(Object.keys(q.drywall).length).toBeGreaterThan(2);
  });

  it('applies a ceiling type to the selected rooms in one step', () => {
    const app = fakeApp();
    const room = app.store.rooms('L1')[0];
    app.select({ type: 'room', id: room.id });
    expect(applyCeilingType(app, 'coffered')).toBe(1);
    expect(resolveCeiling(app, app.store.room(app.selection[0].id)!).type).toBe('coffered');
    app.store.undo();
    expect(resolveCeiling(app, app.store.rooms('L1')[0]).type).toBe('flat');
  });

  it('survives a save/load round trip', () => {
    const app = fakeApp();
    const room = app.store.rooms('L1')[0];
    editCeiling(app, room.id, (spec) => {
      spec.type = 'tray';
      spec.trayRise = 10;
    });
    const json = JSON.parse(JSON.stringify(app.store.data));
    const app2 = fakeApp(json);
    const r = resolveCeiling(app2, app2.store.rooms('L1')[0]);
    expect(r.type).toBe('tray');
    expect(r.spec.trayRise).toBe(10);
  });
});
