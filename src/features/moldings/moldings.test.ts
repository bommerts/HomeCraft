import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, newId, PlanStore, type PlanData } from '../../core/model';
import { registerCatalogItem, registerRoomType, registerWallKind } from '../../core/registry';
import { ROOM_TYPE_DEFS } from '../room-types/defs';
import { itemOutline, itemReference, orderQuantity, roomMoldings } from './plan';
import { polylineLength, polylineNormals, polylineRuns, rectanglePath } from './polyline-geom';
import { PROFILES, sizedExtent, sizedOutline } from './profiles';
import { freeIntervals, moldingRuns, runsLength, CASING } from './runs';
import { builtinTypeInfo, effectiveMoldings, legacyToList, MOLDING_DEFAULTS, type MoldingItem } from './settings';
import { mitreVectors, sweepRuns } from './sweep';
import { coveringBand } from './wallcover';

for (const t of ROOM_TYPE_DEFS) registerRoomType({ id: t.id, label: t.label, kind: t.kind });
registerWallKind({ id: 'divider', label: 'Room Divider', hostsOpenings: false, snapsObjects: false, exterior: false });
registerCatalogItem({
  id: 'test-base-cabinet',
  name: 'Base Cabinet 36"',
  category: 'Cabinets/Base',
  width: 36,
  depth: 24,
  height: 34.5,
  symbol: () => {},
  model: (_o, kit) => kit.group(),
});

const rect = (w: number, h: number): Vec2[] => [
  { x: 0, y: 0 },
  { x: w, y: 0 },
  { x: w, y: h },
  { x: 0, y: h },
];

