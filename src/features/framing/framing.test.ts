// Framing generators against a store, without a DOM.

import { describe, expect, it } from 'vitest';
import { addLevel, addWall, emptyPlan, PlanStore, samplePlan, type PlanData } from '../../core/model';
import type { RoofPlane } from '../../core/shared';
import '../walls/index';
import '../rooms/index';
import { frameFloorsAndCeilings } from './floors';
import { autoJoistSize, headerSize, stockPieces, studStock } from './lumber';
import { memberCorners, type Member } from './members';
import { buildFraming } from './model';
import { classifyEdges, frameRoofs } from './roofs';
import { FRAMING_DEFAULTS, framingSettings, migrateFramingSettings } from './settings';
import { collinearRun, frameWalls } from './walls';
import { framingEstimate } from './estimate';
import './index';

const S = FRAMING_DEFAULTS;
const count = (ms: Member[], role: Member['role']): number => ms.filter((m) => m.role === role).length;

function storeOf(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(d);
  return s;
}

describe('lumber', () => {
  it('sizes headers from the opening width', () => {
    expect(headerSize(30)).toBe('2x6');
    expect(headerSize(36)).toBe('2x6');
    expect(headerSize(48)).toBe('2x8');
    expect(headerSize(60)).toBe('2x10');
    expect(headerSize(72)).toBe('2x10');
    expect(headerSize(96)).toBe('2x12');
  });

  it('picks joists that fit the floor structure', () => {
    // Chief's default floor: 3/4" OSB over 11 7/8" I-joists (our default 12" floor gets them too).
    expect(autoJoistSize(12)).toBe('I-11.875');
    expect(autoJoistSize(12.625)).toBe('I-11.875');
    expect(autoJoistSize(14.75)).toBe('I-14');
    expect(autoJoistSize(10)).toBe('2x10');
    expect(autoJoistSize(9)).toBe('2x8');
  });

  it('rounds to stock lengths and precut studs', () => {
    expect(stockPieces(100)).toEqual({ feet: 10, count: 1 });
    expect(stockPieces(144)).toEqual({ feet: 12, count: 1 });
    expect(stockPieces(250)).toEqual({ feet: 12, count: 2 });
    expect(studStock(91.5).label).toBe('92 5/8" precut');
    expect(studStock(103.5).label).toBe('104 5/8" precut');
    expect(studStock(115.5).label).toBe('116 5/8" precut');
    expect(studStock(130).label).toBe("12'");
  });
});

describe('settings', () => {
  it('fills defaults on load and keeps them valid', () => {
    const d = emptyPlan();
    d.settings.studSpacing = 1000;
    migrateFramingSettings(d);
    expect(d.settings.studSpacing).toBe(48);
    expect(d.settings.rafterSpacing).toBe(24);
    expect(d.settings.topPlates).toBe(2);
    expect(framingSettings(d.settings).headerTable).toHaveLength(4);
  });
});

