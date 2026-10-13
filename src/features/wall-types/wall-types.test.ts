// Wall types: thickness sums, exterior detection and layer orientation,
// automatic types, hand thickness edits, pony bands, plan clipping and estimates.

import { describe, expect, it } from 'vitest';
import { add, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, mergeCollinearWalls, PlanStore, samplePlan, type PlanData, type Wall } from '../../core/model';
import { addSplitWall } from '../../core/tee-fixtures';
import '../walls/index';
import '../rooms/index';
import './hooks';
import { clipBand, gapsOf, lineInPolygon, solidPieces } from './clip';
import { estimateWallLayers } from './estimate';
import { defaultWallTypes } from './library';
import { exteriorSign, findType, layerBands, levelRegions, levelRooms, newPony, ponyBand, typeThickness, wallPosition } from './logic';
import { subtractIntervals } from './pony3d';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** A 20' x 15' room (drawn counter-clockwise or clockwise) split by an interior wall at x = 120. */
function roomPlan(clockwise = false): PlanData {
  const d = emptyPlan();
  const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
  if (clockwise) pts.reverse();
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  addWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 96);
  return d;
}

function load(d: PlanData): PlanStore {
  const store = new PlanStore();
  store.load(JSON.parse(JSON.stringify(d)));
  return store;
}

const isInteriorWall = (w: Wall): boolean => Math.abs(w.a.x - 120) < 0.5 && Math.abs(w.b.x - 120) < 0.5;

/** Does the wall's exterior face point away from the building's centre? */
function exteriorFacesOut(w: Wall, center: Vec2 = P(120, 90)): boolean {
  const n = perp(norm(sub(w.b, w.a)));
  const ext = scale(n, exteriorSign(w));
  const mid = scale(add(w.a, w.b), 0.5);
  return dot(ext, sub(mid, center)) > 0;
}

describe('wall type thickness', () => {
  it('is the sum of the layers', () => {
    const lib = defaultWallTypes();
    const t = (id: string): number => typeThickness(lib.find((x) => x.id === id)!);
    expect(t('siding-6')).toBeCloseTo(0.75 + 7 / 16 + 5.5 + 0.5, 6);
    expect(t('interior-4')).toBeCloseTo(4.5, 6);
    expect(t('interior-6')).toBeCloseTo(6.5, 6);
    expect(t('foundation-8')).toBeCloseTo(8, 6);
    expect(t('brick-10')).toBeCloseTo(10.5625, 6);
  });

  it('library types have their main layer on the framing or structure', () => {
    for (const t of defaultWallTypes()) {
      expect(t.main).toBeGreaterThanOrEqual(0);
      expect(t.main).toBeLessThan(t.layers.length);
      if (t.layers.some((l) => l.role === 'framing')) expect(t.layers[t.main].role).toBe('framing');
    }
  });

  it('places layers across the wall from the exterior face to the interior face', () => {
    const t = defaultWallTypes().find((x) => x.id === 'siding-6')!;
    const T = typeThickness(t);
    const bands = layerBands({ thickness: T }, t);
    expect(bands[0].o0).toBeCloseTo(T / 2, 6);
    expect(bands[bands.length - 1].o1).toBeCloseTo(-T / 2, 6);
    const rev = layerBands({ thickness: T, reverseLayers: true }, t);
    expect(rev[0].o0).toBeCloseTo(-T / 2, 6);
    for (let i = 1; i < bands.length; i++) expect(bands[i].o0).toBeCloseTo(bands[i - 1].o1, 9);
  });
});

