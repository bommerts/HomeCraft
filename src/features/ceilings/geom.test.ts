import { describe, expect, it } from 'vitest';
import { polygonArea, type Vec2 } from '../../core/geometry';
import {
  cathedralField,
  cathedralPieces,
  cofferGrid,
  cofferLayout,
  dominantAxis,
  envelopeField,
  fieldProfile,
  flatField,
  liftTriangles,
  liftedArea,
  lineIntervals,
  maxHeight,
  mergeProfiles,
  offsetPolygon,
  profileAt,
  roofField,
  roomFrame,
  simplifyPolygon,
  slopedPeak,
  trayField,
  trayLayout,
  vaultedField,
  vaultedPiece,
} from './geom';
import { fullSpec, sanitizeSpec, type CeilingSpec } from './spec';

const rect = (w: number, h: number, x = 0, y = 0): Vec2[] => [
  { x, y },
  { x: x + w, y },
  { x: x + w, y: y + h },
  { x, y: y + h },
];

// A 16' x 12' room (192" along x, 144" along y).
const ROOM = rect(192, 144);

describe('room frame', () => {
  it('runs along the long side by default', () => {
    const f = roomFrame(ROOM, 'auto');
    expect(f.u).toEqual({ x: 1, y: 0 });
    expect(f.t1 - f.t0).toBeCloseTo(144);
    const g = roomFrame(rect(100, 300), 'auto');
    expect(Math.abs(g.u.y)).toBeCloseTo(1);
    expect(g.t1 - g.t0).toBeCloseTo(100);
  });

  it('follows an explicit direction and rotated rooms', () => {
    expect(roomFrame(ROOM, 'y').t1 - roomFrame(ROOM, 'y').t0).toBeCloseTo(192);
    const a = Math.PI / 6;
    const rot = ROOM.map((p) => ({ x: p.x * Math.cos(a) - p.y * Math.sin(a), y: p.x * Math.sin(a) + p.y * Math.cos(a) }));
    const ax = dominantAxis(rot);
    expect(Math.atan2(ax.y, ax.x)).toBeCloseTo(a);
    const f = roomFrame(rot, 'auto');
    expect(f.s1 - f.s0).toBeCloseTo(192);
    expect(f.t1 - f.t0).toBeCloseTo(144);
  });
});

describe('vaulted and cathedral ceilings', () => {
  it('a shed vault rises at its pitch from the low wall', () => {
    const f = roomFrame(ROOM, 'auto');
    const v = vaultedField(f, 96, 6, false);
    expect(v.at({ x: 50, y: 0 })).toBeCloseTo(96);
    expect(v.at({ x: 50, y: 144 })).toBeCloseTo(96 + 72);
    expect(v.at({ x: 50, y: 72 })).toBeCloseTo(96 + 36);
    expect(slopedPeak(f, 96, 6, 'vaulted')).toBeCloseTo(168);
    // Reversed: low along the far wall.
    const r = vaultedField(f, 96, 6, true);
    expect(r.at({ x: 10, y: 144 })).toBeCloseTo(96);
    expect(r.at({ x: 10, y: 0 })).toBeCloseTo(168);
  });

  it('a cathedral peaks at a ridge along the long axis', () => {
    const f = roomFrame(ROOM, 'auto');
    const c = cathedralField(f, 96, 6);
    expect(c.at({ x: 100, y: 0 })).toBeCloseTo(96);
    expect(c.at({ x: 100, y: 144 })).toBeCloseTo(96);
    expect(c.at({ x: 100, y: 72 })).toBeCloseTo(96 + 36);
    expect(c.at({ x: 0, y: 36 })).toBeCloseTo(96 + 18);
    expect(slopedPeak(f, 96, 6, 'cathedral')).toBeCloseTo(132);
    // Beyond the walls the ceiling never drops below the wall height.
    expect(c.at({ x: 100, y: -20 })).toBeCloseTo(96);
  });

  it('lifted sloped ceilings are larger than the floor', () => {
    const f = roomFrame(ROOM, 'auto');
    const floor = 192 * 144;
    const flat = liftedArea(liftTriangles(ROOM, [], flatField(96)));
    expect(flat).toBeCloseTo(floor);
    const slope = Math.sqrt(1 + 0.25);
    expect(liftedArea(liftTriangles(ROOM, [], cathedralField(f, 96, 6)))).toBeCloseTo(floor * slope, 3);
    expect(liftedArea(liftTriangles(ROOM, [], vaultedField(f, 96, 6, false)))).toBeCloseTo(floor * slope, 3);
  });

  it('every lifted triangle is planar on the field (split at the ridge)', () => {
    const f = roomFrame(ROOM, 'auto');
    const field = cathedralField(f, 96, 8);
    for (const t of liftTriangles(ROOM, [], field)) {
      const c = { x: (t.p[0].x + t.p[1].x + t.p[2].x) / 3, y: (t.p[0].y + t.p[1].y + t.p[2].y) / 3 };
      expect((t.h[0] + t.h[1] + t.h[2]) / 3).toBeCloseTo(field.at(c), 6);
    }
  });

  it('cuts holes out of the ceiling', () => {
    const hole = rect(36, 120, 100, 10);
    const tris = liftTriangles(ROOM, [hole], flatField(96));
    expect(liftedArea(tris)).toBeCloseTo(192 * 144 - 36 * 120, 3);
    // A hole that runs past the room's edge only removes the part inside.
    const edge = rect(40, 40, 170, -10);
    expect(liftedArea(liftTriangles(ROOM, [edge], flatField(96)))).toBeCloseTo(192 * 144 - 22 * 30, 3);
  });
});

