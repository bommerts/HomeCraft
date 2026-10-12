// Chief Architect X18 roof behaviour: Build Roof options, Gable/Roof Lines,
// Extend Slope Downward, roof returns, interlocked roof plane heights,
// retained planes, skylight sizing.

import { describe, expect, it } from 'vitest';
import { pointInPolygon } from '../../core/geometry';
import { addLevel, addWall, emptyPlan, PlanStore, type PlanData, type Wall } from '../../core/model';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { buildRoofPanels, storeRoofSettings, type BuildRoofForm } from './buildroof';
import { analyzeRoof } from './analysis';
import { downspoutSpots, gutterRuns, returnFloor, slabFor } from './build3d';
import { generateRoofPlanes, rebuildAutoRoof } from './generate';
import { joinOutline } from './join';
import { planeHeights, setPlaneHeight, setPlaneOverhang, setPlanePitch } from './planeedit';
import { degreesToPitch, pitchText, pitchToDegrees, planeSettings, roofSettings, verticalThickness, type BayRoof, type RoofReturn, type WallRoofDirectives } from './types';
import './normalize';

const ft = (n: number): number => n * 12;
const T6 = verticalThickness(8.75, 6);

function plan(pts: [number, number][], dir: (i: number) => WallRoofDirectives | undefined = () => undefined, levelId = 'L1', d = emptyPlan()): PlanData {
  for (let i = 0; i < pts.length; i++) {
    const a = { x: ft(pts[i][0]), y: ft(pts[i][1]) };
    const b = { x: ft(pts[(i + 1) % pts.length][0]), y: ft(pts[(i + 1) % pts.length][1]) };
    const r = dir(i);
    addWall(d, levelId, a, b, 6, 96, r ? ({ roof: r } as Partial<Wall>) : {});
  }
  return d;
}

const RECT: [number, number][] = [
  [0, 0],
  [40, 0],
  [40, 30],
  [0, 30],
];
const top = (p: RoofPlane): number => Math.max(...p.outline.map((q) => roofHeightAt(p, q)));
const low = (p: RoofPlane): number => Math.min(...p.outline.map((q) => roofHeightAt(p, q)));

