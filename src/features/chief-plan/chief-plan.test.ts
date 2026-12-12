import fs from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { Raycaster, Vector3, type Mesh } from 'three';
import type { App } from '../../core/app';
import { buildScene, disposeTree } from '../../core/build3d';
import { DrawingBuilder } from '../../core/drawing';
import { catalog, drawers } from '../../core/registry';
import { loadAllRegistries } from '../../core/ui/ui-test-env';
import { add, dot, perp, scale, sub } from '../../core/geometry';
import { PlanStore, pointOnWall } from '../../core/model';
import { EYE_HEIGHT, View3D } from '../../core/view3d';
import { stairInfo } from '../stairs/heights';
import { stairwellFor } from '../stairs/stairwell';
import { importChiefPlan } from './import';
import { parseChiefPlan } from './parser';

// ---------------------------------------------------------------------------
// Synthetic Chief Architect .plan binary builder for portable unit tests

function concatBytes(...parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((n, p) => n + p.length, 0);
  const out = new Uint8Array(total);
  let off = 0;
  for (const p of parts) {
    out.set(p, off);
    off += p.length;
  }
  return out;
}

function u16(v: number): Uint8Array {
  const b = new Uint8Array(2);
  new DataView(b.buffer).setUint16(0, v, true);
  return b;
}

function u32(v: number): Uint8Array {
  const b = new Uint8Array(4);
  new DataView(b.buffer).setUint32(0, v, true);
  return b;
}

function f64(v: number): Uint8Array {
  const b = new Uint8Array(8);
  new DataView(b.buffer).setFloat64(0, v, true);
  return b;
}

function lstr(s: string): Uint8Array {
  const b = new Uint8Array(4 + s.length + 1);
  new DataView(b.buffer).setUint32(0, s.length, true);
  for (let i = 0; i < s.length; i++) b[4 + i] = s.charCodeAt(i);
  b[4 + s.length] = 0;
  return b;
}

function chunk(type: number, payload: Uint8Array): Uint8Array {
  // Header is 0xCD 0xAB + u16 type + u32 (payload.length + 4) + payload
  return concatBytes(new Uint8Array([0xcd, 0xab]), u16(type), u32(payload.length + 4), payload);
}

function objWithId(id: number, c: Uint8Array): Uint8Array {
  return concatBytes(u32(id), u32(0), c);
}

function makeWallTypeChunk(objId: number, name: string, cumThicknesses: number[], stride = 133): Uint8Array {
  const layerCount = cumThicknesses.length + 1;
  const body = new Uint8Array(55 + layerCount * stride);
  const dv = new DataView(body.buffer);
  dv.setUint32(0, layerCount, true);
  cumThicknesses.forEach((t, k) => {
    dv.setFloat64(4 + (k + 1) * stride, t, true);
  });
  return objWithId(objId, chunk(215, concatBytes(lstr(name), body)));
}

function makeWallChunk(
  x1: number,
  y1: number,
  dx: number,
  dy: number,
  length: number,
  wallTypeId: number,
  openings: Uint8Array[] = [],
): Uint8Array {
  const linePayload = new Uint8Array(89);
  const ldv = new DataView(linePayload.buffer);
  ldv.setFloat64(42, x1, true);
  ldv.setFloat64(50, y1, true);
  ldv.setFloat64(58, dx, true);
  ldv.setFloat64(66, dy, true);
  ldv.setFloat64(74, length, true);

  const pre93 = concatBytes(new Uint8Array(10), new Uint8Array([1]), u32(wallTypeId), u32(0), new Uint8Array(16));
  const surf = chunk(93, new Uint8Array(16));
  return chunk(6, concatBytes(new Uint8Array(32), chunk(31, linePayload), pre93, surf, ...openings));
}

function makeOpeningChunk(
  type: 9 | 10,
  offset: number,
  width: number,
  height: number,
  top: number,
  label: string,
  version = 3810,
): Uint8Array {
  const dh = version >= 3500 ? 26 : 20;
  const pad = new Uint8Array(100);
  const mid = new Uint8Array(dh - 16);
  const payload = concatBytes(pad, f64(offset), f64(width), mid, f64(height), f64(top), new Uint8Array(16), lstr(label));
  return chunk(type, payload);
}

function makeBoxChunk(
  type: 15 | 123,
  x: number,
  y: number,
  dirX: number,
  dirY: number,
  depth: number,
  width: number,
  height: number,
  top: number,
  label: string,
  useOldU32Width = false,
): Uint8Array {
  const widthBytes = useOldU32Width ? u32(Math.round(width * 16)) : f64(width);
  const payload = concatBytes(
    new Uint8Array(100),
    f64(x),
    f64(y),
    f64(dirX),
    f64(dirY),
    f64(depth),
    widthBytes,
    f64(height),
    f64(top),
    new Uint8Array(16),
    lstr(label),
  );
  return chunk(type, payload);
}