describe('tray ceilings', () => {
  it('insets the room outline', () => {
    const inner = offsetPolygon(rect(144, 120), 18)!;
    expect(inner).not.toBeNull();
    expect(polygonArea(inner)).toBeCloseTo(108 * 84);
    const xs = inner.map((p) => p.x).sort((a, b) => a - b);
    const ys = inner.map((p) => p.y).sort((a, b) => a - b);
    expect(xs[0]).toBeCloseTo(18);
    expect(xs[3]).toBeCloseTo(126);
    expect(ys[0]).toBeCloseTo(18);
    expect(ys[3]).toBeCloseTo(102);
  });

  it('insets an L-shaped room and refuses a too-large inset', () => {
    const L = [
      { x: 0, y: 0 },
      { x: 200, y: 0 },
      { x: 200, y: 100 },
      { x: 100, y: 100 },
      { x: 100, y: 200 },
      { x: 0, y: 200 },
    ];
    const inner = offsetPolygon(L, 20)!;
    expect(inner).toHaveLength(6);
    // 160x60 + 60x100 (two arms of the inset L).
    expect(polygonArea(inner)).toBeCloseTo(160 * 60 + 60 * 100);
    expect(offsetPolygon(L, 60)).toBeNull();
    expect(offsetPolygon(rect(30, 30), 18)).toBeNull();
  });

  it('ignores collinear points on the room outline', () => {
    const pts = [{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 80 }, { x: 0, y: 80 }];
    expect(simplifyPolygon(pts)).toHaveLength(4);
    expect(offsetPolygon(pts, 10)).toHaveLength(4);
  });

  it('raises the centre by the tray depth', () => {
    const t = trayLayout(ROOM, 96, { inset: 18, rise: 12, sides: 'vertical', recess: true })!;
    const f = trayField(t);
    expect(f.at({ x: 5, y: 5 })).toBe(96);
    expect(f.at({ x: 96, y: 72 })).toBe(108);
    // Not recessed: the centre stays at the ceiling height and the band drops.
    const d = trayLayout(ROOM, 96, { inset: 18, rise: 12, sides: 'vertical', recess: false })!;
    expect(d.bandY).toBe(84);
    expect(d.topY).toBe(96);
  });

  it('builds 45° sloped sides between the band and the top', () => {
    const t = trayLayout(ROOM, 96, { inset: 18, rise: 12, sides: 'sloped', recess: true })!;
    expect(t.sloped).toBe(true);
    expect(polygonArea(t.top)).toBeCloseTo((192 - 60) * (144 - 60));
    const f = trayField(t);
    expect(f.at({ x: 96, y: 18 })).toBeCloseTo(96);
    expect(f.at({ x: 96, y: 24 })).toBeCloseTo(102);
    expect(f.at({ x: 96, y: 30 })).toBeCloseTo(108);
    expect(f.at({ x: 96, y: 72 })).toBeCloseTo(108);
    // Surface: band + top + four 45° sides.
    const area = liftedArea(liftTriangles(ROOM, [], f));
    const band = 192 * 144 - 156 * 108;
    const top = 132 * 84;
    const sides = (156 * 108 - 132 * 84) * Math.SQRT2;
    expect(area).toBeCloseTo(band + top + sides, 2);
  });

  it('falls back to vertical sides when the room is too narrow to slope', () => {
    const t = trayLayout(rect(80, 70), 96, { inset: 18, rise: 20, sides: 'sloped', recess: true })!;
    expect(t.sloped).toBe(false);
  });
});

