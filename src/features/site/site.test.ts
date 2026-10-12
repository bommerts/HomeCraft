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
import { autoPerimeter, breakRegions, clipPolyline, computeField, contourLines, makeInterpolator, nearestOnLine, profileAt, projectSigned, smoothPolyline, type GridSpec } from './terrain-math';
import { meshRegion, ringSamples } from './region-mesh';
import { offsetPolyline, ribbonPolygon } from './geom';
import { fenceLayout } from './fence-layout';
import { delaunay, makeTinInterpolator } from './tin';
import { guessColumns, parseTable, tableToPoints } from './import';
import { joinSection } from './paths';
import { contourLabel } from './terrain';
import { contourDefaults, migrateTerrain } from './model';
import { shapePoints } from './common';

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

  it('grows the automatic perimeter to take in property lines, fences and paving', () => {
    const house = { minX: 0, minY: 0, maxX: 528, maxY: 384 };
    const lot = { minX: -124, minY: -400, maxX: 656, maxY: 680 };
    const p = autoPerimeter(house, lot);
    const b = { minX: p[0].x, minY: p[0].y, maxX: p[2].x, maxY: p[2].y };
    // The house keeps its 25' yard; the lot gets 5' to spare.
    expect(b.minX).toBeLessThanOrEqual(-300);
    expect(b.maxX).toBeGreaterThanOrEqual(828);
    expect(b.minY).toBeLessThanOrEqual(-460);
    expect(b.maxY).toBeGreaterThanOrEqual(740);
    for (const q of p) {
      expect(Math.abs(q.x % 12)).toBe(0);
      expect(Math.abs(q.y % 12)).toBe(0);
    }
  });
});

