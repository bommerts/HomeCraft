import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, samplePlan, type PlanData, type Wall } from '../../core/model';
import { gradeOf } from '../../core/shared';
import { addSplitWall } from '../../core/tee-fixtures';
import '../rooms/index';
import './index';
import { applyFoundation, chainLoops, footprintLoops, foundationSegments, pierLayout, spacedPoints } from './generate';
import { foundationEstimate } from './estimate';
import { BEAM_WIDTH, foundationLevel, foundationOf, gradeFor, withDefaults } from './model';

type P = { x: number; y: number };

function planWith(poly: P[], thickness = 6): PlanData {
  const d = emptyPlan();
  for (let i = 0; i < poly.length; i++) addWall(d, 'L1', poly[i], poly[(i + 1) % poly.length], thickness, 96);
  return d;
}

function load(d: PlanData): PlanStore {
  const store = new PlanStore();
  store.load(JSON.parse(JSON.stringify(d)));
  return store;
}

const foundationWalls = (store: PlanStore): Wall[] => {
  const level = foundationLevel(store.data);
  return level ? store.data.walls.filter((w) => w.levelId === level.id && w.kind === 'foundation') : [];
};

/** Corner points of a set of walls, sorted, as "x,y" strings. */
const corners = (walls: { a: P; b: P }[]): string[] =>
  [...new Set(walls.flatMap((w) => [w.a, w.b]).map((p) => `${Math.round(p.x * 100) / 100},${Math.round(p.y * 100) / 100}`))].sort();

