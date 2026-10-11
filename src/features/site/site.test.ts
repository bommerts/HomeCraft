import { describe, expect, it } from 'vitest';
import {
  azimuthToVector,
  formatBearing,
  formatSurveyDistance,
  legsToPoints,
  parseBearing,
  parseDMS,
  parseSurveyDistance,
  pointsToLegs,
  vectorToAzimuth,
} from './bearings';
import { autoPerimeter, clipPolyline, computeField, contourLines, makeInterpolator, smoothPolyline, type GridSpec } from './terrain-math';
import { meshRegion, ringSamples } from './region-mesh';
import { offsetPolyline, ribbonPolygon } from './geom';
import { fenceLayout } from './fence-layout';

describe('surveyor bearings', () => {
  it('parses quadrant bearings in the usual notations', () => {
    const want = 360 - (89 + 48 / 60 + 30 / 3600);
    expect(parseBearing(`N 89°48'30" W`)).toBeCloseTo(want, 9);
    expect(parseBearing(`n 89d 48' 30" w`)).toBeCloseTo(want, 9);
    expect(parseBearing('N89-48-30W')).toBeCloseTo(want, 9);
    expect(parseBearing('N 89 48 30 W')).toBeCloseTo(want, 9);
    expect(parseBearing(`N 89°48'30'' W`)).toBeCloseTo(want, 9);
    expect(parseBearing('S 45 E')).toBeCloseTo(135, 9);
    expect(parseBearing(`S 45°30' W`)).toBeCloseTo(225.5, 9);
    expect(parseBearing('N 0 E')).toBe(0);
    expect(parseBearing('N 90° E')).toBe(90);
    expect(parseBearing('N 95 E')).toBeNull();
    expect(parseBearing(`N 45°61' E`)).toBeNull();
    expect(parseBearing('nonsense')).toBeNull();
  });

  it('parses azimuths', () => {
    expect(parseBearing(`Az 270°11'30"`)).toBeCloseTo(270 + 11 / 60 + 30 / 3600, 9);
    expect(parseBearing('123.5')).toBeCloseTo(123.5, 9);
    expect(parseBearing('AZ=359-59-59')).toBeCloseTo(360 - 1 / 3600, 9);
    expect(parseBearing('400')).toBeNull();
    expect(parseDMS(`12°30.5'`)).toBeCloseTo(12 + 30.5 / 60, 9);
  });

  it('formats and parses back (round trip to the second)', () => {
    for (let k = 0; k < 2000; k++) {
      const az = (k * 0.1803) % 360;
      const text = formatBearing(az);
      expect(text).toMatch(/^[NS] \d{1,2}°\d\d'\d\d" [EW]$/);
      const back = parseBearing(text)!;
      let diff = Math.abs(back - az);
      diff = Math.min(diff, 360 - diff);
      expect(diff).toBeLessThanOrEqual(0.5 / 3600 + 1e-9);
    }
    expect(formatBearing(0)).toBe(`N 0°00'00" E`);
    expect(formatBearing(90)).toBe(`N 90°00'00" E`);
    expect(formatBearing(270.19166667)).toBe(`N 89°48'30" W`);
    expect(formatBearing(359.99999999)).toBe(`N 0°00'00" E`);
  });

  it('maps azimuths to plan directions with the north arrow', () => {
    const n = azimuthToVector(0);
    expect(n.x).toBeCloseTo(0, 12);
    expect(n.y).toBeCloseTo(-1, 12); // plan up
    const e = azimuthToVector(90);
    expect(e.x).toBeCloseTo(1, 12);
    expect(e.y).toBeCloseTo(0, 12);
    // North rotated 90° clockwise: due north points plan-right.
    const r = azimuthToVector(0, 90);
    expect(r.x).toBeCloseTo(1, 12);
    for (const az of [0, 12.5, 90, 181, 270, 359]) expect(vectorToAzimuth(azimuthToVector(az, 33), 33)).toBeCloseTo(az, 9);
  });

  it('builds a closing traverse from legs and back', () => {
    const legs = ['N 0 E', 'N 90 E', 'S 0 E', 'S 90 W'].map((b, i) => ({ azimuth: parseBearing(b)!, distance: i % 2 ? 1200 : 1800 }));
    const pts = legsToPoints({ x: 0, y: 0 }, legs);
    expect(pts[4].x).toBeCloseTo(0, 6);
    expect(pts[4].y).toBeCloseTo(0, 6);
    expect(pts[1]).toEqual({ x: 0, y: -1800 });
    const back = pointsToLegs(pts.slice(0, 4), true);
    back.forEach((l, i) => {
      expect(l.distance).toBeCloseTo(legs[i].distance, 6);
      expect(l.azimuth).toBeCloseTo(legs[i].azimuth, 6);
    });
  });

  it('reads survey distances', () => {
    expect(parseSurveyDistance("120.50'")).toBeCloseTo(1446, 9);
    expect(parseSurveyDistance('120.5')).toBeCloseTo(1446, 9);
    expect(parseSurveyDistance('120 ft')).toBe(1440);
    expect(parseSurveyDistance(`10' 6"`)).toBe(126);
    expect(parseSurveyDistance('10m')).toBeCloseTo(393.7008, 3);
    expect(parseSurveyDistance('x')).toBeNull();
    expect(formatSurveyDistance(1446)).toBe("120.50'");
  });
});

describe('terrain interpolation', () => {
  it('passes through every control point', () => {
    const pts = [
      { x: 0, y: 0, z: 100 },
      { x: 600, y: 40, z: 112 },
      { x: 300, y: 500, z: 95 },
      { x: 900, y: 700, z: 130 },
      { x: 120, y: 900, z: 88 },
      { x: 700, y: 300, z: 104.5 },
    ];
    const f = makeInterpolator(pts);
    for (const p of pts) expect(f(p.x, p.y)).toBeCloseTo(p.z, 4);
  });

  it('keeps planar data planar', () => {
    const plane = (x: number, y: number): number => 50 + 0.08 * x - 0.03 * y;
    const pts = [
      [0, 0],
      [500, 0],
      [0, 500],
      [800, 640],
      [250, 900],
    ].map(([x, y]) => ({ x, y, z: plane(x, y) }));
    const f = makeInterpolator(pts);
    for (const [x, y] of [
      [100, 100],
      [-200, 300],
      [1500, 1200],
    ])
      expect(f(x, y)).toBeCloseTo(plane(x, y), 3);
  });

  it('is flat for one point and linear along collinear data', () => {
    expect(makeInterpolator([{ x: 5, y: 5, z: 42 }])(1000, -40)).toBe(42);
    const f = makeInterpolator([
      { x: 0, y: 0, z: 0 },
      { x: 100, y: 0, z: 10 },
    ]);
    expect(f(50, 200)).toBeCloseTo(5, 9);
    expect(f(-50, 0)).toBe(0);
  });

  it('builds a field whose grid hits the elevation lines', () => {
    const per = [
      { x: 0, y: 0 },
      { x: 1200, y: 0 },
      { x: 1200, y: 600 },
      { x: 0, y: 600 },
    ];
    const field = computeField({
      perimeter: per,
      points: [],
      lines: [
        { pts: [{ x: 0, y: 100 }, { x: 1200, y: 100 }], z: 1200 },
        { pts: [{ x: 0, y: 500 }, { x: 1200, y: 500 }], z: 1260 },
      ],
      modifiers: [],
      footprints: [],
      grade: -20,
      pad: true,
      padMargin: 60,
      padBlend: 96,
      datum: 1200,
      targetCells: 4000,
    });
    expect(field.elevAt(600, 100)).toBeCloseTo(1200, 1);
    expect(field.elevAt(600, 500)).toBeCloseTo(1260, 1);
    expect(field.elevAt(600, 300)).toBeCloseTo(1230, 1);
    // Height: the datum sits at grade.
    expect(field.heightAt(300, 100)).toBeCloseTo(-20, 1);
    expect(field.heightAt(300, 500)).toBeCloseTo(40, 1);
  });

  it('flattens the building pad and raises hills', () => {
    const per = [
      { x: -1200, y: -1200 },
      { x: 1200, y: -1200 },
      { x: 1200, y: 1200 },
      { x: -1200, y: 1200 },
    ];
    const house = [
      { x: -200, y: -150 },
      { x: 200, y: -150 },
      { x: 200, y: 150 },
      { x: -200, y: 150 },
    ];
    const field = computeField({
      perimeter: per,
      points: [
        { p: { x: -1200, y: 0 }, z: 0 },
        { p: { x: 1200, y: 0 }, z: 120 },
        { p: { x: 0, y: 1200 }, z: 60 },
      ],
      lines: [],
      modifiers: [{ kind: 'hill', c: { x: 800, y: 800 }, r: 240, height: 96 }],
      footprints: [house],
      grade: 0,
      pad: true,
      padMargin: 60,
      padBlend: 96,
      datum: null,
      targetCells: 20000,
    });
    // Pad: flat at grade under and 5' around the house.
    for (const [x, y] of [
      [0, 0],
      [-230, 0],
      [225, 170],
    ])
      expect(field.heightAt(x, y)).toBeCloseTo(0, 6);
    // The hill adds its height at the centre over the natural surface.
    const noHill = computeField({
      perimeter: per,
      points: [
        { p: { x: -1200, y: 0 }, z: 0 },
        { p: { x: 1200, y: 0 }, z: 120 },
        { p: { x: 0, y: 1200 }, z: 60 },
      ],
      lines: [],
      modifiers: [],
      footprints: [house],
      grade: 0,
      pad: true,
      padMargin: 60,
      padBlend: 96,
      datum: null,
      targetCells: 20000,
    });
    expect(field.heightAt(800, 800) - noHill.heightAt(800, 800)).toBeCloseTo(96, 0);
    expect(field.heightAt(800, 1100) - noHill.heightAt(800, 1100)).toBeCloseTo(0, 6);
    expect(field.inside(0, 0)).toBe(false);
    expect(field.inside(600, 0)).toBe(true);
  });
});

describe('contours', () => {
  const coneSpec: GridSpec = { x0: -500, y0: -500, cell: 10, nx: 100, ny: 100 };
  const cone = new Float64Array(101 * 101);
  for (let j = 0; j <= 100; j++) for (let i = 0; i <= 100; i++) cone[j * 101 + i] = Math.hypot(-500 + i * 10, -500 + j * 10);

  it('traces circles on a cone', () => {
    for (const level of [55, 120, 333]) {
      const lines = contourLines(coneSpec, cone, level);
      expect(lines).toHaveLength(1);
      const ring = lines[0];
      // Closed: first point repeated at the end.
      expect(ring[0]).toEqual(ring[ring.length - 1]);
      for (const p of ring) expect(Math.abs(Math.hypot(p.x, p.y) - level)).toBeLessThan(0.25);
      // Circumference ~ 2πr
      let L = 0;
      for (let k = 0; k + 1 < ring.length; k++) L += Math.hypot(ring[k + 1].x - ring[k].x, ring[k + 1].y - ring[k].y);
      expect(L).toBeGreaterThan(2 * Math.PI * level * 0.99);
      expect(L).toBeLessThan(2 * Math.PI * level * 1.01);
    }
  });

  it('opens lines that leave the grid and clips to a region', () => {
    const lines = contourLines(coneSpec, cone, 600); // beyond the square's half-width
    expect(lines.length).toBe(4);
    for (const l of lines) expect(l[0]).not.toEqual(l[l.length - 1]);
    const ring = contourLines(coneSpec, cone, 200)[0];
    const square = [
      { x: 0, y: -400 },
      { x: 400, y: -400 },
      { x: 400, y: 400 },
      { x: 0, y: 400 },
    ];
    const pieces = clipPolyline(ring, [square], (p) => p.x > 0 && p.x < 400 && p.y > -400 && p.y < 400);
    expect(pieces).toHaveLength(1);
    for (const p of pieces[0]) expect(p.x).toBeGreaterThanOrEqual(-1e-9);
    const smooth = smoothPolyline(pieces[0], 2);
    expect(smooth[0]).toEqual(pieces[0][0]);
  });
});

describe('region meshing', () => {
  const triArea = (pos: number[], idx: number[]): number => {
    let s = 0;
    for (let k = 0; k < idx.length; k += 3) {
      const [a, b, c] = [idx[k], idx[k + 1], idx[k + 2]];
      const ax = pos[a * 3];
      const ay = pos[a * 3 + 2];
      s += Math.abs((pos[b * 3] - ax) * (pos[c * 3 + 2] - ay) - (pos[b * 3 + 2] - ay) * (pos[c * 3] - ax)) / 2;
    }
    return s;
  };

  it('covers exactly the perimeter minus the building, facing up', () => {
    const outer = [
      { x: 3, y: 7 },
      { x: 1003, y: -40 },
      { x: 1100, y: 800 },
      { x: 40, y: 760 },
    ];
    const hole = [
      { x: 300, y: 250 },
      { x: 640, y: 250 },
      { x: 640, y: 380 },
      { x: 500, y: 380 },
      { x: 500, y: 520 },
      { x: 300, y: 520 },
    ];
    const area = (p: { x: number; y: number }[]): number => Math.abs(p.reduce((s, q, i) => s + q.x * p[(i + 1) % p.length].y - p[(i + 1) % p.length].x * q.y, 0) / 2);
    const spec: GridSpec = { x0: -20, y0: -60, cell: 23.7, nx: 50, ny: 37 };
    const m = meshRegion(outer, [hole], spec, (x, y) => 0.01 * x + 0.02 * y);
    expect(triArea(m.positions, m.indices)).toBeCloseTo(area(outer) - area(hole), 0);
    // Every triangle faces up.
    for (let k = 0; k < m.indices.length; k += 3) {
      const [a, b, c] = [m.indices[k], m.indices[k + 1], m.indices[k + 2]];
      const P = m.positions;
      const e1 = [P[b * 3] - P[a * 3], P[b * 3 + 1] - P[a * 3 + 1], P[b * 3 + 2] - P[a * 3 + 2]];
      const e2 = [P[c * 3] - P[a * 3], P[c * 3 + 1] - P[a * 3 + 1], P[c * 3 + 2] - P[a * 3 + 2]];
      expect(e1[2] * e2[0] - e1[0] * e2[2]).toBeGreaterThan(0);
    }
    const ring = ringSamples(outer, spec);
    expect(ring.length).toBeGreaterThan(4 + 40);
  });
});

describe('fence layout', () => {
  it('puts posts at corners and at most 8 feet apart, with gates between posts', () => {
    const pts = [
      { x: 0, y: 0 },
      { x: 400, y: 0 },
      { x: 400, y: 200 },
    ];
    const plain = fenceLayout(pts, false, 96);
    expect(plain.length).toBe(600);
    // 400" -> 5 bays, 200" -> 3 bays: 9 posts.
    expect(plain.posts).toHaveLength(9);
    for (const b of plain.bays) expect(b.s1 - b.s0).toBeLessThanOrEqual(96 + 1e-9);
    expect(plain.posts.filter((p) => p.end)).toHaveLength(3);
    const gated = fenceLayout(pts, false, 96, [{ s: 200, width: 42 }]);
    const gate = gated.bays.filter((b) => b.gate);
    expect(gate).toHaveLength(1);
    expect(gate[0].s1 - gate[0].s0).toBeCloseTo(42, 9);
    expect(gated.posts.some((p) => Math.abs(p.s - 179) < 1e-9)).toBe(true);
    expect(gated.posts.some((p) => p.s > 179.5 && p.s < 220.5)).toBe(false);
    // A closed fence doesn't double its first post.
    const ring = fenceLayout([...pts, { x: 0, y: 200 }], true, 96);
    expect(new Set(ring.posts.map((p) => `${Math.round(p.p.x)},${Math.round(p.p.y)}`)).size).toBe(ring.posts.length);
  });
});

describe('site geometry', () => {
  it('offsets polylines and builds ribbons', () => {
    const line = [
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 100 },
    ];
    const left = offsetPolyline(line, 10);
    expect(left[0]).toEqual({ x: 0, y: 10 });
    expect(left[1].x).toBeCloseTo(90, 9);
    expect(left[1].y).toBeCloseTo(10, 9);
    const rib = ribbonPolygon(line, 20);
    const area = Math.abs(rib.reduce((s, q, i) => s + q.x * rib[(i + 1) % rib.length].y - rib[(i + 1) % rib.length].x * q.y, 0) / 2);
    expect(area).toBeCloseTo(200 * 20, 6);
  });

  it('sizes the automatic perimeter around the house', () => {
    const p = autoPerimeter({ minX: 0, minY: 0, maxX: 528, maxY: 384 });
    const w = p[1].x - p[0].x;
    const h = p[2].y - p[1].y;
    expect(w).toBe(1200);
    expect(h).toBe(984);
    expect(autoPerimeter(null)[1].x - autoPerimeter(null)[0].x).toBe(1200);
  });
});
