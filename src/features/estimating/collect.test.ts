import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { polygonArea } from '../../core/geometry';
import { addLevel, addWall, emptyPlan, newId, PlanStore, type PlanData } from '../../core/model';
import { registerEntityType, registerEstimator, type EstimateLine } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import {
  aggregate,
  attributeToLevels,
  collectLines,
  difference,
  filterPlan,
  isLevelBound,
  levelFilter,
  NO_FLOOR_ITEMS,
  normalizeLine,
  positionOf,
  roomContentsFilter,
  roomWalls,
  selectionFilters,
  siteLevelId,
} from './collect';

interface TestPaved {
  id: string;
  material: string;
  area: number;
}

declare module '../../core/model' {
  interface PlanData {
    /** Test-only feature collections. */
    testStairs?: { id: string; levelId: string; a: { x: number; y: number }; b: { x: number; y: number }; treads: number }[];
    testSite?: { acres: number };
    testPaved?: TestPaved[];
  }
}

const P = (x: number, y: number) => ({ x: x * 12, y: y * 12 });

/** A two-floor 30' x 20' box house with a door on floor 1, a stair on each floor, paving, a terrain and a site setting. */
function house(): PlanData {
  const d = emptyPlan();
  const L1 = d.levels[0].id;
  const L2 = addLevel(d, 'above').id;
  for (const L of [L1, L2]) {
    const c = [P(0, 0), P(30, 0), P(30, 20), P(0, 20)];
    for (let i = 0; i < 4; i++) addWall(d, L, c[i], c[(i + 1) % 4], 6, 96);
  }
  const w = d.walls.find((x) => x.levelId === L1)!;
  d.openings.push({ id: 'door1', wallId: w.id, kind: 'door', offset: 60, width: 36, height: 80, sill: 0 });
  d.testStairs = [
    { id: 'st1', levelId: L1, a: P(5, 5), b: P(5, 15), treads: 14 },
    { id: 'st2', levelId: L2, a: P(50, 5), b: P(50, 15), treads: 3 },
  ];
  d.testSite = { acres: 2 };
  d.testPaved = [
    { id: 'drive', material: 'concrete', area: 400 },
    { id: 'walk', material: 'concrete', area: 100 },
  ];
  (d as unknown as Record<string, unknown>).terrain = { area: 10000 };
  d.objects.push({ id: 'o1', levelId: L1, catalogId: 'x', x: 120, y: 120, rotation: 0, width: 10, depth: 10, height: 10, elevation: 0 });
  return d;
}

/** The house with floor 1 split into two rooms by an interior wall at x = 12'. */
function splitHouse(): PlanData {
  const d = house();
  addWall(d, d.levels[0].id, P(12, 0), P(12, 20), 4, 96);
  return d;
}

function fakeApp(data: PlanData): App {
  const store = new PlanStore();
  store.load(data);
  return { store, levelId: store.data.levels[0].id, selection: [] } as unknown as App;
}

const terrainOf = (d: PlanData): { area: number } | undefined => (d as unknown as { terrain?: { area: number } }).terrain;

/** A "foreign" estimator like another feature's: plan-wide lines only. */
registerEstimator({
  id: 'test-foreign',
  estimate(app) {
    const d = app.store.data;
    const out: EstimateLine[] = [];
    let wallLen = 0;
    for (const w of d.walls) wallLen += Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y) / 12;
    if (wallLen) out.push({ category: 'Framing', item: 'Wall plates', code: 'plate-2x6', qty: wallLen * 3, unit: 'lf' });
    const doors = d.openings.filter((o) => o.kind === 'door').length;
    if (doors) out.push({ category: 'Doors', item: 'Door', code: 'door', qty: doors, unit: 'ea', unitCost: 300 });
    for (const s of d.testStairs ?? []) out.push({ category: 'Stairs', item: 'Tread', code: 'tread', qty: s.treads, unit: 'ea' });
    if (d.testSite) out.push({ category: 'Site Work', item: 'Clearing', code: 'clearing', qty: d.testSite.acres, unit: 'ea' });
    out.push({ category: 'General', item: 'Permit', code: 'permit', qty: 1, unit: 'ea', unitCost: 1500 });
    return out;
  },
});

