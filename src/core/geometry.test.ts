import { describe, expect, it } from 'vitest';
import { computeWallOutlines, detectRooms, labelPoint, pointInPolygon, polygonArea, teePoints, type WallLike } from './geometry';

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

  it('divides rooms at T-junctions without splitting the through wall (Chief)', () => {
    // The middle wall ends on the middle of the top and bottom walls, which stay whole.
    const walls = [W('t', 0, 0, 240, 0), W('r', 240, 0, 240, 120), W('b', 240, 120, 0, 120), W('l', 0, 120, 0, 0), W('mid', 120, 0, 120, 120, 4)];
    const rooms = detectRooms(walls);
    expect(rooms).toHaveLength(2);
    for (const r of rooms) expect(r.area).toBeCloseTo((120 - 3 - 2) * (120 - 6));
    expect(rooms.flatMap((r) => r.wallIds).filter((id) => id === 't')).toHaveLength(2);
    // The stem butts into the faces of the walls it meets; they keep straight faces.
    const o = computeWallOutlines(walls);
    const mid = o.get('mid')!;
    expect(mid.aLeft.y).toBeCloseTo(3);
    expect(mid.aRight.y).toBeCloseTo(3);
    expect(mid.bLeft.y).toBeCloseTo(117);
    const t = o.get('t')!;
    expect(t.aLeft.y).toBeCloseTo(3);
    expect(t.bLeft.y).toBeCloseTo(3);
    expect(t.bLeft.x).toBeCloseTo(237);
    expect(teePoints(walls).get('t')).toEqual([{ x: 120, y: 0 }]);
  });

  it('finds rooms on large plans quickly', () => {
    // A 30 x 30 grid of cells: 1,860 walls split at every crossing.
    const walls: WallLike[] = [];
    const n = 30;
    for (let i = 0; i <= n; i++) {
      for (let j = 0; j < n; j++) {
        walls.push(W(`h${i}_${j}`, j * 100, i * 100, (j + 1) * 100, i * 100));
        walls.push(W(`v${i}_${j}`, i * 100, j * 100, i * 100, (j + 1) * 100));
      }
    }
    const t0 = performance.now();
    expect(detectRooms(walls)).toHaveLength(n * n);
    expect(performance.now() - t0).toBeLessThan(1500);
  });

  it('ignores dangling walls and open shapes', () => {
    expect(detectRooms([W('a', 0, 0, 100, 0), W('b', 100, 0, 100, 100)])).toHaveLength(0);
    const box = [W('1', 0, 0, 100, 0), W('2', 100, 0, 100, 100), W('3', 100, 100, 0, 100), W('4', 0, 100, 0, 0)];
    const spur = W('spur', 50, 100, 50, 160);
    expect(detectRooms([...box, spur])).toHaveLength(1);
  });
});