describe('Build Roof options', () => {
  it('raises every plane by Raise/Lower All and Raise Off Plate (Heel Height with trusses)', () => {
    const d = plan(RECT);
    const base = generateRoofPlanes(d)[0].baseHeight;
    d.settings.roofRaiseLower = 6;
    d.settings.roofRaiseOffPlate = 4;
    expect(generateRoofPlanes(d)[0].baseHeight).toBeCloseTo(base + 10, 6);
    d.settings.roofFraming = 'trusses';
    d.settings.roofHeelHeight = 12;
    expect(generateRoofPlanes(d)[0].baseHeight).toBeCloseTo(base + 18, 6);
  });

  it('Ignore Top Floor builds the roof on the floor below', () => {
    const d = plan(RECT);
    const up = addLevel(d, 'above');
    plan(RECT, () => undefined, up.id, d);
    expect(new Set(generateRoofPlanes(d).map((p) => p.levelId))).toEqual(new Set([up.id]));
    d.settings.roofIgnoreTopFloor = true;
    expect(new Set(generateRoofPlanes(d).map((p) => p.levelId))).toEqual(new Set(['L1']));
  });

  it('Same Height Eaves moves a steeper plane up so its eave lines up; Same Roof Height shortens its overhang', () => {
    const steep = (i: number): WallRoofDirectives | undefined => (i === 2 ? { pitch: 12 } : undefined);
    const eaves = (d: PlanData): number[] => generateRoofPlanes(d).map((p) => Math.round(low(p) * 100) / 100);
    const d1 = plan(RECT, steep);
    // Default: the steep plane's overhang shrinks, the eaves line up at the same plate height.
    expect(new Set(eaves(d1)).size).toBe(1);
    const d2 = plan(RECT, steep);
    d2.settings.roofSameEaves = true;
    const planes = generateRoofPlanes(d2);
    expect(new Set(eaves(d2)).size).toBe(1);
    const s = planes.find((p) => p.pitch > 11)!;
    expect(s.baseHeight).toBeGreaterThan(96 + T6 + 1);
    expect(roofSettings(d2.settings).sameHeight).toBe(false);
  });

  it('roofs over an alcove smaller than the Minimum Alcove Size', () => {
    // A 20" wide, 20" deep notch in the front wall.
    const notch: [number, number][] = [[0, 0], [40, 0], [40, 30], [21, 30], [21, 30 - 20 / 12], [19 + 4 / 12, 30 - 20 / 12], [19 + 4 / 12, 30], [0, 30]];
    const d = plan(notch);
    d.settings.roofMinAlcove = 0;
    d.settings.eaveOverhang = 6;
    const without = generateRoofPlanes(d).length;
    d.settings.roofMinAlcove = 24;
    expect(generateRoofPlanes(d).length).toBeLessThan(without);
  });

  it('keeps or drops manual and edited planes per Retain Manually Drawn / Retain Edited', () => {
    const d = plan(RECT);
    d.roofPlanes = generateRoofPlanes(d);
    const manual: RoofPlane = { ...d.roofPlanes[0], id: 'manual', auto: false, outline: d.roofPlanes[0].outline.map((q) => ({ x: q.x + 1000, y: q.y })) };
    const edited: RoofPlane = { ...d.roofPlanes[1], id: 'edited', auto: false, edited: true, pitch: 9 };
    d.roofPlanes = [...d.roofPlanes.filter((p) => p.id !== d.roofPlanes![1].id), manual, edited];
    rebuildAutoRoof(d);
    expect(d.roofPlanes.map((p) => p.id)).toEqual(expect.arrayContaining(['manual', 'edited']));
    d.settings.roofRetainManual = false;
    d.settings.roofRetainEdited = false;
    rebuildAutoRoof(d);
    expect(d.roofPlanes.some((p) => p.id === 'manual' || p.id === 'edited')).toBe(false);
    expect(d.roofPlanes).toHaveLength(4);
  });

  it('stores every dialog setting and reads it back', () => {
    const d = emptyPlan();
    const f = { ...roofSettings(d.settings), build: true, style: 'keep' } as BuildRoofForm;
    f.pitchDegrees = true;
    f.retainManual = false;
    f.raiseLower = 3;
    f.frieze = true;
    f.gutterStyle = 'half-round';
    f.supply = { ...f.supply, ridgeVent: true };
    storeRoofSettings(d.settings as unknown as Record<string, unknown>, f);
    const back = roofSettings(d.settings);
    expect(back.pitchDegrees).toBe(true);
    expect(back.retainManual).toBe(false);
    expect(back.raiseLower).toBe(3);
    expect(back.frieze).toBe(true);
    expect(back.gutterStyle).toBe('half-round');
    expect(back.supply.ridgeVent).toBe(true);
  });

  it('lays the dialog out in Chief’s panels', () => {
    const f = { ...roofSettings({}), build: false, style: 'keep' } as BuildRoofForm;
    const panels = buildRoofPanels(f, () => {});
    expect(panels.map((p) => p.name)).toEqual(['Roof', 'Options', 'Structure', 'Rafter Tails', 'Ridge Caps', 'Gutter', 'Frieze', 'Shadow Boards', 'Materials', 'Roof Styles']);
    const roof = panels[0].groups!.map((g) => g.title);
    expect(roof).toEqual(['Build', 'Specifications', 'Roof Height', 'Roof Overhang', 'Options']);
    const labels = panels[0].groups!.flatMap((g) => g.fields.map((x) => ('label' in x ? x.label : '')));
    for (const want of ['Build Roof Planes', 'Retain Manually Drawn Roof Planes', 'Retain Edited Automatic Roof Planes', 'Pitch in Degrees', 'Raise/Lower All Roof Planes', 'Ignore Top Floor', 'Same Height Eaves', 'Minimum Alcove Size']) {
      expect(labels).toContain(want);
    }
  });

  it('shows pitches in degrees', () => {
    expect(pitchToDegrees(12)).toBeCloseTo(45, 6);
    expect(degreesToPitch(45)).toBeCloseTo(12, 6);
    expect(pitchText(6, true)).toBe('26.57°');
    expect(pitchText(6)).toBe('6/12');
  });
});

describe('Gable/Roof Lines', () => {
  it('builds a cross gable out to a line drawn in front of a wall', () => {
    const d = plan(RECT);
    // The front wall's outer face is at y = 363; a porch gable 4' deep, 10' wide.
    d.gableLines = [{ id: 'g', levelId: 'L1', a: { x: 180, y: 411 }, b: { x: 300, y: 411 } }];
    const planes = generateRoofPlanes(d);
    expect(planes.length).toBe(6);
    // The gable's two planes rise to half its width at the default pitch.
    const gable = planes.filter((p) => Math.abs(p.up.x) > 0.99 && p.outline.some((q) => q.y > 400));
    expect(gable).toHaveLength(2);
    for (const p of gable) expect(top(p)).toBeCloseTo(96 + T6 + (0.5 * 120) / 2, 1);
    // The roof covers the porch.
    expect(planes.some((p) => pointInPolygon({ x: 240, y: 400 }, p.outline))).toBe(true);
  });

  it('a gable just outside the wall reaches the main eave', () => {
    const d = plan(RECT);
    d.gableLines = [{ id: 'g', levelId: 'L1', a: { x: 210, y: 364 }, b: { x: 270, y: 364 } }];
    const planes = generateRoofPlanes(d);
    expect(planes.length).toBe(6);
    const front = Math.max(...planes.flatMap((p) => p.outline.map((q) => q.y)));
    expect(front).toBeCloseTo(363 + 18, 3);
  });
});