/** Like the site feature: paving by material, and grading/lawn that subtract the house and the paving. */
registerEstimator({
  id: 'site',
  estimate(app) {
    const d = app.store.data;
    const out: EstimateLine[] = [];
    const byMat = new Map<string, number>();
    for (const p of d.testPaved ?? []) byMat.set(p.material, (byMat.get(p.material) ?? 0) + p.area);
    for (const [m, a] of byMat) out.push({ category: 'Concrete', item: `${m} paving`, code: `paving-${m}`, qty: a, unit: 'sf' });
    const t = terrainOf(d);
    if (t) {
      const built = app.store.footprints(d.levels[0].id).reduce((s, fp) => s + Math.abs(polygonArea(fp)) / 144, 0);
      const paved = (d.testPaved ?? []).reduce((s, p) => s + p.area, 0);
      out.push({ category: 'Landscaping', item: 'Rough grading', code: 'grading', qty: t.area - built, unit: 'sf' });
      out.push({ category: 'Landscaping', item: 'Sod', code: 'sod', qty: t.area - built - paved, unit: 'sf' });
    }
    return out;
  },
});

/** Floor joists of an upper floor exist only with the walls below them (like the framing feature). */
registerEstimator({
  id: 'test-joists',
  estimate(app) {
    const d = app.store.data;
    const out: EstimateLine[] = [];
    d.levels.forEach((l, i) => {
      if (!i) return;
      const below = d.walls.some((w) => w.levelId === d.levels[i - 1].id);
      const here = d.walls.some((w) => w.levelId === l.id);
      if (below && here) out.push({ category: 'Framing', item: '2x12 floor joist', code: 'joist', qty: 20, unit: 'ea' });
    });
    return out;
  },
});

/** Per-room lines (like moldings and ceiling framing), read from store.rooms. */
registerEstimator({
  id: 'test-rooms',
  estimate(app) {
    const out: EstimateLine[] = [];
    for (const r of app.store.allRooms()) {
      let per = 0;
      for (let i = 0; i < r.inner.length; i++) {
        const a = r.inner[i];
        const b = r.inner[(i + 1) % r.inner.length];
        per += Math.hypot(b.x - a.x, b.y - a.y) / 12;
      }
      out.push({ category: 'Moldings', item: 'Base molding', code: 'base-molding', qty: per, unit: 'lf' });
      out.push({ category: 'Framing', item: '2x6 ceiling joist', code: 'ceiling-joist', qty: 10, unit: 'ea' });
    }
    return out;
  },
});

/** Door casing counted per room side (like the door and window library). */
registerEstimator({
  id: 'door-window-library',
  estimate(app) {
    return app.store.allRooms().map(() => ({ category: 'Interior Trim', item: 'Casing, colonial', code: 'casing', qty: 17, unit: 'lf' as const }));
  },
});

/** Wall layers (like the wall-types feature): drywall sheets on both faces, studs. */
registerEstimator({
  id: 'test-walls',
  estimate(app) {
    let len = 0;
    for (const w of app.store.data.walls) len += Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y) / 12;
    if (!len) return [];
    return [
      { category: 'Wallboard', item: '1/2" drywall sheet', code: 'drywall-sheet', qty: (len * 8 * 2) / 32, unit: 'ea' },
      { category: 'Framing', item: '2x4 stud', code: 'stud', qty: len, unit: 'ea' },
    ];
  },
});

/**
 * Like the framing feature: members know their floor. Each floor alone would
 * be a top floor with ceiling joists; over the whole plan only the top one is.
 */
function leveled(app: App): (EstimateLine & { levelId?: string })[] {
  const d = app.store.data;
  const walled = d.levels.filter((l) => d.walls.some((w) => w.levelId === l.id));
  const top = walled[walled.length - 1];
  if (!top) return [];
  return [
    ...walled.map((l) => ({ category: 'Framing', item: 'Stud (by floor)', code: 'lv-stud', qty: 7, unit: 'ea' as const, levelId: l.id })),
    { category: 'Framing', item: 'Ceiling joist (by floor)', code: 'lv-cj', qty: 9, unit: 'ea', levelId: top.id },
    // No floor known: split the usual way.
    { category: 'Framing', item: 'Truss (by floor)', code: 'lv-truss', qty: 3, unit: 'ea' },
  ];
}

