import { describe, expect, it } from 'vitest';
import { arcThrough, circumcenter, rectCorners, rotateAbout, sampleArc, shapeArea, shapeLength, shapeSnapPoints } from './geom';
import type { CadShape } from './types';

describe('CAD geometry', () => {
  it('finds the circle through three points', () => {
    const c = circumcenter({ x: 10, y: 0 }, { x: 0, y: 10 }, { x: -10, y: 0 })!;
    expect(c.x).toBeCloseTo(0);
    expect(c.y).toBeCloseTo(0);
    expect(circumcenter({ x: 0, y: 0 }, { x: 1, y: 1 }, { x: 2, y: 2 })).toBeNull();
  });

  it('sweeps a 3-point arc through its middle point', () => {
    // Upper half (screen y down: the middle point is at y = -10).
    const a = arcThrough({ x: 10, y: 0 }, { x: 0, y: -10 }, { x: -10, y: 0 })!;
    expect(a.r).toBeCloseTo(10);
    expect(Math.abs(a.a1 - a.a0)).toBeCloseTo(Math.PI);
    const pts = sampleArc(a, 8);
    expect(pts[4].y).toBeCloseTo(-10);
    // The other way round goes through the lower half.
    const b = arcThrough({ x: 10, y: 0 }, { x: 0, y: 10 }, { x: -10, y: 0 })!;
    expect(sampleArc(b, 8)[4].y).toBeCloseTo(10);
    // A short arc stays short.
    const c = arcThrough({ x: 10, y: 0 }, { x: 7.0710678, y: 7.0710678 }, { x: 0, y: 10 })!;
    expect(Math.abs(c.a1 - c.a0)).toBeCloseTo(Math.PI / 2);
  });

  it('measures lengths and areas', () => {
    const rect: CadShape = { id: 'r', levelId: 'L1', kind: 'polyline', pts: rectCorners({ x: 0, y: 0 }, { x: 120, y: 60 }), closed: true };
    expect(shapeLength(rect)).toBeCloseTo(360);
    expect(shapeArea(rect)).toBeCloseTo(7200);
    const circle: CadShape = { id: 'c', levelId: 'L1', kind: 'circle', pts: [{ x: 0, y: 0 }], r: 10 };
    expect(shapeLength(circle)).toBeCloseTo(2 * Math.PI * 10);
    expect(shapeArea(circle)).toBeCloseTo(Math.PI * 100);
    const line: CadShape = { id: 'l', levelId: 'L1', kind: 'line', pts: [{ x: 0, y: 0 }, { x: 30, y: 40 }] };
    expect(shapeLength(line)).toBeCloseTo(50);
    expect(shapeArea(line)).toBe(0);
    // Snap points: ends and midpoint.
    expect(shapeSnapPoints(line)).toContainEqual({ x: 15, y: 20 });
  });

  it('rotates about a point clockwise on screen', () => {
    const p = rotateAbout({ x: 10, y: 0 }, { x: 0, y: 0 }, Math.PI / 2);
    expect(p.x).toBeCloseTo(0);
    expect(p.y).toBeCloseTo(10);
  });
});