function makeTextChunk(text: string, x: number, y: number): Uint8Array {
  const hdr = new Uint8Array(64);
  const dv = new DataView(hdr.buffer);
  dv.setFloat64(42, x, true);
  dv.setFloat64(50, y, true);
  return chunk(25, concatBytes(hdr, new Uint8Array(8), lstr(text)));
}

function makeRoomChunk(name: string, cx: number, cy: number, ceilingHeight: number): Uint8Array {
  const pre = new Uint8Array(42);
  const geom = concatBytes(f64(120), f64(120), f64(cx), f64(cy));
  const ceilPad = new Uint8Array(80);
  return chunk(23, concatBytes(pre, lstr(name), geom, ceilPad, f64(ceilingHeight)));
}

function makeSyntheticPlan(version: number, floorChunks: Uint8Array[], extraRootChunks: Uint8Array[] = []): Uint8Array {
  const fakePng = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const meta =
    version < 3800
      ? concatBytes(u32(2), lstr('First Save Product:'), lstr('Chief Architect Premier X12'), lstr('First Save Build:'), lstr('22.3.0.55x64'))
      : concatBytes(u32(1), u32(8), new Uint8Array([0xf6, 0x33, 0x06, 0xbe, 0xb1, 0x5e, 0xd0, 0x0e, 0x00]));
  return concatBytes(
    new Uint8Array([0x01, 0xca]),
    u32(version),
    u32(fakePng.length),
    fakePng,
    meta,
    ...extraRootChunks,
    ...floorChunks,
  );
}

function rectangle(x: number, y: number, width: number, length: number): Uint8Array {
  const edge = (a: number, b: number, dx: number, dy: number, len: number) => {
    const e = new Uint8Array(114);
    e.set(u16(31));
    e[23] = 254;
    e.set(concatBytes(...[a, b, dx, dy, len].map(f64)), 44);
    return e;
  };
  return concatBytes(u32(4), edge(x, y, 0, 1, length), edge(x, y + length, 1, 0, width),
    edge(x + width, y + length, 0, -1, length), edge(x + width, y, -1, 0, width));
}

function roofChunk(placed: boolean, pitch = 8) {
  const baseline = new Uint8Array(140);
  baseline.set([254, 255, 255, 255, 255], 4);
  baseline.set(concatBytes(...[8, 0, 0, 1, 180].map(f64)), 25);
  baseline.set(f64(115), 25 + 56);
  baseline.set(u32(1), 25 + 64);
  baseline.set(f64(Math.atan(pitch / 12)), 25 + 68);
  const outline = placed ? concatBytes(rectangle(0, 0, 120, 180), rectangle(40, 50, 10, 20)) : new Uint8Array();
  return chunk(50, concatBytes(outline, baseline, chunk(93, new Uint8Array(16))));
}

function stairChunk(treads = 8) {
  const axis = new Uint8Array(100);
  axis[4] = 254;
  axis.set(concatBytes(...[35, 90, 1, 0, 80].map(f64), new Uint8Array([1]), u32(4), u16(8)), 25);
  const dims = new Uint8Array(224);
  dims.set(concatBytes(f64(42), f64(58), f64(2)), 17);
  dims.set(concatBytes(f64(10), u16(treads), f64(7)), 17 + 149 - 8);
  return chunk(46, concatBytes(axis, chunk(93, new Uint8Array(8)), dims));
}

type LandingCase = 'closed' | 'door' | 'window' | 'side-exit' | 'outside' | 'siding' | 'closet' | 'void';