describe('Extend Slope Downward and roof returns', () => {
  const BUMP: [number, number][] = [[0, 0], [40, 0], [40, 30], [26, 30], [26, 34], [14, 34], [14, 30], [0, 30]];

  it('continues the main plane down over a bump-out and cuts its walls', () => {
    const d = plan(BUMP, (i) => (i === 4 ? { extendDown: true } : i === 3 || i === 5 ? { gable: true } : undefined));
    const planes = generateRoofPlanes(d);
    const south = planes.find((p) => p.up.y < -0.99)!;
    // One plane over the main wall and the bump-out, 4' further out: 24" lower at 6/12.
    expect(planes.filter((p) => p.up.y < -0.99)).toHaveLength(1);
    expect(south.outline.some((q) => q.y > 408 + 17)).toBe(true);
    expect(low(south)).toBeCloseTo(96 + T6 - 0.5 * (48 + 18), 1);
    expect(south.clipWalls).toHaveLength(3);
  });

  it('adds hip returns at both eave corners of a gable wall', () => {
    const d = plan(RECT, (i) => (i === 1 ? { gable: true, roofReturn: { length: 24, extend: 0, style: 'hip', sloping: true } } : i === 3 ? { gable: true } : undefined));
    const planes = generateRoofPlanes(d);
    const ret = planes.filter((p) => p.returnOf);
    expect(ret).toHaveLength(4);
    // The return's fascia is at the main eave's height.
    const eave = 96 + T6 - 0.5 * 18;
    for (const p of ret) expect(low(p)).toBeCloseTo(eave, 3);
    // Full returns span the gable in one plane.
    const d2 = plan(RECT, (i) => (i === 1 ? { gable: true, roofReturn: { length: 24, extend: 0, style: 'full', sloping: true } } : i === 3 ? { gable: true } : undefined));
    expect(generateRoofPlanes(d2).filter((p) => p.returnOf)).toHaveLength(1);
  });

  it('carries the return’s Include options onto its planes, gutters off unless asked', () => {
    const ret = (extra: Partial<RoofReturn>): PlanData =>
      plan(RECT, (i) => (i === 1 ? { gable: true, roofReturn: { length: 24, extend: 0, style: 'hip', sloping: true, ...extra } } : i === 3 ? { gable: true } : undefined));
    const plain = generateRoofPlanes(ret({})).filter((p) => p.returnOf);
    for (const p of plain) expect(p.options).toEqual({ gutters: false });
    const all = generateRoofPlanes(ret({ gutters: true, shadowBoards: true, ridgeCaps: false })).filter((p) => p.returnOf);
    for (const p of all) expect(p.options).toEqual({ gutters: true, shadowBoards: true, ridgeCaps: false });
  });

  it('rests the gable’s rake trim on the returns', () => {
    const d = plan(RECT, (i) => (i === 1 ? { gable: true, roofReturn: { length: 24, extend: 0, style: 'hip', sloping: true } } : i === 3 ? { gable: true } : undefined));
    const planes = generateRoofPlanes(d).map((p, i) => ({ ...p, id: `p${i}` }));
    const main = planes.find((p) => !p.returnOf && p.up.y < -0.99)!;
    const floor = returnFloor(main, planes)!;
    expect(floor).toBeDefined();
    // At the east rake (outside the gable wall), near the south eave: on the return's roof.
    const rake = Math.max(...main.outline.map((q) => q.x));
    const southEave = Math.max(...main.outline.map((q) => q.y));
    expect(floor({ x: rake, y: southEave - 6 })).toBeGreaterThan(90);
    // Away from the returns there is nothing under the rake.
    expect(floor({ x: rake, y: 180 })).toBe(-Infinity);
    expect(returnFloor(planes.find((p) => p.returnOf)!, planes)).toBeUndefined();
  });
});

