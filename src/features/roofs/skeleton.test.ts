import { describe, expect, it } from 'vitest';
import { perp, norm, sub, dot, polygonArea, type Vec2 } from '../../core/geometry';
import { straightSkeleton, type SkEdge } from './skeleton';

/** Build skeleton input for one CCW polygon; speeds per edge (default 2 = 6/12). */
function run(poly: Vec2[], speeds?: number[], changes?: ({ t: number; s: number }[] | undefined)[]) {
  const edges: SkEdge[] = poly.map((a, i) => {
    const b = poly[(i + 1) % poly.length];
    const n = perp(norm(sub(b, a)));
    const s = speeds?.[i] ?? 2;
    return { n, c: dot(a, n), s, changes: changes?.[i] };
  });
  return straightSkeleton(
    edges,
    [poly.map((p, i) => ({ edge: i, p }))],
    0,
  );
}

const rect = (w: number, h: number): Vec2[] => [
  { x: 0, y: 0 },
  { x: w, y: 0 },
  { x: w, y: h },
  { x: 0, y: h },
];

const totalArea = (r: ReturnType<typeof run>): number => r.faces.reduce((s, f) => s + f.loops.reduce((a, l) => a + polygonArea(l), 0), 0);

describe('straight skeleton', () => {
  it('builds a hip roof on a rectangle', () => {
    const r = run(rect(480, 384));
    expect(r.ok).toBe(true);
    expect(r.faces).toHaveLength(4);
    expect(r.faces.every((f) => f.loops.length === 1)).toBe(true);
    expect(totalArea(r)).toBeCloseTo(480 * 384, 3);
    // Long sides are trapezoids, short sides triangles.
    expect(r.faces[0].loops[0]).toHaveLength(4);
    expect(r.faces[1].loops[0]).toHaveLength(3);
  });

  it('builds a hip roof on a square (all four meet at one point)', () => {
    const r = run(rect(300, 300));
    expect(r.ok).toBe(true);
    expect(r.faces.every((f) => f.loops.length === 1 && f.loops[0].length === 3)).toBe(true);
    expect(totalArea(r)).toBeCloseTo(90000, 3);
  });

  it('builds a gable roof when the short edges do not move', () => {
    const r = run(rect(480, 384), [2, 0, 2, 0]);
    expect(r.ok).toBe(true);
    expect(r.faces).toHaveLength(2);
    expect(totalArea(r)).toBeCloseTo(480 * 384, 3);
    for (const f of r.faces) expect(f.loops[0]).toHaveLength(4);
  });

  it('handles an L shape with a valley', () => {
    const L: Vec2[] = [
      { x: 0, y: 0 },
      { x: 480, y: 0 },
      { x: 480, y: 240 },
      { x: 240, y: 240 },
      { x: 240, y: 480 },
      { x: 0, y: 480 },
    ];
    const r = run(L);
    expect(r.ok).toBe(true);
    expect(r.faces).toHaveLength(6);
    expect(totalArea(r)).toBeCloseTo(Math.abs(polygonArea(L)), 2);
  });

  it('handles a T shape (split event)', () => {
    const T: Vec2[] = [
      { x: 0, y: 0 },
      { x: 600, y: 0 },
      { x: 600, y: 240 },
      { x: 420, y: 240 },
      { x: 420, y: 540 },
      { x: 180, y: 540 },
      { x: 180, y: 240 },
      { x: 0, y: 240 },
    ];
    const r = run(T);
    expect(r.ok).toBe(true);
    expect(totalArea(r)).toBeCloseTo(Math.abs(polygonArea(T)), 2);
  });

  it('handles a shed roof (one moving edge)', () => {
    const r = run(rect(480, 240), [2, 0, 0, 0]);
    expect(r.ok).toBe(true);
    expect(r.faces).toHaveLength(1);
    expect(totalArea(r)).toBeCloseTo(480 * 240, 3);
  });

  it('splits a face at a pitch change (gambrel)', () => {
    const r = run(rect(480, 384), [0.5, 0, 0.5, 0], [[{ t: 72, s: 2 }], undefined, [{ t: 72, s: 2 }], undefined]);
    expect(r.ok).toBe(true);
    expect(r.faces).toHaveLength(4);
    expect(totalArea(r)).toBeCloseTo(480 * 384, 3);
  });
});
