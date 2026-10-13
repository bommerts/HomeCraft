import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, type PlanData, type Wall } from '../../core/model';
import '../walls/index';
import '../rooms/index';
import './index';
import { footingOutlines, footingShift, sillBand } from './build3d';
import { foundationEstimate, sillSize } from './estimate';
import { applyFoundation, foundationSegments } from './generate';
import { MeshBatch } from './mesh';
import { chamferOf, footingOffsetOf, foundationLevel, foundationOf, mainLayerOffset, wallSill, type FoundationSettings } from './model';
import { grow, holesOf, slabArea, slabChamfer, slabEstimate, slabHeights, slabVolume, type Slab } from './slabs';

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
    // The interior line tees into the front and back stem walls, which stay whole there.
    expect(count()).toBe(before + 1);
  });

  /** The generated back stem wall (y = 1, outside toward -y). */
  const backWall = (store: PlanStore): Wall => {
    const level = foundationLevel(store.data)!;
    return store.data.walls.find((x) => x.levelId === level.id && x.kind === 'foundation' && Math.abs(x.a.y - x.b.y) < 0.01 && x.a.y < 10)!;
  };
  const editWall = (store: PlanStore, id: string, fn: (w: Wall) => void): Wall => {
    store.commit((d) => fn(d.walls.find((x) => x.id === id)!));
    return store.data.walls.find((x) => x.id === id)!;
  };

  it('moves a footing by its offset: positive toward the inside face (Chief)', () => {
    const store = load(twoRooms());
    const level = foundationLevel(store.data)!;
    const w = backWall(store);
    const before = footingOutlines(store, level.id).get(w.id)!;
    let moved = editWall(store, w.id, (x) => (x.footingOffset = -4));
    expect(footingShift(store, moved).y).toBeCloseTo(-4, 6);
    const after = footingOutlines(store, level.id).get(w.id)!;
    expect(after.aLeft.y - before.aLeft.y).toBeCloseTo(-4, 6);
    moved = editWall(store, w.id, (x) => (x.footingOffset = 3));
    expect(footingShift(store, moved).y).toBeCloseTo(3, 6);
    expect(foundationOf(store.data).built).toBe(true);
  });

  it('aligns a footing on the outside or on the main layer', () => {
    const store = load(twoRooms());
    const w = backWall(store);
    const f = foundationOf(store.data);
    // 16" footing under an 8" wall, flush outside: 4" toward the inside.
    let x = editWall(store, w.id, (q) => {
      q.footingOffset = -6;
      q.footingAlign = 'outside';
    });
    expect(footingOffsetOf(x, f, store.data.wallTypes)).toBeCloseTo(4, 6);
    expect(footingShift(store, x).y).toBeCloseTo(4, 6);
    // Main layer: 2" foam outside an 8" concrete core (10" wall): the core's centre is 1" toward the inside.
    store.commit((d) => {
      d.wallTypes = [{ id: 'icf', name: 'Concrete + foam', main: 1, layers: [{ name: 'Foam', thickness: 2, material: 'default', role: 'standard' }, { name: 'Concrete', thickness: 8, material: 'concrete', role: 'standard' }] }];
    });
    expect(mainLayerOffset({ typeId: 'icf' }, store.data.wallTypes)).toBeCloseTo(1, 6);
    x = editWall(store, w.id, (q) => (q.footingAlign = 'main'));
    expect(footingOffsetOf({ ...x, typeId: 'icf' }, f, store.data.wallTypes)).toBeCloseTo(1, 6);
    // No layered type: centred on the wall.
    expect(footingOffsetOf(x, f, store.data.wallTypes)).toBe(0);
  });

  it('leaves the footing off a wall and leaves its neighbours square-ended', () => {
    const store = load(twoRooms());
    const level = foundationLevel(store.data)!;
    const w = backWall(store);
    editWall(store, w.id, (q) => (q.footing = false));
    const outlines = footingOutlines(store, level.id);
    expect(outlines.has(w.id)).toBe(false);
    expect(outlines.size).toBe(store.data.walls.filter((x) => x.levelId === level.id && x.kind === 'foundation').length - 1);
    const lines = foundationEstimate(store.data);
    const full = foundationEstimate(load(twoRooms()).data);
    const get = (ls: typeof lines, code: string): number => ls.find((l) => l.code === code)?.qty ?? 0;
    expect(get(lines, 'concrete-footing')).toBeLessThan(get(full, 'concrete-footing'));
  });

  it('lays a sill plate narrower than the wall flush with its outside face', () => {
    const w = { id: 'w', levelId: 'L1', a: { x: 0, y: 0 }, b: { x: 100, y: 0 }, thickness: 8, height: 30 } as Wall;
    const poly = [
      { x: 0, y: -4 },
      { x: 100, y: -4 },
      { x: 100, y: 4 },
      { x: 0, y: 4 },
    ];
    const ys = (side: number): number[] => [...new Set(sillBand(poly, w, side, 5.5).map((p) => Math.round(p.y * 100) / 100))].sort((a, b) => a - b);
    // The wall's left side (+y here) outside: the plate spans 4 - 5.5 .. 4.
    expect(ys(1)).toEqual([-1.5, 4]);
    expect(ys(-1)).toEqual([-4, 1.5]);
    expect(ys(0)).toEqual([-2.75, 2.75]);
    expect(sillBand(poly, w, 1, 10)).toBe(poly);
  });

  it('sizes sill plates and counts them by lumber size', () => {
    const f = foundationOf(load(twoRooms()).data);
    expect(wallSill({}, f)).toEqual({ on: true, width: 5.5, height: 1.5, count: 1, total: 1.5 });
    expect(wallSill({ sillCount: 2, sillWidth: 7.25 }, f).total).toBe(3);
    expect(wallSill({ sillHeight: 0 }, f).on).toBe(false);
    expect(wallSill({ sillPlate: false }, f).total).toBe(0);
    expect(sillSize(5.5)).toBe('2x6');
    expect(sillSize(7.25)).toBe('2x8');
    const store = load(twoRooms());
    const w = backWall(store);
    editWall(store, w.id, (q) => {
      q.sillWidth = 7.25;
      q.sillCount = 2;
    });
    const lines = foundationEstimate(store.data);
    expect(lines.find((l) => l.code === 'sill-pt-2x8')!.qty).toBeGreaterThanOrEqual(Math.ceil((2 * 238) / 12));
    expect(lines.find((l) => l.code === 'sill-pt-2x6')!.qty).toBeGreaterThan(0);
  });

  it('keeps a stem wall’s footing and sill settings when Floor 1 changes it', () => {
    const store = load(twoRooms());
    const w = backWall(store);
    editWall(store, w.id, (q) => {
      q.footingOffset = -2;
      q.sillCount = 2;
    });
    // Move Floor 1's back wall out 24": the stem wall under it is replaced.
    store.commit((d) => {
      for (const x of d.walls) {
        if (x.levelId !== 'L1') continue;
        if (Math.abs(x.a.y) < 0.01) x.a = { ...x.a, y: -24 };
        if (Math.abs(x.b.y) < 0.01) x.b = { ...x.b, y: -24 };
      }
    });
    const level = foundationLevel(store.data)!;
    const back = store.data.walls.filter((x) => x.levelId === level.id && x.kind === 'foundation' && Math.abs(x.a.y - x.b.y) < 0.01 && x.a.y < -20);
    expect(back.length).toBeGreaterThan(0);
    expect(store.data.walls.some((x) => x.id === w.id)).toBe(false);
    for (const x of back) {
      expect(x.footingOffset).toBe(-2);
      expect(x.sillCount).toBe(2);
    }
  });
});

