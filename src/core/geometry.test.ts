import { describe, expect, it } from 'vitest';
import { computeWallOutlines, detectFaces, detectRooms, faceProbe, labelPoint, pointInPolygon, polygonArea, roomIndexAt, teePoints, type WallLike } from './geometry';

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

  it('meets the face of a whole wall with a wall ending a fraction of an inch off its line, as it meets the wall split there', () => {
    // A 6" wall along y = 0, whole; a 4.5" wall from just off its line (inside the join tolerance) up to y = 100.
    for (const y of [0.4, 0.2, -0.2, -0.4]) {
      const host = W('h', 0, 0, 240, 0);
      const stem = W('s', 120, y, 120, 100, 4.5);
      const whole = computeWallOutlines([host, stem]).get('s')!;
      const split = computeWallOutlines([W('h1', 0, 0, 120, 0), W('h2', 120, 0, 240, 0), stem]).get('s')!;
      // Its end corners lie on the host's face y = 3: no gap, no overlap.
      expect(whole.aLeft.y, String(y)).toBeCloseTo(3, 6);
      expect(whole.aRight.y, String(y)).toBeCloseTo(3, 6);
      expect(whole.aLeft.x, String(y)).toBeCloseTo(split.aLeft.x, 6);
      expect(whole.aRight.x, String(y)).toBeCloseTo(split.aRight.x, 6);
      // The host's own faces stay straight.
      const h = computeWallOutlines([host, stem]).get('h')!;
      expect([h.aLeft.y, h.bLeft.y, h.aRight.y, h.bRight.y], String(y)).toEqual([3, 3, -3, -3]);
    }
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

describe('stretches and room edges', () => {
  // A box whose top wall `t` runs whole past the middle wall's end, and whose bottom wall is split there.
  const tee = (): WallLike[] => [
    W('t', 0, 0, 240, 0),
    W('r', 240, 0, 240, 120),
    W('b2', 240, 120, 120, 120),
    W('b1', 120, 120, 0, 120),
    W('l', 0, 120, 0, 0),
    W('mid', 120, 0, 120, 120, 4),
  ];

  it('cuts a whole wall at its T points and names the room on each side', () => {
    const { rooms, stretches } = detectFaces(tee());
    const west = rooms.findIndex((r) => pointInPolygon({ x: 60, y: 60 }, r.center));
    const east = rooms.findIndex((r) => pointInPolygon({ x: 180, y: 60 }, r.center));
    const t = stretches.filter((s) => s.wallId === 't');
    // The top wall runs +x: its left (perp, +y) side faces the rooms, its right side the outside.
    expect(t.map((s) => [s.index, s.s0, s.s1, s.left, s.right])).toEqual([
      [0, 0, 120, west, -1],
      [1, 120, 240, east, -1],
    ]);
    expect(t[1].a).toEqual({ x: 120, y: 0 });
    const mid = stretches.filter((s) => s.wallId === 'mid');
    // The middle wall runs +y: its left (perp of (0,1) = (-1,0)) side faces the west room.
    expect(mid.map((s) => [s.s0, s.s1, s.left, s.right])).toEqual([[0, 120, west, east]]);
  });

  it('lists the part of each wall a room edge runs along, and the side facing the room', () => {
    const { rooms } = detectFaces(tee());
    const west = rooms.find((r) => pointInPolygon({ x: 60, y: 60 }, r.center))!;
    const east = rooms.find((r) => pointInPolygon({ x: 180, y: 60 }, r.center))!;
    const sorted = (r: typeof west): string[] => r.edges.map((e) => `${e.wallId} ${e.s0}-${e.s1} ${e.side}`).sort();
    expect(sorted(west)).toEqual(['b1 0-120 left', 'l 0-120 left', 'mid 0-120 left', 't 0-120 left']);
    expect(sorted(east)).toEqual(['b2 0-120 left', 'mid 0-120 right', 'r 0-120 left', 't 120-240 left']);
    // Edge i runs along wallIds[i] from center[i] to center[i + 1].
    for (const r of [west, east]) expect(r.edges.map((e) => e.wallId)).toEqual(r.wallIds);
  });

  it('gives the sides no room is traced on the room around them', () => {
    // An island of walls inside a room, and a dangling stub.
    const box = [W('1', 0, 0, 400, 0), W('2', 400, 0, 400, 400), W('3', 400, 400, 0, 400), W('4', 0, 400, 0, 0)];
    const island = [W('i1', 100, 100, 200, 100), W('i2', 200, 100, 200, 200), W('i3', 200, 200, 100, 200), W('i4', 100, 200, 100, 100)];
    const stub = W('stub', 300, 400, 300, 300);
    const { rooms, stretches } = detectFaces([...box, ...island, stub]);
    const big = rooms.findIndex((r) => r.area > 100 * 100);
    const inner = rooms.findIndex((r) => r.area < 100 * 100);
    expect(rooms).toHaveLength(2);
    const side = (id: string): [number, number] => {
      const s = stretches.find((x) => x.wallId === id)!;
      return [s.left, s.right];
    };
    // i1 runs +x: its left (+y) side faces the island's room, its right side the big room around it.
    expect(side('i1')).toEqual([inner, big]);
    expect(side('stub')).toEqual([big, big]);
    // Outside walls: the outside has no room.
    expect(side('1')).toEqual([big, -1]);
    expect(roomIndexAt(rooms, { x: 150, y: 150 })).toBe(inner);
    expect(faceProbe({ x: 0, y: 0 }, { x: 100, y: 0 }, 6, 1)).toEqual({ x: 50, y: 6 });
  });
});
