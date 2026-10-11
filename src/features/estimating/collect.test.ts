import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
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
  positionOf,
  roomContentsFilter,
  selectionFilters,
} from './collect';

declare module '../../core/model' {
  interface PlanData {
    /** Test-only feature collections. */
    testStairs?: { id: string; levelId: string; a: { x: number; y: number }; b: { x: number; y: number }; treads: number }[];
    testSite?: { acres: number };
  }
}

/** A two-floor box house with a door on floor 1, a stair on each floor and a site setting. */
function house(): PlanData {
  const d = emptyPlan();
  const L1 = d.levels[0].id;
  const L2 = addLevel(d, 'above').id;
  const P = (x: number, y: number) => ({ x: x * 12, y: y * 12 });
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
  d.objects.push({ id: 'o1', levelId: L1, catalogId: 'x', x: 120, y: 120, rotation: 0, width: 10, depth: 10, height: 10, elevation: 0 });
  return d;
}

function fakeApp(data: PlanData): App {
  const store = new PlanStore();
  store.load(data);
  return { store, levelId: store.data.levels[0].id, selection: [] } as unknown as App;
}

/** A "foreign" estimator like another feature's: plan-wide lines only. */
const foreign: EstimateLine[] = [];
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
    foreign.push(...out);
    return out;
  },
});

registerEstimator({
  id: 'test-broken',
  estimate() {
    throw new Error('boom');
  },
});

// Minimal entity types so selection scopes can tell levels apart.
registerEntityType({ id: 'stair', title: () => 'Stair', exists: () => true, levelOf: (app, id) => app.store.data.testStairs?.find((s) => s.id === id)?.levelId });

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
    // The original is untouched.
    expect(d.walls).toHaveLength(8);
  });

  it('can drop every floor item', () => {
    const f = filterPlan(house(), NO_FLOOR_ITEMS);
    expect(f.walls).toHaveLength(0);
    expect(f.openings).toHaveLength(0);
    expect(f.testStairs).toHaveLength(0);
    expect(f.objects).toHaveLength(0);
    expect(f.testSite).toEqual({ acres: 2 });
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

  it('splits plan-wide quantities by floor, scales overshoots and keeps the remainder', () => {
    const L = (qty: number) => aggregate([{ category: 'C', item: 'i', code: 'c', qty, unit: 'sf' }]);
    const none = aggregate([]);
    const exact = attributeToLevels(L(30), none, [
      ['L1', L(10)],
      ['L2', L(20)],
    ]);
    expect(exact.map((l) => [l.levelId, l.qty])).toEqual([
      ['L1', 10],
      ['L2', 20],
    ]);
    const short = attributeToLevels(L(40), none, [
      ['L1', L(10)],
      ['L2', L(20)],
    ]);
    expect(short.map((l) => [l.levelId, l.qty])).toEqual([
      ['L1', 10],
      ['L2', 20],
      [undefined, 10],
    ]);
    const over = attributeToLevels(L(15), none, [
      ['L1', L(10)],
      ['L2', L(20)],
    ]);
    expect(over.map((l) => l.qty)).toEqual([5, 10]);
    // A baseline (plan-wide part) present on every floor is not attributed to any floor.
    const based = attributeToLevels(L(35), L(5), [
      ['L1', L(15)],
      ['L2', L(25)],
    ]);
    expect(based.map((l) => [l.levelId, l.qty])).toEqual([
      ['L1', 10],
      ['L2', 20],
      [undefined, 5],
    ]);
  });
});