describe('terrain surfaces (Chief smoothing, breaks, regions, bands)', () => {
  const per = [
    { x: 0, y: 0 },
    { x: 1200, y: 0 },
    { x: 1200, y: 1200 },
    { x: 0, y: 1200 },
  ];
  const base = {
    perimeter: per,
    lines: [] as { pts: { x: number; y: number }[]; z: number; closed?: boolean }[],
    modifiers: [],
    footprints: [],
    grade: 0,
    pad: false,
    padMargin: 60,
    padBlend: 96,
    datum: 0,
    targetCells: 8000,
  };

  it('interpolates linearly over a TIN and stays exact at the samples', () => {
    const pts = [
      { x: 0, y: 0, z: 0 },
      { x: 1000, y: 0, z: 100 },
      { x: 0, y: 1000, z: 50 },
      { x: 1000, y: 1000, z: 150 },
      { x: 500, y: 500, z: 200 },
    ];
    expect(delaunay(pts)).toHaveLength(4);
    const f = makeTinInterpolator(pts)!;
    for (const p of pts) expect(f(p.x, p.y)).toBeCloseTo(p.z, 6);
    // Halfway from a corner to the peak: linear.
    expect(f(250, 250)).toBeCloseTo(100, 6);
    // Outside the hull: the nearest edge.
    expect(f(-200, 0)).toBeCloseTo(0, 6);
  });

  it('keeps data on one side of a terrain break from shaping the other side', () => {
    const points = [
      { p: { x: 100, y: 100 }, z: 100 },
      { p: { x: 100, y: 1100 }, z: 100 },
      { p: { x: 500, y: 600 }, z: 100 },
      { p: { x: 700, y: 100 }, z: 20 },
      { p: { x: 700, y: 1100 }, z: 20 },
      { p: { x: 1100, y: 600 }, z: 20 },
    ];
    const broken = computeField({ ...base, points, breaks: [[{ x: 600, y: -10 }, { x: 600, y: 1210 }]] });
    // Each side is flat at its own elevation, with a sharp step at the break.
    expect(broken.elevAt(300, 600)).toBeCloseTo(100, 3);
    expect(broken.elevAt(900, 600)).toBeCloseTo(20, 3);
    const spec = broken.spec;
    const regions = breakRegions(spec, [[{ x: 600, y: -10 }, { x: 600, y: 1210 }]]);
    expect(regions.count).toBe(2);
    const smooth = computeField({ ...base, points });
    expect(smooth.elevAt(560, 600)).toBeLessThan(95);
  });

  it('makes a sharp step along a break that does not cross the whole terrain, blended at its ends', () => {
    const points = [
      { p: { x: 450, y: 450 }, z: 100 },
      { p: { x: 450, y: 750 }, z: 100 },
      { p: { x: 750, y: 450 }, z: 20 },
      { p: { x: 750, y: 750 }, z: 20 },
      { p: { x: 450, y: 50 }, z: 100 },
      { p: { x: 750, y: 50 }, z: 20 },
      { p: { x: 450, y: 1150 }, z: 100 },
      { p: { x: 750, y: 1150 }, z: 20 },
    ];
    const brk = [[{ x: 600, y: 300 }, { x: 600, y: 900 }]];
    const f = computeField({ ...base, points, breaks: brk });
    expect(breakRegions(f.spec, brk).count).toBe(1);
    const left = f.elevAt(570, 600);
    const right = f.elevAt(630, 600);
    expect(left - right).toBeGreaterThan(60);
    const smooth = computeField({ ...base, points });
    expect(Math.abs(smooth.elevAt(570, 600) - smooth.elevAt(630, 600))).toBeLessThan(45);
    // Past the ends the surface is the whole one again.
    expect(f.elevAt(600, 100)).toBeCloseTo(smooth.elevAt(600, 100), 6);
    expect(projectSigned(brk[0], { x: 650, y: 600 }).sign).toBe(-projectSigned(brk[0], { x: 550, y: 600 }).sign);
  });

  it('holds an elevation region flat inside', () => {
    const f = computeField({
      ...base,
      points: [
        { p: { x: 0, y: 0 }, z: 0 },
        { p: { x: 1200, y: 1200 }, z: 120 },
        { p: { x: 1200, y: 0 }, z: 60 },
      ],
      lines: [{ pts: [{ x: 300, y: 300 }, { x: 600, y: 300 }, { x: 600, y: 600 }, { x: 300, y: 600 }], z: 80, closed: true }],
    });
    for (const [x, y] of [
      [350, 350],
      [450, 500],
      [580, 580],
    ])
      expect(f.elevAt(x, y)).toBeCloseTo(80, 6);
  });

  it('keeps a straight driveway level across its width and grades the terrain to it', () => {
    const f = computeField({
      ...base,
      points: [
        { p: { x: 0, y: 0 }, z: 0 },
        { p: { x: 1200, y: 0 }, z: 120 },
        { p: { x: 0, y: 1200 }, z: 0 },
        { p: { x: 1200, y: 1200 }, z: 120 },
      ],
      // Runs along y (across the slope): level cross-sections mean cut on one side, fill on the other.
      bands: [{ id: 'd', line: [{ x: 600, y: 100 }, { x: 600, y: 1100 }], width: 144, margin: 36 }],
    });
    const prof = f.bands.get('d')!;
    expect(prof).toBeTruthy();
    const z = profileAt(prof, 500);
    expect(z).toBeCloseTo(60, 0);
    // Under the slab the terrain is level across the width.
    expect(f.elevAt(540, 600)).toBeCloseTo(z, 0);
    expect(f.elevAt(660, 600)).toBeCloseTo(z, 0);
    // Away from it, the natural slope is back.
    expect(f.elevAt(900, 600)).toBeCloseTo(90, 0);
    expect(nearestOnLine([{ x: 600, y: 100 }, { x: 600, y: 1100 }], { x: 650, y: 600 })).toEqual({ s: 500, d: 50 });
  });

  it('anchors the surface at a reference point or contour 0', () => {
    const points = [
      { p: { x: 0, y: 600 }, z: 1000 },
      { p: { x: 1200, y: 600 }, z: 1120 },
    ];
    const atRef = computeField({ ...base, points, grade: -10, anchor: { kind: 'point', p: { x: 600, y: 600 } } });
    expect(atRef.heightAt(600, 600)).toBeCloseTo(-10, 3);
    expect(atRef.refPoint).toEqual({ x: 600, y: 600 });
    const at0 = computeField({ ...base, points, grade: -10, anchor: { kind: 'elevation', z: 0 } });
    expect(at0.heightAt(600, 600)).toBeCloseTo(-10 + 1060, 3);
  });

  it('cuts terrain holes', () => {
    const f = computeField({ ...base, points: [], modifiers: [{ kind: 'hole', height: 0, pts: [{ x: 100, y: 100 }, { x: 300, y: 100 }, { x: 300, y: 300 }, { x: 100, y: 300 }] }] });
    expect(f.inside(200, 200)).toBe(false);
    expect(f.inside(500, 500)).toBe(true);
    expect(f.holes).toHaveLength(1);
  });
});

