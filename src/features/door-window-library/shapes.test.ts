import { describe, expect, it } from 'vitest';
import { archCurve, clipSegmentConvex, effectiveRise, liteLines, offsetPolygon, openingOutline, shapeOutline, signedArea, sizeCode } from './shapes';
import type { ArchType } from './types';

describe('size codes', () => {
  it('formats width and height as feet-inch digits', () => {
    expect(sizeCode(36, 80, false)).toBe('3068');
    expect(sizeCode(32, 80, false)).toBe('2868');
    expect(sizeCode(30, 80, false)).toBe('2668');
    expect(sizeCode(24, 80, false)).toBe('2068');
    expect(sizeCode(36, 48, false)).toBe('3040');
    expect(sizeCode(60, 80, false)).toBe('5068');
  });
  it('handles inches of 10 and 11 and doors over 10 feet', () => {
    expect(sizeCode(34, 82, false)).toBe('210610');
    expect(sizeCode(192, 84, false)).toBe('16070');
    expect(sizeCode(108, 84, false)).toBe('9070');
  });
  it('rounds to whole inches', () => {
    expect(sizeCode(35.6, 79.8, false)).toBe('3068');
    expect(sizeCode(11.6, 24, false)).toBe('1020');
  });
  it('uses millimetres in metric plans', () => {
    expect(sizeCode(36, 80, true)).toBe('914x2032');
  });
});

describe('arches', () => {
  const types: ArchType[] = ['round', 'segment', 'elliptical', 'gothic', 'tudor'];
  for (const t of types) {
    it(`${t}: runs from spring to spring over the apex`, () => {
      const w = 36;
      const rise = effectiveRise(t, w, 80, 12);
      const pts = archCurve(t, w, rise, 24);
      expect(pts.length).toBe(25);
      expect(pts[0]).toEqual({ x: -18, y: 0 });
      expect(pts[pts.length - 1]).toEqual({ x: 18, y: 0 });
      const apex = pts[12];
      expect(apex.x).toBeCloseTo(0, 6);
      expect(apex.y).toBeCloseTo(rise, 6);
      for (const p of pts) {
        expect(Math.abs(p.x)).toBeLessThanOrEqual(18 + 1e-9);
        expect(p.y).toBeGreaterThanOrEqual(-1e-9);
        expect(p.y).toBeLessThanOrEqual(rise + 1e-9);
      }
      // x increases along the curve, and the curve is symmetric.
      for (let i = 1; i < pts.length; i++) expect(pts[i].x).toBeGreaterThan(pts[i - 1].x - 1e-9);
      for (let i = 0; i < pts.length; i++) {
        expect(pts[i].x).toBeCloseTo(-pts[pts.length - 1 - i].x, 6);
        expect(pts[i].y).toBeCloseTo(pts[pts.length - 1 - i].y, 6);
      }
    });
  }

  it('makes a round top a half circle of the width', () => {
    expect(effectiveRise('round', 36, 80, 5)).toBe(18);
    const pts = archCurve('round', 36, 18, 24);
    for (const p of pts) expect(Math.hypot(p.x, p.y)).toBeCloseTo(18, 6);
  });

  it('limits segments to half the width and every arch to the opening height', () => {
    expect(effectiveRise('segment', 36, 80, 30)).toBe(18);
    expect(effectiveRise('elliptical', 36, 10, 30)).toBe(9);
    expect(effectiveRise('none', 36, 80, 30)).toBe(0);
  });

  it('draws low gothic arches as a flattened point', () => {
    const pts = archCurve('gothic', 36, 12, 24);
    expect(Math.max(...pts.map((p) => p.y))).toBeCloseTo(12, 6);
  });

  it('points the gothic arch at the apex', () => {
    const pts = archCurve('gothic', 36, 30, 24);
    const left = pts[11];
    const right = pts[13];
    // Both sides still rise toward the apex: a point, not a smooth crown.
    expect(left.y).toBeLessThan(30);
    expect(right.y).toBeLessThan(30);
    const slopeL = (pts[12].y - left.y) / (pts[12].x - left.x);
    expect(slopeL).toBeGreaterThan(0.3);
  });

  it('builds a closed outline with the arch on top', () => {
    const o = openingOutline(36, 80, 'round', 18, 24);
    expect(o[0]).toEqual({ x: -18, y: 0 });
    expect(o[1]).toEqual({ x: 18, y: 0 });
    expect(Math.max(...o.map((p) => p.y))).toBeCloseTo(80, 6);
    expect(signedArea(o)).toBeGreaterThan(0);
    // Area: rectangle below the spring line plus a half disc.
    expect(signedArea(o)).toBeCloseTo(36 * 62 + (Math.PI * 18 * 18) / 2, -1);
    const sq = openingOutline(36, 80);
    expect(signedArea(sq)).toBeCloseTo(36 * 80, 6);
  });
});