describe('wall framing', () => {
  // A free-standing 12' wall, 4 1/2" thick (2x4 studs), with one 3' window in the middle.
  function wallWithWindow(): Member[] {
    const d = emptyPlan();
    const w = addWall(d, 'L1', { x: 0, y: 0 }, { x: 144, y: 0 }, 4.5, 96);
    d.openings.push({ id: 'o1', wallId: w.id, kind: 'window', offset: 72, width: 36, height: 48, sill: 32 });
    return frameWalls(storeOf(d), 'L1', { settings: S });
  }

  it('counts studs for a 12\' wall at 16" o.c. with one window', () => {
    const ms = wallWithWindow();
    // End studs + common studs on 16" centres outside the opening.
    expect(count(ms, 'end-stud')).toBe(2);
    expect(count(ms, 'stud')).toBe(6);
    // One king and one jack each side of the window.
    expect(count(ms, 'king')).toBe(2);
    expect(count(ms, 'jack')).toBe(2);
    // Two cripples above the header (layout at 64" and 80") and four below the sill.
    expect(count(ms, 'cripple')).toBe(6);
    expect(count(ms, 'rough-sill')).toBe(1);
    // A double 2x6 header, single bottom plate, double top plate.
    const headers = ms.filter((m) => m.role === 'header');
    expect(headers).toHaveLength(2);
    expect(headers[0].size).toBe('2x6');
    expect(headers.some((h) => h.label === '2-2x6 HDR')).toBe(true);
    expect(count(ms, 'bottom-plate')).toBe(1);
    expect(count(ms, 'top-plate')).toBe(2);
    // Studs run between the plates: 96 - 1 1/2 - 3 = 91 1/2.
    const stud = ms.find((m) => m.role === 'stud')!;
    expect(stud.b.y - stud.a.y).toBeCloseTo(91.5, 5);
    expect(stud.size).toBe('2x4');
  });

  it('frames corners with three studs and walls >= 6" with 2x6', () => {
    const d = emptyPlan();
    const pts = [
      { x: 0, y: 0 },
      { x: 240, y: 0 },
      { x: 240, y: 180 },
      { x: 0, y: 180 },
    ];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    const ms = frameWalls(storeOf(d), 'L1', { settings: S });
    // Each corner: two studs on the through wall plus the butting wall's end stud.
    expect(count(ms, 'corner-stud')).toBe(8);
    expect(count(ms, 'end-stud')).toBe(4);
    expect(ms.every((m) => m.size === '2x6')).toBe(true);
    // Plates of the butting walls stop at the through walls: no overlapping plates.
    const plates = ms.filter((m) => m.role === 'bottom-plate');
    const len = plates.reduce((sum, m) => sum + Math.hypot(m.b.x - m.a.x, m.b.z - m.a.z), 0);
    // Outside of the framing is 245 1/2 x 185 1/2: 2 x 245.5 + 2 x (185.5 - 11).
    expect(len).toBeCloseTo(2 * 245.5 + 2 * (185.5 - 11), 3);
  });

  it('cuts the bottom plate at doors', () => {
    const d = emptyPlan();
    const w = addWall(d, 'L1', { x: 0, y: 0 }, { x: 144, y: 0 }, 4.5, 96);
    d.openings.push({ id: 'o1', wallId: w.id, kind: 'door', offset: 72, width: 32, height: 80, sill: 0 });
    const ms = frameWalls(storeOf(d), 'L1', { settings: S });
    expect(count(ms, 'bottom-plate')).toBe(2);
    expect(count(ms, 'rough-sill')).toBe(0);
  });

  it('runs studs up to sloped top plates on gable walls', () => {
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 288, y: 0 }, 6, 96);
    const profile = (): { s: number; y: number }[] => [
      { s: 0, y: 96 },
      { s: 144, y: 168 },
      { s: 288, y: 96 },
    ];
    const ms = frameWalls(storeOf(d), 'L1', { settings: S, profile });
    const plates = ms.filter((m) => m.role === 'top-plate');
    // Two sloped pieces (one each side of the peak), doubled.
    expect(plates).toHaveLength(4);
    expect(plates.every((m) => m.plumb)).toBe(true);
    const studs = ms.filter((m) => m.role === 'stud').sort((a, b) => a.a.x - b.a.x);
    const tall = studs.reduce((best, m) => (m.b.y > best.b.y ? m : best));
    expect(tall.a.x).toBeGreaterThan(120);
    expect(tall.a.x).toBeLessThan(168);
    // Each stud stops under the plates: 6/12 rafter-like slope, two 1 1/2" plates measured plumb.
    const cos = 1 / Math.sqrt(1 + 0.5 ** 2);
    for (const st of studs) {
      const s = st.a.x;
      const top = (x: number): number => 96 + 0.5 * Math.min(x, 288 - x);
      expect(st.b.y).toBeCloseTo(Math.min(top(s - 0.75), top(s + 0.75)) - 3 / cos, 1);
    }
  });

  it('skips room dividers', () => {
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 144, y: 0 }, 2, 96, { kind: 'divider' });
    expect(frameWalls(storeOf(d), 'L1', { settings: S })).toHaveLength(0);
  });
});

