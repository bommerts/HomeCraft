import { describe, expect, it } from 'vitest';
import { pointInPolygon, polygonArea, type Vec2 } from '../../core/geometry';
import { addLevel, addWall, emptyPlan, samplePlan, type PlanData, type Wall } from '../../core/model';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { generateRoofPlanes, storeFor } from './generate';
import { insideOrOn } from './poly';
import { verticalThickness, type WallRoofDirectives } from './types';

const ft = (n: number): number => n * 12;

/** Closed loop of exterior walls (centerlines in feet) on a level. */
function walls(d: PlanData, levelId: string, pts: [number, number][], extra: (i: number) => Partial<Wall> = () => ({})): Wall[] {
  const out: Wall[] = [];
  for (let i = 0; i < pts.length; i++) {
    const a = { x: ft(pts[i][0]), y: ft(pts[i][1]) };
    const b = { x: ft(pts[(i + 1) % pts.length][0]), y: ft(pts[(i + 1) % pts.length][1]) };
    const level = d.levels.find((l) => l.id === levelId)!;
    out.push(addWall(d, levelId, a, b, 6, level.height, extra(i)));
  }
  return out;
}

function plan(pts: [number, number][], directives: (i: number) => WallRoofDirectives | undefined = () => undefined): PlanData {
  const d = emptyPlan();
  walls(d, 'L1', pts, (i) => (directives(i) ? { roof: directives(i) } : {}));
  return d;
}

const BASE = 96 + verticalThickness(8.75, 6);
const maxHeight = (planes: RoofPlane[]): number => Math.max(...planes.flatMap((p) => p.outline.map((q) => roofHeightAt(p, q))));
const planArea = (planes: RoofPlane[]): number => planes.reduce((s, p) => s + Math.abs(polygonArea(p.outline)), 0);

/** Pairs of planes whose shared outline vertices disagree in height (a gap in the roof). */
function gaps(planes: RoofPlane[]): string[] {
  const out: string[] = [];
  for (let i = 0; i < planes.length; i++) {
    for (let j = i + 1; j < planes.length; j++) {
      const A = planes[i];
      const B = planes[j];
      if (A.levelId !== B.levelId) continue;
      for (const p of A.outline) {
        for (const q of B.outline) {
          if (Math.abs(p.x - q.x) > 1e-3 || Math.abs(p.y - q.y) > 1e-3) continue;
          const ha = roofHeightAt(A, p);
          const hb = roofHeightAt(B, q);
          if (Math.abs(ha - hb) > 0.01) out.push(`${A.id}/${B.id} at ${p.x.toFixed(1)},${p.y.toFixed(1)}: ${ha.toFixed(3)} vs ${hb.toFixed(3)}`);
        }
      }
    }
  }
  return out;
}

/** Sample points inside the footprint covered by exactly one plane each. */
function coverage(planes: RoofPlane[], poly: Vec2[]): number {
  let bad = 0;
  const xs = poly.map((p) => p.x);
  const ys = poly.map((p) => p.y);
  for (let x = Math.min(...xs) + 1.37; x < Math.max(...xs); x += 11.3) {
    for (let y = Math.min(...ys) + 1.91; y < Math.max(...ys); y += 9.7) {
      if (!pointInPolygon({ x, y }, poly)) continue;
      const n = planes.filter((p) => pointInPolygon({ x, y }, p.outline)).length;
      if (n !== 1) bad++;
    }
  }
  return bad;
}

