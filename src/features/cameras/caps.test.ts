import { describe, expect, it } from 'vitest';
import { sectionCaps, subtractRect, type CapWall } from './caps';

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

  it('subtracts a hole from the middle of a rectangle in four pieces', () => {
    const pieces = subtractRect([{ t0: 0, t1: 10, y0: 0, y1: 10 }], { t0: 4, t1: 6, y0: 4, y1: 6 });
    expect(pieces).toHaveLength(4);
    const area = pieces.reduce((s, r) => s + (r.t1 - r.t0) * (r.y1 - r.y0), 0);
    expect(area).toBeCloseTo(96);
  });
});