registerEstimator({
  id: 'test-leveled',
  estimate: (app) => leveled(app).map(({ levelId: _, ...l }) => l),
  estimateByLevel: leveled,
});

registerEstimator({
  id: 'test-broken',
  estimate() {
    throw new Error('boom');
  },
});

// Minimal entity types so selection scopes can tell levels apart.
registerEntityType({ id: 'stair', title: () => 'Stair', exists: () => true, levelOf: (app, id) => app.store.data.testStairs?.find((s) => s.id === id)?.levelId });
registerEntityType({ id: 'paved', title: () => 'Paving', exists: () => true });
registerEntityType({ id: 'terrain', title: () => 'Terrain', exists: () => true });

const sum = (lines: { code: string; qty: number; levelId?: string }[], code: string, levelId?: string | null): number =>
  lines.filter((l) => l.code === code && (levelId === null || l.levelId === levelId)).reduce((s, l) => s + l.qty, 0);

describe('plan filtering', () => {
  it('recognises floor- and wall-bound collections', () => {
    expect(isLevelBound([{ levelId: 'L1' }])).toBe(true);
    expect(isLevelBound([{ wallId: 'w' }])).toBe(true);
    expect(isLevelBound([{ id: 'wt', layers: [] }])).toBe(false);
    expect(isLevelBound([])).toBe(false);
  });

  it('keeps one floor, the openings in its walls and plan-wide data', () => {
    const d = house();
    const L1 = d.levels[0].id;
    const f = filterPlan(d, levelFilter(L1));
    expect(f.walls.every((w) => w.levelId === L1)).toBe(true);
    expect(f.walls).toHaveLength(4);
    expect(f.openings).toHaveLength(1);
    expect(f.testStairs?.map((s) => s.id)).toEqual(['st1']);
    expect(f.objects).toHaveLength(1);
    expect(f.levels).toHaveLength(2);
    expect(f.testSite).toEqual({ acres: 2 });
    expect(f.testPaved).toHaveLength(2);
    // The original is untouched.
    expect(d.walls).toHaveLength(8);
  });

  it('can keep several floors', () => {
    const d = house();
    const f = filterPlan(d, levelFilter(d.levels[0].id, d.levels[1].id));
    expect(f.walls).toHaveLength(8);
    expect(f.testStairs).toHaveLength(2);
  });

  it('can drop every floor item', () => {
    const f = filterPlan(house(), NO_FLOOR_ITEMS);
    expect(f.walls).toHaveLength(0);
    expect(f.openings).toHaveLength(0);
    expect(f.testStairs).toHaveLength(0);
    expect(f.objects).toHaveLength(0);
    expect(f.testSite).toEqual({ acres: 2 });
    expect(terrainOf(f)).toEqual({ area: 10000 });
  });

  it('keeps the walls hosting a selected door as context only', () => {
    const d = house();
    const { selection, context } = selectionFilters(d, new Set(['door1']));
    const withSel = filterPlan(d, selection);
    const ctx = filterPlan(d, context);
    expect(withSel.openings.map((o) => o.id)).toEqual(['door1']);
    expect(withSel.walls).toHaveLength(1);
    expect(ctx.walls).toHaveLength(1);
    expect(ctx.openings).toHaveLength(0);
  });

  it('isolates selected site items and leaves the terrain out of both', () => {
    const d = house();
    const { selection, context } = selectionFilters(d, new Set(['drive']));
    const withSel = filterPlan(d, selection);
    const ctx = filterPlan(d, context);
    expect(withSel.testPaved?.map((p) => p.id)).toEqual(['drive']);
    expect(ctx.testPaved).toEqual([]);
    expect(terrainOf(withSel)).toBeUndefined();
    expect(terrainOf(ctx)).toBeUndefined();
    expect(withSel.walls).toHaveLength(0);
    // Definitions and other plan-wide data stay.
    expect(withSel.testSite).toEqual({ acres: 2 });
  });

  it('finds positions of plan items', () => {
    expect(positionOf({ x: 1, y: 2 })).toEqual({ x: 1, y: 2 });
    expect(positionOf({ at: { x: 3, y: 4 } })).toEqual({ x: 3, y: 4 });
    expect(positionOf({ a: { x: 0, y: 0 }, b: { x: 10, y: 4 } })).toEqual({ x: 5, y: 2 });
    expect(positionOf({ points: [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 4, y: 4 }, { x: 0, y: 4 }] })).toEqual({ x: 2, y: 2 });
    expect(positionOf({ name: 'x' })).toBeUndefined();
  });

  it('takes a room’s contents by position', () => {
    const d = house();
    const L1 = d.levels[0].id;
    const square = [
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 200 },
      { x: 0, y: 200 },
    ];
    const f = filterPlan(d, roomContentsFilter(L1, square));
    expect(f.testStairs?.map((s) => s.id)).toEqual(['st1']);
    expect(f.walls).toHaveLength(0);
    expect(f.openings).toHaveLength(0);
    expect(f.objects).toHaveLength(0);
  });

  it('puts site work on the first floor that is not a basement', () => {
    const d = house();
    expect(siteLevelId(d)).toBe(d.levels[0].id);
    const below = addLevel(d, 'below');
    expect(d.levels[0].id).toBe(below.id);
    expect(siteLevelId(d)).toBe(d.levels[1].id);
  });
});

