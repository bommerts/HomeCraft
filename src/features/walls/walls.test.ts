// Walls: doors and windows stay put when attached walls move, Lock Start /
// Center / End, Enter Coordinates, curved walls, Polygon Shaped Room, Fix
// Wall Connections, slab footings and No Room Definition.

import { describe, expect, it } from 'vitest';
import { dist, type Vec2 } from '../../core/geometry';
import { addWall, addWallPieces, deleteWall, emptyPlan, newId, PlanStore, splitWall, type PlanData, type Wall } from '../../core/model';
import { DrawingBuilder } from '../../core/drawing';
import { drawers, entityTypes, tools, wallKinds } from '../../core/registry';
import './index';
import { anchorOpenings, moveWallEnd, restoreOpenings } from './anchors';
import { coordInputFor, coordTarget, polarPoint, screenAngle } from './coords';
import { arcPoints, arcThrough, arcWithRadius, curveChain, normalizeCurves, setCurve, wholeCurves } from './curved';
import { isRaked, pastedCurveId, resizedEnds, rotatedEnds, wallAngle } from './data';
import { SLAB_FOOTING, slabFootingDefaults, slabFootingEstimate } from './footing';
import { addRegion, faceRange, quadsArea, rectSpan, regionQuads, regionSurface } from './regions';
import { fixWallConnections, polygonCorners } from './tools';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** Absolute position of an opening's center. */
function openingAt(d: PlanData, id: string): Vec2 {
  const o = d.openings.find((x) => x.id === id)!;
  const w = d.walls.find((x) => x.id === o.wallId)!;
  const L = dist(w.a, w.b);
  return { x: w.a.x + ((w.b.x - w.a.x) / L) * o.offset, y: w.a.y + ((w.b.y - w.a.y) / L) * o.offset };
}

