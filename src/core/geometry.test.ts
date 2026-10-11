import { describe, expect, it } from 'vitest';
import { computeWallOutlines, detectRooms, labelPoint, pointInPolygon, polygonArea, type WallLike } from './geometry';

const W = (id: string, ax: number, ay: number, bx: number, by: number, t = 6): WallLike => ({ id, a: { x: ax, y: ay }, b: { x: bx, y: by }, thickness: t });

describe('wall outlines', () => {
  it('mitres an L corner', () => {
    const o = computeWallOutlines([W('a', 0, 0, 100, 0), W('b', 100, 0, 100, 100)]);
    const a = o.get('a')!;
    const b = o.get('b')!;
    // Wall a runs +x; its left (perp = +y) side is y = 3, right side y = -3.
    // At the shared corner the outer faces meet at (103, -3) and the inner faces at (97, 3).
    expect(a.bRight.x).toBeCloseTo(103);
    expect(a.bRight.y).toBeCloseTo(-3);
    expect(a.bLeft.x).toBeCloseTo(97);
    expect(a.bLeft.y).toBeCloseTo(3);
    expect(b.aLeft.x).toBeCloseTo(97);
    expect(b.aRight.x).toBeCloseTo(103);
    expect(b.aRight.y).toBeCloseTo(-3);
  });

  it('leaves free ends square', () => {
    const o = computeWallOutlines([W('a', 0, 0, 100, 0)]).get('a')!;
    expect(o.aLeft).toEqual({ x: 0, y: 3 });
    expect(o.aRight).toEqual({ x: 0, y: -3 });
  });
});

describe('room detection', () => {
  it('finds two rooms in a divided rectangle', () => {
    const walls = [
      W('t1', 0, 0, 120, 0),
      W('t2', 120, 0, 240, 0),
      W('r', 240, 0, 240, 120),
      W('b2', 240, 120, 120, 120),
      W('b1', 120, 120, 0, 120),
      W('l', 0, 120, 0, 0),
      W('mid', 120, 0, 120, 120, 4),
    ];
    const rooms = detectRooms(walls);
    expect(rooms).toHaveLength(2);
    for (const r of rooms) {
      expect(polygonArea(r.center)).toBeCloseTo(120 * 120);
      // Inset by 3" on the exterior sides and 2" at the middle wall.
      expect(r.area).toBeCloseTo((120 - 3 - 2) * (120 - 6));
      expect(pointInPolygon(labelPoint(r.inner), r.inner)).toBe(true);
    }
  });

  it('ignores dangling walls and open shapes', () => {
    expect(detectRooms([W('a', 0, 0, 100, 0), W('b', 100, 0, 100, 100)])).toHaveLength(0);
    const box = [W('1', 0, 0, 100, 0), W('2', 100, 0, 100, 100), W('3', 100, 100, 0, 100), W('4', 0, 100, 0, 0)];
    const spur = W('spur', 50, 100, 50, 160);
    expect(detectRooms([...box, spur])).toHaveLength(1);
  });
});