function polyArea(pts: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

function segmentsCross(a: Vec2, b: Vec2, c: Vec2, d: Vec2): boolean {
  const o = (p: Vec2, q: Vec2, r: Vec2): number => (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
  return o(a, b, c) * o(a, b, d) < -1e-12 && o(c, d, a) * o(c, d, b) < -1e-12;
}

describe('profiles', () => {
  it('are simple counter-clockwise outlines against the wall', () => {
    for (const p of PROFILES) {
      expect(polyArea(p.pts), p.id).toBeGreaterThan(0);
      expect(Math.min(...p.pts.map((q) => q.x)), p.id).toBeCloseTo(0, 6);
      const n = p.pts.length;
      for (let i = 0; i < n; i++)
        for (let j = i + 2; j < n; j++) {
          if (i === 0 && j === n - 1) continue;
          expect(segmentsCross(p.pts[i], p.pts[(i + 1) % n], p.pts[j], p.pts[(j + 1) % n]), `${p.id} edges ${i}/${j}`).toBe(false);
        }
      const ext = sizedExtent(p, p.size);
      if (p.kind === 'crown') {
        expect(ext.y1).toBeCloseTo(0, 6);
        expect(ext.y0).toBeCloseTo(-p.size, 6);
      } else {
        expect(ext.y0).toBeCloseTo(0, 6);
        expect(ext.y1).toBeCloseTo(p.size, 6);
      }
      expect(ext.depth).toBeCloseTo(p.depth, 6);
    }
  });

  it('stretch base to a height and scale crown uniformly', () => {
    const base = PROFILES.find((p) => p.id === 'base-colonial')!;
    expect(sizedExtent(base, 7).y1).toBeCloseTo(7, 6);
    expect(sizedExtent(base, 7).depth).toBeCloseTo(base.depth, 6);
    const crown = PROFILES.find((p) => p.id === 'crown-classic')!;
    const big = sizedOutline(crown, crown.size * 2);
    expect(Math.max(...big.map((q) => q.x))).toBeCloseTo(crown.depth * 2, 6);
  });
});

describe('molding runs', () => {
  it('a room without gaps is one closed loop', () => {
    const runs = moldingRuns(rect(148, 120), [{ gaps: [] }, { gaps: [] }, { gaps: [] }, { gaps: [] }]);
    expect(runs).toHaveLength(1);
    expect(runs[0].closed).toBe(true);
    expect(runsLength(runs)).toBeCloseTo(2 * (148 + 120), 6);
  });

  it('a door gap opens the loop into one run that turns every corner', () => {
    // Door 32" wide centred 40" along the bottom edge (edge 0), with casing.
    const gap: [number, number] = [40 - 16 - CASING, 40 + 16 + CASING];
    const runs = moldingRuns(rect(148, 120), [{ gaps: [gap] }, { gaps: [] }, { gaps: [] }, { gaps: [] }]);
    expect(runs).toHaveLength(1);
    const r = runs[0];
    expect(r.closed).toBe(false);
    // Starts at the casing, runs round three corners and four walls, and ends at the other casing.
    expect(r.pts[0]).toEqual({ x: gap[1], y: 0 });
    expect(r.pts[r.pts.length - 1]).toEqual({ x: gap[0], y: 0 });
    expect(r.pts).toHaveLength(6);
    expect(runsLength(runs)).toBeCloseTo(2 * (148 + 120) - (gap[1] - gap[0]), 6);
    // Inward normals: up into the room along the bottom edge.
    expect(r.normals[0].x).toBeCloseTo(0, 9);
    expect(r.normals[0].y).toBeCloseTo(1, 9);
  });

  it('skipped edges and gaps split runs; slivers by a corner are dropped', () => {
    const runs = moldingRuns(rect(100, 100), [{ gaps: [[0.3, 50]] }, { skip: true, gaps: [] }, { gaps: [] }, { gaps: [] }]);
    // Edge 0 keeps [50, 100] (the 0.3" sliver goes); edge 1 is skipped: two runs.
    expect(runs).toHaveLength(2);
    expect(runsLength(runs)).toBeCloseTo(50 + 100 + 100, 6);
    expect(freeIntervals(100, [[10, 20], [15, 30], [99.5, 120]])).toEqual([
      [0, 10],
      [30, 99.5],
    ]);
  });

  it('mitres corners along the bisector', () => {
    const runs = moldingRuns(rect(100, 80), [{ gaps: [] }, { gaps: [] }, { gaps: [] }, { gaps: [] }]);
    const m = mitreVectors(runs[0]);
    // Corner (0,0) between the left wall (normal +x) and bottom wall (normal +y).
    expect(m[0].x).toBeCloseTo(1, 9);
    expect(m[0].y).toBeCloseTo(1, 9);
  });
});

describe('sweeping profiles', () => {
  it('builds a closed loop inside the room with outward-facing caps on open runs', () => {
    const base = PROFILES.find((p) => p.id === 'base-colonial')!;
    const loop = moldingRuns(rect(148, 120), [{ gaps: [] }, { gaps: [] }, { gaps: [] }, { gaps: [] }]);
    const geo = sweepRuns(loop, base.pts, 0)!;
    geo.computeBoundingBox();
    const bb = geo.boundingBox!;
    expect(bb.min.x).toBeCloseTo(0, 6);
    expect(bb.max.x).toBeCloseTo(148, 6);
    expect(bb.min.y).toBeCloseTo(0, 6);
    expect(bb.max.y).toBeCloseTo(base.size, 6);
    expect(geo.getAttribute('normal').count).toBe(geo.getAttribute('position').count);
    const open = moldingRuns(rect(148, 120), [{ gaps: [[20, 60]] }, { gaps: [] }, { gaps: [] }, { gaps: [] }]);
    const g2 = sweepRuns(open, base.pts, 96)!;
    // Two end caps of (n - 2) triangles each on top of the swept sides.
    const sides = base.pts.length * 2 * (open[0].pts.length - 1);
    expect(g2.getAttribute('position').count / 3).toBe(sides + 2 * (base.pts.length - 2));
    // Front faces look along their normals.
    const pos = g2.getAttribute('position');
    const nrm = g2.getAttribute('normal');
    const a = new THREE.Vector3();
    const b = new THREE.Vector3();
    const c = new THREE.Vector3();
    const n = new THREE.Vector3();
    for (let i = 0; i < pos.count; i += 3) {
      a.fromBufferAttribute(pos, i);
      b.fromBufferAttribute(pos, i + 1);
      c.fromBufferAttribute(pos, i + 2);
      n.fromBufferAttribute(nrm, i).add(new THREE.Vector3().fromBufferAttribute(nrm, i + 1)).add(new THREE.Vector3().fromBufferAttribute(nrm, i + 2));
      const g = new THREE.Vector3().crossVectors(b.clone().sub(a), c.clone().sub(a));
      expect(g.dot(n)).toBeGreaterThanOrEqual(0);
    }
  });
});

describe('room moldings in a plan', () => {
  function plan(): PlanData {
    const d = emptyPlan();
    const pts = rect(240, 168);
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    return d;
  }
  const load = (d: PlanData): PlanStore => {
    const s = new PlanStore();
    s.load(d);
    return s;
  };

  it('breaks the base at a door, and the chair rail at a window it crosses', () => {
    const d = plan();
    const bottom = d.walls.find((w) => w.a.y === 0 && w.b.y === 0)!;
    const top = d.walls.find((w) => w.a.y === 168 && w.b.y === 168)!;
    d.openings.push({ id: newId('o'), wallId: bottom.id, kind: 'door', offset: 60, width: 32, height: 80, sill: 0 });
    d.openings.push({ id: newId('o'), wallId: top.id, kind: 'window', offset: 120, width: 48, height: 48, sill: 30 });
    d.roomTags.push({ id: 'din', levelId: 'L1', at: { x: 120, y: 84 }, type: 'dining' });
    const store = load(d);
    const room = store.rooms('L1')[0];
    const ms = roomMoldings(store, room);
    const base = ms.find((m) => m.type === 'base')!;
    const chair = ms.find((m) => m.type === 'chair')!;
    const crown = ms.find((m) => m.type === 'crown')!;
    const perimeter = 2 * (234 + 162);
    // Base: broken only at the door (32" + two casings).
    expect(base.runs).toHaveLength(1);
    expect(base.length).toBeCloseTo(perimeter - (32 + 2 * CASING), 6);
    // Chair rail at 34": broken at the door and at the window (48" + casings).
    expect(chair.runs).toHaveLength(2);
    expect(chair.length).toBeCloseTo(perimeter - (32 + 2 * CASING) - (48 + 2 * CASING), 6);
    // Crown at the ceiling clears both: one closed loop.
    expect(crown.runs).toHaveLength(1);
    expect(crown.runs[0].closed).toBe(true);
    expect(crown.y).toBe(96);
  });

  it('skips base behind cabinets and along dividers; none in exterior rooms', () => {
    const d = plan();
    // A 36" base cabinet against the bottom wall's inside face (y = 3).
    d.objects.push({ id: 'cab', levelId: 'L1', catalogId: 'test-base-cabinet', x: 100, y: 3 + 12, rotation: Math.PI, width: 36, depth: 24, height: 34.5, elevation: 0 });
    d.roomTags.push({ id: 'k', levelId: 'L1', at: { x: 120, y: 84 }, type: 'kitchen' });
    let store = load(d);
    let base = roomMoldings(store, store.rooms('L1')[0]).find((m) => m.type === 'base')!;
    expect(base.length).toBeCloseTo(2 * (234 + 162) - 36, 6);
    // Make the room a deck: no moldings at all.
    d.roomTags[0].type = 'deck';
    store = load(d);
    expect(roomMoldings(store, store.rooms('L1')[0])).toHaveLength(0);
    // Split with a divider: each half's base skips the divider.
    const d2 = plan();
    addWall(d2, 'L1', { x: 120, y: 0 }, { x: 120, y: 168 }, 2, 96, { kind: 'divider' });
    store = load(d2);
    const halves = store.rooms('L1');
    expect(halves).toHaveLength(2);
    base = roomMoldings(store, halves[0]).find((m) => m.type === 'base')!;
    expect(base.runs).toHaveLength(1);
    expect(base.runs[0].closed).toBe(false);
  });

  it('wraps a wall stub standing in the room, around its free end and not into the wall it joins', () => {
    const d = plan();
    // A 4" stub from the left wall 8' into the room, with a 32" door in it.
    const stub = addWall(d, 'L1', { x: 0, y: 72 }, { x: 96, y: 72 }, 4, 96);
    d.openings.push({ id: newId('o'), wallId: stub.id, kind: 'door', offset: 60, width: 32, height: 80, sill: 0 });
    const store = load(d);
    const rooms = store.rooms('L1');
    expect(rooms).toHaveLength(1);
    const base = roomMoldings(store, rooms[0]).find((m) => m.type === 'base')!;
    // The room's own loop, plus the stub: two faces of 93" (from the wall face at x = 3 to x = 96) and its 4" end, less the door on both faces.
    const stubLength = 2 * 93 + 4 - 2 * (32 + 2 * CASING);
    expect(base.length).toBeCloseTo(2 * (234 + 162) + stubLength, 6);
    expect(base.runs.filter((r) => r.closed)).toHaveLength(1);
    // The stub's run starts at the joined wall's face, not inside it.
    const open = base.runs.filter((r) => !r.closed);
    expect(open.some((r) => Math.abs(r.pts[0].x - 3) < 1e-6)).toBe(true);
  });

  it('resolves moldings from the floor defaults, the room type and the room', () => {
    const types = (list: MoldingItem[]): string[] => list.map((m) => `${m.type}:${m.profile}`);
    const living = effectiveMoldings(undefined, builtinTypeInfo('living', 'interior'), MOLDING_DEFAULTS);
    expect(types(living)).toEqual(['base:base-colonial', 'crown:crown-classic']);
    const dining = effectiveMoldings(undefined, builtinTypeInfo('dining', 'interior'), MOLDING_DEFAULTS);
    expect(dining.find((m) => m.type === 'chair')?.vOffset).toBe(34);
    const closet = effectiveMoldings(undefined, builtinTypeInfo('closet', 'interior'), MOLDING_DEFAULTS);
    expect(types(closet)).toEqual(['base:base-colonial']);
    // The room's own list (Use Floor Default unchecked): base plus shoe, a built-up crown.
    const own: MoldingItem[] = [
      { profile: 'base-square', type: 'base', height: 5.5 },
      { profile: 'base-shoe', type: 'base', height: 0.75, hOffset: 0.75 },
      { profile: 'crown-cove', type: 'crown', height: 3.5, vOffset: 0 },
      { profile: 'board-1x4', type: 'crown', height: 3.5, vOffset: 3.5 },
    ];
    const mine = effectiveMoldings({ moldingList: own }, builtinTypeInfo('closet', 'interior'), MOLDING_DEFAULTS);
    expect(types(mine)).toEqual(['base:base-square', 'base:base-shoe', 'crown:crown-cove', 'crown:board-1x4']);
    // Open below: crown only by default; exterior rooms: none.
    expect(types(effectiveMoldings(undefined, builtinTypeInfo('open-below', 'open-below'), MOLDING_DEFAULTS))).toEqual(['crown:crown-classic']);
    expect(effectiveMoldings(undefined, builtinTypeInfo('deck', 'exterior'), MOLDING_DEFAULTS)).toEqual([]);
    // A room type with its own list.
    const typed = effectiveMoldings(undefined, { trim: 'utility', chairRail: false, moldings: [{ profile: 'base-ranch', type: 'base', height: 3.25 }] }, MOLDING_DEFAULTS);
    expect(types(typed)).toEqual(['base:base-ranch']);
  });

  it('migrates per-slot settings of earlier versions to a list', () => {
    const byType = effectiveMoldings(undefined, builtinTypeInfo('dining', 'interior'), MOLDING_DEFAULTS);
    const list = legacyToList({ base: null, chairRail: { profile: 'chair-rail', height: 36 } }, byType, MOLDING_DEFAULTS);
    expect(list.map((m) => m.type)).toEqual(['chair', 'crown']);
    expect(list[0].vOffset).toBe(36);
    expect(list[0].height).toBe(2.5);
  });

  it('stacks moldings: a shoe in front of the base, crown offsets down from the ceiling', () => {
    const shoe = itemOutline({ profile: 'base-shoe', type: 'base', height: 0.75, hOffset: 0.75 });
    expect(Math.min(...shoe.map((q) => q.x))).toBeCloseTo(0.75, 6);
    expect(Math.min(...shoe.map((q) => q.y))).toBeCloseTo(0, 6);
    // A board used as crown hangs from its reference.
    const board = itemOutline({ profile: 'board-1x4', type: 'crown', height: 3.5 });
    expect(Math.max(...board.map((q) => q.y))).toBeCloseTo(0, 6);
    expect(Math.min(...board.map((q) => q.y))).toBeCloseTo(-3.5, 6);
    expect(itemReference({ profile: 'board-1x4', type: 'crown', height: 3.5, vOffset: 3.5 }, 0, 96)).toBe(92.5);
    expect(itemReference({ profile: 'chair-rail', type: 'chair', height: 2.5, vOffset: 34 }, -6, 96)).toBe(28);
  });

  it('follows a sunken floor', () => {
    const d = plan();
    d.roomTags.push({ id: 'k', levelId: 'L1', at: { x: 120, y: 84 }, type: 'living', floorOffset: -12 });
    const store = load(d);
    const ms = roomMoldings(store, store.rooms('L1')[0]);
    expect(ms.find((m) => m.type === 'base')!.y).toBe(-12);
    expect(ms.find((m) => m.type === 'crown')!.y).toBe(96);
  });

  it('orders with 10% waste in 16-foot sticks', () => {
    expect(orderQuantity(100 * 12)).toEqual({ lf: 110, sticks: 7 });
  });
});

describe('molding polylines', () => {
  it('a rectangle drawn either way keeps its profiles inside', () => {
    const pts = rectanglePath({ x: 100, y: 50 }, { x: 0, y: 0 });
    const n = polylineNormals({ pts, closed: true });
    // Bottom edge (y = 0 on screen top) of the rectangle: profile toward +y (inside).
    expect(n[0].y).toBeCloseTo(1, 9);
    const reversed = polylineNormals({ pts: pts.slice().reverse(), closed: true });
    expect(reversed.every((v, i) => Math.abs(v.x) + Math.abs(v.y) > 0.99 && i >= 0)).toBe(true);
    // Every normal of the reversed path still points inside.
    const rev = pts.slice().reverse();
    rev.forEach((a, i) => {
      const b = rev[(i + 1) % rev.length];
      const mid = { x: (a.x + b.x) / 2 + reversed[i].x, y: (a.y + b.y) / 2 + reversed[i].y };
      expect(mid.x > 0 && mid.x < 100 && mid.y > 0 && mid.y < 50).toBe(true);
    });
    expect(polylineLength({ pts, closed: true })).toBeCloseTo(300, 9);
  });

  it('skipped edges split a closed polyline into one open run', () => {
    const pts = rectanglePath({ x: 0, y: 0 }, { x: 100, y: 50 });
    const runs = polylineRuns({ pts, closed: true, skip: [2] });
    expect(runs).toHaveLength(1);
    expect(runs[0].closed).toBe(false);
    expect(runsLength(runs)).toBeCloseTo(200, 9);
    expect(polylineRuns({ pts, closed: true, flip: true })[0].normals[0].y).toBeCloseTo(-1, 9);
  });
});

describe('wall coverings', () => {
  it('bands run from the floor or to the ceiling', () => {
    expect(coveringBand({ material: 'x', bottom: 0, height: 36 }, 96)).toEqual({ y0: 0, y1: 36 });
    expect(coveringBand({ material: 'x', bottom: 6, toCeiling: 12 }, 96)).toEqual({ y0: 6, y1: 84 });
    expect(coveringBand({ material: 'x', bottom: 100, height: 4 }, 96)).toBeNull();
  });
});