/** A 44' x 20' box divided by an interior wall at x = 408 teeing into its top and bottom walls (whole there); a window in the top wall right of the T. */
function teePlan(): { store: PlanStore; tee: Wall; win: string } {
  const d = emptyPlan();
  const pts = [P(0, 0), P(528, 0), P(528, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  addWall(d, 'L1', P(408, 0), P(408, 240), 4.5, 96);
  const top = d.walls.find((w) => w.a.y === 0 && w.b.y === 0)!;
  const win = newId('o');
  const offset = Math.abs(468 - top.a.x);
  d.openings.push({ id: win, wallId: top.id, kind: 'window', offset, width: 36, height: 48, sill: 36 });
  const store = new PlanStore();
  store.load(JSON.parse(JSON.stringify(d)));
  const tee = store.data.walls.find((w) => w.a.x === 408 && w.b.x === 408)!;
  return { store, tee, win };
}

describe('moving a wall that tees into another', () => {
  it('leaves the doors and windows of the wall it tees into where they are (Chief)', () => {
    const { store, tee, win } = teePlan();
    const before = openingAt(store.data, win);
    expect(before.x).toBeCloseTo(468, 3);
    const t = entityTypes.get('wall')!;
    store.commit((d) => t.translate!(d, tee.id, P(4.5, 0), [{ type: 'wall', id: tee.id }]));
    const after = openingAt(store.data, win);
    expect(after.x).toBeCloseTo(468, 3);
    expect(after.y).toBeCloseTo(0, 3);
    // The tee itself moved.
    expect(store.data.walls.some((w) => w.a.x === 412.5 && w.b.x === 412.5)).toBe(true);
  });

  it('keeps them through a whole drag of corners too', () => {
    const { store, win } = teePlan();
    store.commit((d) => moveWallEnd(d, 'L1', P(408, 0), P(420, 0)));
    expect(openingAt(store.data, win).x).toBeCloseTo(468, 3);
  });

  it('re-measures offsets from absolute positions', () => {
    const d = emptyPlan();
    const w = addWall(d, 'L1', P(0, 0), P(100, 0), 6, 96);
    d.openings.push({ id: 'o1', wallId: w.id, kind: 'door', offset: 60, width: 30, height: 80, sill: 0 });
    const anchors = anchorOpenings(d, [w.id]);
    w.a = P(20, 0);
    restoreOpenings(d, anchors);
    expect(d.openings[0].offset).toBeCloseTo(40, 6);
  });
});

describe('Wall Specification General panel helpers', () => {
  const w = { a: P(0, 0), b: P(100, 0) };
  it("reports Chief's wall angle (counter-clockwise from east, y down on screen)", () => {
    expect(wallAngle(w)).toBe(0);
    expect(wallAngle({ a: P(0, 0), b: P(0, -50) })).toBe(90);
    expect(wallAngle({ a: P(0, 0), b: P(-50, 0) })).toBe(180);
    expect(wallAngle({ a: P(0, 0), b: P(0, 50) })).toBe(270);
  });

  it('resizes about the locked point', () => {
    expect(resizedEnds(w, 120, 'start')).toEqual({ a: P(0, 0), b: P(120, 0) });
    expect(resizedEnds(w, 120, 'end')).toEqual({ a: P(-20, 0), b: P(100, 0) });
    expect(resizedEnds(w, 120, 'center')).toEqual({ a: P(-10, 0), b: P(110, 0) });
  });

  it('turns about the locked point', () => {
    const r = rotatedEnds(w, 90, 'start');
    expect(r.a).toEqual(P(0, 0));
    expect(r.b.x).toBeCloseTo(0, 6);
    expect(r.b.y).toBeCloseTo(-100, 6);
    const c = rotatedEnds(w, 90, 'center');
    expect(c.a.x).toBeCloseTo(50, 6);
    expect(c.a.y).toBeCloseTo(50, 6);
  });

  it('knows a raked wall', () => {
    expect(isRaked({ height: 96 })).toBe(false);
    expect(isRaked({ height: 96, heightB: 96 })).toBe(false);
    expect(isRaked({ height: 96, heightB: 120 })).toBe(true);
  });
});

describe('Enter Coordinates', () => {
  const start = P(100, 100);
  it('places polar points counter-clockwise from east', () => {
    expect(polarPoint(start, 10, 0)).toEqual(P(110, 100));
    const up = polarPoint(start, 10, 90);
    expect(up.x).toBeCloseTo(100, 6);
    expect(up.y).toBeCloseTo(90, 6);
    expect(screenAngle(start, up)).toBeCloseTo(90, 6);
  });

  it('switches methods without moving the point', () => {
    const end = P(160, 20);
    for (const mode of ['absolute', 'relative', 'polar'] as const) {
      const at = coordTarget(start, coordInputFor(start, end, mode));
      expect(at.x).toBeCloseTo(160, 3);
      expect(at.y).toBeCloseTo(20, 3);
    }
    expect(coordInputFor(start, end, 'relative')).toMatchObject({ x: 60, y: -80 });
  });
});

describe('curved walls', () => {
  it('finds the arc through three points', () => {
    const arc = arcThrough(P(-100, 0), P(100, 0), P(0, -100))!;
    expect(arc.c.x).toBeCloseTo(0, 6);
    expect(arc.c.y).toBeCloseTo(0, 6);
    expect(arc.r).toBeCloseTo(100, 6);
    expect(Math.abs(arc.sweep)).toBeCloseTo(Math.PI, 6);
    // Nearly straight: no arc.
    expect(arcThrough(P(0, 0), P(100, 0), P(50, 0.2))).toBeNull();
  });

  it('cuts the arc into 7.5° facets that end exactly at the picked points', () => {
    const arc = arcThrough(P(-100, 0), P(100, 0), P(0, -100))!;
    const pts = arcPoints(arc, 7.5, P(-100, 0), P(100, 0));
    expect(pts.length).toBe(25);
    expect(pts[0]).toEqual(P(-100, 0));
    expect(pts[pts.length - 1]).toEqual(P(100, 0));
    for (const p of pts) expect(dist(p, arc.c)).toBeCloseTo(100, 2);
    // The bulge is on the picked side.
    expect(Math.min(...pts.map((p) => p.y))).toBeCloseTo(-100, 2);
  });

  it('keeps the ends and the bulge side when the radius changes', () => {
    const arc = arcThrough(P(-100, 0), P(100, 0), P(0, -30))!;
    const r2 = arcWithRadius(P(-100, 0), P(100, 0), arc, 300);
    expect(r2.r).toBeCloseTo(300, 4);
    const mid = arcPoints(r2, 2, P(-100, 0), P(100, 0)).reduce((m, p) => (p.y < m.y ? p : m));
    expect(mid.y).toBeLessThan(0);
  });

  function curvedPlan(): PlanStore {
    const d = emptyPlan();
    const arc = arcThrough(P(0, 0), P(240, 0), P(120, -60))!;
    const pts = arcPoints(arc, 7.5, P(0, 0), P(240, 0));
    const curve = { id: 'c1', cx: arc.c.x, cy: arc.c.y, r: arc.r };
    for (let i = 0; i + 1 < pts.length; i++) addWall(d, 'L1', pts[i], pts[i + 1], 6, 96, { curve: { ...curve } });
    addWall(d, 'L1', P(240, 0), P(240, 200), 6, 96);
    addWall(d, 'L1', P(240, 200), P(0, 200), 6, 96);
    addWall(d, 'L1', P(0, 200), P(0, 0), 6, 96);
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(d)));
    return store;
  }

  it('orders the facets of a curved wall and makes a room with it', () => {
    const store = curvedPlan();
    const ch = curveChain(store.data, 'c1')!;
    expect(ch.walls.length).toBeGreaterThan(4);
    expect([ch.start, ch.end].map((p) => p.x).sort((a, b) => a - b)).toEqual([0, 240]);
    expect(store.rooms('L1').length).toBe(1);
    expect(wholeCurves(store.data, [ch.walls[2].id]).length).toBe(ch.walls.length);
  });

  it('rebuilds the facets for a new radius or facet angle, keeping the ends', () => {
    const store = curvedPlan();
    const before = curveChain(store.data, 'c1')!;
    store.commit((d) => setCurve(d, 'c1', { facet: 15 }));
    const coarse = curveChain(store.data, 'c1')!;
    expect(coarse.walls.length).toBeLessThan(before.walls.length);
    expect(coarse.facet).toBe(15);
    store.commit((d) => setCurve(d, 'c1', { r: 400 }));
    const flat = curveChain(store.data, 'c1')!;
    expect(flat.arc.r).toBeCloseTo(400, 2);
    expect([flat.start, flat.end].map((p) => p.x).sort((a, b) => a - b)).toEqual([0, 240]);
    expect(store.rooms('L1').length).toBe(1);
  });

  it('turns a facet moved off its circle back into a straight wall', () => {
    const store = curvedPlan();
    const id = curveChain(store.data, 'c1')!.walls[3].id;
    const d = store.data;
    const w = d.walls.find((x) => x.id === id)!;
    w.a = { x: w.a.x + 10, y: w.a.y + 10 };
    normalizeCurves(d);
    expect(w.curve).toBeUndefined();
  });

  it('gives pasted copies their own curve id', () => {
    const a = pastedCurveId('c1', 'L1', P(120, 0));
    expect(a).not.toBe('c1');
    expect(pastedCurveId('c1', 'L1', P(120, 0))).toBe(a);
    expect(pastedCurveId('c1', 'L1', P(240, 0))).not.toBe(a);
  });
});

