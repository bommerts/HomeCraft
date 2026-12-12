import fs from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { buildScene, disposeTree } from '../../core/build3d';
import { DrawingBuilder } from '../../core/drawing';
import { catalog, drawers } from '../../core/registry';
import { loadAllRegistries } from '../../core/ui/ui-test-env';
import { PlanStore } from '../../core/model';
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

  // Opt-in for local drawings. Never include customer plans in the repository.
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
    expect(d.roofPlanes).toHaveLength(0);
    expect(summary.walls).toBe(walls.length);
    expect(d.openings).toHaveLength(walls.flatMap(w => w.openings).length);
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
    const scene = buildScene(app);
    try {
      expect(scene.failed).toEqual([]);
      expect(scene.root.children.length).toBeGreaterThan(0);
      scene.root.updateMatrixWorld();
      scene.root.traverse(obj => {
        if (!obj.matrixWorld.elements.every(Number.isFinite)) throw new Error('Invalid 3D position');
      });
    } finally {
      disposeTree(scene.root);
    }
  }, 30000);
});