describe('coffered ceilings', () => {
  it('counts the coffers in the grid', () => {
    expect(cofferGrid(144, 192, 48)).toEqual({ nu: 3, nv: 4, count: 12 });
    expect(cofferGrid(150, 100, 48)).toEqual({ nu: 3, nv: 2, count: 6 });
    expect(cofferGrid(30, 30, 48).count).toBe(1);
  });

  it('lays out the beams inside the perimeter beam', () => {
    const f = roomFrame(ROOM, 'auto'); // u along x (192), v along y (144)
    const c = cofferLayout(ROOM, [], f, 48, 6);
    expect(c.nu).toBe(4);
    expect(c.nv).toBe(3);
    expect(c.count).toBe(12);
    // Two continuous beams along x, three beams along y each cut in three by them.
    const alongX = c.beams.filter((b) => Math.abs(b.a.y - b.b.y) < 1e-6);
    const alongY = c.beams.filter((b) => Math.abs(b.a.x - b.b.x) < 1e-6);
    expect(alongX).toHaveLength(2);
    expect(alongY).toHaveLength(9);
    for (const b of alongX) {
      expect(Math.min(b.a.x, b.b.x)).toBeCloseTo(6);
      expect(Math.max(b.a.x, b.b.x)).toBeCloseTo(186);
    }
    expect(alongX.map((b) => b.a.y).sort((a, b) => a - b)).toEqual([48, 96]);
  });

  it('finds where a line runs inside a polygon with holes', () => {
    const iv = lineIntervals(ROOM, [rect(20, 20, 50, 60)], { p: { x: 0, y: 70 }, d: { x: 1, y: 0 } });
    expect(iv).toHaveLength(2);
    expect(iv[0][0]).toBeCloseTo(0);
    expect(iv[0][1]).toBeCloseTo(50);
    expect(iv[1][0]).toBeCloseTo(70);
    expect(iv[1][1]).toBeCloseTo(192);
  });
});

describe('roof-following cathedral', () => {
  it('follows the lower of two roof planes and never drops below the walls', () => {
    // A gable over the room: ridge along x at y = 72, rising 6/12 from both long walls (heights above the floor).
    const k = 0.5;
    const outline = (y0: number, y1: number): Vec2[] => rect(240, y1 - y0, -24, y0);
    const north = { outline: outline(-24, 72), c: 100 - k * 0, g: { x: 0, y: k } };
    const south = { outline: outline(72, 168), c: 100 + k * 144, g: { x: 0, y: -k } };
    const f = roofField([north, south], 96);
    expect(f.at({ x: 50, y: 0 })).toBeCloseTo(100);
    expect(f.at({ x: 50, y: 72 })).toBeCloseTo(136);
    expect(f.at({ x: 50, y: 144 })).toBeCloseTo(100);
    const low = roofField([{ ...north, c: 80 }], 96);
    expect(low.at({ x: 50, y: 10 })).toBeCloseTo(96);
    expect(low.at({ x: 50, y: 60 })).toBeCloseTo(110);
  });

  it('keeps a vault under the roof: its own slope until it meets the roof, then the roof', () => {
    const f = roomFrame(ROOM, 'auto');
    // A 3/12 roof underside rising from 100" at y = 0 across the room (heights above the floor).
    const roof = { outline: rect(240, 192, -24, -24), c: 100, g: { x: 0, y: 0.25 } };
    const own = vaultedPiece(f, 96, 6, false);
    const v = envelopeField([own, roof], 96);
    // The vault (6/12 from 96" at y = 0) meets the 3/12 roof where 96 + y/2 = 100 + y/4: y = 16.
    expect(v.at({ x: 50, y: 8 })).toBeCloseTo(100);
    expect(v.at({ x: 50, y: 0 })).toBeCloseTo(96);
    expect(v.at({ x: 50, y: 100 })).toBeCloseTo(125);
    const tris = liftTriangles(ROOM, [], v);
    expect(maxHeight(tris, 96)).toBeCloseTo(136);
    // Every triangle is planar on the capped field.
    for (const t of tris) {
      const c = { x: (t.p[0].x + t.p[1].x + t.p[2].x) / 3, y: (t.p[0].y + t.p[1].y + t.p[2].y) / 3 };
      const mean = (t.h[0] + t.h[1] + t.h[2]) / 3;
      expect(v.at(c)).toBeCloseTo(mean, 6);
    }
    // The high wall rises only to the roof's underside, never through it.
    const high = fieldProfile({ x: -3, y: 147 }, { x: 195, y: 147 }, 6, -6, 204, v);
    expect(Math.max(...high.map((p) => p.y))).toBeCloseTo(100 + 0.25 * 150);
  });

  it('builds a plain cathedral from two planes, with the ridge and wall creases', () => {
    const f = roomFrame(ROOM, 'auto');
    const c = envelopeField(cathedralPieces(f, 96, 6), 96);
    expect(c.at({ x: 10, y: 72 })).toBeCloseTo(132);
    expect(c.at({ x: 10, y: 36 })).toBeCloseTo(114);
    expect(c.at({ x: 10, y: -10 })).toBeCloseTo(96);
    // A flat floor structure above at 120" caps it.
    const capped = envelopeField([...cathedralPieces(f, 96, 6), { outline: rect(300, 300, -50, -50), c: 120, g: { x: 0, y: 0 } }], 96);
    expect(maxHeight(liftTriangles(ROOM, [], capped), 96)).toBeCloseTo(120);
    expect(capped.at({ x: 10, y: 36 })).toBeCloseTo(114);
  });
});

