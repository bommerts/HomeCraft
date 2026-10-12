import { describe, expect, it } from 'vitest';
import { ceilingPlatform, joistDepth, sectionCaps, sliceMesh, subtractRect, type CapWall, type SlicePlane } from './caps';

describe('section caps', () => {
  // A 6" wall along x from (0, 0) to (240, 0), 96" tall, with a 36" door at 100..136.
  const wall: CapWall = {
    outline: [
      { x: 0, y: -3 },
      { x: 240, y: -3 },
      { x: 240, y: 3 },
      { x: 0, y: 3 },
    ],
    a: { x: 0, y: 0 },
    b: { x: 240, y: 0 },
    thickness: 6,
    y0: 0,
    y1: 96,
    holes: [{ s0: 100, s1: 136, y0: 0, y1: 80 }],
  };

  it('cuts a wall crossed by the section line as a full-height rectangle', () => {
    // Cut line running across the wall (along y) at x = 50.
    const caps = sectionCaps({ x: 50, y: -100 }, { x: 50, y: 100 }, [wall], []);
    expect(caps).toHaveLength(1);
    expect(caps[0].t0).toBeCloseTo(97);
    expect(caps[0].t1).toBeCloseTo(103);
    expect(caps[0].y0).toBe(0);
    expect(caps[0].y1).toBe(96);
  });

  it('leaves the door opening open, keeping the header above it', () => {
    const caps = sectionCaps({ x: 118, y: -100 }, { x: 118, y: 100 }, [wall], []);
    expect(caps).toHaveLength(1);
    expect(caps[0].y0).toBe(80);
    expect(caps[0].y1).toBe(96);
  });

  it('cuts floor platforms and misses what the line does not cross', () => {
    const slab = {
      poly: [
        { x: 0, y: 0 },
        { x: 100, y: 0 },
        { x: 100, y: 100 },
        { x: 0, y: 100 },
      ],
      y0: 96,
      y1: 108,
    };
    const caps = sectionCaps({ x: -50, y: 50 }, { x: 300, y: 50 }, [wall], [slab]);
    expect(caps).toEqual([{ t0: 50, t1: 150, y0: 96, y1: 108 }]);
  });

  it('leaves a slab open where a stairwell is cut through it', () => {
    const slab = {
      poly: [
        { x: 0, y: 0 },
        { x: 100, y: 0 },
        { x: 100, y: 100 },
        { x: 0, y: 100 },
      ],
      y0: 96,
      y1: 108,
      holes: [
        [
          { x: 40, y: 20 },
          { x: 80, y: 20 },
          { x: 80, y: 120 },
          { x: 40, y: 120 },
        ],
        // A hole the cut misses changes nothing.
        [
          { x: 10, y: 70 },
          { x: 20, y: 70 },
          { x: 20, y: 90 },
          { x: 10, y: 90 },
        ],
      ],
    };
    const caps = sectionCaps({ x: -50, y: 50 }, { x: 300, y: 50 }, [], [slab]);
    expect(caps).toEqual([
      { t0: 50, t1: 90, y0: 96, y1: 108 },
      { t0: 130, t1: 150, y0: 96, y1: 108 },
    ]);
  });

  it('subtracts a hole from the middle of a rectangle in four pieces', () => {
    const pieces = subtractRect([{ t0: 0, t1: 10, y0: 0, y1: 10 }], { t0: 4, t1: 6, y0: 4, y1: 6 });
    expect(pieces).toHaveLength(4);
    const area = pieces.reduce((s, r) => s + (r.t1 - r.t0) * (r.y1 - r.y0), 0);
    expect(area).toBeCloseTo(96);
  });
});