describe('Bay/Box/Bow roof options', () => {
  // A 45-degree bay, 8' across the front and 2' deep, in the 40' south wall.
  const BAY: [number, number][] = [[0, 0], [40, 0], [40, 30], [26, 30], [24, 32], [16, 32], [14, 30], [0, 30]];
  const withBay = (mode?: BayRoof): PlanData => plan(BAY, (i) => (mode && i >= 3 && i <= 5 ? { bayRoof: mode } : undefined));
  const south = (planes: RoofPlane[]): RoofPlane[] => planes.filter((p) => p.up.y < -0.99);

  it('hips the bay into the main roof by default', () => {
    expect(generateRoofPlanes(withBay()).length).toBeGreaterThan(4);
  });

  it('Extend Existing Roof Over carries the main plane down over the bay’s footprint', () => {
    const planes = generateRoofPlanes(withBay('extend'));
    expect(planes).toHaveLength(4);
    const [s] = south(planes);
    // Out past the bay's front wall (outer face at 32' + 3") by the eave overhang.
    expect(Math.max(...s.outline.map((q) => q.y))).toBeCloseTo(ft(32) + 3 + 18, 0);
    // The angled sides follow the bay: the corner beside the bay stays open.
    expect(pointInPolygon({ x: ft(14) - 6, y: ft(32) + 12 }, s.outline)).toBe(false);
    expect(s.clipWalls).toHaveLength(3);
  });

  it('Use Existing Roof runs the main eave straight past the bay', () => {
    const planes = generateRoofPlanes(withBay('existing'));
    expect(planes).toHaveLength(4);
    const [s] = south(planes);
    expect(Math.max(...s.outline.map((q) => q.y))).toBeCloseTo(ft(30) + 3 + 18, 3);
    expect(s.clipWalls).toHaveLength(3);
  });

  it('Rectangular Roof Over roofs the bay’s bounding rectangle', () => {
    const planes = generateRoofPlanes(withBay('rect'));
    // The triangle beside the angled side is under the roof now.
    const corner = { x: ft(14) + 6, y: ft(32) };
    expect(planes.some((p) => pointInPolygon(corner, p.outline))).toBe(true);
    // Square to the house: no plane faces the bay's 45-degree sides (the default roof has two).
    const diagonal = (ps: RoofPlane[]): number => ps.filter((p) => Math.abs(p.up.x) > 0.1 && Math.abs(p.up.y) > 0.1).length;
    expect(diagonal(planes)).toBe(0);
    expect(diagonal(generateRoofPlanes(withBay()))).toBe(2);
  });
});

describe('Flush Eave', () => {
  const slabs = (d: PlanData): ReturnType<typeof slabFor>[] => {
    const planes = generateRoofPlanes(d).map((p, i) => ({ ...p, id: `p${i}` }));
    const { kinds } = analyzeRoof(planes);
    return planes.map((p, i) => slabFor(p, kinds[i], planeSettings(roofSettings(d.settings), p)));
  };

  it('stops a gable roof’s boxed eave at the gable walls', () => {
    const d = plan(RECT, (i) => (i === 1 || i === 3 ? { gable: true } : undefined));
    for (const s of slabs(d)) expect(s.cut?.s0 ?? s.cut?.s1).toBeUndefined();
    d.settings.roofFlushEave = true;
    for (const s of slabs(d)) {
      expect(s.cut?.boxed).toBe(true);
      const [lo, hi] = [s.cut!.s0!, s.cut!.s1!].sort((x, y) => x - y);
      // The box spans the 40' eave wall exactly (outer faces 6" walls: 40' + 6").
      expect(hi - lo).toBeCloseTo(ft(40) + 6, 3);
      // Under the rake overhang the soffit slopes; under the box it is flat.
      const s0 = s.cut!.s0!;
      const out = { x: s.plane.baseA.x + (s0 - 6) * s.plane.up.y - 9 * s.plane.up.x, y: s.plane.baseA.y - (s0 - 6) * s.plane.up.x - 9 * s.plane.up.y };
      const inn = { x: s.plane.baseA.x + (s0 + 6) * s.plane.up.y - 9 * s.plane.up.x, y: s.plane.baseA.y - (s0 + 6) * s.plane.up.x - 9 * s.plane.up.y };
      expect(s.under(inn)).toBeCloseTo(s.cut!.y, 6);
      expect(s.under(out)).toBeCloseTo(s.h(out) - s.plane.thickness, 6);
    }
  });

  it('leaves a hip roof’s boxes meeting at the corners', () => {
    const d = plan(RECT);
    d.settings.roofFlushEave = true;
    for (const s of slabs(d)) expect(s.cut?.s0 ?? s.cut?.s1).toBeUndefined();
  });
});