describe('aggregation', () => {
  const lines: EstimateLine[] = [
    { category: 'Framing', item: 'Stud', code: 'stud', qty: 10, unit: 'ea', notes: 'a' },
    { category: 'Framing', item: 'Stud', code: 'stud', qty: 5, unit: 'ea', notes: 'a' },
    { category: 'Framing', item: 'Stud', code: 'stud', qty: 2, unit: 'lf' },
    { category: 'Framing', item: 'Bad', code: 'bad', qty: Number.NaN, unit: 'ea' },
  ];

  it('sums identical category/code/item/unit lines', () => {
    const m = aggregate(lines);
    expect(m.size).toBe(2);
    const ea = [...m.values()].find((a) => a.unit === 'ea')!;
    expect(ea.qty).toBe(15);
    expect(ea.notes).toEqual(['a']);
  });

  it('takes positive differences only', () => {
    const a = aggregate([{ category: 'C', item: 'i', code: 'c', qty: 10, unit: 'ea' }, { category: 'C', item: 'j', code: 'd', qty: 1, unit: 'ea' }]);
    const b = aggregate([{ category: 'C', item: 'i', code: 'c', qty: 4, unit: 'ea' }, { category: 'C', item: 'j', code: 'd', qty: 3, unit: 'ea' }]);
    const diff = difference(a, b);
    expect(diff).toHaveLength(1);
    expect(diff[0].qty).toBe(6);
  });

  const L = (qty: number) => aggregate([{ category: 'C', item: 'i', code: 'c', qty, unit: 'sf' }]);
  const none = aggregate([]);
  const levels = (out: { levelId?: string; qty: number }[]) => out.map((l) => [l.levelId, l.qty]);

  it('splits quantities by floor and scales overshoots', () => {
    expect(levels(attributeToLevels(L(30), none, [['L1', L(10)], ['L2', L(20)]]))).toEqual([
      ['L1', 10],
      ['L2', 20],
    ]);
    expect(levels(attributeToLevels(L(15), none, [['L1', L(10)], ['L2', L(20)]]))).toEqual([
      ['L1', 5],
      ['L2', 10],
    ]);
  });

  it('gives every line one floor: what floors make together goes to the upper floor, the rest to the largest share', () => {
    // Floor joists: neither floor alone, the pair does -> the upper floor.
    const pairs = () => [L(12)];
    expect(levels(attributeToLevels(L(12), none, [['L1', none], ['L2', none]], { pairs, siteLevel: 'L1' }))).toEqual([['L2', 12]]);
    // A remainder no pair explains goes to the floor with the largest share.
    expect(levels(attributeToLevels(L(40), none, [['L1', L(10)], ['L2', L(20)]], { siteLevel: 'L1' }))).toEqual([
      ['L1', 10],
      ['L2', 30],
    ]);
    // Nothing at all from single floors: the site floor.
    expect(levels(attributeToLevels(L(7), none, [['L1', none]], { siteLevel: 'L1' }))).toEqual([['L1', 7]]);
  });

  it('never splits counted pieces into fractions', () => {
    const E = (qty: number) => aggregate([{ category: 'C', item: 'i', code: 'c', qty, unit: 'ea' }]);
    // 41 pieces, each floor alone 40: 20.5 each before rounding.
    const out = attributeToLevels(E(41), none, [['L1', E(40)], ['L2', E(40)]]);
    expect(out.every((l) => Number.isInteger(l.qty))).toBe(true);
    expect(out.reduce((s, l) => s + l.qty, 0)).toBe(41);
    expect(levels(attributeToLevels(E(40), none, [['L1', E(31)], ['L2', E(31)], ['L3', E(18)]]))).toEqual([
      ['L1', 16],
      ['L2', 15],
      ['L3', 9],
    ]);
  });

  it('keeps whole-plan quantities undivided on the site floor', () => {
    // The baseline (no floor items) produces the line: site work, never split, even when floors change it.
    const out = attributeToLevels(L(35), L(50), [['L1', L(15)], ['L2', L(50)]], { siteLevel: 'L1' });
    expect(levels(out)).toEqual([['L1', 35]]);
    expect(out[0].planWide).toBe(true);
  });
});