describe('terrain data import', () => {
  it('reads x,y,z CSV with a header and P,N,E,Z,D point files', () => {
    const csv = 'Easting,Northing,Elevation\n1000,2000,101.5\n1010,2000,102\n1010,2010,103\n# comment\nbad,row,here\n';
    const t = parseTable(csv);
    expect(t.rows).toHaveLength(3);
    expect(t.header).toEqual(['Easting', 'Northing', 'Elevation']);
    expect(t.skipped).toBe(1);
    expect(guessColumns(t)).toEqual({ x: 0, y: 1, z: 2 });
    const pnezd = parseTable('1 5000.0 3000.0 98.2 TOP\n2 5010.0 3000.0 98.9 TOP\n3 5010.0 3020.0 99.4 EP\n');
    expect(guessColumns(pnezd)).toEqual({ x: 2, y: 1, z: 3 });
    const pts = tableToPoints(t, { x: 0, y: 1, z: 2, unit: 'ft', northUp: true, centerOn: { x: 0, y: 0 } });
    expect(pts).toHaveLength(3);
    // Feet to inches; northings point up (negative plan y); centred on the origin.
    expect(pts[0].z).toBeCloseTo(1218, 6);
    expect(pts[1].p.x - pts[0].p.x).toBeCloseTo(120, 6);
    expect(pts[2].p.y - pts[1].p.y).toBeCloseTo(-120, 6);
    expect((pts[0].p.x + pts[1].p.x) / 2).toBeCloseTo(0, 6);
  });
});

describe('site paving', () => {
  it('joins straight sections drawn end to end', () => {
    const a = { id: 'a', kind: 'driveway' as const, shape: 'line' as const, pts: [{ x: 0, y: 0 }, { x: 100, y: 0 }], width: 144, material: 'concrete', thickness: 4 };
    const b = { ...a, id: 'b', pts: [{ x: 100, y: 0 }, { x: 100, y: 200 }] };
    const c = { ...a, id: 'c', pts: [{ x: 500, y: 500 }, { x: 600, y: 500 }] };
    const list = [a];
    expect(joinSection(list, b)).toBe('a');
    expect(a.pts).toEqual([{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 200 }]);
    expect(joinSection(list, c)).toBeNull();
    expect(joinSection(list, { ...a, id: 'd', material: 'asphalt', pts: [{ x: 100, y: 200 }, { x: 0, y: 200 }] })).toBeNull();
  });

  it('labels contours in the chosen units, rounded to the interval', () => {
    expect(contourLabel(1212, 'in', 12)).toBe(`101'`);
    expect(contourLabel(1218, 'ft', 6)).toBe(`101.5'`);
    expect(contourLabel(250 / 25.4 * 7, 'm', 250 / 25.4)).toBe('1.75 m');
    expect(contourLabel(1000 / 25.4, 'mm', 250 / 25.4)).toBe('1000 mm');
  });

  it('migrates old terrains: default contours follow the units, a pad elevation stays', () => {
    const t = migrateTerrain({ perimeter: [], points: [], lines: [], modifiers: [], contourInterval: 12, primaryEvery: 5, datum: 1200 });
    expect(t.contourInterval).toBeNull();
    expect(t.primaryEvery).toBeNull();
    expect(t.elevationMode).toBe('pad');
    expect(contourDefaults(true).interval).toBeCloseTo(250 / 25.4, 9);
    const kept = migrateTerrain({ contourInterval: 24, primaryEvery: 4 });
    expect(kept.contourInterval).toBe(24);
    expect(kept.elevationMode).toBe('auto');
  });

  it('places round and kidney shapes inside their box', () => {
    const r = shapePoints('round', { x: 0, y: 0 }, { x: 100, y: 100 });
    expect(r).toHaveLength(8);
    const k = shapePoints('kidney', { x: 0, y: 0 }, { x: 100, y: 60 });
    expect(k.length).toBeGreaterThan(6);
    expect(shapePoints('rect', { x: 10, y: 50 }, { x: 0, y: 0 })).toEqual([
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 50 },
      { x: 0, y: 50 },
    ]);
  });
});