describe('polygon helpers', () => {
  it('offsets polygons in and out', () => {
    const sq = openingOutline(10, 10);
    expect(signedArea(offsetPolygon(sq, 1))).toBeCloseTo(144, 6);
    expect(signedArea(offsetPolygon(sq, -1))).toBeCloseTo(64, 6);
  });

  it('clips segments to a convex polygon', () => {
    const sq = openingOutline(10, 10);
    const seg = clipSegmentConvex({ x: -20, y: 5 }, { x: 20, y: 5 }, sq)!;
    expect(seg[0].x).toBeCloseTo(-5, 6);
    expect(seg[1].x).toBeCloseTo(5, 6);
    expect(clipSegmentConvex({ x: -20, y: 15 }, { x: 20, y: 15 }, sq)).toBeNull();
  });

  it('inscribes round and octagon windows', () => {
    const r = shapeOutline('round', 24, 24, 48);
    for (const p of r) expect(Math.hypot(p.x, p.y - 12)).toBeCloseTo(12, 6);
    const oct = shapeOutline('octagon', 24, 24);
    expect(oct).toHaveLength(8);
    const sides = oct.map((p, i) => Math.hypot(oct[(i + 1) % 8].x - p.x, oct[(i + 1) % 8].y - p.y));
    for (const s of sides) expect(s).toBeCloseTo(sides[0], 6);
  });
});

describe('lites', () => {
  const pane = openingOutline(30, 40).map((p) => ({ x: p.x, y: p.y + 2 }));
  it('colonial grids divide the pane into roughly square lites', () => {
    const lines = liteLines('colonial', pane);
    const vertical = lines.filter(([a, b]) => Math.abs(a.x - b.x) < 1e-6);
    const horizontal = lines.filter(([a, b]) => Math.abs(a.y - b.y) < 1e-6);
    expect(vertical).toHaveLength(2);
    expect(horizontal).toHaveLength(2);
    for (const [a, b] of lines) {
      for (const p of [a, b]) {
        expect(p.x).toBeGreaterThanOrEqual(-15 - 1e-6);
        expect(p.x).toBeLessThanOrEqual(15 + 1e-6);
        expect(p.y).toBeGreaterThanOrEqual(2 - 1e-6);
        expect(p.y).toBeLessThanOrEqual(42 + 1e-6);
      }
    }
  });
  it('prairie lites border the pane; none adds nothing', () => {
    expect(liteLines('prairie', pane)).toHaveLength(4);
    expect(liteLines('prairie', pane, 'upper')).toHaveLength(3);
    expect(liteLines('none', pane)).toHaveLength(0);
    expect(liteLines('craftsman', pane, 'lower')).toHaveLength(0);
  });
  it('diamond lattices stay inside an arched pane', () => {
    const arch = openingOutline(30, 40, 'round', 15);
    const lines = liteLines('diamond', arch);
    expect(lines.length).toBeGreaterThan(4);
    for (const [a, b] of lines) for (const p of [a, b]) expect(Math.hypot(p.x, Math.max(0, p.y - 25))).toBeLessThanOrEqual(15 + 1e-6);
  });
});
