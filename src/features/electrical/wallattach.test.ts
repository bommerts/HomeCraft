import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, type PlacedObject, type PlanData, type Wall } from '../../core/model';
import './index';
import { ID } from './ids';
import { backOf, followWalls, frontOf, type AttachRules } from './wallattach';

const RULES: AttachRules = { isWallDevice: (o) => o.catalogId.startsWith('el-outlet') || o.catalogId.startsWith('el-switch'), hosts: (w) => w.kind !== 'railing' };

/** A duplex outlet with its back on the right face (x = 3) of a 6" wall running down x = 0. */
function outlet(id: string, y: number, x = 3.25): PlacedObject {
  return { id, levelId: 'L1', catalogId: ID.outletDuplex, x, y, rotation: Math.atan2(-1, 0), width: 2.75, depth: 0.5, height: 4.5, elevation: 11.75 };
}

function plan(): { d: PlanData; wall: Wall } {
  const d = emptyPlan();
  addWall(d, 'L1', { x: 0, y: 0 }, { x: 0, y: 120 }, 6, 96);
  return { d, wall: d.walls[0] };
}

describe('wall-mounted devices follow their wall', () => {
  it('attaches a device whose back is on a wall face', () => {
    const { d, wall } = plan();
    d.objects.push(outlet('o1', 60));
    followWalls(d, RULES);
    const o = d.objects[0];
    expect(o.elecWall?.wall).toBe(wall.id);
    expect(backOf(o).x).toBeCloseTo(3, 3);
    expect(frontOf(o).x).toBeCloseTo(1, 6);
  });

  it('moves with the wall when it is dragged sideways', () => {
    const { d, wall } = plan();
    d.objects.push(outlet('o1', 60));
    followWalls(d, RULES);
    wall.a = { x: 12, y: 0 };
    wall.b = { x: 12, y: 120 };
    followWalls(d, RULES);
    const o = d.objects[0];
    expect(backOf(o).x).toBeCloseTo(15, 3);
    expect(o.y).toBeCloseTo(60, 3);
    expect(o.elevation).toBe(11.75);
  });

  it('keeps its place when the far end of the wall is dragged, and its distance from the end that moved otherwise', () => {
    const { d, wall } = plan();
    d.objects.push(outlet('o1', 30));
    followWalls(d, RULES);
    wall.b = { x: 0, y: 200 };
    followWalls(d, RULES);
    expect(d.objects[0].y).toBeCloseTo(30, 3);
    wall.a = { x: 0, y: -40 };
    followWalls(d, RULES);
    // The start moved: the outlet keeps its distance from the end that stayed (y = 200).
    expect(d.objects[0].y).toBeCloseTo(30, 3);
  });

  it('follows a thicker wall face', () => {
    const { d, wall } = plan();
    d.objects.push(outlet('o1', 60));
    followWalls(d, RULES);
    wall.thickness = 10;
    followWalls(d, RULES);
    expect(backOf(d.objects[0]).x).toBeCloseTo(5, 3);
  });

  it('is deleted with its wall, and hops to the piece that holds it when the wall is split', () => {
    const { d, wall } = plan();
    d.objects.push(outlet('o1', 90), outlet('o2', 20));
    followWalls(d, RULES);
    // Split: the original wall keeps 0..50, a new wall takes 50..120.
    wall.b = { x: 0, y: 50 };
    d.walls.push({ ...wall, id: 'w2', a: { x: 0, y: 50 }, b: { x: 0, y: 120 } });
    followWalls(d, RULES);
    expect(d.objects.find((o) => o.id === 'o1')?.elecWall?.wall).toBe('w2');
    expect(d.objects.find((o) => o.id === 'o1')?.y).toBeCloseTo(90, 3);
    expect(d.objects.find((o) => o.id === 'o2')?.elecWall?.wall).toBe(wall.id);
    d.walls = d.walls.filter((w) => w.id !== 'w2');
    const gone = followWalls(d, RULES);
    expect(gone).toEqual(['o1']);
    expect(d.objects.map((o) => o.id)).toEqual(['o2']);
  });

  it('leaves free devices and devices moved off the wall alone', () => {
    const { d } = plan();
    d.objects.push(outlet('o1', 60), outlet('free', 60, 50));
    followWalls(d, RULES);
    expect(d.objects.find((o) => o.id === 'free')?.elecWall).toBeUndefined();
    const o = d.objects.find((x) => x.id === 'o1')!;
    o.x += 30;
    followWalls(d, RULES);
    expect(o.elecWall).toBeUndefined();
    expect(o.x).toBeCloseTo(33.25, 3);
    expect(d.objects).toHaveLength(2);
  });

  it('runs on every edit through the store (normalizer), with undo', () => {
    const { d } = plan();
    d.objects.push(outlet('o1', 60));
    const store = new PlanStore();
    store.load(d);
    const wid = store.data.walls[0].id;
    expect(store.object('o1')?.elecWall?.wall).toBe(wid);
    store.commit((x) => {
      const w = x.walls[0];
      w.a = { x: 24, y: 0 };
      w.b = { x: 24, y: 120 };
    });
    expect(backOf(store.object('o1')!).x).toBeCloseTo(27, 3);
    store.commit((x) => (x.walls = []));
    expect(store.object('o1')).toBeUndefined();
    store.undo();
    expect(store.object('o1')).toBeDefined();
    expect(backOf(store.object('o1')!).x).toBeCloseTo(27, 3);
  });
});