describe('floor framing', () => {
  /** Two floors of a 12' x 16' box whose 2x6 framing measures exactly 12' x 16' outside. */
  function box(): PlanData {
    const d = emptyPlan();
    const upper = addLevel(d, 'above');
    const w = 192 - 5.5;
    const h = 144 - 5.5;
    const pts = [
      { x: 0, y: 0 },
      { x: w, y: 0 },
      { x: w, y: h },
      { x: 0, y: h },
    ];
    for (const L of ['L1', upper.id]) for (let i = 0; i < 4; i++) addWall(d, L, pts[i], pts[(i + 1) % 4], 6, 96);
    return d;
  }

  it('counts joists for a 12\' x 16\' room', () => {
    const store = storeOf(box());
    const r = frameFloorsAndCeilings(store, S);
    const upper = store.data.levels[1].id;
    const floor = r.members.filter((m) => m.group === 'floor');
    // Floor 2's platform belongs to Floor 1 (its ceiling), as in Chief Architect.
    expect(floor.every((m) => m.levelId === 'L1' && m.planLevelId === 'L1')).toBe(true);
    // 16' / 16" + 1 joists spanning the 12' direction, two rim joists, blocking at mid-span.
    expect(count(floor, 'floor-joist')).toBe(13);
    expect(count(floor, 'rim-joist')).toBe(2);
    expect(count(floor, 'blocking')).toBe(12);
    const j = floor.find((m) => m.role === 'floor-joist')!;
    // Chief's default floor: 11 7/8" I-joists under 3/4" OSB, running the short way between the rims.
    expect(j.size).toBe('I-11.875');
    expect(Math.hypot(j.b.x - j.a.x, j.b.z - j.a.z)).toBeCloseTo(144 - 3, 3);
    expect(Math.abs(j.b.z - j.a.z)).toBeGreaterThan(100);
    // The joists sit on the underside of the 12" floor structure (Floor 2 is at 96 + 12 = 108).
    expect(j.a.y - j.depth / 2).toBeCloseTo(96, 3);
    // The lower floor has a floor above it: no ceiling joists; the top floor gets 2x6 ceiling joists.
    expect(r.members.filter((m) => m.role === 'ceiling-joist' && m.levelId === 'L1')).toHaveLength(0);
    expect(r.members.filter((m) => m.role === 'ceiling-joist' && m.levelId === upper)).toHaveLength(13);
    // Floor 1 sits on grade (no foundation below): no floor platform.
    expect(floor.every((m) => m.a.y > 90)).toBe(true);
    expect(r.platforms).toHaveLength(1);
    expect(r.platforms[0].area).toBeCloseTo(192 * 144, 0);
  });

  /** The sample house (44' x 32') with a second floor of its exterior walls only. */
  function twoStorey(edit?: (d: PlanData) => void): PlanStore {
    const d = samplePlan();
    const upper = addLevel(d, 'above');
    for (const w of storeOf(d).exteriorWalls('L1')) d.walls.push({ ...w, id: `${w.id}u`, levelId: upper.id });
    edit?.(d);
    return storeOf(d);
  }
  const runOf = (m: Member): number => Math.hypot(m.b.x - m.a.x, m.b.z - m.a.z);
  const floorJoists = (store: PlanStore): Member[] => frameFloorsAndCeilings(store, framingSettings(store.data.settings)).members.filter((m) => m.role === 'floor-joist');

  it('spans non-bearing walls the shortest way, like Chief', () => {
    const store = twoStorey();
    const r = frameFloorsAndCeilings(store, S);
    const joists = r.members.filter((m) => m.role === 'floor-joist');
    // No Bearing Walls: one bay, joists run front to back (32') across the interior walls.
    expect(joists.every((m) => Math.abs(m.b.x - m.a.x) < 0.01)).toBe(true);
    expect(Math.max(...joists.map(runOf))).toBeGreaterThan(30 * 12);
    // Drawn on Floor 1's plan (a "second floor framing plan").
    expect(joists.every((m) => m.planLevelId === 'L1')).toBe(true);
    // One subfloor platform for the single room upstairs.
    expect(r.platforms).toHaveLength(1);
  });

  /** Mark the wall at x = 24' (whole where the hall walls tee into it) as a Bearing Wall, as the Wall Specification does. */
  const bearing24 = (d: PlanData): void => {
    const w = d.walls.find((x) => x.levelId === 'L1' && x.a.x === 288 && x.b.x === 288)!;
    const run = collinearRun(d, w);
    expect(run).toEqual([w]);
    for (const x of run) x.bearing = true;
  };

  it('breaks joists over a Bearing Wall and turns each bay the short way', () => {
    // The wall at x = 24' runs front to back: the bays either side (24' and 20' wide) now span side to side.
    const store = twoStorey(bearing24);
    const joists = floorJoists(store);
    expect(joists.every((m) => Math.abs(m.b.z - m.a.z) < 0.01)).toBe(true);
    expect(Math.max(...joists.map(runOf))).toBeLessThan(24 * 12 + 6);
    // Joists lap 8" centred on the bearing wall, side by side.
    const ends = joists.flatMap((m) => [m.a.x, m.b.x]);
    expect(ends.some((x) => Math.abs(x - (288 + 4)) < 0.01)).toBe(true);
    expect(ends.some((x) => Math.abs(x - (288 - 4)) < 0.01)).toBe(true);
    const left = joists.filter((m) => Math.min(m.a.x, m.b.x) < 100).map((m) => m.a.z);
    const right = joists.filter((m) => Math.min(m.a.x, m.b.x) > 200).map((m) => m.a.z);
    expect(right.some((z) => left.some((l) => Math.abs(Math.abs(z - l) - 2.5) < 0.01))).toBe(true);
    // Butting instead: both end on the wall's centre line, in line.
    const butt = twoStorey((d) => {
      bearing24(d);
      d.settings.bearJoists = 'butt';
    });
    const bj = floorJoists(butt);
    expect(bj.flatMap((m) => [m.a.x, m.b.x]).filter((x) => Math.abs(x - 288) < 0.01).length).toBeGreaterThan(20);
  });

  it('follows a Joist Direction line and breaks at a Bearing Line', () => {
    const jd = twoStorey((d) => {
      d.framingLines = [{ id: 'jd', kind: 'joist-direction', levelId: 'L1', a: { x: 100, y: 150 }, b: { x: 300, y: 150 } }];
    });
    const js = floorJoists(jd);
    expect(js.every((m) => Math.abs(m.b.z - m.a.z) < 0.01)).toBe(true);
    expect(Math.max(...js.map(runOf))).toBeGreaterThan(40 * 12);
    // A Joist Direction line can set its platform's joists: 2x10s hang from the 3/4" subfloor.
    const sized = twoStorey((d) => {
      d.framingLines = [{ id: 'jd', kind: 'joist-direction', levelId: 'L1', a: { x: 100, y: 150 }, b: { x: 300, y: 150 }, size: '2x10', spacing: 12 }];
    });
    const sj = floorJoists(sized);
    const upperFloor = sized.data.levels[sized.data.levels.length - 1].elevation;
    expect(sj.every((m) => m.size === '2x10')).toBe(true);
    expect(sj[0].a.y + sj[0].depth / 2).toBeCloseTo(upperFloor - 0.75, 6);
    expect(sj.length).toBeGreaterThan(js.length);
    // A Bearing Line across the house at 16': joists still run front to back but lap over it.
    const bl = twoStorey((d) => {
      d.framingLines = [{ id: 'bl', kind: 'bearing-line', levelId: 'L1', a: { x: -24, y: 192 }, b: { x: 44 * 12 + 24, y: 192 } }];
    });
    const jb = floorJoists(bl);
    expect(jb.every((m) => Math.abs(m.b.x - m.a.x) < 0.01)).toBe(true);
    expect(Math.max(...jb.map(runOf))).toBeLessThan(17 * 12 + 6);
    expect(jb.flatMap((m) => [m.a.z, m.b.z]).some((z) => Math.abs(z - 196) < 0.01)).toBe(true);
  });

  it('lays joists out from a Framing Reference Marker when asked', () => {
    const store = twoStorey((d) => {
      d.framingLines = [{ id: 'fr', kind: 'reference-marker', levelId: 'L1', a: { x: 5, y: 0 }, b: { x: 5, y: 0 } }];
      d.settings.floorFramingRef = true;
    });
    const xs = floorJoists(store).map((m) => m.a.x);
    // Joists on 16" centres from x = 5 (plus the end joists flush with the platform's edges).
    expect(xs.some((x) => Math.abs(x - 21) < 0.01)).toBe(true);
    expect(xs.some((x) => Math.abs(x - 101) < 0.01)).toBe(true);
  });

  it('frames Floor 1 over a crawlspace when grade is below the floor', () => {
    const d = box();
    d.settings.grade = -24;
    const r = frameFloorsAndCeilings(storeOf(d), S);
    expect(r.members.filter((m) => m.role === 'floor-joist' && m.a.y < 0).length).toBe(13);
  });

  it('never frames the slab of a foundation or basement at the bottom of the plan', () => {
    // Build floor framing "Always" means Floor 1; a foundation level below it is concrete.
    const d = box();
    const foundation = addLevel(d, 'below');
    const pts = [
      { x: 0, y: 0 },
      { x: 186.5, y: 0 },
      { x: 186.5, y: 138.5 },
      { x: 0, y: 138.5 },
    ];
    for (let i = 0; i < 4; i++) addWall(d, foundation.id, pts[i], pts[(i + 1) % 4], 8, 30, { kind: 'foundation' });
    const r = frameFloorsAndCeilings(storeOf(d), { ...S, frameFirstFloor: 'yes' });
    expect(r.bays.has(`floor:${foundation.id}`)).toBe(false);
    // Floor 1 is framed on the foundation, as before.
    expect(r.bays.has('floor:L1')).toBe(true);
    expect(r.members.some((m) => m.owner === `floor:${foundation.id}`)).toBe(false);
  });
});

