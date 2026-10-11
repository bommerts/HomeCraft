import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import '../walls/index';
import { buildAnchorWorld } from './anchors';
import { resolvedPoints } from './data';
import { applyWallResize, wallResizeFor } from './dim-entity';
import type { Dimension } from './types';

const T = 6;
const ft = (n: number): number => n * 12;

function house(): PlanData {
  const d = emptyPlan();
  const pts: Vec2[] = [
    { x: 0, y: 0 },
    { x: ft(30), y: 0 },
    { x: ft(30), y: ft(20) },
    { x: 0, y: ft(20) },
  ];
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], T, 96);
  // An interior wall T'd into the top and bottom walls.
  addWall(d, 'L1', { x: ft(12), y: 0 }, { x: ft(12), y: ft(20) }, 4, 96);
  return d;
}

function fakeApp(d: PlanData): App {
  const store = new PlanStore();
  store.load(d);
  return { store, levelId: 'L1' } as unknown as App;
}

describe('typing a wall length into its dimension', () => {
  it('moves the wall line at the far end in parallel, stretching the walls connected to it', () => {
    const app = fakeApp(house());
    const left = app.store.data.walls.find((w) => w.a.x === 0 && w.b.x === 0)!;
    // The left wall runs (0,240) -> (0,0); its outside is its right side.
    const dim: Dimension = {
      id: 'd1',
      levelId: 'L1',
      kind: 'aligned',
      a: { x: -3, y: ft(20) + 3 },
      b: { x: -3, y: -3 },
      offset: -30,
      anchors: [
        { k: 'wend', w: left.id, end: 'a', side: -1 },
        { k: 'wend', w: left.id, end: 'b', side: -1 },
      ],
    };
    app.store.commit((d) => (d.dimensions = [dim]));
    const world = buildAnchorWorld(app.store.data, 'L1', app.store.outlines('L1'));
    const r = wallResizeFor(world, dim, resolvedPoints(dim, world))!;
    expect(r).not.toBeNull();
    expect(r.value).toBeCloseTo(ft(20) + T);
    // The whole top wall line (both pieces either side of the T) moves.
    expect(r.moveWalls).toHaveLength(2);
    expect(applyWallResize(app, r, ft(22) + T)).toBe(true);
    const top = app.store.data.walls.filter((w) => w.a.y === w.b.y && w.a.y < 0);
    expect(top).toHaveLength(2);
    expect(top.every((w) => w.a.y === -24)).toBe(true);
    // Left, right and the interior wall stretched up to it.
    expect(app.store.data.walls.filter((w) => w.a.x === w.b.x && Math.min(w.a.y, w.b.y) === -24)).toHaveLength(3);
    // The dimension now reads the new length.
    const after = app.store.data.dimensions![0];
    expect(Math.abs(after.a.y - after.b.y)).toBeCloseTo(ft(22) + T);
  });

  it('is not offered for a dimension between two different walls', () => {
    const app = fakeApp(house());
    const top = app.store.data.walls.find((w) => w.a.y === 0 && w.b.y === 0)!;
    const left = app.store.data.walls.find((w) => w.a.x === 0 && w.b.x === 0)!;
    const dim: Dimension = {
      id: 'd2',
      levelId: 'L1',
      kind: 'aligned',
      a: { x: 0, y: 0 },
      b: { x: 0, y: 10 },
      offset: 0,
      anchors: [
        { k: 'wend', w: top.id, end: 'a', side: 0 },
        { k: 'wpt', w: left.id, s: 100, side: 0 },
      ],
    };
    const world = buildAnchorWorld(app.store.data, 'L1', app.store.outlines('L1'));
    expect(wallResizeFor(world, dim, resolvedPoints(dim, world))).toBeNull();
  });
});

describe('associative dimension points', () => {
  it('a point on a wall face keeps its place along the wall when the wall is stretched', () => {
    const app = fakeApp(house());
    const inner = app.store.data.walls.find((w) => w.a.x === ft(12) && w.b.x === ft(12))!;
    const left = app.store.data.walls.find((w) => w.a.x === 0 && w.b.x === 0)!;
    const y = 150;
    const dim: Dimension = {
      id: 'd3',
      levelId: 'L1',
      kind: 'aligned',
      a: { x: 3, y },
      b: { x: ft(12) - 2, y },
      offset: 20,
      anchors: [
        { k: 'wpt', w: left.id, s: ft(20) - y, side: 1 },
        { k: 'wpt', w: inner.id, s: y, side: 1 },
      ],
    };
    app.store.commit((d) => (d.dimensions = [dim]));
    // Stretch the interior wall's top end up by 2' (its 'a' end).
    app.store.commit((d) => {
      const w = d.walls.find((x) => x.id === inner.id)!;
      w.a = { x: w.a.x, y: w.a.y - 24 };
    });
    const after = app.store.data.dimensions![0];
    expect(after.a.y).toBeCloseTo(y);
    expect(after.b.y).toBeCloseTo(y);
    // Moving the interior wall 6" to the right moves that end of the dimension with it.
    app.store.commit((d) => {
      const w = d.walls.find((x) => x.id === inner.id)!;
      w.a = { x: w.a.x + 6, y: w.a.y };
      w.b = { x: w.b.x + 6, y: w.b.y };
    });
    expect(app.store.data.dimensions![0].b.x).toBeCloseTo(ft(12) + 6 - 2);
  });
});
