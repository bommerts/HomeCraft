// Behaviour of the core-owned features against a store, without a DOM.

import { describe, expect, it } from 'vitest';
import type { App } from '../core/app';
import { PlanStore, samplePlan, addWall, emptyPlan } from '../core/model';
import { entityTypes, type EntityRef, type ToolPointer } from '../core/registry';
import './walls/index';
import './openings/index';
import './rooms/index';
import { jointDrag } from './walls/index';
import { freeOffset } from './openings/index';

function fakeApp(data = samplePlan()): App {
  const store = new PlanStore();
  store.load(data);
  return { store, levelId: store.data.levels[0].id, editor: { zoom: 1 } } as unknown as App;
}

/** Copy refs and paste them with an offset, like Edit > Copy / Paste. */
function copyPaste(app: App, refs: EntityRef[], delta = { x: 0, y: 600 }): void {
  const items = refs
    .map((r) => ({ type: r.type, data: entityTypes.get(r.type)?.copy?.(app, r.id, refs) }))
    .filter((it) => it.data !== null && it.data !== undefined);
  app.store.commit((d) => {
    for (const it of items) entityTypes.get(it.type)?.paste?.(d, JSON.parse(JSON.stringify(it.data)), app.levelId, delta);
  });
}

describe('copy and paste', () => {
  it('pastes a wall together with its opening only once', () => {
    const app = fakeApp();
    const o = app.store.data.openings[0];
    const before = app.store.data.openings.length;
    copyPaste(app, [
      { type: 'wall', id: o.wallId },
      { type: 'opening', id: o.id },
    ]);
    const onWall = app.store.data.openings.filter((x) => x.wallId === o.wallId).length;
    expect(app.store.data.openings.length).toBe(before + onWall);
  });

  it('copies a room with the walls that define it, its name, type and floor material', () => {
    const d = emptyPlan();
    const pts = [
      { x: 0, y: 0 },
      { x: 240, y: 0 },
      { x: 240, y: 180 },
      { x: 0, y: 180 },
    ];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    d.roomTags.push({ id: 'kit', levelId: 'L1', at: { x: 120, y: 90 }, name: 'Kitchen', type: 'kitchen' });
    d.materials['kit:floor'] = 'tile-white';
    const app = fakeApp(d);
    copyPaste(app, [{ type: 'room', id: 'kit' }], { x: 0, y: 600 });
    expect(app.store.data.walls).toHaveLength(8);
    const rooms = app.store.rooms('L1');
    expect(rooms).toHaveLength(2);
    const copy = rooms.find((r) => r.id !== 'kit')!;
    expect(copy.tag).toMatchObject({ name: 'Kitchen', type: 'kitchen' });
    expect(copy.area).toBeCloseTo(rooms.find((r) => r.id === 'kit')!.area, 6);
    expect(app.store.data.materials[`${copy.id}:floor`]).toBe('tile-white');
    // Pasted onto itself, nothing is doubled.
    copyPaste(app, [{ type: 'room', id: 'kit' }], { x: 0, y: 0 });
    expect(app.store.data.walls).toHaveLength(8);
    expect(app.store.data.roomTags).toHaveLength(2);
  });

  it('carries painted faces with a pasted wall', () => {
    const app = fakeApp();
    const w = app.store.data.walls[0];
    app.store.commit((d) => (d.materials[`${w.id}:left`] = 'brick'));
    const ids = new Set(app.store.data.walls.map((x) => x.id));
    copyPaste(app, [{ type: 'wall', id: w.id }]);
    const added = app.store.data.walls.filter((x) => !ids.has(x.id));
    expect(added.length).toBeGreaterThan(0);
    expect(added.every((x) => app.store.data.materials[`${x.id}:left`] === 'brick')).toBe(true);
  });
});

describe('moving walls keeps room names', () => {
  const names = (app: App): string[] =>
    app.store
      .rooms(app.levelId)
      .map((r) => r.tag?.name ?? '')
      .sort();

  it('translates the tags of rooms whose walls all move', () => {
    const app = fakeApp();
    const before = names(app);
    const walls: EntityRef[] = app.store.data.walls.map((w) => ({ type: 'wall', id: w.id }));
    const followers = entityTypes.get('room')!.followers!(app, walls);
    expect(followers).toHaveLength(6);
    const sel = [...walls, ...followers];
    for (const delta of [{ x: 120, y: 0 }, { x: 600, y: 0 }]) {
      app.store.commit((d) => {
        for (const r of sel) entityTypes.get(r.type)?.translate?.(d, r.id, delta, sel);
      });
      expect(names(app)).toEqual(before);
    }
  });

  it('rotates the tags with the walls', () => {
    const app = fakeApp();
    const before = names(app);
    const walls: EntityRef[] = app.store.data.walls.map((w) => ({ type: 'wall', id: w.id }));
    const sel = [...walls, ...entityTypes.get('room')!.followers!(app, walls)];
    app.store.commit((d) => {
      for (const r of sel) entityTypes.get(r.type)?.rotate?.(d, r.id, Math.PI / 2, { x: 264, y: 192 });
    });
    expect(names(app)).toEqual(before);
  });
});

describe('dragging a corner', () => {
  it('does not pick up the walls of a corner it passes over', () => {
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 100, y: 0 }, 6, 96);
    addWall(d, 'L1', { x: 100, y: 0 }, { x: 100, y: 100 }, 6, 96);
    addWall(d, 'L1', { x: 300, y: 0 }, { x: 300, y: 100 }, 6, 96); // free wall
    const app = fakeApp(d);
    const pointer = (to: { x: number; y: number }): ToolPointer =>
      ({ p: to, snap: () => ({ point: to, kind: 'grid' }) }) as unknown as ToolPointer;
    app.store.beginPreview();
    const drag = jointDrag(app, { x: 300, y: 100 });
    // Onto the other corner, then on past it.
    app.store.preview(() => drag.move({ x: 100, y: 100 }, pointer({ x: 100, y: 100 })));
    app.store.preview(() => drag.move({ x: 150, y: 150 }, pointer({ x: 150, y: 150 })));
    app.store.preview(() => drag.end?.());
    app.store.endPreview();
    const corner = app.store.data.walls.filter((w) => [w.a, w.b].some((p) => p.x === 100 && p.y === 100));
    expect(corner).toHaveLength(1);
  });
});

describe('doors and windows', () => {
  it('finds the nearest free spot and refuses a full wall', () => {
    const d = emptyPlan();
    const w = addWall(d, 'L1', { x: 0, y: 0 }, { x: 120, y: 0 }, 6, 96);
    const others = [{ id: 'o1', wallId: w.id, kind: 'window' as const, offset: 60, width: 36, height: 48, sill: 32 }];
    // Asking for the window's own position gives a spot just clear of it.
    const at = freeOffset(w, others, 30, 60)!;
    expect(Math.abs(at - 60)).toBeGreaterThanOrEqual(33 + 2 - 1e-9);
    // A 100" door doesn't fit beside a 36" window in a 120" wall.
    expect(freeOffset(w, others, 100, 60)).toBeNull();
  });
});
