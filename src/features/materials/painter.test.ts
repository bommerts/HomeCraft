import { describe, expect, it } from 'vitest';
import { pointInPolygon } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import { addSplitWall } from '../../core/tee-fixtures';
import {
  applyPaint,
  collinearRun,
  continuedWallSides,
  matchingSide,
  scopeSurfaces,
  splitKey,
  wallFaceAt,
  wallSideAt,
  wallSidesFacing,
  type SurfaceIndex,
} from './painter-core';
import { roomFaceKeys } from '../rooms/faces';

/**
 * Two rooms side by side: a 240" x 144" box divided by an interior wall at
 * x = 120 (left room "A", right room "B"). `add` adds the walls: addWall
 * keeps the front and back walls whole where it tees into them,
 * addSplitWall splits them there (as older plans have them).
 */
function twoRooms(add: typeof addWall = addWall): PlanStore {
  const d = emptyPlan();
  const P = (x: number, y: number): { x: number; y: number } => ({ x, y });
  const pts = [P(0, 0), P(240, 0), P(240, 144), P(0, 144)];
  for (let i = 0; i < 4; i++) add(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  add(d, 'L1', P(120, 0), P(120, 144), 4, 96);
  const store = new PlanStore();
  store.load(d);
  return store;
}

const roomAt = (store: PlanStore, x: number, y: number) => store.roomAt('L1', { x, y })!;

/** Index like the 3D model would produce: inner wall faces painted, outer faces sided. */
function indexFor(store: PlanStore): SurfaceIndex {
  const index: SurfaceIndex = new Map();
  const rooms = store.rooms('L1');
  for (const w of store.wallsOn('L1')) {
    for (const side of ['left', 'right'] as const) {
      const inside = rooms.some((r) => wallSidesFacing([w], r).includes(`${w.id}:${side}`));
      index.set(`${w.id}:${side}`, { material: inside ? 'paint-white' : 'siding-lap-white', levelId: 'L1' });
    }
  }
  for (const r of rooms) {
    index.set(`${r.id}:floor`, { material: 'floor-oak', levelId: 'L1' });
    index.set(`${r.id}:ceiling`, { material: 'paint-ceiling', levelId: 'L1' });
  }
  return index;
}

describe('wall sides facing a room', () => {
  it('finds exactly the four sides around each room (walls split at the T, as older plans have them)', () => {
    const store = twoRooms(addSplitWall);
    expect(store.rooms('L1')).toHaveLength(2);
    const a = roomAt(store, 60, 72);
    const sides = wallSidesFacing(store.wallsOn('L1'), a);
    expect(sides).toHaveLength(4);
    // Each listed side really faces room A: a point just off that face is inside it.
    for (const key of sides) {
      const { entity, slot } = splitKey(key);
      const w = store.wall(entity)!;
      const mid = { x: (w.a.x + w.b.x) / 2, y: (w.a.y + w.b.y) / 2 };
      const ux = (w.b.x - w.a.x) / Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
      const uy = (w.b.y - w.a.y) / Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
      const s = slot === 'left' ? 1 : -1;
      const p = { x: mid.x - uy * s * (w.thickness / 2 + 2), y: mid.y + ux * s * (w.thickness / 2 + 2) };
      expect(pointInPolygon(p, a.inner)).toBe(true);
    }
    // The interior wall shows one side to each room.
    const b = roomAt(store, 180, 72);
    const sidesB = wallSidesFacing(store.wallsOn('L1'), b);
    const shared = sides.filter((k) => sidesB.some((q) => splitKey(q).entity === splitKey(k).entity));
    expect(shared).toHaveLength(1);
    expect(sidesB.find((q) => splitKey(q).entity === splitKey(shared[0]).entity)).not.toBe(shared[0]);
  });

  it('finds the inside of a front or back wall kept whole at the T facing both rooms', () => {
    const store = twoRooms();
    const [a, b] = [roomAt(store, 60, 72), roomAt(store, 180, 72)];
    const [sidesA, sidesB] = [a, b].map((r) => wallSidesFacing(store.wallsOn('L1'), r));
    expect(sidesA).toHaveLength(4);
    expect(sidesB).toHaveLength(4);
    // The front and back walls' inside sides face both; the interior wall shows one side to each.
    const both = sidesA.filter((k) => sidesB.includes(k)).map((k) => store.wall(splitKey(k).entity)!);
    expect(both.map((w) => w.a.y).sort((m, n) => m - n)).toEqual([0, 144]);
    // The Material Painter paints each room's part of those sides (a section per room).
    expect(roomFaceKeys(store, a).filter((k) => k.includes('@'))).toHaveLength(2);
  });
});

describe('painter scopes', () => {
  it('Room scope with matching paints only the walls around the clicked room', () => {
    // Walls split at the T (each side faces one room) or whole there (the room's sections of the sides facing both).
    for (const [form, add] of [
      ['split', addSplitWall],
      ['whole', addWall],
    ] as const) {
      const store = twoRooms(add);
      const index = indexFor(store);
      const a = roomAt(store, 60, 72);
      const sides = wallSidesFacing(store.wallsOn('L1'), a);
      const keys = scopeSurfaces(store, index, { surface: sides[0], levelId: 'L1', at: { x: 60, y: 72 } }, 'room', true);
      expect({ form, keys: new Set(keys) }).toEqual({ form, keys: new Set(roomFaceKeys(store, a)) });
      if (form === 'split') expect(new Set(keys)).toEqual(new Set(sides));
    }
  });

  it('Room scope without matching only takes the clicked kind of surface', () => {
    // Walls split at the T, or whole there: the room's sections of the sides facing both rooms.
    for (const [form, add] of [
      ['split', addSplitWall],
      ['whole', addWall],
    ] as const) {
      const store = twoRooms(add);
      const index = indexFor(store);
      const a = roomAt(store, 60, 72);
      const sides = wallSidesFacing(store.wallsOn('L1'), a);
      const faces = roomFaceKeys(store, a);
      // One wall side already shows a different material (whole, the front wall's side facing both rooms).
      index.set(sides[1], { material: 'paint-red', levelId: 'L1' });
      const red = faces.filter((k) => k === sides[1] || k.startsWith(`${sides[1]}@`));
      expect({ form, red }).toEqual({ form, red: [form === 'split' ? sides[1] : `${sides[1]}@${a.id}`] });
      expect(scopeSurfaces(store, index, { surface: `${a.id}:floor`, levelId: 'L1' }, 'room', false)).toEqual([`${a.id}:floor`]);
      expect(scopeSurfaces(store, index, { surface: `${a.id}:ceiling`, levelId: 'L1' }, 'room', false)).toEqual([`${a.id}:ceiling`]);
      // Without matching it is repainted too.
      const walls = scopeSurfaces(store, index, { surface: sides[0], levelId: 'L1', at: { x: 60, y: 72 } }, 'room', false);
      expect({ form, keys: new Set(walls) }).toEqual({ form, keys: new Set(faces) });
      if (form === 'split') expect(new Set(walls)).toEqual(new Set(sides));
      // With matching, the differently painted side is left alone, and floors/ceilings never join a wall click.
      const matched = scopeSurfaces(store, index, { surface: sides[0], levelId: 'L1', at: { x: 60, y: 72 } }, 'room', true);
      expect({ form, keys: new Set(matched) }).toEqual({ form, keys: new Set(faces.filter((k) => !red.includes(k))) });
      expect(matched.some((k) => k.endsWith(':floor') || k.endsWith(':ceiling'))).toBe(false);
    }
  });

  it('Room scope with matching takes the room’s moldings showing the clicked material', () => {
    const store = twoRooms();
    const index = indexFor(store);
    const a = roomAt(store, 60, 72);
    index.set(`${a.id}:base-molding`, { material: 'paint-white', levelId: 'L1' });
    index.set(`${a.id}:crown-molding`, { material: 'trim-white', levelId: 'L1' });
    const sides = wallSidesFacing(store.wallsOn('L1'), a);
    const keys = scopeSurfaces(store, index, { surface: sides[0], levelId: 'L1', at: { x: 60, y: 72 } }, 'room', true);
    expect(keys).toContain(`${a.id}:base-molding`);
    expect(keys).not.toContain(`${a.id}:crown-molding`);
  });

  it('Component scope paints a whole straight facade outside, split walls included', () => {
    // The front wall kept whole at the interior wall's T: its outside side.
    const whole = twoRooms();
    const wall = whole.wallsOn('L1').find((w) => w.thickness === 6 && w.a.y === 144 && w.b.y === 144)!;
    const out = `${wall.id}:${wallSideAt(wall, { x: 60, y: 160 })}`;
    expect(scopeSurfaces(whole, indexFor(whole), { surface: out, levelId: 'L1' }, 'component', true)).toEqual([out]);
    const store = twoRooms(addSplitWall);
    const index = indexFor(store);
    // Split at the T (as older plans have it): the front (y = 144) and back (y = 0) walls are in two.
    const front = store.wallsOn('L1').filter((w) => w.thickness === 6 && w.a.y === 144 && w.b.y === 144);
    expect(front).toHaveLength(2);
    expect(collinearRun(store.wallsOn('L1'), front[0]).map((w) => w.id).sort()).toEqual(front.map((w) => w.id).sort());
    const outside = (w: (typeof front)[number]): string => `${w.id}:${wallSideAt(w, { x: (w.a.x + w.b.x) / 2, y: 160 })}`;
    const inside = (w: (typeof front)[number]): string => `${w.id}:${wallSideAt(w, { x: (w.a.x + w.b.x) / 2, y: 130 })}`;
    const keys = scopeSurfaces(store, index, { surface: outside(front[0]), levelId: 'L1' }, 'component', true);
    expect(new Set(keys)).toEqual(new Set(front.map(outside)));
    // Inside, each part bounds a different room: only the clicked part.
    expect(scopeSurfaces(store, index, { surface: inside(front[0]), levelId: 'L1' }, 'component', true)).toEqual([inside(front[0])]);
    // A part already painted differently is left alone.
    index.set(outside(front[1]), { material: 'brick-red', levelId: 'L1' });
    expect(scopeSurfaces(store, index, { surface: outside(front[0]), levelId: 'L1' }, 'component', true)).toEqual([outside(front[0])]);
  });

  it('continues a wall side whichever way the parts were drawn', () => {
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 100, y: 0 }, 6, 96);
    addWall(d, 'L1', { x: 200, y: 0 }, { x: 100, y: 0 }, 6, 96);
    addWall(d, 'L1', { x: 300, y: 0 }, { x: 400, y: 0 }, 6, 96); // not connected
    const store = new PlanStore();
    store.load(d);
    const [w1, w2] = store.wallsOn('L1');
    const run = collinearRun(store.wallsOn('L1'), w1);
    expect(run.map((w) => w.id).sort()).toEqual([w1.id, w2.id].sort());
    // The side facing +y is 'left' on one part and 'right' on the reversed one.
    const s1 = wallSideAt(w1, { x: 50, y: 10 });
    expect(matchingSide(w1, s1, w2)).toBe(wallSideAt(w2, { x: 150, y: 10 }));
    expect(continuedWallSides(store, new Map(), `${w1.id}:${s1}`)).toEqual([`${w2.id}:${matchingSide(w1, s1, w2)}`]);
  });

  it('Object scope covers both sides of a wall, Floor and Plan replace by material', () => {
    const store = twoRooms();
    const index = indexFor(store);
    const w = store.wallsOn('L1').find((x) => x.thickness === 4)!;
    expect(scopeSurfaces(store, index, { surface: `${w.id}:left`, levelId: 'L1' }, 'object', false).sort()).toEqual([`${w.id}:left`, `${w.id}:right`]);
    const floors = scopeSurfaces(store, index, { surface: `${roomAt(store, 60, 72).id}:floor`, levelId: 'L1' }, 'floor', true);
    expect(floors).toHaveLength(2);
    const siding = [...index].filter(([, i]) => i.material === 'siding-lap-white').map(([k]) => k);
    expect(scopeSurfaces(store, index, { surface: siding[0], levelId: 'L1' }, 'plan', true).sort()).toEqual(siding.sort());
  });

  it('tags an untagged room before painting its floor, as one undo step', () => {
    const store = twoRooms();
    const a = roomAt(store, 60, 72);
    expect(a.id.startsWith('auto:')).toBe(true);
    expect(applyPaint(store, [`${a.id}:floor`, `${a.id}:ceiling`], 'tile-marble')).toBe(2);
    const d: PlanData = store.data;
    expect(d.roomTags).toHaveLength(1);
    const tag = d.roomTags[0];
    expect(d.materials[`${tag.id}:floor`]).toBe('tile-marble');
    expect(d.materials[`${tag.id}:ceiling`]).toBe('tile-marble');
    expect(store.room(tag.id)?.tag?.id).toBe(tag.id);
    store.undo();
    expect(store.data.roomTags).toHaveLength(0);
    expect(Object.keys(store.data.materials)).toHaveLength(0);
    // Painting back to the default removes the override.
    store.redo();
    applyPaint(store, [`${tag.id}:floor`], null);
    expect(store.data.materials[`${tag.id}:floor`]).toBeUndefined();
  });
});

describe('plan targets', () => {
  it('picks the face nearest the click, on or beside a wall', () => {
    const store = twoRooms();
    const walls = store.wallsOn('L1');
    const inner = walls.find((x) => x.thickness === 4)!;
    // Just left of the interior wall (inside room A).
    const left = wallFaceAt(walls, { x: 115, y: 72 }, 6)!;
    expect(left.wall.id).toBe(inner.id);
    expect(roomAt(store, left.at.x, left.at.y).id).toBe(roomAt(store, 60, 72).id);
    // On the wall body, right half: the side facing room B.
    const right = wallFaceAt(walls, { x: 121, y: 72 }, 6)!;
    expect(right.side).not.toBe(left.side);
    expect(roomAt(store, right.at.x, right.at.y).id).toBe(roomAt(store, 180, 72).id);
    // Far from any wall: nothing.
    expect(wallFaceAt(walls, { x: 60, y: 72 }, 6)).toBeNull();
  });

  it('splits keys of untagged rooms at the last colon', () => {
    expect(splitKey('auto:L1:120,96:floor')).toEqual({ entity: 'auto:L1:120,96', slot: 'floor' });
    expect(splitKey('w12:left')).toEqual({ entity: 'w12', slot: 'left' });
  });
});