describe('typing walls by location', () => {
  it('gives the rectangle exterior siding walls and the dividing wall an interior type', () => {
    const store = load(roomPlan());
    const d = store.data;
    expect(d.wallTypes?.length).toBeGreaterThan(5);
    for (const w of d.walls) {
      if (isInteriorWall(w)) {
        expect(w.typeId).toBe('interior-4');
        expect(w.thickness).toBeCloseTo(4.5, 6);
      } else {
        expect(w.typeId).toBe('siding-6');
        expect(w.thickness).toBeCloseTo(7.1875, 6);
      }
    }
    expect(d.settings.exteriorWallThickness).toBeCloseTo(7.1875, 6);
  });

  it('detects which side of a wall faces outside', () => {
    const store = load(roomPlan());
    const d = store.data;
    const regions = levelRegions(d, 'L1');
    expect(regions.length).toBe(2);
    for (const w of d.walls) {
      const pos = wallPosition(w, regions);
      if (isInteriorWall(w)) expect(pos).toEqual({ position: 'interior', outside: null });
      else {
        expect(pos.position).toBe('exterior');
        const n = perp(norm(sub(w.b, w.a)));
        const outward = pos.outside === 'left' ? n : scale(n, -1);
        expect(dot(outward, sub(scale(add(w.a, w.b), 0.5), P(120, 90)))).toBeGreaterThan(0);
      }
    }
  });

  it('types a whole wall exterior when any stretch of it is, with siding on its longest outside stretch', () => {
    // A 40' x 30' house whose right wall stays whole where a garage tees into it (Chief): outside, garage, outside.
    const d = emptyPlan();
    const wall = (id: string, a: Vec2, b: Vec2): Wall => ({ id, levelId: 'L1', a, b, thickness: 6, height: 96 });
    d.walls = [
      wall('top', P(0, 0), P(480, 0)),
      wall('right', P(480, 0), P(480, 360)),
      wall('bottom', P(480, 360), P(0, 360)),
      wall('left', P(0, 360), P(0, 0)),
      wall('gTop', P(480, 72), P(720, 72)),
      wall('gEnd', P(720, 72), P(720, 312)),
      wall('gBottom', P(720, 312), P(480, 312)),
    ];
    const store = load(d);
    const right = store.wall('right')!;
    // It runs +y: its left side (-x) faces the house, its right side the outside and the garage.
    const rooms = levelRooms(store.data, 'L1');
    expect(rooms.stretches.get('right')!.map((st) => [st.s0, st.s1])).toEqual([
      [0, 72],
      [72, 312],
      [312, 360],
    ]);
    expect(wallPosition(right, rooms.regions, rooms.stretches.get('right'))).toEqual({ position: 'exterior', outside: 'right' });
    // Its midpoint lies between the house and the garage, where it would have been interior.
    expect(wallPosition(right, rooms.regions).position).toBe('interior');
    expect(right).toMatchObject({ typeId: 'siding-6', extSide: 'right', reverseLayers: true });
    expect(right.thickness).toBeCloseTo(7.1875, 6);
  });

  it('lets pieces typed by position merge whatever type their position gave them, but not a type chosen by hand', () => {
    const d = emptyPlan();
    const pts: [Vec2, Vec2][] = [
      [P(0, 0), P(480, 0)],
      [P(480, 0), P(480, 360)],
      [P(480, 360), P(0, 360)],
      [P(0, 360), P(0, 0)],
      [P(480, 72), P(720, 72)],
      [P(720, 72), P(720, 312)],
      [P(720, 312), P(480, 312)],
    ];
    // The house's right wall split at the garage's T's, as older plans have it.
    for (const [a, b] of pts) addSplitWall(d, 'L1', a, b, 6, 96);
    const plan = load(d).data;
    const pieces = (x: PlanData): Wall[] => x.walls.filter((w) => w.a.x === 480 && w.b.x === 480);
    expect(pieces(plan).map((w) => [w.typeId, w.typeAuto])).toEqual([
      ['siding-6', 'position'],
      ['interior-4', 'position'],
      ['siding-6', 'position'],
    ]);
    const merged = JSON.parse(JSON.stringify(plan)) as PlanData;
    expect(mergeCollinearWalls(merged)).toHaveLength(2);
    expect(pieces(merged).map((w) => [w.a.y, w.b.y])).toEqual([[0, 360]]);
    // The garage's wall typed by hand stays apart.
    const chosen = JSON.parse(JSON.stringify(plan)) as PlanData;
    delete pieces(chosen)[1].typeAuto;
    expect(mergeCollinearWalls(chosen)).toEqual([]);
  });

  it('turns the exterior layer outside whichever way the walls were drawn', () => {
    for (const clockwise of [false, true]) {
      const store = load(roomPlan(clockwise));
      for (const w of store.data.walls) if (!isInteriorWall(w)) expect(exteriorFacesOut(w)).toBe(true);
    }
  });

  it('keeps a manual Reverse Layers until the outside side changes', () => {
    const store = load(roomPlan());
    const target = store.data.walls.find((w) => !isInteriorWall(w))!;
    store.commit((d) => {
      const w = d.walls.find((x) => x.id === target.id)!;
      w.reverseLayers = !w.reverseLayers;
    });
    expect(exteriorFacesOut(store.wall(target.id)!)).toBe(false);
    // Another edit elsewhere leaves it reversed.
    store.commit((d) => (d.walls.find((x) => isInteriorWall(x))!.height = 90));
    expect(exteriorFacesOut(store.wall(target.id)!)).toBe(false);
    store.undo();
    store.undo();
    expect(exteriorFacesOut(store.wall(target.id)!)).toBe(true);
  });

  it('switches an automatic exterior wall to the interior type when a room is added beyond it', () => {
    const store = load(roomPlan());
    const east = () => store.data.walls.find((w) => Math.abs(w.a.x - 240) < 0.5 && Math.abs(w.b.x - 240) < 0.5)!;
    expect(east().typeId).toBe('siding-6');
    store.commit((d) => {
      addWall(d, 'L1', P(240, 0), P(400, 0), 7.1875, 96);
      addWall(d, 'L1', P(400, 0), P(400, 180), 7.1875, 96);
      addWall(d, 'L1', P(400, 180), P(240, 180), 7.1875, 96);
    });
    expect(east().typeId).toBe('interior-4');
    expect(east().thickness).toBeCloseTo(4.5, 6);
  });

  it('gives walls drawn at the interior thickness the interior type even outside', () => {
    const store = load(roomPlan());
    store.commit((d) => addWall(d, 'L1', P(0, 400), P(200, 400), d.settings.interiorWallThickness, 96));
    const w = store.data.walls.find((x) => x.a.y === 400)!;
    expect(w.typeId).toBe('interior-4');
    expect(w.typeAuto).toBe('interior');
  });

  it('opens a v1 plan with its walls at their own thickness', () => {
    // As saved by version 0.1 (no levels, no wall types): 6" outside walls, a 4 1/2" partition.
    const v1 = {
      version: 1,
      walls: [
        { id: 'w1', a: P(0, 0), b: P(240, 0), thickness: 6, height: 96 },
        { id: 'w2', a: P(240, 0), b: P(240, 180), thickness: 6, height: 96 },
        { id: 'w3', a: P(240, 180), b: P(0, 180), thickness: 6, height: 96 },
        { id: 'w4', a: P(0, 180), b: P(0, 0), thickness: 6, height: 96 },
        { id: 'w5', a: P(120, 0), b: P(120, 180), thickness: 4.5, height: 96 },
      ],
      openings: [{ id: 'o1', wallId: 'w1', kind: 'door', offset: 60, width: 36, height: 80, sill: 0 }],
    };
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(v1)));
    const thick = (s: PlanStore): number[] => ['w1', 'w2', 'w3', 'w4', 'w5'].map((id) => s.data.walls.find((w) => w.id === id)!.thickness);
    expect(thick(store)).toEqual([6, 6, 6, 6, 4.5]);
    // Every wall has a type: the outside walls a copy of the siding wall sized to 6".
    expect(store.data.walls.every((w) => !!findType(store.data, w.typeId))).toBe(true);
    const ext = findType(store.data, store.data.walls.find((w) => w.id === 'w1')!.typeId)!;
    expect(typeThickness(ext)).toBeCloseTo(6, 6);
    expect(ext.layers.some((l) => /siding/i.test(l.name))).toBe(true);
    // Edits and a save/load leave them so.
    store.commit((d) => (d.settings.northAngle = 10));
    expect(thick(store)).toEqual([6, 6, 6, 6, 4.5]);
    expect(thick(load(store.data))).toEqual([6, 6, 6, 6, 4.5]);
  });

  it('converts the sample house and survives a save/load round trip', () => {
    const store = load(samplePlan());
    expect(store.data.walls.every((w) => !!findType(store.data, w.typeId))).toBe(true);
    const walls = (s: PlanStore): string => JSON.stringify({ w: s.data.walls, t: s.data.wallTypes, s: s.data.settings });
    const before = walls(store);
    store.load(JSON.parse(JSON.stringify(store.data)));
    expect(walls(store)).toBe(before);
    // Once converted, a plan reloads unchanged.
    const all = JSON.stringify(store.data);
    store.load(JSON.parse(all));
    expect(JSON.stringify(store.data)).toBe(all);
  });
});

