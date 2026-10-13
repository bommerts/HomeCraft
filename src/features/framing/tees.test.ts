// Framing of whole walls at T-junctions (Chief's form) against the same plans
// split at their T's, compared by geometry: the walls feature, rooms and
// framing only (tees-registries.test.ts loads every feature).

import { describe, expect, it } from 'vitest';
import { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, PlanStore, type PlanData, type Wall } from '../../core/model';
import { addSplitWall, bothForms, ellPlan, FIXTURES, fixtureApp, joinSegments, rakedPlan, sortedKeys, type PlanBuilder } from '../../core/tee-fixtures';
import '../walls/index';
import '../rooms/index';
import { framingEstimate } from './estimate';
import { platformAt } from './floors';
import type { Member } from './members';
import { buildFraming, deriveFraming } from './model';
import { drawFramingPlan } from './plan2d';
import { FRAMING_DEFAULTS, framingSettings, type FramingSettings } from './settings';
import { exteriorWallTop, frameWalls } from './walls';
import './index';

const P = (x: number, y: number): Vec2 => ({ x, y });
const wall = (id: string, a: Vec2, b: Vec2, thickness = 6): Wall => ({ id, levelId: 'L1', a, b, thickness, height: 96 });
const r2 = (x: number): string => (Math.round(x * 100) / 100 + 0).toFixed(2);
const pt = (p: Member['a']): string => `${r2(p.x)},${r2(p.y)},${r2(p.z)}`;
const label = (m: Member): string => `${m.group} ${m.role} ${m.size} ${pt(m.a)} ${pt(m.b)}`;

/** The members of `ms` with no match in `others`: same role, size and section, ends within 0.02" either way round. */
function unmatched(ms: Member[], others: Member[]): string[] {
  const kind = (m: Member): string => `${m.group}|${m.role}|${m.size}|${r2(m.width)}|${r2(m.depth)}`;
  const pool = new Map<string, Member[]>();
  for (const m of others) {
    const list = pool.get(kind(m)) ?? [];
    list.push(m);
    pool.set(kind(m), list);
  }
  const close = (p: Member['a'], q: Member['a']): boolean => Math.abs(p.x - q.x) < 0.02 && Math.abs(p.y - q.y) < 0.02 && Math.abs(p.z - q.z) < 0.02;
  const out: string[] = [];
  for (const m of ms) {
    const list = pool.get(kind(m)) ?? [];
    const i = list.findIndex((o) => (close(m.a, o.a) && close(m.b, o.b)) || (close(m.a, o.b) && close(m.b, o.a)));
    if (i < 0) out.push(label(m));
    else list.splice(i, 1);
  }
  return out.sort();
}

/** Both lists hold the same members (by geometry). */
function expectSameMembers(whole: Member[], split: Member[]): void {
  expect(whole.length).toBe(split.length);
  expect({ whole: unmatched(whole, split), split: unmatched(split, whole) }).toEqual({ whole: [], split: [] });
}

const count = (ms: Member[]): Record<string, number> => {
  const out: Record<string, number> = {};
  for (const m of ms) out[`${m.group} ${m.role} ${m.size}`] = (out[`${m.group} ${m.role} ${m.size}`] ?? 0) + 1;
  return out;
};

const derived = (s: PlanStore): Member[] => deriveFraming(s, fixtureApp(s)).members;
const estimate = (s: PlanStore): string[] => framingEstimate(buildFraming(s, fixtureApp(s))).map((l) => `${l.item}: ${l.qty}`);

/** The framing plan's wall outline lines (faces, jambs and free ends), joined where they run on. */
function outlineLines(s: PlanStore): string[] {
  const app = fixtureApp(s);
  const d = new DrawingBuilder();
  for (const level of s.data.levels) drawFramingPlan(app, d, level, { ghost: false, print: true, zoom: 1 });
  const segs: { a: Vec2; b: Vec2 }[] = [];
  for (const p of d.prims) {
    if (p.k === 'poly' && !p.closed && p.pts.length === 2 && p.stroke?.color === '#3b3a36' && p.stroke.width === 0.75) segs.push({ a: p.pts[0], b: p.pts[1] });
  }
  return sortedKeys(joinSegments(segs));
}