describe('chamfers', () => {
  it('adds the monolithic slab chamfer to the thickened edge concrete', () => {
    const store = load(twoRooms());
    const set = (patch: Partial<FoundationSettings>): void => store.commit((d) => applyFoundation(d, { ...foundationOf(d), ...patch }));
    set({ type: 'slab', slabChamfer: false });
    const edge = (): number => foundationEstimate(store.data).find((l) => l.code === 'concrete-slab-edge')!.qty;
    const plain = edge();
    set({ slabChamfer: true, chamferWidth: 8, chamferHeight: 8 });
    expect(chamferOf(foundationOf(store.data))).toEqual({ width: 8, height: 8 });
    expect(edge()).toBeGreaterThan(plain);
    // The chamfer never runs deeper than the thickened edge below the slab.
    expect(chamferOf({ ...foundationOf(store.data), chamferHeight: 40 })!.height).toBe(16);
    expect(chamferOf({ ...foundationOf(store.data), slabChamfer: false })).toBeNull();
  });

  it('builds a chamfer face inside a footing ring', () => {
    const b = new MeshBatch();
    b.chamfer(rect(0, 0, 100, 60), 6, 6, -4);
    // One sloped quad (two triangles) per edge.
    expect(b.triangles).toBe(8);
    const tiny = new MeshBatch();
    tiny.chamfer(rect(0, 0, 10, 8), 6, 6, -4);
    expect(tiny.triangles).toBe(0);
  });

  it('adds a slab footing chamfer to the slab volume', () => {
    const s: Slab = { id: 's', levelId: 'L1', pts: rect(0, 0, 120, 120), footing: { depth: 16, width: 12 } };
    const d = emptyPlan();
    d.slabs = [s];
    const plain = slabVolume(d, s);
    s.footing!.chamferWidth = 6;
    s.footing!.chamferHeight = 6;
    expect(slabChamfer(s.footing!, 4)).toEqual({ width: 6, height: 6 });
    // The inside of the ring is 96" square: 384" of chamfer, 18 sq in in section.
    expect(slabVolume(d, s) - plain).toBeCloseTo(384 * 18, 6);
  });
});