describe('foundation walls', () => {
  it('builds stem walls under a rectangle, outer faces flush with the walls above', () => {
    const store = load(planWith([{ x: 0, y: 0 }, { x: 240, y: 0 }, { x: 240, y: 180 }, { x: 0, y: 180 }]));
    const level = foundationLevel(store.data)!;
    expect(level).toBeTruthy();
    expect(level.kind).toBe('basement');
    expect(store.data.levels.indexOf(level)).toBe(0);
    const walls = foundationWalls(store);
    expect(walls).toHaveLength(4);
    // 8" walls under 6" walls: centerlines 1" inside the wall centerlines, so the outer faces line up at -3.
    expect(corners(walls)).toEqual(['1,1', '1,179', '239,1', '239,179'].sort());
    for (const w of walls) {
      expect(w.thickness).toBe(8);
      expect(w.height).toBe(30);
    }
    // Footing top 30" below the underside of Floor 1's 12" floor structure.
    expect(level.elevation).toBe(-42);
    // One room under the house, named as a crawlspace with a gravel floor.
    const rooms = store.rooms(level.id);
    expect(rooms).toHaveLength(1);
    expect(rooms[0].tag?.type).toBe('crawlspace');
    expect(store.data.materials[`${rooms[0].tag!.id}:floor`]).toBe('gravel');
  });

  it('follows an L-shaped house, including the inside corner', () => {
    const L = [
      { x: 0, y: 0 },
      { x: 240, y: 0 },
      { x: 240, y: 120 },
      { x: 120, y: 120 },
      { x: 120, y: 240 },
      { x: 0, y: 240 },
    ];
    const store = load(planWith(L));
    const walls = foundationWalls(store);
    expect(walls).toHaveLength(6);
    expect(corners(walls)).toEqual(['1,1', '239,1', '239,119', '119,119', '119,239', '1,239'].sort());
    // Interior walls don't get a foundation (no garage, no change in floor).
    const d = store.data;
    store.commit((x) => void addWall(x, 'L1', { x: 60, y: 0 }, { x: 60, y: 240 }, 4.5, 96));
    expect(foundationWalls(store)).toHaveLength(6);
    expect(d).not.toBe(undefined);
  });

  it('keeps straight runs as one wall even where interior walls meet the wall above', () => {
    // 44' x 32' box: four stem walls, whether the exterior walls are whole where the interior walls tee into
    // them or split there (as older plans have them).
    for (const plan of [samplePlan(), samplePlan(addSplitWall)]) {
      const walls = foundationWalls(load(plan));
      expect(walls).toHaveLength(4);
      expect(corners(walls)).toEqual(['1,1', '1,383', '527,1', '527,383'].sort());
    }
  });

  it('separates a garage with its own wall and drops its slab', () => {
    const d = planWith([{ x: 0, y: 0 }, { x: 600, y: 0 }, { x: 600, y: 300 }, { x: 0, y: 300 }]);
    addWall(d, 'L1', { x: 360, y: 0 }, { x: 360, y: 300 }, 4.5, 96);
    d.roomTags.push({ id: 'g1', levelId: 'L1', at: { x: 480, y: 150 }, type: 'garage' });
    const store = load(d);
    const walls = foundationWalls(store);
    // Exterior walls whole through the separator's T (as walls drawn there are), plus the separator itself,
    // centred under the wall above.
    expect(walls).toHaveLength(5);
    expect(walls.some((w) => Math.abs(w.a.x - 360) < 1e-6 && Math.abs(w.b.x - 360) < 1e-6)).toBe(true);
    expect(corners(walls)).toContain('360,1');
    const level = foundationLevel(store.data)!;
    const names = store.rooms(level.id).map((r) => r.tag?.name ?? r.tag?.type).sort();
    expect(names).toEqual(['Garage Slab', 'crawlspace']);
  });

  it('keeps one straight line where a house wall continues as the garage separator', () => {
    // A garage beside the house, shorter than it: the house's side wall is
    // partly the separator (house | garage) and partly exterior (house | outside).
    const d = planWith([{ x: 0, y: 0 }, { x: 480, y: 0 }, { x: 480, y: 360 }, { x: 0, y: 360 }]);
    for (const [a, b] of [
      [{ x: 480, y: 0 }, { x: 720, y: 0 }],
      [{ x: 720, y: 0 }, { x: 720, y: 300 }],
      [{ x: 720, y: 300 }, { x: 480, y: 300 }],
    ])
      addWall(d, 'L1', a, b, 6, 96);
    d.roomTags.push({ id: 'g', levelId: 'L1', at: { x: 600, y: 150 }, type: 'garage' });
    const store = load(d);
    const walls = foundationWalls(store);
    // Everything along x = 480 sits on one line (no jog), and both foundation rooms close.
    const xs = new Set(walls.filter((w) => Math.abs(w.a.x - w.b.x) < 1e-6 && w.a.x > 400 && w.a.x < 560).map((w) => w.a.x));
    expect(xs.size).toBe(1);
    const level = foundationLevel(store.data)!;
    expect(store.rooms(level.id)).toHaveLength(2);
    expect(walls.every((w) => Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y) >= 1)).toBe(true);
  });

  it('rebuilds automatically when Floor 1 changes, and undo puts it back', () => {
    const store = load(planWith([{ x: 0, y: 0 }, { x: 240, y: 0 }, { x: 240, y: 180 }, { x: 0, y: 180 }]));
    const ids = foundationWalls(store).map((w) => w.id).sort();
    // An unrelated edit keeps the same walls (same ids).
    store.commit((d) => (d.materials['x:y'] = 'paint-white'));
    expect(foundationWalls(store).map((w) => w.id).sort()).toEqual(ids);
    // Move the right wall out 60".
    store.commit((d) => {
      for (const w of d.walls) {
        if (w.levelId !== 'L1') continue;
        if (w.a.x === 240) w.a = { ...w.a, x: 300 };
        if (w.b.x === 240) w.b = { ...w.b, x: 300 };
      }
    });
    expect(corners(foundationWalls(store))).toEqual(['1,1', '1,179', '299,1', '299,179'].sort());
    store.undo();
    expect(corners(foundationWalls(store))).toEqual(['1,1', '1,179', '239,1', '239,179'].sort());
  });

  it('keeps walls an interior foundation wall was joined to', () => {
    const store = load(planWith([{ x: 0, y: 0 }, { x: 240, y: 0 }, { x: 240, y: 180 }, { x: 0, y: 180 }]));
    const level = foundationLevel(store.data)!;
    // A bearing wall drawn in the crawlspace tees into two stem walls (which stay whole).
    store.commit((d) => void addWall(d, level.id, { x: 120, y: 1 }, { x: 120, y: 179 }, 8, level.height));
    expect(store.rooms(level.id)).toHaveLength(2);
    store.commit((d) => (d.materials['x:y'] = 'paint-white'));
    expect(store.rooms(level.id)).toHaveLength(2);
  });

  it('removes the foundation when its floor is deleted', () => {
    const store = load(planWith([{ x: 0, y: 0 }, { x: 240, y: 0 }, { x: 240, y: 180 }, { x: 0, y: 180 }]));
    const level = foundationLevel(store.data)!;
    store.commit((d) => (d.levels = d.levels.filter((l) => l.id !== level.id)));
    expect(store.data.foundation?.built).toBe(false);
    expect(store.data.levels).toHaveLength(1);
    expect(gradeOf(store.data.settings)).toBe(0);
  });

  it('does not add a foundation under a plan that already has a floor below Floor 1', () => {
    const d = planWith([{ x: 0, y: 0 }, { x: 240, y: 0 }, { x: 240, y: 180 }, { x: 0, y: 180 }]);
    d.levels.unshift({ id: 'B', name: 'Basement', height: 96, floorThickness: 12, kind: 'basement', elevation: 0 });
    const store = load(d);
    expect(store.data.foundation?.built).toBe(false);
    expect(store.data.levels).toHaveLength(2);
  });

  it('survives a save/load round trip unchanged', () => {
    const store = load(samplePlan());
    const before = JSON.stringify(store.data);
    const again = load(JSON.parse(before));
    expect(JSON.stringify(again.data)).toBe(before);
  });
});