describe('framing of whole walls at T-junctions, as of the same plans split there', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`frames the ${name} fixture the same in both forms`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      const ws = derived(whole);
      const ss = derived(split);
      expect(count(ws)).toEqual(count(ss));
      expectSameMembers(ws, ss);
      expect(estimate(whole)).toEqual(estimate(split));
    });
  }

  it('draws the same wall outlines in the framing plan (a whole wall open where a stem meets it)', async () => {
    for (const builder of Object.values(FIXTURES)) {
      const { split, whole } = await bothForms(builder, { registries: false });
      expect(outlineLines(whole)).toEqual(outlineLines(split));
    }
  });

  it('puts blocking on exterior stretches only, in both forms', async () => {
    // The ell's right wall is exterior above the wing and interior beside it.
    const blocked: PlanBuilder = () => {
      const d = ellPlan();
      d.settings.wallBlockingExt = true;
      d.settings.wallBlockingInt = false;
      return d;
    };
    const { split, whole } = await bothForms(blocked, { registries: false });
    const blocks = (s: PlanStore): Member[] => derived(s).filter((m) => m.group === 'wall' && m.role === 'blocking');
    expect(blocks(split).length).toBeGreaterThan(0);
    // None beside the wing (x = 240, y > 60).
    expect(blocks(whole).filter((m) => Math.abs(m.a.x - 240) < 4 && Math.abs(m.b.x - 240) < 4 && Math.min(m.a.z, m.b.z) > 61)).toEqual([]);
    expectSameMembers(blocks(whole), blocks(split));
  });

  it('frames the pieces of a raked wall at their own heights', async () => {
    // Blocking half-way up each piece, and flat pieces when no top profile is asked for.
    const blocked: PlanBuilder = () => {
      const d = rakedPlan();
      d.settings.wallBlockingExt = true;
      d.settings.wallBlockingInt = true;
      return d;
    };
    const { split, whole } = await bothForms(blocked, { registries: false });
    expectSameMembers(derived(whole), derived(split));
    const flat = (s: PlanStore): Member[] => frameWalls(s, 'L1', { settings: framingSettings(s.data.settings) });
    expectSameMembers(flat(whole), flat(split));
  });

  it('hangs each room\'s ceiling joists under the raked wall\'s top where the room starts along it', async () => {
    // A 240" x 180" box of 144" walls whose top wall rises from 96" to 144", a wall teeing into
    // it at x = 120: the east room's lowest wall top is the raked wall's 120" there.
    const raked: PlanBuilder = () => {
      const d = emptyPlan();
      addSplitWall(d, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 });
      addSplitWall(d, 'L1', P(240, 0), P(240, 180), 6, 144);
      addSplitWall(d, 'L1', P(240, 180), P(0, 180), 6, 144);
      addSplitWall(d, 'L1', P(0, 180), P(0, 0), 6, 144);
      addSplitWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 144);
      return d;
    };
    const { split, whole } = await bothForms(raked, { registries: false });
    const joists = (s: PlanStore): Member[] => derived(s).filter((m) => m.role === 'ceiling-joist');
    const heights = (s: PlanStore): number[] => [...new Set(joists(s).map((m) => Math.round(m.a.y - m.depth / 2)))].sort((p, q) => p - q);
    expect(heights(split)).toEqual([96, 120]);
    expect(heights(whole)).toEqual([96, 120]);
    expectSameMembers(derived(whole), derived(split));
  });

  it('reads a raked wall\'s top where each piece starts, at T\'s of walls that bound no room too', async () => {
    // A 240" x 180" box of 144" walls whose top wall falls from 144" to 96", a No Room Definition
    // wall teeing into it at x = 120: one room, but the piece from the T starts at 120".
    const falling: PlanBuilder = () => {
      const d = emptyPlan();
      addSplitWall(d, 'L1', P(0, 0), P(240, 0), 6, 144, { heightB: 96 });
      addSplitWall(d, 'L1', P(240, 0), P(240, 180), 6, 144);
      addSplitWall(d, 'L1', P(240, 180), P(0, 180), 6, 144);
      addSplitWall(d, 'L1', P(0, 180), P(0, 0), 6, 144);
      addSplitWall(d, 'L1', P(120, 0), P(120, 90), 4.5, 144, { noRoomDef: true } as Partial<Wall>);
      return d;
    };
    const { split, whole } = await bothForms(falling, { registries: false });
    expect(whole.wallsOn('L1').length).toBe(split.wallsOn('L1').length - 1);
    const joists = (s: PlanStore): Member[] => derived(s).filter((m) => m.role === 'ceiling-joist');
    const heights = (s: PlanStore): number[] => [...new Set(joists(s).map((m) => Math.round(m.a.y - m.depth / 2)))];
    expect(heights(split)).toEqual([120]);
    expect(heights(whole)).toEqual([120]);
    expectSameMembers(derived(whole), derived(split));
    // Joists drawn over the room take the same height.
    const plat = (s: PlanStore) => platformAt(s, framingSettings(s.data.settings), 'L1', P(60, 90));
    expect(plat(whole)).toEqual(plat(split));
    expect(plat(split)?.top).toBeGreaterThan(120);
    expect(plat(split)?.top).toBeLessThan(144);
  });

  it('takes the exterior wall top where each piece of a raked wall starts, at T\'s of walls that bound no room too', async () => {
    // A 240" x 180" box whose top wall rises from 96" to 144", a No Room Definition wall teeing
    // into it at x = 180: the piece from the T starts at 132".
    const rising: PlanBuilder = () => {
      const d = emptyPlan();
      addSplitWall(d, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 });
      addSplitWall(d, 'L1', P(240, 0), P(240, 180), 6, 96);
      addSplitWall(d, 'L1', P(240, 180), P(0, 180), 6, 96);
      addSplitWall(d, 'L1', P(0, 180), P(0, 0), 6, 96);
      addSplitWall(d, 'L1', P(180, 0), P(180, 90), 4.5, 96, { noRoomDef: true } as Partial<Wall>);
      return d;
    };
    const { split, whole } = await bothForms(rising, { registries: false });
    expect(whole.wallsOn('L1').length).toBe(split.wallsOn('L1').length - 1);
    expect(exteriorWallTop(split, 'L1')).toBeCloseTo(132, 6);
    expect(exteriorWallTop(whole, 'L1')).toBeCloseTo(132, 6);
  });
});