describe('Polygon Shaped Room', () => {
  it('makes regular polygons by side length or radius, with a flat side at the bottom', () => {
    const hex = polygonCorners(P(0, 0), { sides: 6, by: 'side', size: 120 });
    expect(hex.length).toBe(6);
    for (let i = 0; i < 6; i++) expect(dist(hex[i], hex[(i + 1) % 6])).toBeCloseTo(120, 2);
    const bottom = hex.filter((p) => Math.abs(p.y - Math.max(...hex.map((q) => q.y))) < 1e-6);
    expect(bottom.length).toBe(2);
    const sq = polygonCorners(P(0, 0), { sides: 4, by: 'flat', size: 60 });
    expect(Math.max(...sq.map((p) => p.x))).toBeCloseTo(60, 3);
    const oct = polygonCorners(P(0, 0), { sides: 8, by: 'corner', size: 100 });
    for (const p of oct) expect(dist(p, P(0, 0))).toBeCloseTo(100, 2);
  });
});

describe('Wall Hatching', () => {
  it('draws a hatch over a hatched wall, around its openings, on its own layer', () => {
    const { store, win } = teePlan();
    const o = store.data.openings.find((x) => x.id === win)!;
    store.commit((d) => (d.walls.find((w) => w.id === o.wallId)!.hatch = 'cross'));
    const db = new DrawingBuilder();
    const app = { store, editor: { zoom: 1 } } as never;
    drawers.get('wall-hatching')!.draw(app, db, store.data.levels.find((l) => l.kind === 'floor')!, { ghost: false, print: false, zoom: 1 });
    const prims = db.prims.filter((p) => p.layer === 'wall-hatching');
    // The window splits the wall into two hatched pieces.
    expect(prims.length).toBe(2);
    expect(prims.every((p) => p.k === 'poly' && p.hatch?.cross)).toBe(true);
  });
});