describe('thickness edits', () => {
  it('give the wall a copy of its type named after the new thickness', () => {
    const store = load(roomPlan());
    const w0 = store.data.walls.find((w) => !isInteriorWall(w))!;
    store.commit((d) => (d.walls.find((x) => x.id === w0.id)!.thickness = 9.1875));
    const w = store.wall(w0.id)!;
    const t = findType(store.data, w.typeId)!;
    expect(t.id).not.toBe('siding-6');
    expect(t.name).toMatch(/^Siding-6 \(/);
    expect(w.thickness).toBeCloseTo(9.1875, 6);
    expect(t.layers[t.main].thickness).toBeCloseTo(7.5, 6);
    expect(w.typeAuto).toBeUndefined();
    // A second wall set to the same thickness reuses that copy.
    const count = store.data.wallTypes!.length;
    const other = store.data.walls.find((x) => !isInteriorWall(x) && x.id !== w0.id)!;
    store.commit((d) => (d.walls.find((x) => x.id === other.id)!.thickness = 9.1875));
    expect(store.data.wallTypes!.length).toBe(count);
    expect(store.wall(other.id)!.typeId).toBe(t.id);
  });

  it('never makes the main layer thinner than 1/16"', () => {
    const store = load(roomPlan());
    const w0 = store.data.walls.find((w) => isInteriorWall(w))!;
    store.commit((d) => (d.walls.find((x) => x.id === w0.id)!.thickness = 0.5));
    expect(store.wall(w0.id)!.thickness).toBeCloseTo(1 + 1 / 16, 6);
  });

  it('a new wall drawn at a thickness of its own gets a sized copy of the default', () => {
    const store = load(roomPlan());
    store.commit((d) => addWall(d, 'L1', P(0, 400), P(200, 400), 10, 96));
    const w = store.data.walls.find((x) => x.a.y === 400)!;
    expect(w.thickness).toBeCloseTo(10, 6);
    expect(findType(store.data, w.typeId)!.name).toMatch(/^Siding-6/);
  });
});

describe('pony walls', () => {
  it('aligns the lower part at the chosen surfaces', () => {
    const store = load(roomPlan());
    const lib = store.data.wallTypes!;
    const w = { ...store.data.walls.find((x) => !isInteriorWall(x))! };
    const lower = lib.find((t) => t.id === 'brick-10')!;
    const T = w.thickness;
    const TL = typeThickness(lower);
    const s = exteriorSign(w);
    w.pony = { height: 36, lowerTypeId: lower.id };
    // Interior surfaces flush: the brick sticks out past the exterior face.
    let b = ponyBand(w, lower);
    expect(s > 0 ? b.lo : -b.hi).toBeCloseTo(-T / 2, 6);
    expect(b.hi - b.lo).toBeCloseTo(TL, 6);
    w.pony.align = 'exterior';
    b = ponyBand(w, lower);
    expect(s > 0 ? b.hi : -b.lo).toBeCloseTo(T / 2, 6);
  });

  it('aligns main layers (Chief: Main Layer Inside / Outside)', () => {
    const store = load(roomPlan());
    const lib = store.data.wallTypes!;
    const w = { ...store.data.walls.find((x) => !isInteriorWall(x))! };
    const upper = findType(store.data, w.typeId)!;
    const lower = lib.find((t) => t.id === 'stone-8')!;
    const s = exteriorSign(w);
    w.pony = { height: 36, lowerTypeId: lower.id, align: 'main-inside' };
    // Both have 2x6 studs and 1/2" drywall inside: the stone's extra 3/4" projects outside.
    const b = ponyBand(w, lower, upper);
    expect(b.faceAt).toBeCloseTo(w.thickness / 2 + 0.75, 6);
    expect(s > 0 ? b.hi : -b.lo).toBeCloseTo(w.thickness / 2 + 0.75, 6);
    w.pony.align = 'main-outside';
    expect(ponyBand(w, lower, upper).faceAt).toBeCloseTo(w.thickness / 2 + 0.75, 6);
    w.pony.align = 'center';
    expect(ponyBand(w, lower, upper).faceAt).toBeCloseTo(typeThickness(lower) / 2, 6);
  });

  it('starts new pony walls from the Pony Wall Defaults', () => {
    const store = load(roomPlan());
    const d = store.data;
    const ext = d.walls.find((x) => !isInteriorWall(x))!;
    const p = newPony(d, ext);
    expect(p.lowerTypeId).toBe('stone-8');
    expect(p.height).toBe(36);
    expect(p.align).toBe('main-inside');
    expect(p.cap).toBe(true);
    d.settings.ponyDefaults = { height: 48, lowerTypeId: 'brick-10', align: 'interior', cap: false };
    const q = newPony(d, ext);
    expect(q).toEqual({ height: 48, lowerTypeId: 'brick-10' });
    // Interior walls keep their own type below.
    const int = d.walls.find(isInteriorWall)!;
    expect(newPony(d, int).lowerTypeId).toBe(int.typeId);
  });

  it('gives plans the Glass Wall type (a single glass layer)', () => {
    const d = roomPlan();
    d.wallTypes = defaultWallTypes().filter((t) => t.id !== 'glass-wall');
    const store = load(d);
    const g = findType(store.data, 'glass-wall')!;
    expect(g.layers.length).toBe(1);
    expect(g.layers[0].material).toBe('glass-clear');
    store.commit((dd) => addWall(dd, 'L1', P(20, 20), P(80, 20), typeThickness(g), 96, { typeId: 'glass-wall' }));
    const w = store.data.walls.find((x) => x.typeId === 'glass-wall')!;
    expect(w.thickness).toBeCloseTo(0.5, 6);
  });

  it('leaves the lower part solid below a window sill and open through a door', () => {
    expect(subtractIntervals([[0, 36]], [[32, 80]])).toEqual([[0, 32]]);
    expect(subtractIntervals([[0, 36]], [[0, 80]])).toEqual([]);
    expect(subtractIntervals([[0, 36]], [[10, 20]])).toEqual([
      [0, 10],
      [20, 36],
    ]);
  });

  it('keeps a valid lower type and split height', () => {
    const store = load(roomPlan());
    const id = store.data.walls[0].id;
    store.commit((d) => (d.walls.find((x) => x.id === id)!.pony = { height: 500, lowerTypeId: 'nope' }));
    const w = store.wall(id)!;
    expect(w.pony!.lowerTypeId).toBe(w.typeId);
    expect(w.pony!.height).toBe(w.height - 1);
  });
});

describe('plan clipping', () => {
  const square = [P(0, -5), P(100, -5), P(100, 5), P(0, 5)];
  it('finds where a line parallel to the wall runs inside a piece', () => {
    expect(lineInPolygon(square, P(0, 0), P(1, 0), P(0, 1), 2)).toEqual([[0, 100]]);
    expect(lineInPolygon(square, P(0, 0), P(1, 0), P(0, 1), 7)).toEqual([]);
  });
  it('clips a piece to a layer band', () => {
    const band = clipBand(square, P(0, 0), P(0, 1), 1, 3);
    const ys = band.map((p) => p.y);
    expect(Math.min(...ys)).toBeCloseTo(1, 9);
    expect(Math.max(...ys)).toBeCloseTo(3, 9);
  });
  it('leaves door gaps empty', () => {
    const w = { a: P(0, 0), b: P(200, 0), thickness: 6 };
    const outline = { aLeft: P(0, 3), aRight: P(0, -3), bLeft: P(200, 3), bRight: P(200, -3) };
    const pieces = solidPieces(w, outline, gapsOf(200, [{ offset: 100, width: 36 }]));
    expect(pieces.map((p) => [p.s0, p.s1])).toEqual([
      [0, 82],
      [118, 200],
    ]);
  });
});

describe('estimates', () => {
  it('measures siding, sheathing, insulation and drywall net of openings', () => {
    const store = load(roomPlan());
    const d = store.data;
    const south = d.walls.find((w) => Math.abs(w.a.y - 180) < 0.5 && Math.abs(w.b.y - 180) < 0.5 && Math.min(w.a.x, w.b.x) < 1)!;
    store.commit((dd) => dd.openings.push({ id: 'o1', wallId: south.id, kind: 'window', offset: 60, width: 36, height: 48, sill: 36 }));
    const lines = estimateWallLayers(store.data, (w) => store.outline(w.id), (id) => id);
    const by = (code: string) => lines.find((l) => l.code === code);
    const siding = by('siding-siding-lap-gray')!;
    // Measured along the middle of the 3/4" siding: a (240 + T - 3/4) x (180 + T - 3/4) loop, 96" tall, less one window.
    const T = 7.1875 - 0.75;
    const outside = (2 * (240 + T) + 2 * (180 + T)) * 96 - 36 * 48;
    expect(siding.category).toBe('Siding');
    expect(siding.qty).toBeCloseTo(outside / 144, 0);
    expect(by('house-wrap')).toBeTruthy();
    expect(by('wall-insulation-2x6')!.category).toBe('Insulation');
    const drywall = by('drywall-0.5')!;
    expect(drywall.category).toBe('Wallboard');
    expect(drywall.unit).toBe('ea');
    expect(lines.some((l) => /stud/i.test(l.item) && l.category === 'Framing')).toBe(false);
  });
});