describe('automatic roof', () => {
  it('puts a hip roof with 4 planes on a rectangle', () => {
    const d = plan([[0, 0], [40, 0], [40, 30], [0, 30]]);
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(4);
    // Footprint to the outer wall faces is 30'6" deep: the ridge rises half of that at 6/12.
    expect(maxHeight(planes)).toBeCloseTo(BASE + 0.5 * (ft(30) + 6) / 2, 3);
    // Every plane rises from its wall's outer face at the base height.
    for (const p of planes) expect(p.baseHeight).toBeCloseTo(BASE, 3);
    expect(gaps(planes)).toEqual([]);
    // The roof covers the footprint plus 18" eaves all round.
    expect(planArea(planes)).toBeCloseTo((ft(40) + 6 + 36) * (ft(30) + 6 + 36), 0);
    expect(planes.every((p) => p.auto && p.levelId === 'L1')).toBe(true);
  });

  it('builds a gable roof (2 planes) when the short walls are gables', () => {
    const d = plan([[0, 0], [40, 0], [40, 30], [0, 30]], (i) => (i % 2 === 1 ? { gable: true } : undefined));
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(2);
    expect(maxHeight(planes)).toBeCloseTo(BASE + 0.5 * (ft(30) + 6) / 2, 3);
    expect(gaps(planes)).toEqual([]);
    // Eaves overhang 18", rakes overhang the gable walls by 12".
    expect(planArea(planes)).toBeCloseTo((ft(40) + 6 + 24) * (ft(30) + 6 + 36), 0);
  });

  it('roofs an L shape with hips and valleys at the right heights', () => {
    const pts: [number, number][] = [[0, 0], [40, 0], [40, 20], [20, 20], [20, 40], [0, 40]];
    const d = plan(pts);
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(6);
    expect(gaps(planes)).toEqual([]);
    // Both 20' (20'6" outside) arms peak at the same ridge height.
    expect(maxHeight(planes)).toBeCloseTo(BASE + 0.5 * (ft(20) + 6) / 2, 3);
    // The valley runs from the inside corner (base height) up to the ridges' meeting point.
    const corner = { x: ft(20) + 3, y: ft(20) + 3 };
    const atCorner = planes.filter((p) => insideOrOn(corner, p.outline, 0.01));
    expect(atCorner.length).toBe(2);
    for (const p of atCorner) expect(roofHeightAt(p, corner)).toBeCloseTo(BASE, 3);
    const footprint = storeFor(d).footprints('L1')[0];
    expect(coverage(planes, footprint)).toBe(0);
  });

  it('keeps heights consistent where planes meet on complex footprints', () => {
    const shapes: [number, number][][] = [
      [[0, 0], [50, 0], [50, 20], [35, 20], [35, 40], [15, 40], [15, 20], [0, 20]], // T
      [[0, 0], [40, 0], [40, 30], [28, 30], [28, 12], [12, 12], [12, 30], [0, 30]], // U
      [[0, 0], [36, 0], [44, 8], [44, 30], [0, 30]], // angled corner
      [[0, 0], [44, 0], [44, 32], [30, 32], [30, 36], [18, 36], [18, 32], [0, 32]], // bump-out
    ];
    for (const pts of shapes) {
      const d = plan(pts);
      const planes = generateRoofPlanes(d);
      expect(planes.length).toBeGreaterThanOrEqual(pts.length - 2);
      expect(gaps(planes)).toEqual([]);
      expect(coverage(planes, storeFor(d).footprints('L1')[0])).toBe(0);
    }
  });

  it('roofs the sample house', () => {
    const d = samplePlan();
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(4);
    expect(gaps(planes)).toEqual([]);
  });

  it('builds a shed roof from a high shed wall and gable sides', () => {
    const d = plan([[0, 0], [40, 0], [40, 20], [0, 20]], (i) => (i === 0 ? { shedHigh: true } : i % 2 === 1 ? { gable: true } : { pitch: 3 }));
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(1);
    expect(planes[0].pitch).toBe(3);
  });

  it('builds a gambrel roof from an upper pitch', () => {
    const d = plan([[0, 0], [40, 0], [40, 30], [0, 30]], (i) => (i % 2 === 1 ? { gable: true } : { pitch: 20, upperPitch: 6, upperStart: 96 + 60 }));
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(4);
    expect(planes.filter((p) => p.pitch === 20)).toHaveLength(2);
    expect(planes.filter((p) => p.pitch === 6)).toHaveLength(2);
    expect(gaps(planes)).toEqual([]);
  });

  it('builds a saltbox from unequal pitches', () => {
    const d = plan([[0, 0], [40, 0], [40, 30], [0, 30]], (i) => (i % 2 === 1 ? { gable: true } : i === 0 ? { pitch: 6 } : { pitch: 12 }));
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(2);
    expect(gaps(planes)).toEqual([]);
  });

  it('builds a Dutch gable (hip below, gable above)', () => {
    const d = plan([[0, 0], [40, 0], [40, 30], [0, 30]], (i) => (i % 2 === 1 ? { dutch: true, upperStart: 96 + 36 } : undefined));
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(4);
    expect(gaps(planes)).toEqual([]);
  });

  it('puts one roof on top of stacked identical floors', () => {
    const d = emptyPlan();
    const L2 = addLevel(d, 'above');
    walls(d, 'L1', [[0, 0], [40, 0], [40, 30], [0, 30]]);
    walls(d, L2.id, [[0, 0], [40, 0], [40, 30], [0, 30]]);
    const planes = generateRoofPlanes(d);
    expect(planes).toHaveLength(4);
    expect(planes.every((p) => p.levelId === L2.id)).toBe(true);
    expect(planes[0].baseHeight).toBeCloseTo(L2.elevation + 96 + verticalThickness(8.75, 6), 3);
  });

  it('gives a one-storey wing beside a two-storey block its own lower roof', () => {
    const d = emptyPlan();
    const L2 = addLevel(d, 'above');
    // Floor 1: block 30'x30' plus a 20' wing to the right.
    walls(d, 'L1', [[0, 0], [50, 0], [50, 30], [0, 30]]);
    addWall(d, 'L1', { x: ft(30), y: 0 }, { x: ft(30), y: ft(30) }, 4.5, 96);
    walls(d, L2.id, [[0, 0], [30, 0], [30, 30], [0, 30]]);
    const planes = generateRoofPlanes(d);
    const upper = planes.filter((p) => p.levelId === L2.id);
    const lower = planes.filter((p) => p.levelId === 'L1');
    expect(upper).toHaveLength(4);
    expect(lower.length).toBeGreaterThanOrEqual(3);
    // The lower roof sits over the wing only and stays below the upper floor's roof.
    for (const p of lower) for (const q of p.outline) expect(q.x).toBeGreaterThan(ft(30) - 1);
    expect(maxHeight(lower)).toBeLessThan(Math.min(...upper.map((p) => p.baseHeight)));
    expect(gaps(lower)).toEqual([]);
  });

  it('runs a lower roof all around an upper floor set back on every side', () => {
    const d = emptyPlan();
    const L2 = addLevel(d, 'above');
    walls(d, 'L1', [[0, 0], [50, 0], [50, 40], [0, 40]]);
    walls(d, L2.id, [[10, 10], [40, 10], [40, 30], [10, 30]]);
    const planes = generateRoofPlanes(d);
    const lower = planes.filter((p) => p.levelId === 'L1');
    expect(planes.filter((p) => p.levelId === L2.id)).toHaveLength(4);
    expect(lower.length).toBeGreaterThanOrEqual(4);
    expect(gaps(lower)).toEqual([]);
    // Nothing of the lower roof lies inside the upper floor's walls.
    for (const p of lower) {
      const c = p.outline.reduce((s, q) => ({ x: s.x + q.x / p.outline.length, y: s.y + q.y / p.outline.length }), { x: 0, y: 0 });
      expect(c.x > ft(10) + 3 && c.x < ft(40) - 3 && c.y > ft(10) + 3 && c.y < ft(30) - 3).toBe(false);
    }
  });

  it('gives stable ids so painted surfaces survive a rebuild', () => {
    const d = samplePlan();
    const a = generateRoofPlanes(d).map((p) => p.id).sort();
    const b = generateRoofPlanes(d).map((p) => p.id).sort();
    expect(a).toEqual(b);
    expect(new Set(a).size).toBe(a.length);
  });
});