describe('Fix Wall Connections', () => {
  it('joins wall ends that stop a few inches short of a wall or a corner', () => {
    const d = emptyPlan();
    addWall(d, 'L1', P(0, 0), P(200, 0), 6, 96);
    addWall(d, 'L1', P(200, 0), P(200, 150), 6, 96);
    // Stops 3" short of the corner at (0, 0)...
    addWall(d, 'L1', P(0, 150), P(0, 3), 6, 96);
    // ...and 4" short of the left wall's middle (a T).
    addWall(d, 'L1', P(100, 4), P(100, 150), 4.5, 96);
    // A wall far from anything is left alone.
    addWall(d, 'L1', P(400, 0), P(400, 100), 6, 96);
    const n = fixWallConnections(d, 'L1');
    expect(n).toBe(2);
    // The corner: both walls keep their angles and meet at (0, 0).
    const left = d.walls.find((w) => w.a.x === 0 && w.b.x === 0)!;
    expect(left.b).toEqual(P(0, 0));
    expect(d.walls.find((w) => w.a.y === 0 && w.b.y === 0 && Math.min(w.a.x, w.b.x) === 0)!.a).toEqual(P(0, 0));
    // The T: the end extended straight to the top wall, which stays whole (Chief: only Add Break divides walls).
    const tee = d.walls.find((w) => w.a.x === 100 && w.b.x === 100)!;
    expect(tee.a).toEqual(P(100, 0));
    expect(d.walls.filter((w) => w.a.y === 0 && w.b.y === 0).map((w) => [w.a, w.b])).toEqual([[P(0, 0), P(200, 0)]]);
    // The far wall is untouched.
    expect(d.walls.some((w) => w.a.x === 400 && w.a.y === 0 && w.b.y === 100)).toBe(true);
  });
});