function stairRoom(up: boolean, down: boolean, options: { singleFloor?: boolean; reversed?: boolean; landing?: LandingCase } = {}) {
  const { singleFloor, reversed, landing } = options;
  const walls = concatBytes(makeWallChunk(0, 0, 1, 0, 48, 1), makeWallChunk(48, 0, 0, 1, 150, 1),
    makeWallChunk(48, 150, -1, 0, 48, 1), makeWallChunk(0, 150, 0, -1, 150, 1));
  const header = (z: number) => concatBytes(new Uint8Array(287), f64(z), new Uint8Array(1), f64(108));
  const mark = (text: string, y: number) => {
    const c = makeTextChunk(text, 24, y);
    c.set(u32(-55), 42);
    return c;
  };
  const main = chunk(30, concatBytes(header(0), walls,
    ...(up ? [mark('UP', reversed ? 130 : 20)] : []), ...(down ? [mark('DN', reversed ? 20 : 130)] : [])));
  // The landing is offset slightly from the stair. Its far wall runs past
  // both side walls, in the opposite direction to the near wall.
  const door = (offset: number) => makeOpeningChunk(9, offset, 36, 80, 80, 'Door', 2994);
  const upperWalls = !landing ? walls : concatBytes(
    makeWallChunk(0.5, 145, 1, 0, 50, 1, landing === 'door' ? [door(23.5)] : []),
    makeWallChunk(0.5, 145, 0, 1, 74, 1, landing === 'side-exit' ? [door(37)] : []),
    makeWallChunk(50.5, 145, 0, 1, 74, 1),
    makeWallChunk(96, 219, -1, 0, 144, 2, landing === 'window' ? [makeOpeningChunk(10, 72, 36, 48, 80, 'Window', 2994)] : []),
    ...(landing === 'outside' ? [] : [makeWallChunk(-48, 219, 0, 1, 120, 1),
      makeWallChunk(-48, 339, 1, 0, 144, 1), makeWallChunk(96, 339, 0, -1, 120, 1)]),
    ...(landing === 'closet' ? [makeRoomChunk('Closet', 24, 180, 108)] : []),
    ...(landing === 'void' ? [makeRoomChunk('Open Below', 24, 262, 108)] : []),
  );
  const upper = chunk(30, concatBytes(header(120), upperWalls));
  const farType = makeWallTypeChunk(2, landing === 'siding' ? 'Siding-6' : 'Interior-6', [0.5, 6, 6.5]);
  return makeSyntheticPlan(2994, singleFloor ? [main] : [main, upper], [roofChunk(false), farType]);
}

function verifyScene(app: App): void {
  const d = app.store.data;
  const scene = buildScene(app);
  try {
    expect(scene.failed).toEqual([]);
    expect(scene.root.children.length).toBeGreaterThan(0);
    scene.root.updateMatrixWorld();
    const rendered = new Set<string>();
    scene.root.traverse(obj => {
      if (!obj.matrixWorld.elements.every(Number.isFinite)) throw new Error('Invalid 3D position');
      const ref = obj.userData.ref;
      if (ref?.type !== 'roofPlane' && ref?.type !== 'stair') return;
      const positions = (obj as Mesh).geometry?.getAttribute('position');
      if (!positions?.count) return;
      if (!positions.array.every(Number.isFinite)) throw new Error('Invalid 3D geometry');
      rendered.add(ref.id);
    });
    for (const item of [...(d.roofPlanes ?? []), ...(d.stairs ?? [])]) expect(rendered.has(item.id), item.id).toBe(true);
    // Exercise the walkthrough's actual floor and collision queries without
    // constructing a WebGL renderer. Cross the last step and both openings.
    const walk: View3D = Object.assign(Object.create(View3D.prototype), { app, blockers: scene.blockers, surfaces: scene.surfaces });
    for (const stair of d.stairs ?? []) {
      const passages = d.openings.filter(o => o.id.startsWith(`${stair.id}-passage-`));
      if (passages.length !== 2) continue;
      const forward = { x: Math.sin(stair.rotation), y: -Math.cos(stair.rotation) };
      const top = add(stair, scale(forward, stair.tread * (stair.risers! - 1)));
      const elevation = app.store.levelAbove(stair.levelId)!.elevation;
      const offsets = passages.map(o => {
        const delta = sub(pointOnWall(app.store.wall(o.wallId)!, o.offset), top);
        expect(dot(delta, perp(forward))).toBeCloseTo(0);
        return dot(delta, forward);
      });
      const end = Math.max(...offsets) + 12;
      const start = add(top, scale(forward, -24));
      const ray = new Raycaster(new Vector3(start.x, elevation + EYE_HEIGHT, start.y),
        new Vector3(forward.x, 0, forward.y), 0, end + 24);
      expect(ray.intersectObject(scene.root).map(hit => hit.object.userData.ref?.type)).toEqual([]);
      let feet = elevation - 3 * stairInfo(d, stair).L.rH;
      for (let at = -24; at < end; at++) {
        const p = add(top, scale(forward, at));
        feet = walk.groundBelow(p, feet);
        expect(walk.blockedAt(p.x, p.y, feet, feet + EYE_HEIGHT), `Blocked ${at} inches from stair exit`).toBe(false);
        if (at > 0) expect(feet, `Landing height at ${at}`).toBeCloseTo(elevation);
      }
    }
  } finally {
    disposeTree(scene.root);
  }
}