describe('foundation types', () => {
  const rect = (): PlanStore => load(planWith([{ x: 0, y: 0 }, { x: 240, y: 0 }, { x: 240, y: 180 }, { x: 0, y: 180 }]));

  it('sets the grade for each type', () => {
    const store = rect();
    expect(gradeOf(store.data.settings)).toBe(-19.5);
    const set = (patch: Partial<ReturnType<typeof foundationOf>>): void => store.commit((d) => applyFoundation(d, { ...foundationOf(d), ...patch }));
    set({ type: 'basement' });
    expect(gradeOf(store.data.settings)).toBe(-19.5);
    expect(foundationLevel(store.data)!.height).toBe(97.125);
    const basement = store.rooms(foundationLevel(store.data)!.id)[0];
    expect(basement.tag?.name).toBe('Basement');
    expect(store.data.materials[`${basement.tag!.id}:floor`]).toBe('concrete');
    set({ type: 'slab' });
    expect(gradeOf(store.data.settings)).toBe(-8);
    expect(store.data.levels).toHaveLength(1);
    set({ type: 'piers' });
    expect(gradeOf(store.data.settings)).toBe(-(12 + 36) + 12);
    expect(foundationWalls(store)).toHaveLength(0);
    expect(foundationLevel(store.data)).toBeTruthy();
    set({ type: 'crawlspace', sillPlate: false });
    expect(gradeOf(store.data.settings)).toBe(-18);
    set({ gradeAuto: false, grade: -30 });
    expect(gradeOf(store.data.settings)).toBe(-30);
  });

  it('computes the grade from the floor structure', () => {
    const f = withDefaults({});
    expect(gradeFor(f, 12)).toBe(-19.5);
    expect(gradeFor({ ...f, type: 'slab' }, 12)).toBe(-8);
    expect(gradeFor({ ...f, type: 'piers' }, 10)).toBe(-34);
  });

  it('outlines the slab and its thickened edge', () => {
    const store = rect();
    const outer = footprintLoops(store.data, 'L1', 0);
    expect(outer).toHaveLength(1);
    expect(corners(outer[0].map((p, i) => ({ a: p, b: outer[0][(i + 1) % outer[0].length] })))).toEqual(['-3,-3', '-3,183', '243,-3', '243,183'].sort());
    const inner = footprintLoops(store.data, 'L1', 16);
    expect(inner[0].some((p) => Math.abs(p.x - 13) < 1e-6 && Math.abs(p.y - 13) < 1e-6)).toBe(true);
  });

  it('lays out piers along the beams', () => {
    const store = rect();
    const lines = foundationSegments(store.data, 'L1', BEAM_WIDTH);
    expect(lines).toHaveLength(4);
    const layout = pierLayout(lines, footprintLoops(store.data, 'L1', 0), 96, BEAM_WIDTH);
    // 246" x 186" outside: one girder across the middle; piers at most 8' apart.
    expect(layout.beams).toHaveLength(5);
    for (const b of layout.beams) {
      const pts = spacedPoints(b.a, b.b, 96);
      for (let i = 1; i < pts.length; i++) expect(Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y)).toBeLessThanOrEqual(96 + 1e-6);
    }
    expect(layout.piers.length).toBeGreaterThanOrEqual(10);
  });

  it('chains segments into a counter-clockwise loop', () => {
    const loops = chainLoops([
      { a: { x: 0, y: 0 }, b: { x: 10, y: 0 } },
      { a: { x: 10, y: 10 }, b: { x: 10, y: 0 } },
      { a: { x: 10, y: 10 }, b: { x: 0, y: 10 } },
      { a: { x: 0, y: 10 }, b: { x: 0, y: 0 } },
    ]);
    expect(loops).toHaveLength(1);
    expect(loops[0]).toHaveLength(4);
  });

  it('estimates concrete, rebar, anchor bolts and sill plates', () => {
    const store = rect();
    const lines = foundationEstimate(store.data);
    const get = (code: string): number => lines.find((l) => l.code === code)?.qty ?? 0;
    // Footing: (2 x 238" + 2 x 178") x 16" x 8" = 2.28 cy.
    expect(get('concrete-footing')).toBeGreaterThan(2.2);
    expect(get('concrete-footing')).toBeLessThan(2.5);
    expect(get('concrete-wall')).toBeGreaterThan(1);
    expect(get('rebar-4')).toBeGreaterThan(100);
    expect(get('anchor-bolt')).toBeGreaterThanOrEqual(12);
    expect(get('sill-pt-2x6')).toBeGreaterThanOrEqual(70);
    expect(get('vapor-barrier-6mil')).toBeGreaterThan(250);
    expect(lines.every((l) => l.category === 'Foundation')).toBe(true);
  });
});