describe('wall top profiles', () => {
  it('raises a gable end wall to a cathedral ceiling', () => {
    const f = roomFrame(ROOM, 'auto');
    const field = cathedralField(f, 96, 6);
    // The left end wall, running down the screen at x = -3 (6" thick).
    const prof = fieldProfile({ x: -3, y: -3 }, { x: -3, y: 147 }, 6, -3, 153, field);
    expect(profileAt(prof, 3)).toBeCloseTo(96);
    expect(profileAt(prof, 75)).toBeCloseTo(132);
    expect(profileAt(prof, 39)).toBeCloseTo(114);
    expect(Math.max(...prof.map((p) => p.y))).toBeCloseTo(132);
  });

  it('keeps an eave wall flat and raises the high wall of a vault', () => {
    const f = roomFrame(ROOM, 'auto');
    const v = vaultedField(f, 96, 6, false);
    const eave = fieldProfile({ x: -3, y: -3 }, { x: 195, y: -3 }, 6, -6, 204, v);
    expect(Math.max(...eave.map((p) => p.y))).toBeCloseTo(96);
    const high = fieldProfile({ x: -3, y: 147 }, { x: 195, y: 147 }, 6, -6, 204, v);
    // The high wall reaches the ceiling over its outer face (hidden above the ceiling inside).
    expect(Math.min(...high.map((p) => p.y))).toBeCloseTo(96 + 0.5 * 150);
  });

  it('merges profiles by keeping the higher top', () => {
    const a = [
      { s: 0, y: 100 },
      { s: 100, y: 100 },
    ];
    const b = [
      { s: 0, y: 80 },
      { s: 100, y: 120 },
    ];
    const m = mergeProfiles(a, b);
    expect(profileAt(m, 0)).toBeCloseTo(100);
    expect(profileAt(m, 50)).toBeCloseTo(100);
    expect(profileAt(m, 75)).toBeCloseTo(110);
    expect(profileAt(m, 100)).toBeCloseTo(120);
  });
});

describe('ceiling settings', () => {
  it('fills defaults and clamps values', () => {
    const s: CeilingSpec = { type: 'tray', trayInset: -5, pitch: 99 };
    sanitizeSpec(s);
    expect(s.trayInset).toBe(1);
    expect(s.pitch).toBe(24);
    expect(s.trayRise).toBe(12);
    expect(s.cofferSpacing).toBe(48);
    expect(s.beamWidth).toBe(6);
    expect(s.beamDepth).toBe(6);
    expect(s.direction).toBe('auto');
    const bad = { type: 'dome' } as unknown as CeilingSpec;
    sanitizeSpec(bad);
    expect(bad.type).toBe('flat');
    expect(fullSpec(undefined).adjustWalls).toBe(true);
  });

  it('follows the roof by default (Flat Ceiling Over This Room unchecked)', () => {
    expect(fullSpec({ type: 'cathedral' }).followRoof).toBe(true);
    const own: CeilingSpec = { type: 'cathedral', followRoof: false };
    sanitizeSpec(own);
    expect(own.followRoof).toBe(false);
    const roof: CeilingSpec = { type: 'cathedral', followRoof: true };
    sanitizeSpec(roof);
    expect('followRoof' in roof).toBe(false);
  });
});