// ---------------------------------------------------------------------------
// Portable unit tests

describe('Chief Architect .plan importer', () => {
  beforeAll(loadAllRegistries, 30000);

  it('rejects non-Chief files and truncated files with clear messages', () => {
    expect(() => parseChiefPlan(new Uint8Array([0x7b, 0x7d]))).toThrow(/too small/i);
    expect(() => parseChiefPlan(new Uint8Array(32))).toThrow(/Chief Architect/i);
    const trunc = concatBytes(new Uint8Array([0x01, 0xca]), u32(2994), u32(5000), new Uint8Array(16));
    expect(() => parseChiefPlan(trunc)).toThrow(/truncated/i);
    const twoFloors = makeSyntheticPlan(2994, [chunk(30, new Uint8Array(24)), chunk(30, new Uint8Array(24))]);
    expect(() => importChiefPlan(twoFloors.subarray(0, -8))).toThrow(/truncated/i);
    expect(() => importChiefPlan(makeSyntheticPlan(2994, []))).toThrow(/no readable floors/i);
  });

  it('imports a synthetic X17 room with wall types, doors, windows, cabinets, fixtures, and rooms', () => {
    const wtExt = makeWallTypeChunk(37, 'Siding-6', [0.5, 0.51, 0.9475, 6.4475, 6.9475], 260);
    const wtInt = makeWallTypeChunk(103, 'Interior-4', [0.5, 4.0, 4.5], 260);

    // 200" x 140" room in Chief coordinates (Y-up): (0,0)->(200,0)->(200,140)->(0,140)->(0,0)
    const door = makeOpeningChunk(9, 100, 36, 80, 80, 'Door E21', 3810);
    const win = makeOpeningChunk(10, 70, 48, 48, 84, 'Double Hung', 3810);
    const wBottom = makeWallChunk(0, 0, 1, 0, 200, 37, [door]);
    const wRight = makeWallChunk(200, 0, 0, 1, 140, 37, [win]);
    const wTop = makeWallChunk(200, 140, -1, 0, 200, 37);
    const wLeft = makeWallChunk(0, 140, 0, -1, 140, 37);
    const wDiv = makeWallChunk(100, 0, 0, 1, 140, 103);

    // Cabinet against top wall (y=136.5) facing down (dirY=-1)
    const cab = makeBoxChunk(15, 50, 136.5, 0, -1, 24, 30, 36, 36, 'Base Cabinet', false);
    // Upper wall cabinet at elevation 54" (top=90, h=36)
    const wallCab = makeBoxChunk(15, 50, 136.5, 0, -1, 12, 30, 36, 90, 'Wall Cabinet', false);
    // Refrigerator against bottom wall (y=3.5) facing up (dirY=+1)
    const fridge = makeBoxChunk(123, 150, 3.5, 0, 1, 27, 36, 70, 70, 'Double Door Refrigerator', false);
    const room = makeRoomChunk('Kitchen', 50, 70, 109.125);
    const label = makeTextChunk('Study', 150, 70);

    const floor = chunk(30, concatBytes(new Uint8Array(16), wBottom, wRight, wTop, wLeft, wDiv, cab, wallCab, fridge, room, label));
    const bin = makeSyntheticPlan(3810, [floor], [wtExt, wtInt]);

    const { plan, summary } = importChiefPlan(bin);
    expect(summary.version).toBe(3810);
    expect(summary.levels).toBe(1);
    expect(summary.walls).toBe(5);
    expect(summary.doors).toBe(1);
    expect(summary.windows).toBe(1);
    expect(summary.cabinets).toBe(2);
    expect(summary.fixtures).toBe(1);
    expect(summary.rooms).toBe(2);
    const siding = plan.wallTypes!.find(w => w.id === plan.walls[0].typeId)!;
    expect(siding.layers.map(l => l.thickness)).toEqual([0.5, 0.01, 0.4375, 5.5, 0.5]);
    expect(plan.walls[0].thickness).toBeCloseTo(6.9475, 6);

    // Ceiling height decoded from room
    expect(plan.levels[0].height).toBeCloseTo(109.125, 3);

    // Y-axis flipped: Chief y=140 -> Open Architect y=-140
    const ys = plan.walls.flatMap((w) => [w.a.y, w.b.y]);
    expect(Math.min(...ys)).toBeCloseTo(-140, 2);
    expect(Math.max(...ys)).toBeCloseTo(0, 2);

    // Window sill = top (84) - height (48) = 36"
    const importedWin = plan.openings.find((o) => o.kind === 'window')!;
    expect(importedWin.width).toBe(48);
    expect(importedWin.height).toBe(48);
    expect(importedWin.sill).toBe(36);

    // Base cabinet center shifted forward by depth/2 = 12" in facing direction (Chief y: 136.5 - 12 = 124.5 -> OA y = -124.5)
    // Facing down on screen in OA => rotation = 0
    const importedBase = plan.objects.find((o) => o.depth === 24 && o.width === 30)!;
    expect(importedBase.x).toBeCloseTo(50, 2);
    expect(importedBase.y).toBeCloseTo(-124.5, 2);
    expect(importedBase.rotation).toBeCloseTo(0, 3);
    expect(importedBase.elevation).toBe(0);

    // Wall cabinet sits at elevation 54"
    const importedWallCab = plan.objects.find((o) => o.depth === 12 && o.width === 30)!;
    expect(importedWallCab.elevation).toBe(54);

    // Refrigerator facing up on screen => rotation = PI (or -PI)
    const importedFridge = plan.objects.find((o) => o.width === 36 && o.depth === 27)!;
    expect(Math.abs(importedFridge.rotation)).toBeCloseTo(Math.PI, 3);
    expect(importedFridge.y).toBeCloseTo(-(3.5 + 13.5), 2);

    // Plan normalizes cleanly in PlanStore and detects both closed rooms
    const store = new PlanStore();
    store.load(plan);
    expect(store.rooms(plan.levels[0].id).length).toBe(2);
  });

  it('imports legacy X11/X12 uint32-1/16th-inch cabinet widths and dh=20 openings', () => {
    const wt = makeWallTypeChunk(34, 'Siding-6', [0.5, 0.51, 0.9475, 6.4475, 6.9475], 133);
    const garageDoor = makeOpeningChunk(9, 120, 216, 96, 96, 'Garage Door CHD05', 2994);
    const wall = makeWallChunk(0, 0, 1, 0, 240, 34, [garageDoor]);
    const oldCab = makeBoxChunk(15, 60, 20, 0, 1, 24, 21, 36, 36, 'Base Cabinet', true);
    const floor = chunk(30, concatBytes(new Uint8Array(16), wall, oldCab));
    const bin = makeSyntheticPlan(2994, [floor], [wt]);

    const { plan, summary } = importChiefPlan(bin);
    expect(summary.product).toBe('Chief Architect Premier X12');
    expect(summary.doors).toBe(1);
    expect(plan.openings[0].width).toBe(216);
    expect(plan.openings[0].height).toBe(96);
    expect(plan.openings[0].style).toBe('door-garage-16');
    expect(summary.cabinets).toBe(1);
    expect(plan.objects[0].width).toBeCloseTo(21, 3);
  });

  it.each([true, false])('keeps the correct host after a crossing splits a wall, host first = %s', (first) => {
    const door = makeOpeningChunk(9, 200, 108, 80, 80, 'Sliding Patio Door');
    const host = makeWallChunk(0, 0, 1, 0, 300, 1, [door]);
    const crossing = makeWallChunk(120, -70, 0, 1, 140, 1);
    const floor = chunk(30, first ? concatBytes(host, crossing) : concatBytes(crossing, host));
    const { plan } = importChiefPlan(makeSyntheticPlan(3810, [floor]));
    const store = new PlanStore();
    store.load(plan);
    const op = store.data.openings[0];
    expect(op).toMatchObject({ style: 'door-sliding-3', width: 108 });
    const wall = store.data.walls.find(w => w.id === op.wallId)!;
    expect(wall.a.x + op.offset).toBeCloseTo(200);
    expect(wall.b.x).toBe(300);
  });

  it('retains X12 floor elevations, fractional device positions and chained dimensions', () => {
    const header = (z: number, height: number) => concatBytes(new Uint8Array(287), f64(z), new Uint8Array(1), f64(height));
    const fan = chunk(21, concatBytes(new Uint8Array(215), f64(12.345), f64(45.625), lstr('Classic Ceiling Fan'), lstr('Fans & Exhaust')));
    const dim = new Uint8Array(438 + 3 * 126);
    dim.set(f64(100), 351);
    dim.set(f64(17), 375);
    dim.set(f64(42), 383);
    dim.set(u32(3), 434);
    [0, 40, 100].forEach((s, i) => dim.set(concatBytes(f64(s), f64(10)), 438 + 126 * i));
    const first = chunk(30, concatBytes(header(0, 111), fan));
    const second = chunk(30, concatBytes(header(117.25, 96), chunk(24, dim), chunk(24, dim.slice(0, 600))));
    const { plan, summary } = importChiefPlan(makeSyntheticPlan(2994, [first, second]));
    expect(plan.levels[1]).toMatchObject({ height: 96, floorThickness: 6.25, elevation: 117.25 });
    expect(plan.objects[0]).toMatchObject({ x: 12.345, y: -45.625, catalogId: 'el-fan-light' });
    expect(plan.dimensions).toHaveLength(1);
    expect(plan.dimensions![0]).toMatchObject({ levelId: 'L2', a: { x: 17, y: -32 }, b: { x: 117, y: -32 }, mid: [{ x: 57, y: -32 }], offset: -10 });
    expect(summary.skipped).toContainEqual(expect.objectContaining({ type: 'Dimensions', count: 1 }));
  });

  it('reads X12 door handing, base molding, CAD points and an indexed wall type', () => {
    const door = new Uint8Array(697);
    door.set(concatBytes(f64(30), f64(30), u32(0), f64(80), f64(80)), 229);
    door[624] = 1;
    door.set(u32(0x7ffe7ffe), 628);
    door.set(concatBytes(f64(45), f64(50)), 636);
    const wall = makeWallChunk(0, 0, 1, 0, 100, 35, [chunk(9, door)]);
    wall[8 + 32 + 97] = 4; // nonzero index before the eight reserved bytes
    const molding = chunk(93, concatBytes(new Uint8Array(32), f64(0.625), f64(3.5),
      chunk(122, concatBytes(u32(0), lstr('Default Base Molding')))));
    const marker = chunk(67, concatBytes(new Uint8Array(87), f64(22), f64(9)));
    const type = makeWallTypeChunk(35, 'Interior-8', [0.5, 8, 8.5]);
    const { plan } = importChiefPlan(makeSyntheticPlan(2994, [chunk(30, concatBytes(wall, molding, marker))], [type]));
    expect(plan.walls[0].thickness).toBe(8.5);
    expect(plan.openings[0]).toMatchObject({ hingeAtB: true, swingRight: true, openAngle: 45, openPct: 50 });
    expect(plan.settings.moldings).toMatchObject({ baseHeight: 3.5, baseWidth: 0.625 });
    expect(plan.cadShapes).toMatchObject([{ kind: 'point', pts: [{ x: 22, y: -9 }] }]);
  });

  it('closes short centerline gaps without moving a door or extending across an intentional gap', () => {
    const wall = makeWallChunk(2, 0, 1, 0, 98, 1, [makeOpeningChunk(9, 40, 30, 80, 80, 'Door')]);
    const floor = chunk(30, concatBytes(wall, makeWallChunk(0, 0, 0, 1, 80, 1),
      makeWallChunk(0, 80, 1, 0, 100, 1), makeWallChunk(100, 80, 0, -1, 80, 1),
      makeWallChunk(-12, 0, 0, 1, 80, 1)));
    const { plan } = importChiefPlan(makeSyntheticPlan(3810, [floor]));
    const store = new PlanStore();
    store.load(plan);
    expect(store.rooms('L1')).toHaveLength(1);
    expect(store.data.walls[0].a.x).toBe(0);
    expect(store.data.openings[0].offset).toBeCloseTo(42);
  });

  it('reports openings resized to fit the imported level', () => {
    const wall = makeWallChunk(0, 0, 1, 0, 120, 1, [makeOpeningChunk(9, 60, 36, 120, 120, 'Door')]);
    const { plan, summary } = importChiefPlan(makeSyntheticPlan(3810, [chunk(30, wall)]));
    expect(plan.openings[0].height).toBeLessThanOrEqual(plan.levels[0].height);
    expect(summary.warnings.join(' ')).toContain('adjusted to fit');
  });

  it('reads placed roofs, cutouts, flights and landings without generating duplicates', () => {
    const landing = chunk(47, concatBytes(rectangle(115, 69, 42, 42), new Uint8Array(1), f64(65), new Uint8Array(18)));
    const floor = chunk(30, concatBytes(roofChunk(true), stairChunk(), landing));
    const { plan, summary } = importChiefPlan(makeSyntheticPlan(2994, [floor], [roofChunk(false, 6), stairChunk()]));
    expect(summary).toMatchObject({ roofPlanes: 1, stairFlights: 1, landings: 1, rebuiltRoofPlanes: 0, rebuiltStairs: 0 });
    expect(plan.settings.roofPitch).toBe(6);
    expect(plan.roofPlanes![0]).toMatchObject({ pitch: 8, baseHeight: 115, baseB: { x: 8, y: -180 }, up: { x: 1 }, auto: false });
    expect(plan.stairs![0]).toMatchObject({ type: 'straight', x: 35, y: -90, rotation: Math.PI / 2, risers: 9, width: 42, tread: 10, bottom: 2, rise: 63 });
    expect(plan.stairs![1]).toMatchObject({ type: 'landing', x: 136, y: -90, width: 42, length: 42, rise: 65 });
    const s = new PlanStore();
    s.load(plan);
    s.load(JSON.parse(JSON.stringify(s.data)));
    expect(s.data.roofPlanes![0].holes).toHaveLength(1);
    expect(s.data.stairs).toHaveLength(2);
  });

  it('does not create objects from defaults, invalid flight counts, or an unclosed roof', () => {
    const roof = roofChunk(true);
    roof.set(f64(5), 8 + 4 + 44);
    const floor = chunk(30, concatBytes(stairChunk(7), roof));
    const { plan, summary } = importChiefPlan(makeSyntheticPlan(2994, [floor], [roofChunk(false), stairChunk()]));
    expect(plan.stairs).toHaveLength(0);
    expect(plan.roofPlanes).toHaveLength(0);
    expect(summary.skipped.map(k => k.type)).toEqual(['Stair flights', 'Roof planes']);
  });

  it('reconstructs a marked stair between floors and roofs the footprint once', () => {
    const { plan, summary } = importChiefPlan(stairRoom(true, true));
    expect(summary.rebuiltStairs).toBe(1);
    expect(summary.rebuiltRoofPlanes).toBeGreaterThan(0);
    expect(summary.roofPlanes).toBe(0);
    expect(summary.warnings.join(' ')).toContain('wall crosses');
    expect(plan.roofPlanes!.every(p => p.auto && p.pitch === 8)).toBe(true);
    const s = new PlanStore();
    s.load(plan);
    s.load(JSON.parse(JSON.stringify(s.data)));
    const stair = s.data.stairs![0];
    expect(stair).toMatchObject({ levelId: 'L1', risers: 16, width: 43.5, tread: 10, reconstructed: true });
    expect(stairInfo(s.data, stair).h).toMatchObject({ rise: 120, reachesAbove: true });
    expect(stairwellFor(s.data, s.data.levels[1]).holes).toHaveLength(1);
    expect(s.data.roofPlanes).toHaveLength(summary.rebuiltRoofPlanes);
  });

  it('keeps a reversed stair ending on the other edge of the upstairs room', () => {
    const { plan } = importChiefPlan(stairRoom(true, true, { reversed: true }));
    expect(plan.stairs).toHaveLength(1);
    expect(Math.cos(plan.stairs![0].rotation)).toBeCloseTo(-1);
  });

  it('requires paired stair marks, a matching enclosure and an upper level', () => {
    for (const buf of [stairRoom(false, true), stairRoom(true, false), stairRoom(true, true, { singleFloor: true })]) {
      expect(importChiefPlan(buf).plan.stairs).toHaveLength(0);
    }
  });

  it('keeps two aligned, walkable passages across an enclosed landing after reload', () => {
    const { plan, summary } = importChiefPlan(stairRoom(true, true, { landing: 'closed' }));
    expect(summary).toMatchObject({ stairOpenings: 2, rebuiltStairs: 1, openings: 0 });
    expect(summary.warnings.join(' ')).not.toContain('wall crosses');
    const store = new PlanStore();
    store.load(plan);
    store.load(JSON.parse(JSON.stringify(store.data)));
    const openings = store.openingsOn('L2');
    expect(openings).toHaveLength(2);
    expect(store.rooms('L2')).toHaveLength(2);
    expect(store.openingsOn('L1')).toHaveLength(0);
    for (const o of openings) expect(o).toMatchObject({ kind: 'opening', width: 38, height: 84, sill: 0 });
    expect(openings.map(o => pointOnWall(store.wall(o.wallId)!, o.offset))).toEqual([{ x: 24, y: -145 }, { x: 24, y: -219 }]);
    verifyScene({ store, prefs: { get: () => undefined }, isLayerVisible3d: () => true } as unknown as App);
  });

  it('uses an existing door without cutting a duplicate or resizing it', () => {
    const { plan, summary } = importChiefPlan(stairRoom(true, true, { landing: 'door' }));
    expect(summary.stairOpenings).toBe(1);
    expect(plan.openings).toMatchObject([{ kind: 'door', width: 36, offset: 23.5 }, { kind: 'opening', width: 36, offset: 72 }]);
  });

  it.each(['window', 'side-exit', 'outside', 'siding', 'closet', 'void'] as const)('preserves both walls for an ambiguous landing (%s)', landing => {
    const { plan, summary } = importChiefPlan(stairRoom(true, true, { landing }));
    expect(summary.rebuiltStairs).toBe(1);
    expect(summary.stairOpenings).toBe(0);
    expect(plan.openings).toHaveLength(landing === 'window' || landing === 'side-exit' ? 1 : 0);
    expect(summary.warnings.join(' ')).toContain('wall crosses');
  });

  // Opt-in for local drawings. Never include customer plans in the repository.
  const native = process.env.CHIEF_STRUCTURE_SAMPLE;
  it.runIf(native)('builds native roof planes, cutouts and stairs from a separate reference plan', () => {
    const { plan, summary } = importChiefPlan(fs.readFileSync(native!));
    expect(summary.roofPlanes).toBeGreaterThan(0);
    expect(summary.stairFlights).toBeGreaterThan(0);
    expect(summary.rebuiltRoofPlanes + summary.rebuiltStairs).toBe(0);
    const store = new PlanStore();
    store.load(plan);
    store.load(JSON.parse(JSON.stringify(store.data)));
    const d = store.data;
    expect(d.roofPlanes).toHaveLength(summary.roofPlanes);
    for (const plane of d.roofPlanes!) {
      expect(plane.holes ?? []).toEqual(plane.cutouts ?? []);
      expect(plane.auto).toBe(false);
    }
    expect(d.stairs).toHaveLength(summary.stairFlights + summary.landings);
    verifyScene({ store, prefs: { get: () => undefined }, isLayerVisible3d: () => true } as unknown as App);
  }, 30000);

  const sample = process.env.CHIEF_PLAN_SAMPLE;
  it.runIf(sample)('round-trips a local plan through the full model, drawing and 3D builders', () => {
    const buf = fs.readFileSync(sample!);
    if (/\.layout$/i.test(sample!)) {
      expect(() => importChiefPlan(buf)).toThrow(/\.layout/i);
      return;
    }
    const parsed = parseChiefPlan(buf);
    const { plan, summary } = importChiefPlan(buf);
    const store = new PlanStore();
    store.load(plan);
    store.load(JSON.parse(JSON.stringify(store.data)));
    const d = store.data;
    const walls = parsed.floors.flatMap(f => f.walls);
    expect(d.levels).toHaveLength(summary.levels);
    expect(d.roofPlanes).toHaveLength(summary.roofPlanes + summary.rebuiltRoofPlanes);
    expect(d.stairs).toHaveLength(summary.stairFlights + summary.landings + summary.rebuiltStairs);
    expect(summary.roofPlanes).toBe(parsed.floors.flatMap(f => f.roofs).length);
    expect(summary.stairFlights + summary.landings).toBe(parsed.floors.flatMap(f => f.stairs).length);
    for (const s of d.stairs ?? []) {
      if (s.reconstructed) expect(stairInfo(d, s).h.reachesAbove).toBe(true);
    }
    expect(summary.walls).toBe(walls.length);
    expect(d.openings).toHaveLength(walls.flatMap(w => w.openings).length + summary.stairOpenings);
    expect(d.objects).toHaveLength(summary.cabinets + summary.fixtures + summary.electrical);
    expect(d.dimensions).toHaveLength(summary.dimensions);
    expect(d.cadShapes).toHaveLength(summary.lines);
    expect(d.annotations).toHaveLength(summary.notes);
    expect(d.roomTags).toHaveLength(summary.rooms);
    expect(d.roomTags.map(t => t.name)).toEqual(plan.roomTags.map(t => t.name));
    expect(d.objects.every(o => catalog.get(o.catalogId))).toBe(true);
    const app = { store, prefs: { get: () => undefined }, isLayerVisible3d: () => true } as unknown as App;
    for (const op of d.openings) {
      expect(d.walls.some(w => w.id === op.wallId)).toBe(true);
      const orig = plan.openings.find(o => o.id === op.id)!;
      expect(op.offset).toBeCloseTo(orig.offset, 3);
      expect([op.width, op.height, op.sill]).toEqual([orig.width, orig.height, orig.sill]);
    }
    let images = 0;
    for (const level of d.levels) {
      const drawing = new DrawingBuilder();
      for (const dr of drawers.sorted()) {
        if (dr.id !== 'layer-locks') dr.draw(app, drawing, level, { print: true, ghost: false, zoom: 1 });
      }
      expect(drawing.prims.length).toBeGreaterThan(0);
      images += drawing.prims.filter(p => p.k === 'image').length;
    }
    expect(images).toBe(d.textures.length);
    verifyScene(app);
  }, 30000);
});