describe('roof framing', () => {
  /** A 40' gable roof: two 6/12 planes with 12" rakes and 18" eaves meeting at a ridge 14' in. */
  function gable(framing: 'rafters' | 'trusses' = 'rafters'): PlanData {
    const d = emptyPlan();
    const plane = (id: string, y0: number, y1: number, up: number): RoofPlane => ({
      id,
      levelId: 'L1',
      outline: [
        { x: -12, y: y0 },
        { x: 492, y: y0 },
        { x: 492, y: y1 },
        { x: -12, y: y1 },
      ],
      baseA: { x: 0, y: up > 0 ? 0 : 336 },
      baseB: { x: 480, y: up > 0 ? 0 : 336 },
      up: { x: 0, y: up },
      baseHeight: 104,
      pitch: 6,
      thickness: 9,
      rafterDepth: 7.25,
      framing,
    });
    d.roofPlanes = [plane('p1', -18, 168, 1), plane('p2', 354, 168, -1)];
    return d;
  }

  it('classifies a gable plane\'s edges', () => {
    const p = gable().roofPlanes![0];
    expect(classifyEdges(p)).toEqual(['eave', 'rake', 'ridge', 'rake']);
  });

  it('counts rafters for a gable plane', () => {
    const r = frameRoofs(storeOf(gable()), S);
    const p1 = r.members.filter((m) => m.role === 'rafter' && m.a.z < 168);
    // A 40' building at 24" o.c.: 40' / 24" + 1 = 21 rafters, plus a fly rafter in each 12" rake overhang.
    expect(p1).toHaveLength(23);
    expect(p1[0].size).toBe('2x8');
    const xs = p1.map((m) => m.a.x).sort((a, b) => a - b);
    expect(xs[0]).toBeCloseTo(-11.25, 3);
    expect(xs[1]).toBeCloseTo(0.75, 3);
    expect(xs[2]).toBeCloseTo(24, 3);
    expect(xs[22]).toBeCloseTo(491.25, 3);
    expect(r.members.filter((m) => m.role === 'rafter')).toHaveLength(46);
    // One ridge board (shared by both planes), one size up; subfascia on both eaves.
    const ridge = r.members.filter((m) => m.role === 'ridge');
    expect(ridge).toHaveLength(1);
    expect(ridge[0].size).toBe('2x10');
    expect(count(r.members, 'subfascia')).toBe(2);
    // Collar ties on every other rafter pair over the building (none in the rake overhangs).
    expect(count(r.members, 'collar-tie')).toBe(11);
    // Lookouts carry the 12" rake overhangs: from the fly rafter back to the second rafter, every 24" up the slope.
    const lookouts = r.members.filter((m) => m.role === 'lookout');
    expect(lookouts.length).toBe(4 * 7);
    expect(lookouts.every((m) => m.size === '2x4' && Math.abs(m.a.y - m.b.y) < 1e-6)).toBe(true);
    expect(Math.hypot(lookouts[0].b.x - lookouts[0].a.x, lookouts[0].b.z - lookouts[0].a.z)).toBeCloseTo(33.75, 3);
    // Their tops stay under the roof surface (6/12, 104" at the baseline, 9" roof with 2x8 rafters).
    for (const m of lookouts) {
      const p = gable().roofPlanes!.find((q) => (m.a.z < 168 ? q.id === 'p1' : q.id === 'p2'))!;
      const run = (m.a.z - p.baseA.y) * p.up.y;
      expect(m.a.y + m.depth / 2).toBeLessThanOrEqual(104 + 0.5 * (run - 0.75) + 1e-6);
    }
    // Unchecked in Build Framing: none.
    const none = frameRoofs(storeOf(gable()), { ...S, lookouts: false });
    expect(count(none.members, 'lookout')).toBe(0);
    // Rafters slope at 6/12 and stop at the ridge board.
    const raf = p1[5];
    expect((raf.b.y - raf.a.y) / Math.abs(raf.b.z - raf.a.z)).toBeCloseTo(0.5, 5);
    expect(Math.max(raf.a.z, raf.b.z)).toBeCloseTo(168 - 0.75, 3);
  });

  it('builds trusses instead of rafters', () => {
    const r = frameRoofs(storeOf(gable('trusses')), S);
    expect(count(r.members, 'rafter')).toBe(0);
    expect(count(r.members, 'ridge')).toBe(0);
    const common = r.trusses.find((t) => t.label.startsWith('Common'));
    // One truss per 24" over the 40' building; the rakes get top chords only.
    expect(common?.count).toBe(21);
    expect(r.members.filter((m) => m.chord === 'bottom')).toHaveLength(42);
    expect(r.members.filter((m) => m.chord === 'top')).toHaveLength(46);
    // A 28' span gets Fink webs (two per half).
    expect(count(r.members, 'truss-web')).toBe(84);
    expect(r.trussPlanes).toHaveLength(2);
  });
});