/** A 20' x 20' room of four walls on L1. */
function boxPlan(): PlanData {
  const d = emptyPlan();
  const pts = [P(0, 0), P(240, 0), P(240, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  return d;
}

function storeOf(d: PlanData): PlanStore {
  const store = new PlanStore();
  store.load(JSON.parse(JSON.stringify(d)));
  return store;
}

describe('Slab Footing', () => {
  it('is a concrete footing wall that defines no rooms and takes no openings or wall type', () => {
    const k = wallKinds.get(SLAB_FOOTING)!;
    expect(k.label).toBe('Slab Footing');
    expect(k.boundsRooms).toBe(false);
    expect(k.hostsOpenings).toBe(false);
    expect(k.exterior).toBe(false);
    expect(tools.get('slab-footing')).toBeTruthy();
  });

  it('takes its width and depth from the Foundation Defaults (16" x 20" without them)', () => {
    expect(slabFootingDefaults({})).toEqual({ thickness: 16, height: 20 });
    expect(slabFootingDefaults({ foundation: { footingWidth: 20, slabEdgeDepth: 24 } })).toEqual({ thickness: 20, height: 24 });
  });

  it('does not split the room it crosses', () => {
    const d = boxPlan();
    addWall(d, 'L1', P(0, 120), P(240, 120), 16, 20, { kind: SLAB_FOOTING });
    expect(storeOf(d).rooms('L1').length).toBe(1);
  });

  it('lists its concrete and rebar for the Materials List', () => {
    const lines = slabFootingEstimate([
      { kind: SLAB_FOOTING, a: P(0, 0), b: P(240, 0), thickness: 16, height: 20 },
      { a: P(0, 0), b: P(0, 240), thickness: 6, height: 96 },
    ]);
    const concrete = lines.find((l) => l.code === 'concrete-slab-footing')!;
    // 240" x 16" x 20" = 76,800 cu in = 1.65 cy, rounded up to a tenth.
    expect(concrete.qty).toBeCloseTo(1.7, 6);
    expect(concrete.unit).toBe('cy');
    expect(lines.find((l) => l.code === 'rebar-4')!.qty).toBe(44);
    expect(slabFootingEstimate([{ a: P(0, 0), b: P(10, 0), thickness: 6, height: 96 }])).toEqual([]);
  });
});

describe('Wall Material Regions', () => {
  /** A 20' wall with a 3' x 4' window at its middle (sill 36"). */
  function windowWall(): { store: PlanStore; w: Wall } {
    const d = boxPlan();
    const w = d.walls.find((x) => x.a.y === 0 && x.b.y === 0)!;
    d.openings.push({ id: 'o1', wallId: w.id, kind: 'window', offset: 120, width: 36, height: 48, sill: 36 });
    const store = storeOf(d);
    return { store, w: store.data.walls.find((x) => x.id === w.id)! };
  }

  it('covers the whole face, cut around the window, with a single click', () => {
    const { store, w } = windowWall();
    const r = { id: 'r', wallId: w.id, side: 'left' as const, s0: 0, s1: 0, y0: 0, y1: 0, full: true };
    const outline = store.outlines('L1').get(w.id);
    const [f0, f1] = faceRange(w, outline, 'left');
    // The inside face between two corners: 240" less half a 6" wall at each end.
    expect(f1 - f0).toBeCloseTo(234, 6);
    const quads = regionQuads(w, r, outline, store.data.openings, null);
    // Face area minus the window.
    expect(quadsArea(quads)).toBeCloseTo((f1 - f0) * 96 - 36 * 48, 3);
    // Below and above the window, nothing in it.
    const inWindow = quads.filter((q) => q.sa >= 102 - 1e-6 && q.sb <= 138 + 1e-6);
    expect(inWindow.map((q) => [q.bottom, q.topA])).toEqual([
      [0, 36],
      [84, 96],
    ]);
  });

  it('keeps a drawn rectangle within the face and under a sloped top', () => {
    const { store, w } = windowWall();
    const outline = store.outlines('L1').get(w.id);
    const r = { id: 'r', wallId: w.id, side: 'left' as const, s0: 20, s1: 60, y0: 10, y1: 200 };
    // A raked top from 96" to 120" over the wall's 240".
    const quads = regionQuads(w, r, outline, [], [
      { s: 0, y: 96 },
      { s: 240, y: 120 },
    ]);
    expect(quads.length).toBe(1);
    expect(quads[0].sa).toBe(20);
    expect(quads[0].sb).toBe(60);
    expect(quads[0].topA).toBeCloseTo(98, 6);
    expect(quads[0].topB).toBeCloseTo(102, 6);
  });

  it('spreads a rectangle over the collinear walls it crosses', () => {
    const d = boxPlan();
    // An interior wall tees into the top wall at x = 120, and the top wall is broken there (Add Break; older plans split it so).
    addWallPieces(d, 'L1', P(120, 0), P(120, 240), 4.5, 96, {});
    splitWall(d, d.walls.find((w) => w.a.y === 0 && w.b.y === 0)!, P(120, 0));
    const store = storeOf(d);
    const top = store.data.walls.filter((w) => w.a.y === 0 && w.b.y === 0);
    expect(top.length).toBe(2);
    const first = top.find((w) => Math.min(w.a.x, w.b.x) === 0)!;
    const span = rectSpan(store.data, first, 'left', P(60, 0), P(180, 0));
    expect(span.length).toBe(2);
    expect(span.reduce((s, p) => s + (p.s1 - p.s0), 0)).toBeCloseTo(120, 6);
    // Both pieces' regions are on the same (inside or outside) face.
    const sides = span.map((p) => {
      const L = dist(p.wall.a, p.wall.b);
      const n = { x: -(p.wall.b.y - p.wall.a.y) / L, y: (p.wall.b.x - p.wall.a.x) / L };
      return Math.sign((p.side === 'left' ? 1 : -1) * n.y);
    });
    expect(sides[0]).toBe(sides[1]);
  });

  it('goes with its wall', () => {
    const { store, w } = windowWall();
    store.commit((d) => {
      addRegion(d, { wallId: w.id, side: 'left', s0: 0, s1: 240, y0: 0, y1: 96, full: true });
    });
    const id = store.data.wallRegions![0].id;
    store.commit((d) => (d.materials[regionSurface(id)] = 'tile-white-12'));
    store.commit((d) => deleteWall(d, w.id));
    expect(store.data.wallRegions ?? []).toEqual([]);
    expect(store.data.materials[regionSurface(id)]).toBeUndefined();
  });
});

describe('No Room Definition', () => {
  it('leaves a wall out of room definition while keeping it in the plan', () => {
    const d = boxPlan();
    addWall(d, 'L1', P(120, 0), P(120, 240), 4.5, 96);
    const store = storeOf(d);
    expect(store.rooms('L1').length).toBe(2);
    store.commit((dd) => {
      for (const w of dd.walls) if (w.a.x === 120 && w.b.x === 120) w.noRoomDef = true;
    });
    expect(store.rooms('L1').length).toBe(1);
    const kept = store.wallsOn('L1').find((w) => w.noRoomDef);
    expect(kept).toBeTruthy();
    expect(store.outlines('L1').get(kept!.id)).toBeTruthy();
  });
});
