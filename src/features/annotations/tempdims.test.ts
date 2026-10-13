import { describe, expect, it } from 'vitest';
import { add, type Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, type PlacedObject, type PlanData } from '../../core/model';
import { outlinePolygon } from '../walls/pieces';
import { buildAnchorWorld } from './anchors';
import { objectTempDims, openingTempDims, tempMove, wallTempDims } from './tempdims';

const T = 6;
const ft = (n: number): number => n * 12;

/** A 20' x 15' room (centerlines) divided by an interior wall at x = 12' (the top and bottom walls stay whole at its T's). */
function plan(): PlanData {
  const d = emptyPlan();
  const pts: Vec2[] = [
    { x: 0, y: 0 },
    { x: ft(20), y: 0 },
    { x: ft(20), y: ft(15) },
    { x: 0, y: ft(15) },
  ];
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], T, 96);
  addWall(d, 'L1', { x: ft(12), y: 0 }, { x: ft(12), y: ft(15) }, 4, 96);
  return d;
}

function load(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(d);
  return s;
}

function polys(store: PlanStore): Vec2[][] {
  const outlines = store.outlines('L1');
  return store.wallsOn('L1').map((w) => outlinePolygon(w, outlines.get(w.id)!));
}

describe('temporary dimensions', () => {
  it('measures an object to the nearest wall surfaces on all four sides', () => {
    const store = load(plan());
    const o: PlacedObject = { id: 'o1', levelId: 'L1', catalogId: 'shape-box', x: 60, y: 90, rotation: 0, width: 30, depth: 20, height: 30, elevation: 0 };
    const dims = objectTempDims(o, polys(store));
    expect(dims).toHaveLength(4);
    const byDir = (x: number, y: number): number => dims.find((t) => Math.round(t.dir.x) === x && Math.round(t.dir.y) === y)!.value;
    // Left side at x = 45, wall face at x = 3; right side at 75, interior wall face at 144 - 2.
    expect(byDir(-1, 0)).toBeCloseTo(45 - 3);
    expect(byDir(1, 0)).toBeCloseTo(142 - 75);
    // Top at y = 80 to the face at 3; bottom at 100 to the face at 180 - 3.
    expect(byDir(0, -1)).toBeCloseTo(80 - 3);
    expect(byDir(0, 1)).toBeCloseTo(177 - 100);
  });

  it('works in the object frame when it is rotated', () => {
    const store = load(plan());
    const o: PlacedObject = { id: 'o1', levelId: 'L1', catalogId: 'shape-box', x: 60, y: 90, rotation: Math.PI / 2, width: 30, depth: 20, height: 30, elevation: 0 };
    const dims = objectTempDims(o, polys(store));
    // Local +x now points down the plan: the width side faces the bottom wall.
    const down = dims.find((t) => Math.abs(t.dir.y - 1) < 1e-9)!;
    expect(down.value).toBeCloseTo(177 - (90 + 15));
  });

  it('typing a value moves the object toward or away from the wall', () => {
    const store = load(plan());
    const o: PlacedObject = { id: 'o1', levelId: 'L1', catalogId: 'shape-box', x: 60, y: 90, rotation: 0, width: 30, depth: 20, height: 30, elevation: 0 };
    const left = objectTempDims(o, polys(store)).find((t) => t.dir.x < -0.5)!;
    const move = tempMove(left, 24);
    const moved = add({ x: o.x, y: o.y }, move);
    expect(moved.x - o.width / 2 - 3).toBeCloseTo(24);
  });

  it('measures a window to the corners and other openings along its wall', () => {
    const d = plan();
    // The bottom wall (y = 15'), drawn right to left from 20' to 0.
    const store0 = load(d);
    const bottom = store0.data.walls.find((w) => w.a.y === ft(15) && w.b.y === ft(15) && Math.max(w.a.x, w.b.x) === ft(20))!;
    const at = (x: number): number => Math.abs(x - bottom.a.x);
    store0.commit((x) => {
      x.openings.push(
        { id: 'w1', wallId: bottom.id, kind: 'window', offset: at(ft(16)), width: 36, height: 48, sill: 32 },
        { id: 'w2', wallId: bottom.id, kind: 'window', offset: at(ft(18) + 6), width: 18, height: 48, sill: 32 },
      );
    });
    const store = store0;
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    const w1 = store.opening('w1')!;
    const sides = [-1, 1] as const;
    for (const side of sides) {
      const dims = openingTempDims(world.ix, w1, store.openingsOn('L1'), side);
      expect(dims).toHaveLength(2);
      const vals = dims.map((t) => Math.round(t.value * 100) / 100).sort((p, q) => p - q);
      // Window 1 spans 174..210; window 2 spans 213..231 (a 3" gap). Toward the T wall: on the
      // inside face it stops at the T wall (146 -> 28"); the outside face runs on to the corner at -3.
      expect(vals[0]).toBeCloseTo(3);
      const other = vals[1];
      expect([174 - 146, 174 + 3]).toContain(other);
    }
  });

  it('measures a wall to its parallel neighbours', () => {
    const store = load(plan());
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    const mid = store.data.walls.find((w) => w.a.x === ft(12) && w.b.x === ft(12))!;
    const dims = wallTempDims(world.ix, mid);
    const vals = dims.map((t) => Math.round(t.value * 100) / 100).sort((p, q) => p - q);
    // 144 - 2 - 3 = 139 to the left wall's face; 240 - 3 - 146 = 91 to the right.
    expect(vals).toEqual([91, 139]);
    // Moving toward the right wall shrinks that distance.
    const right = dims.find((t) => Math.round(t.value) === 91)!;
    expect(right.dir.x).toBeCloseTo(1);
    expect(tempMove(right, 80).x).toBeCloseTo(11);
  });
});
