import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import '../walls/index';
import '../rooms/index';
import './index';
import { footingOutlines, footingShift } from './build3d';
import { foundationSegments } from './generate';
import { foundationLevel, foundationOf } from './model';
import { grow, holesOf, slabArea, slabEstimate, slabHeights, slabVolume, type Slab } from './slabs';

const rect = (x0: number, y0: number, x1: number, y1: number) => [
  { x: x0, y: y0 },
  { x: x1, y: y0 },
  { x: x1, y: y1 },
  { x: x0, y: y1 },
];

function load(d: PlanData): PlanStore {
  const store = new PlanStore();
  store.load(JSON.parse(JSON.stringify(d)));
  return store;
}

/** A 20' x 15' house split by an interior wall at x = 120. */
function twoRooms(): PlanData {
  const d = emptyPlan();
  const box = rect(0, 0, 240, 180);
  for (let i = 0; i < 4; i++) addWall(d, 'L1', box[i], box[(i + 1) % 4], 6, 96);
  addWall(d, 'L1', { x: 120, y: 0 }, { x: 120, y: 180 }, 4.5, 96);
  return d;
}

describe('slabs, holes and piers', () => {
  it('measures a slab with a hole and a footing', () => {
    const store = load(emptyPlan());
    store.commit((d) => {
      d.slabs = [
        { id: 's1', levelId: 'L1', pts: rect(0, 0, 120, 120), footing: { depth: 16, width: 12 } },
        { id: 'h1', levelId: 'L1', pts: rect(40, 40, 64, 64), hole: true },
      ];
      d.piers = [{ id: 'p1', levelId: 'L1', x: 200, y: 0, shape: 'round' }];
    });
    const d = store.data;
    const s = d.slabs!.find((x) => x.id === 's1')!;
    expect(holesOf(d, s)).toHaveLength(1);
    expect(slabArea(d, s)).toBe(120 * 120 - 24 * 24);
    // Slab 4" thick, plus a 12" wide ring from 4" to 16" below the top.
    const ring = 120 * 120 - 96 * 96;
    expect(slabVolume(d, s)).toBeCloseTo((120 * 120 - 576) * 4 + ring * 12, 6);
    const level = d.levels.find((l) => l.id === 'L1')!;
    expect(slabHeights(s, level)).toEqual({ top: 0, bottom: -4, thickness: 4 });
    const lines = slabEstimate(d);
    expect(lines.find((l) => l.code === 'concrete-slab-custom')!.qty).toBeGreaterThan(0);
    expect(lines.find((l) => l.code === 'pier-round')!.qty).toBe(1);
  });

  it('grows and shrinks outlines', () => {
    const r = rect(0, 0, 100, 50);
    const big = grow(r, 2);
    expect(big[0]).toEqual({ x: -2, y: -2 });
    const small = grow(r, -5);
    expect(small[2]).toEqual({ x: 95, y: 45 });
  });

  it('keeps slabs counter-clockwise and drops those on a deleted floor', () => {
    const store = load(emptyPlan());
    store.commit((d) => {
      d.levels.push({ id: 'L2', name: 'Floor 2', height: 96, floorThickness: 12, kind: 'floor', elevation: 0 });
      d.slabs = [
        { id: 'a', levelId: 'L1', pts: rect(0, 0, 50, 50).reverse() } as Slab,
        { id: 'b', levelId: 'L2', pts: rect(0, 0, 50, 50) } as Slab,
      ];
    });
    expect(store.data.slabs!.find((s) => s.id === 'a')!.pts[1]).toEqual({ x: 50, y: 0 });
    store.commit((d) => (d.levels = d.levels.filter((l) => l.id !== 'L2')));
    expect(store.data.slabs!.map((s) => s.id)).toEqual(['a']);
    const again = load(JSON.parse(JSON.stringify(store.data)));
    expect(again.data.slabs).toEqual(store.data.slabs);
  });
});

describe('footings under walls', () => {
  it('builds a foundation wall under an interior bearing wall', () => {
    const store = load(twoRooms());
    const level = foundationLevel(store.data)!;
    const count = (): number => store.data.walls.filter((w) => w.levelId === level.id && w.kind === 'foundation').length;
    const before = count();
    expect(foundationSegments(store.data, 'L1', 8).some((s) => !s.exterior)).toBe(false);
    store.commit((d) => {
      const w = d.walls.find((x) => x.levelId === 'L1' && Math.abs(x.a.x - 120) < 0.01 && Math.abs(x.b.x - 120) < 0.01)!;
      w.bearingFooting = true;
    });
    const inner = foundationSegments(store.data, 'L1', 8).filter((s) => !s.exterior);
    expect(inner).toHaveLength(1);
    expect(inner[0].a.x).toBeCloseTo(120, 6);
    // The interior line splits the front and back stem walls where it meets them.
    expect(count()).toBe(before + 3);
  });

  it('moves a footing toward the outside by its offset', () => {
    const store = load(twoRooms());
    const level = foundationLevel(store.data)!;
    const w = store.data.walls.find((x) => x.levelId === level.id && x.kind === 'foundation' && Math.abs(x.a.y - x.b.y) < 0.01 && x.a.y < 10)!;
    const before = footingOutlines(store, level.id).get(w.id)!;
    store.commit((d) => (d.walls.find((x) => x.id === w.id)!.footingOffset = 4));
    const moved = store.data.walls.find((x) => x.id === w.id)!;
    // The back wall (y = 1) is outside toward -y.
    expect(footingShift(store, moved).y).toBeCloseTo(-4, 6);
    const after = footingOutlines(store, level.id).get(w.id)!;
    expect(after.aLeft.y - before.aLeft.y).toBeCloseTo(-4, 6);
    expect(foundationOf(store.data).built).toBe(true);
  });
});