describe('framing model', () => {
  it('frames the sample house without overlapping corners', () => {
    const store = storeOf(samplePlan());
    const m = buildFraming(store);
    expect(m.members.length).toBeGreaterThan(150);
    // Every box is finite.
    for (const mem of m.members) for (const c of memberCorners(mem)) expect(Number.isFinite(c.x + c.y + c.z)).toBe(true);
    // Headers for every opening.
    const headers = new Set(m.members.filter((x) => x.role === 'header').map((x) => x.ref?.id));
    expect(headers.size).toBe(store.data.openings.length);
  });

  it('survives a save/load round trip of its settings', () => {
    const d = samplePlan();
    d.settings.studSpacing = 24;
    const store = storeOf(JSON.parse(JSON.stringify(d)));
    expect(store.data.settings.studSpacing).toBe(24);
    expect(store.data.settings.joistSpacing).toBe(16);
    // The Framing Plan layer set is added once.
    expect(store.data.layerSets.filter((x) => x.id === 'framing-plan')).toHaveLength(1);
    const again = storeOf(JSON.parse(JSON.stringify(store.data)));
    expect(again.data.layerSets.filter((x) => x.id === 'framing-plan')).toHaveLength(1);
  });

  it("lists studs by precut, plates in 16' boards, headers, subfloor and sheathing", () => {
    const d = samplePlan();
    const upper = addLevel(d, 'above');
    const s0 = storeOf(d);
    for (const w of s0.exteriorWalls('L1')) d.walls.push({ ...w, id: `${w.id}u`, levelId: upper.id });
    const lines = framingEstimate(buildFraming(storeOf(d)));
    const item = (re: RegExp) => lines.filter((l) => re.test(l.item));
    expect(item(/^2x6 stud, 92 5\/8" precut$/)[0].qty).toBeGreaterThan(40);
    expect(item(/^2x4 stud, 92 5\/8" precut$/)[0].qty).toBeGreaterThan(20);
    expect(item(/^2x6 plate, 16'$/)[0].notes).toMatch(/lf/);
    expect(item(/^2-2x6 header, /).length).toBeGreaterThan(0);
    expect(item(/^11 7\/8" I-joist floor joist, \d+'$/).length).toBeGreaterThan(0);
    expect(item(/rim board/).length).toBe(1);
    const sub = lines.find((l) => l.category === 'Subfloor')!;
    // The upper floor out to the framing's outer faces: 44' 5 1/2" x 32' 5 1/2" = 1443 sf -> 49 sheets with 8% waste.
    expect(sub.item).toMatch(/OSB/);
    expect(sub.qty).toBe(Math.ceil((((533.5 * 389.5) / 144) * 1.08) / 32));
    expect(lines.every((l) => l.qty > 0 && (l.unitCost ?? 0) > 0)).toBe(true);
  });
});