describe('ceiling platforms', () => {
  const room = [
    { x: 0, y: 0 },
    { x: 120, y: 0 },
    { x: 120, y: 120 },
    { x: 0, y: 120 },
  ];

  it('reads joist depths from lumber sizes', () => {
    expect(joistDepth('2x4')).toBe(3.5);
    expect(joistDepth('2x6')).toBe(5.5);
    expect(joistDepth('2x8')).toBe(7.25);
    expect(joistDepth('2x12')).toBe(11.25);
    expect(joistDepth(undefined)).toBe(5.5);
    expect(joistDepth('I-11.875')).toBe(5.5);
  });

  it('puts drywall under the ceiling and joists over it when no floor sits on it', () => {
    expect(ceilingPlatform(room, 96, false, 5.5)).toEqual({ poly: room, y0: 95.5, y1: 101.5 });
    // A floor above brings its own platform: only the finish is the ceiling's.
    expect(ceilingPlatform(room, 96, true, 5.5)).toEqual({ poly: room, y0: 95.5, y1: 96 });
  });

  it('shows up in the section caps at ceiling height', () => {
    const caps = sectionCaps({ x: 60, y: -10 }, { x: 60, y: 200 }, [], [ceilingPlatform(room, 96, false, 5.5)]);
    expect(caps).toEqual([{ t0: 10, t1: 130, y0: 95.5, y1: 101.5 }]);
  });
});

/** Triangles of a box (12 per box, world coordinates). */
function boxTris(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number): number[] {
  const v = [
    [x0, y0, z0],
    [x1, y0, z0],
    [x1, y1, z0],
    [x0, y1, z0],
    [x0, y0, z1],
    [x1, y0, z1],
    [x1, y1, z1],
    [x0, y1, z1],
  ];
  const faces = [
    [0, 1, 2, 3],
    [5, 4, 7, 6],
    [4, 0, 3, 7],
    [1, 5, 6, 2],
    [3, 2, 6, 7],
    [4, 5, 1, 0],
  ];
  const out: number[] = [];
  for (const [a, b, c, d] of faces) out.push(...v[a], ...v[b], ...v[c], ...v[a], ...v[c], ...v[d]);
  return out;
}

describe('slicing meshes on a section plane', () => {
  // The plane x = 5, looking along +x; u runs along -z (to the right of the view), v up.
  const plane: SlicePlane = { origin: [5, 0, 0], normal: [1, 0, 0], u: [0, 0, -1], v: [0, 1, 0] };
  const area = (p: { x: number; y: number }[]): number => {
    let a = 0;
    for (let i = 0, j = p.length - 1; i < p.length; j = i++) a += (p[j].x - p[i].x) * (p[j].y + p[i].y);
    return Math.abs(a / 2);
  };

  it('cuts a box into its cross-section rectangle', () => {
    const polys = sliceMesh(boxTris(0, 0, 0, 10, 4, 6), plane);
    expect(polys).toHaveLength(1);
    expect(polys[0].holes).toHaveLength(0);
    expect(area(polys[0].outer)).toBeCloseTo(24);
    const ys = polys[0].outer.map((p) => p.y);
    expect(Math.min(...ys)).toBeCloseTo(0);
    expect(Math.max(...ys)).toBeCloseTo(4);
  });

  it('misses meshes the plane does not cross', () => {
    expect(sliceMesh(boxTris(6, 0, 0, 10, 4, 6), plane)).toEqual([]);
  });

  it('finds a hole inside an outline (a tube)', () => {
    // Outer box minus an inner box, as one mesh: inner faces turned inside out.
    const outer = boxTris(0, 0, 0, 10, 10, 10);
    const inner = boxTris(0, 3, 3, 10, 7, 7);
    const flipped: number[] = [];
    for (let i = 0; i < inner.length; i += 9) flipped.push(...inner.slice(i, i + 3), ...inner.slice(i + 6, i + 9), ...inner.slice(i + 3, i + 6));
    const polys = sliceMesh([...outer, ...flipped], plane);
    expect(polys).toHaveLength(1);
    expect(polys[0].holes).toHaveLength(1);
    expect(area(polys[0].outer)).toBeCloseTo(100);
    expect(area(polys[0].holes[0])).toBeCloseTo(16);
  });

  it('bridges a small gap in a mesh that is not quite closed', () => {
    // A box whose top face (triangles 8 and 9) runs 1/4" past its back face (as some roof meshes do).
    const tris = boxTris(0, 0, 0, 10, 4, 6);
    const shifted = tris.map((n, i) => (i >= 72 && i < 90 && i % 3 === 2 && n === 6 ? 6.25 : n));
    expect(sliceMesh(shifted, plane)).toHaveLength(1);
    expect(sliceMesh(shifted, plane, 0.01)).toHaveLength(0);
  });
});