describe('Downspouts', () => {
  it('stand against the walls at both ends of a gable house’s eaves', () => {
    const d = plan(RECT, (i) => (i === 1 || i === 3 ? { gable: true } : undefined));
    const s = new PlanStore();
    s.load(d);
    const planes = s.data.roofPlanes!;
    const runs = gutterRuns(analyzeRoof(planes).lines);
    expect(runs).toHaveLength(2);
    const house = [
      { x: -3, y: -3 },
      { x: 483, y: -3 },
      { x: 483, y: 363 },
      { x: -3, y: 363 },
    ];
    for (const run of runs) {
      for (const spot of downspoutSpots(run)) {
        // "out" leaves the building at both ends of the run.
        const near = { x: spot.p.x - spot.dIn.x * 30, y: spot.p.y - spot.dIn.y * 30 };
        expect(pointInPolygon({ x: near.x - spot.out.x * 30, y: near.y - spot.out.y * 30 }, house)).toBe(true);
        expect(pointInPolygon({ x: near.x + spot.out.x * 30, y: near.y + spot.out.y * 30 }, house)).toBe(false);
      }
    }
  });
});

describe('Roof Plane Specification heights', () => {
  const sample = (): RoofPlane => {
    const s = new PlanStore();
    s.load(plan(RECT));
    return { ...s.data.roofPlanes!.find((p) => p.up.y < -0.99)! };
  };

  it('turns about the locked baseline when the pitch changes', () => {
    const p = sample();
    const h = planeHeights(p);
    setPlanePitch(p, 8, 'baseline');
    expect(p.baseHeight).toBeCloseTo(h.baseline, 6);
    expect(planeHeights(p).ridge).toBeGreaterThan(h.ridge);
  });

  it('keeps the ridge when it is locked', () => {
    const p = sample();
    const h = planeHeights(p);
    setPlanePitch(p, 8, 'ridge');
    expect(planeHeights(p).ridge).toBeCloseTo(h.ridge, 6);
    expect(p.baseHeight).toBeLessThan(h.baseline);
  });

  it('moves the plane up with the pitch locked, and turns it about the lock otherwise', () => {
    const p = sample();
    const h = planeHeights(p);
    setPlaneHeight(p, 'ridge', h.ridge + 12, 'pitch');
    expect(p.pitch).toBe(6);
    expect(p.baseHeight).toBeCloseTo(h.baseline + 12, 6);
    const q = sample();
    setPlaneHeight(q, 'ridge', h.ridge + 12, 'baseline');
    expect(q.baseHeight).toBeCloseTo(h.baseline, 6);
    expect(planeHeights(q).ridge).toBeCloseTo(h.ridge + 12, 6);
    expect(q.pitch).toBeGreaterThan(6);
    // The roof keeps its square thickness.
    expect(q.thickness / Math.sqrt(1 + (q.pitch / 12) ** 2)).toBeCloseTo(8.75, 3);
  });

  it('sets the overhang from the baseline', () => {
    const p = sample();
    setPlaneOverhang(p, 24);
    expect(-planeHeights(p).runFascia).toBeCloseTo(24, 3);
  });
});

describe('Join Roof Planes', () => {
  it('extends a porch plane up to the main roof', () => {
    const s = new PlanStore();
    s.load(plan(RECT));
    const main = s.data.roofPlanes!.find((p) => p.up.y < -0.99)!;
    // A 3/12 porch roof in front of the south wall whose top edge stops short of the main roof.
    const porch: RoofPlane = {
      id: 'porch',
      levelId: 'L1',
      outline: [
        { x: 120, y: 500 },
        { x: 360, y: 500 },
        { x: 360, y: 400 },
        { x: 120, y: 400 },
      ],
      baseA: { x: 120, y: 500 },
      baseB: { x: 360, y: 500 },
      up: { x: 0, y: -1 },
      baseHeight: 80,
      pitch: 3,
      thickness: 9,
    };
    const out = joinOutline(porch, main, { x: 240, y: 402 })!;
    expect(out).not.toBeNull();
    const ys = out.map((q) => q.y);
    const top = Math.min(...ys);
    // Where the planes meet, they are at the same height.
    const meet = { x: 240, y: top };
    expect(roofHeightAt({ ...porch, outline: out }, meet)).toBeCloseTo(roofHeightAt(main, meet), 3);
    expect(top).toBeLessThan(400);
    // The eave edge stays put.
    expect(Math.max(...ys)).toBe(500);
  });
});