describe('collecting from other features’ estimators', () => {
  it('attributes quantities to floors over the whole plan, site work to the site floor', () => {
    const app = fakeApp(house());
    const [L1, L2] = app.store.data.levels.map((l) => l.id);
    const { lines, errors } = collectLines(app, { kind: 'all' });
    expect(errors.map((e) => e.id)).toEqual(['test-broken']);
    expect(lines.every((l) => l.levelId === L1 || l.levelId === L2)).toBe(true);
    // 100' of wall per floor, 3 plates each.
    expect(sum(lines, 'plate-2x6', L1)).toBeCloseTo(300);
    expect(sum(lines, 'plate-2x6', L2)).toBeCloseTo(300);
    expect(sum(lines, 'door', L1)).toBe(1);
    expect(sum(lines, 'tread', L1)).toBe(14);
    expect(sum(lines, 'tread', L2)).toBe(3);
    // Plan-wide lines are on the site floor.
    expect(sum(lines, 'clearing', L1)).toBe(2);
    expect(sum(lines, 'permit', L1)).toBe(1);
    // Grading subtracts the house but is never split: one line, all of it on floor 1.
    const built = app.store.footprints(L1).reduce((s, fp) => s + Math.abs(polygonArea(fp)) / 144, 0);
    expect(lines.filter((l) => l.code === 'grading')).toHaveLength(1);
    expect(sum(lines, 'grading', L1)).toBeCloseTo(10000 - built);
    expect(sum(lines, 'sod', L1)).toBeCloseTo(10000 - built - 500);
    expect(sum(lines, 'paving-concrete', L1)).toBe(500);
    // Floor joists of floor 2 need floor 1's walls: floor 2.
    expect(sum(lines, 'joist', L2)).toBe(20);
    // Item prices travel with the lines.
    expect(lines.find((l) => l.code === 'door')?.unitCost).toBe(300);
  });

  it('lists lines on the floor the estimator names, and keeps pieces whole', () => {
    const app = fakeApp(house());
    const [L1, L2] = app.store.data.levels.map((l) => l.id);
    const { lines } = collectLines(app, { kind: 'all' });
    expect(sum(lines, 'lv-stud', L1)).toBe(7);
    expect(sum(lines, 'lv-stud', L2)).toBe(7);
    // Each floor alone has ceiling joists; the plan has them only under its top floor.
    expect(sum(lines, 'lv-cj', L2)).toBe(9);
    expect(sum(lines, 'lv-cj', L1)).toBe(0);
    // Unplaced counts are split in whole pieces.
    const trusses = lines.filter((l) => l.code === 'lv-truss');
    expect(sum(trusses, 'lv-truss', null)).toBe(3);
    expect(trusses.every((l) => Number.isInteger(l.qty))).toBe(true);
    // Plan-wide, the estimator's plain lines.
    const flat = collectLines(app, { kind: 'all' }, { byFloor: false }).lines;
    expect(sum(flat, 'lv-cj', null)).toBe(9);
    expect(sum(flat, 'lv-stud', null)).toBe(14);
  });

  it('maps categories onto Chief’s and keeps the estimator’s own as the subcategory', () => {
    const app = fakeApp(house());
    const { lines } = collectLines(app, { kind: 'all' });
    expect(lines.find((l) => l.code === 'paving-concrete')).toMatchObject({ category: 'Landscaping', subcategory: 'Concrete' });
    expect(lines.find((l) => l.code === 'tread')).toMatchObject({ category: 'Framing', subcategory: 'Stairs' });
    expect(lines.find((l) => l.code === 'joist')).toMatchObject({ category: 'Subfloor', subcategory: 'Framing' });
    expect(lines.find((l) => l.code === 'door')?.category).toBe('Doors');
    expect(lines.find((l) => l.code === 'door')?.subcategory).toBeUndefined();
  });

  it('lists plan-wide lines without floors when asked to', () => {
    const app = fakeApp(house());
    const { lines } = collectLines(app, { kind: 'all' }, { byFloor: false });
    const mine = lines.filter((l) => l.source === 'test-foreign');
    expect(mine.every((l) => l.levelId === undefined)).toBe(true);
    expect(sum(mine, 'plate-2x6', null)).toBeCloseTo(600);
  });

  it('restricts to one floor like the all-floors list', () => {
    const app = fakeApp(house());
    const [L1, L2] = app.store.data.levels.map((l) => l.id);
    const all = collectLines(app, { kind: 'all' }).lines;
    const two = collectLines(app, { kind: 'level', levelId: L2 }).lines;
    expect(sum(two, 'plate-2x6', L2)).toBeCloseTo(300);
    expect(sum(two, 'tread', L2)).toBe(3);
    expect(sum(two, 'joist', L2)).toBe(20);
    expect(sum(two, 'door', null)).toBe(0);
    expect(sum(two, 'permit', null)).toBe(0);
    expect(sum(two, 'grading', null)).toBe(0);
    // Floor 1 has the whole site, never a fraction of it.
    const one = collectLines(app, { kind: 'level', levelId: L1 }).lines;
    expect(sum(one, 'grading', null)).toBeCloseTo(sum(all, 'grading', null));
    expect(sum(one, 'paving-concrete', null)).toBe(500);
    expect(one.length + two.length).toBe(all.length);
  });

  it('counts only the selection (a door: not its wall)', () => {
    const app = fakeApp(house());
    const { lines } = collectLines(app, { kind: 'selection', refs: [{ type: 'opening', id: 'door1' }] });
    expect(lines.filter((l) => l.source === 'test-foreign').map((l) => l.code)).toEqual(['door']);
    expect(lines.some((l) => l.source === 'site')).toBe(false);
  });

  it('counts a selected wall with the doors in it, and no site work', () => {
    const app = fakeApp(house());
    const w = app.store.data.openings[0].wallId;
    const len = (() => {
      const x = app.store.wall(w)!;
      return Math.hypot(x.b.x - x.a.x, x.b.y - x.a.y) / 12;
    })();
    const { lines } = collectLines(app, { kind: 'selection', refs: [{ type: 'wall', id: w }] });
    expect(sum(lines, 'plate-2x6', null)).toBeCloseTo(len * 3);
    expect(sum(lines, 'door', null)).toBe(1);
    expect(lines.some((l) => l.code === 'grading' || l.code === 'sod' || l.code.startsWith('paving'))).toBe(false);
  });

  it('counts a selected driveway, fence-like site item or terrain', () => {
    const app = fakeApp(house());
    const L1 = app.store.data.levels[0].id;
    const drive = collectLines(app, { kind: 'selection', refs: [{ type: 'paved', id: 'drive' }] }).lines;
    expect(drive.map((l) => [l.code, l.qty, l.levelId])).toEqual([['paving-concrete', 400, L1]]);
    expect(drive[0].category).toBe('Landscaping');
    const all = collectLines(app, { kind: 'all' }).lines;
    const terrain = collectLines(app, { kind: 'selection', refs: [{ type: 'terrain', id: 'terrain' }] }).lines;
    expect(terrain.map((l) => l.code).sort()).toEqual(['grading', 'sod']);
    expect(sum(terrain, 'grading', L1)).toBeCloseTo(sum(all, 'grading', null));
    expect(sum(terrain, 'sod', L1)).toBeCloseTo(sum(all, 'sod', null));
  });

  it('takes a room’s contents for a room list', () => {
    const app = fakeApp(house());
    const room = app.store.rooms(app.store.data.levels[0].id)[0];
    const { lines } = collectLines(app, { kind: 'room', roomId: room.id });
    const mine = lines.filter((l) => l.source === 'test-foreign');
    expect(mine.map((l) => [l.code, l.qty, l.roomId])).toEqual([['tread', 14, room.id]]);
  });

  it('lists a room’s moldings and the wallboard facing it, but no framing', () => {
    const app = fakeApp(splitHouse());
    const L1 = app.store.data.levels[0].id;
    const rooms = app.store.rooms(L1);
    expect(rooms).toHaveLength(2);
    const a = rooms.find((r) => r.inner.every((p) => p.x <= 12 * 12 + 1))!;
    const { lines } = collectLines(app, { kind: 'room', roomId: a.id });
    let per = 0;
    for (let i = 0; i < a.inner.length; i++) {
      const p = a.inner[i];
      const q = a.inner[(i + 1) % a.inner.length];
      per += Math.hypot(q.x - p.x, q.y - p.y) / 12;
    }
    expect(sum(lines, 'base-molding', L1)).toBeCloseTo(per);
    expect(lines.find((l) => l.code === 'base-molding')).toMatchObject({ category: 'Interior Trim', roomId: a.id });
    expect(lines.some((l) => l.code === 'ceiling-joist' || l.code === 'stud' || l.code === 'plate-2x6' || l.code === 'joist')).toBe(false);
    // Doors and windows (and their casings) are not part of a room's list.
    expect(lines.some((l) => l.code === 'casing')).toBe(false);
    expect(collectLines(app, { kind: 'all' }).lines.some((l) => l.code === 'casing')).toBe(true);
    // The wallboard of the walls around the room (along the room only: the top and bottom walls stay whole at
    // the interior wall's T's and run on past the other room), less the far face of the shared wall.
    const { walls, spans, ratio } = roomWalls(app, new Set([a.id]));
    expect(walls.size).toBe(4);
    expect(ratio).toBeGreaterThan(0.5);
    expect(ratio).toBeLessThan(1);
    let len = 0;
    for (const parts of spans.values()) for (const [s0, s1] of parts) len += (s1 - s0) / 12;
    expect(sum(lines, 'drywall-sheet', L1)).toBeCloseTo(((len * 16) / 32) * ratio);
    expect(lines.find((l) => l.code === 'drywall-sheet')?.category).toBe('Wallboard');
  });

  it('lists a selected room’s finishes but not its contents', () => {
    const app = fakeApp(house());
    const room = app.store.rooms(app.store.data.levels[0].id)[0];
    const { lines } = collectLines(app, { kind: 'selection', refs: [{ type: 'room', id: room.id }] });
    expect(lines.some((l) => l.code === 'base-molding')).toBe(true);
    expect(lines.some((l) => l.code === 'tread')).toBe(false);
    expect(lines.some((l) => l.code === 'ceiling-joist')).toBe(false);
  });

  it('leaves the plan unchanged', () => {
    const app = fakeApp(house());
    const before = JSON.stringify(app.store.data);
    const rev = app.store.revision;
    collectLines(app, { kind: 'all' });
    collectLines(app, { kind: 'selection', refs: [{ type: 'stair', id: 'st1' }] });
    collectLines(app, { kind: 'selection', refs: [{ type: 'terrain', id: 'terrain' }] });
    collectLines(app, { kind: 'room', roomId: app.store.rooms(app.store.data.levels[0].id)[0].id });
    expect(JSON.stringify(app.store.data)).toBe(before);
    expect(app.store.revision).toBe(rev);
    expect(newId('x')).toBeTruthy();
  });
});

describe('category mapping', () => {
  it('normalises once and keeps the original', () => {
    const l = normalizeLine({ category: 'Drywall', item: 'Ceiling drywall', code: 'drywall-ceiling-flat', qty: 1, unit: 'sf' });
    expect(l).toMatchObject({ category: 'Wallboard', subcategory: 'Drywall', sourceCategory: 'Drywall' });
    expect(normalizeLine(l)).toBe(l);
  });
});