describe('collecting from other features’ estimators', () => {
  const sum = (lines: { code: string; qty: number; levelId?: string }[], code: string, levelId?: string | null): number =>
    lines.filter((l) => l.code === code && (levelId === null || l.levelId === levelId)).reduce((s, l) => s + l.qty, 0);

  it('attributes quantities to floors over the whole plan', () => {
    const app = fakeApp(house());
    const [L1, L2] = app.store.data.levels.map((l) => l.id);
    const { lines, errors } = collectLines(app, { kind: 'all' });
    expect(errors.map((e) => e.id)).toEqual(['test-broken']);
    const mine = lines.filter((l) => l.source === 'test-foreign');
    // 100' of wall per floor, 3 plates each.
    expect(sum(mine, 'plate-2x6', L1)).toBeCloseTo(300);
    expect(sum(mine, 'plate-2x6', L2)).toBeCloseTo(300);
    expect(sum(mine, 'door', L1)).toBe(1);
    expect(sum(mine, 'tread', L1)).toBe(14);
    expect(sum(mine, 'tread', L2)).toBe(3);
    // Plan-wide lines have no floor.
    expect(sum(mine, 'clearing', undefined)).toBe(2);
    expect(sum(mine, 'permit', undefined)).toBe(1);
    expect(sum(mine, 'permit', null)).toBe(1);
    // Item prices travel with the lines.
    expect(mine.find((l) => l.code === 'door')?.unitCost).toBe(300);
  });

  it('lists plan-wide lines without floors when asked to', () => {
    const app = fakeApp(house());
    const { lines } = collectLines(app, { kind: 'all' }, { byFloor: false });
    const mine = lines.filter((l) => l.source === 'test-foreign');
    expect(mine.every((l) => l.levelId === undefined)).toBe(true);
    expect(sum(mine, 'plate-2x6', null)).toBeCloseTo(600);
  });

  it('restricts to one floor', () => {
    const app = fakeApp(house());
    const L2 = app.store.data.levels[1].id;
    const { lines } = collectLines(app, { kind: 'level', levelId: L2 });
    const mine = lines.filter((l) => l.source === 'test-foreign');
    expect(sum(mine, 'plate-2x6', L2)).toBeCloseTo(300);
    expect(sum(mine, 'tread', L2)).toBe(3);
    expect(sum(mine, 'door', null)).toBe(0);
    expect(sum(mine, 'permit', null)).toBe(0);
  });

  it('counts only the selection (a door: not its wall)', () => {
    const app = fakeApp(house());
    const { lines } = collectLines(app, { kind: 'selection', refs: [{ type: 'opening', id: 'door1' }] });
    const mine = lines.filter((l) => l.source === 'test-foreign');
    expect(mine.map((l) => l.code)).toEqual(['door']);
  });

  it('counts a selected wall with the doors in it', () => {
    const app = fakeApp(house());
    const w = app.store.data.openings[0].wallId;
    const len = (() => {
      const x = app.store.wall(w)!;
      return Math.hypot(x.b.x - x.a.x, x.b.y - x.a.y) / 12;
    })();
    const { lines } = collectLines(app, { kind: 'selection', refs: [{ type: 'wall', id: w }] });
    const mine = lines.filter((l) => l.source === 'test-foreign');
    expect(sum(mine, 'plate-2x6', null)).toBeCloseTo(len * 3);
    expect(sum(mine, 'door', null)).toBe(1);
  });

  it('takes a room’s contents for a room list', () => {
    const app = fakeApp(house());
    const room = app.store.rooms(app.store.data.levels[0].id)[0];
    const { lines } = collectLines(app, { kind: 'room', roomId: room.id });
    const mine = lines.filter((l) => l.source === 'test-foreign');
    expect(mine.map((l) => [l.code, l.qty, l.roomId])).toEqual([['tread', 14, room.id]]);
  });

  it('leaves the plan unchanged', () => {
    const app = fakeApp(house());
    const before = JSON.stringify(app.store.data);
    const rev = app.store.revision;
    collectLines(app, { kind: 'all' });
    collectLines(app, { kind: 'selection', refs: [{ type: 'stair', id: 'st1' }] });
    expect(JSON.stringify(app.store.data)).toBe(before);
    expect(app.store.revision).toBe(rev);
    expect(newId('x')).toBeTruthy();
  });
});