describe('a T-junction in a whole wall', () => {
  /**
   * A 240" x 120" box (6" walls) with a 4.5" wall at x = 120 from the top
   * wall's middle to the bottom wall's: whole, or with the top and bottom
   * walls split there. `extra` walls are added to both.
   */
  function box(split: boolean, extra: Wall[] = []): PlanStore {
    const d = emptyPlan();
    const top = split ? [wall('t1', P(0, 0), P(120, 0)), wall('t2', P(120, 0), P(240, 0))] : [wall('t', P(0, 0), P(240, 0))];
    const bottom = split ? [wall('b1', P(240, 120), P(120, 120)), wall('b2', P(120, 120), P(0, 120))] : [wall('b', P(240, 120), P(0, 120))];
    d.walls = [...top, wall('r', P(240, 0), P(240, 120)), ...bottom, wall('l', P(0, 120), P(0, 0)), wall('m', P(120, 0), P(120, 120), 4.5), ...extra];
    const s = new PlanStore();
    s.load(d);
    return s;
  }
  const frame = (s: PlanStore, settings: Partial<FramingSettings> = {}): Member[] => frameWalls(s, 'L1', { settings: { ...FRAMING_DEFAULTS, ...settings } });
  const on = (ms: Member[], id: string): Member[] => ms.filter((m) => m.owner === `wall:${id}`);

  it('frames like the split pieces', () => {
    expectSameMembers(frame(box(false)), frame(box(true)));
    expectSameMembers(frame(box(false), { wallIntersections: 'reduced' }), frame(box(true), { wallIntersections: 'reduced' }));
  });

  it('butts the stem into the near face of the wall it meets', () => {
    // The 2x6 stud layers of the top and bottom walls have their inner faces at y = 2.75 and 117.25.
    const plates = on(frame(box(false)), 'm').filter((m) => m.role === 'bottom-plate');
    expect(plates).toHaveLength(1);
    const [z0, z1] = [plates[0].a.z, plates[0].b.z].sort((p, q) => p - q);
    expect(z0).toBeCloseTo(2.75, 6);
    expect(z1).toBeCloseTo(117.25, 6);
  });

  it('backs the T with a stud either side of the stem, unless intersections are reduced', () => {
    // The stem's 2x4 layer is 3 1/2" deep: backing studs centred 1 3/4" + 3/4" either side of x = 120.
    const backing = (ms: Member[]): number[] =>
      on(ms, 't')
        .filter((m) => m.role === 'corner-stud' && m.a.x > 12 && m.a.x < 228)
        .map((m) => Math.round(m.a.x * 1000) / 1000)
        .sort((p, q) => p - q);
    expect(backing(frame(box(false)))).toEqual([117.5, 122.5]);
    expect(backing(frame(box(false), { wallIntersections: 'reduced' }))).toEqual([]);
    // The layout starts again past the T, as on a wall split there.
    const studs = on(frame(box(false)), 't').filter((m) => m.role === 'stud').map((m) => Math.round(m.a.x * 1000) / 1000);
    expect(studs).toContain(136);
  });

  it('frames walls teeing in from both sides of one point as at a split there', () => {
    const below = [wall('m2', P(120, 0), P(120, -60), 4.5)];
    expectSameMembers(frame(box(false, below)), frame(box(true, below)));
    // Offset T's from both sides.
    const offset = [wall('m3', P(60, 0), P(60, -60), 4.5)];
    const whole = box(false, offset);
    const split = new PlanStore();
    const d: PlanData = JSON.parse(JSON.stringify(box(true).data));
    d.walls = d.walls.filter((w) => w.id !== 't1');
    d.walls.push(wall('t1a', P(0, 0), P(60, 0)), wall('t1b', P(60, 0), P(120, 0)), ...offset);
    split.load(d);
    expectSameMembers(frame(whole), frame(split));
  });

  it('frames openings near the T in the piece their centre is in', () => {
    // A window left of the T and a door right of it whose king stud takes the backing stud's place.
    const withOpenings = (s: PlanStore, at: [string, number][]): PlanStore => {
      const d: PlanData = JSON.parse(JSON.stringify(s.data));
      d.openings = [
        { id: 'o1', wallId: at[0][0], kind: 'window', offset: at[0][1], width: 24, height: 48, sill: 36 },
        { id: 'o2', wallId: at[1][0], kind: 'door', offset: at[1][1], width: 30, height: 80, sill: 0 },
      ];
      const out = new PlanStore();
      out.load(d);
      return out;
    };
    const whole = withOpenings(box(false), [
      ['t', 100],
      ['t', 140],
    ]);
    const split = withOpenings(box(true), [
      ['t1', 100],
      ['t2', 20],
    ]);
    expectSameMembers(frame(whole), frame(split));
    expect(on(frame(whole), 't').filter((m) => m.role === 'king' || m.role === 'jack')).toHaveLength(8);
  });
});
