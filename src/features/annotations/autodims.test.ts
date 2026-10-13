import { describe, expect, it } from 'vitest';
import { dist, dot, type Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, newId, PlanStore, type PlanData } from '../../core/model';
import { addSplitWall } from '../../core/tee-fixtures';
import { buildAnchorWorld, resolveAnchor, teeGaps, walkRun } from './anchors';
import { autoExteriorDims, autoInteriorDims, autoRoomDims, roomLabelBox, type NewDimension } from './autodims';
import { linearLayout, measureAxis } from './dimgeom';
import './data';

const T = 6;
const H = 96;
const ft = (n: number): number => n * 12;

function storeOf(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(d);
  return s;
}

function polygonHouse(pts: Vec2[]): PlanData {
  const d = emptyPlan();
  for (let i = 0; i < pts.length; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % pts.length], T, H);
  return d;
}

function exterior(store: PlanStore): NewDimension[] {
  const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
  return autoExteriorDims(
    {
      levelId: 'L1',
      ix: world.ix,
      footprints: store.footprints('L1'),
      exteriorWallIds: new Set(store.exteriorWalls('L1').map((w) => w.id)),
      exteriorStretches: store.exteriorStretches('L1'),
      openings: store.openingsOn('L1'),
    },
    { firstOffset: 40, separation: 20 },
  );
}

/** Segment values of an auto dimension, in inches. */
function values(dim: NewDimension): number[] {
  const pts = [dim.a, ...(dim.mid ?? []), dim.b];
  const L = linearLayout(pts, measureAxis(dim.kind, dim.a, dim.b, dim.dir), dim.offset, { textSize: 6, arrow: 'tick', extGap: 3, extOver: 3 }, String, 0);
  return L.texts.map((t) => Math.round(t.value * 1000) / 1000);
}

/** The dimension line's position across its axis. */
function linePos(dim: NewDimension): number {
  const u = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
  const n = { x: -u.y, y: u.x };
  return dot(dim.a, n) + dim.offset;
}

describe('auto exterior dimensions', () => {
  it('a rectangle with two windows: openings row and overall on the window side, overall elsewhere', () => {
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(30), y: 0 },
      { x: ft(30), y: ft(20) },
      { x: 0, y: ft(20) },
    ]);
    const top = d.walls.find((w) => w.a.y === 0 && w.b.y === 0)!;
    const off = (x: number): number => Math.abs(x - top.a.x);
    d.openings.push(
      { id: 'win1', wallId: top.id, kind: 'window', offset: off(ft(8)), width: 36, height: 48, sill: 32 },
      { id: 'win2', wallId: top.id, kind: 'window', offset: off(ft(20)), width: 48, height: 48, sill: 32 },
    );
    const store = storeOf(d);
    const dims = exterior(store);
    // Top: windows row + overall; bottom, left, right: overall only.
    expect(dims).toHaveLength(5);
    const horizontal = dims.filter((x) => x.kind === 'horizontal');
    const topDims = horizontal.filter((x) => linePos(x) < 0).sort((p, q) => linePos(q) - linePos(p));
    const bottomDims = horizontal.filter((x) => linePos(x) > ft(20));
    expect(topDims).toHaveLength(2);
    expect(bottomDims).toHaveLength(1);
    // Outside faces: the house is 30'6" x 20'6".
    const W = ft(30) + T;
    expect(values(topDims[0])).toEqual([ft(8) + T / 2, ft(12), ft(10) + T / 2]);
    expect(values(topDims[1])).toEqual([W]);
    expect(values(bottomDims[0])).toEqual([W]);
    const vertical = dims.filter((x) => x.kind === 'vertical');
    expect(vertical).toHaveLength(2);
    for (const v of vertical) expect(values(v)).toEqual([ft(20) + T]);
    // Rows sit outside the house: first at 40", second 20" further out, measured from the outside face.
    expect(linePos(topDims[0])).toBeCloseTo(-T / 2 - 40);
    expect(linePos(topDims[1])).toBeCloseTo(-T / 2 - 60);
    // Every point is anchored to the model.
    for (const dim of dims) expect(dim.anchors?.every(Boolean)).toBe(true);
    expect(dims.every((x) => x.auto && x.autoKind === 'exterior')).toBe(true);
  });

  it('an L-shaped house: wall segments row on the sides with a jog', () => {
    // 40' wide; the right part is 20' deep, the left part 30' deep.
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(40), y: 0 },
      { x: ft(40), y: ft(20) },
      { x: ft(20), y: ft(20) },
      { x: ft(20), y: ft(30) },
      { x: 0, y: ft(30) },
    ]);
    const store = storeOf(d);
    const dims = exterior(store);
    const horiz = dims.filter((x) => x.kind === 'horizontal');
    const vert = dims.filter((x) => x.kind === 'vertical');
    const top = horiz.filter((x) => linePos(x) < 0);
    const bottom = horiz.filter((x) => linePos(x) > 0).sort((p, q) => linePos(p) - linePos(q));
    // Vertical dimension lines: linePos is -x of the line.
    const left = vert.filter((x) => -linePos(x) < 0);
    expect(top).toHaveLength(1);
    expect(values(top[0])).toEqual([ft(40) + T]);
    // Bottom: the jog row (to the outside face of the jog at 20'-3": 20'-6" + 20'-0") then the overall 40'-6".
    expect(bottom).toHaveLength(2);
    expect(values(bottom[0])).toEqual([ft(20) + T, ft(20)]);
    expect(values(bottom[1])).toEqual([ft(40) + T]);
    // Bottom rows sit beyond the deepest part (30'3").
    expect(linePos(bottom[0])).toBeCloseTo(ft(30) + T / 2 + 40);
    // Right side: 20'-6" + 10'-0" then overall 30'-6".
    const right = vert.filter((x) => Math.abs(linePos(x)) > ft(40));
    const rightRows = right.map(values).sort((p, q) => q.length - p.length);
    expect(rightRows).toEqual([[ft(20) + T, ft(10)], [ft(30) + T]]);
    expect(left.map(values)).toEqual([[ft(30) + T]]);
    expect(left.length + right.length).toBe(vert.length);
  });

  it('locates interior walls where they meet the outside wall', () => {
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(30), y: 0 },
      { x: ft(30), y: ft(20) },
      { x: 0, y: ft(20) },
    ]);
    addWall(d, 'L1', { x: ft(12), y: 0 }, { x: ft(12), y: ft(20) }, 4.5, H);
    const store = storeOf(d);
    const dims = exterior(store);
    const top = dims.filter((x) => x.kind === 'horizontal' && linePos(x) < 0).sort((p, q) => linePos(q) - linePos(p));
    expect(top.map(values)).toEqual([[ft(12) + T / 2, ft(18) + T / 2], [ft(30) + T]]);
  });

  it('follows the walls when the house is stretched', () => {
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(30), y: 0 },
      { x: ft(30), y: ft(20) },
      { x: 0, y: ft(20) },
    ]);
    const store = storeOf(d);
    const dims = exterior(store);
    store.commit((x) => {
      x.dimensions = dims.map((dim) => ({ ...dim, id: newId('dim') }));
    });
    // Move the right wall 2' out (its corners stretch the top and bottom walls).
    store.commit((x) => {
      for (const w of x.walls) {
        if (w.a.x === ft(30)) w.a = { ...w.a, x: ft(32) };
        if (w.b.x === ft(30)) w.b = { ...w.b, x: ft(32) };
      }
    });
    const top = store.data.dimensions!.find((x) => x.kind === 'horizontal' && linePos(x) < 0)!;
    expect(values(top)).toEqual([ft(32) + T]);
  });
});

describe('wall runs', () => {
  it('walks the outside face of a wall split at a T on past it but stops on the inside', () => {
    const d = emptyPlan();
    const pts = [
      { x: 0, y: 0 },
      { x: ft(30), y: 0 },
      { x: ft(30), y: ft(20) },
      { x: 0, y: ft(20) },
    ];
    for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[(i + 1) % 4], T, H);
    addSplitWall(d, 'L1', { x: ft(12), y: 0 }, { x: ft(12), y: ft(20) }, 4.5, H);
    const store = storeOf(d);
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    // The top wall is split at the T (12'), as older plans have it.
    const left = store.data.walls.find((w) => w.a.y === 0 && w.b.y === 0 && Math.min(w.a.x, w.b.x) === 0)!;
    const toT = left.a.x === 0 ? 'b' : 'a';
    // Which side of `left` is outside (y < 0)?
    const u = { x: left.b.x - left.a.x, y: 0 };
    const outside = u.x > 0 ? -1 : 1; // left normal of +x is +y (inside)
    const outRun = walkRun(world.ix, left, toT, outside);
    expect(outRun.point.x).toBeCloseTo(ft(30) + T / 2);
    const inRun = walkRun(world.ix, left, toT, -outside as 1 | -1);
    expect(inRun.point.x).toBeCloseTo(ft(12) - 2.25);
    // Resolving a wall-end anchor gives the same corner.
    expect(resolveAnchor(world, { k: 'wend', w: left.id, end: toT, side: outside })!.x).toBeCloseTo(ft(30) + T / 2);
  });

  it('runs along a wall kept whole at a T to its far corner, the wall teeing in interrupting only the face it meets', () => {
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(30), y: 0 },
      { x: ft(30), y: ft(20) },
      { x: 0, y: ft(20) },
    ]);
    addWall(d, 'L1', { x: ft(12), y: 0 }, { x: ft(12), y: ft(20) }, 4.5, H);
    const store = storeOf(d);
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    // The top wall stays whole at the T (12'), as in Chief. It runs +x: its left face (+1) is inside.
    const top = store.data.walls.filter((w) => w.a.y === 0 && w.b.y === 0);
    expect(top).toHaveLength(1);
    expect(walkRun(world.ix, top[0], 'b', -1).point.x).toBeCloseTo(ft(30) + T / 2);
    expect(walkRun(world.ix, top[0], 'b', 1).point.x).toBeCloseTo(ft(30) - T / 2);
    expect(teeGaps(world.ix, top[0], 1)).toEqual([[ft(12) - 2.25, ft(12) + 2.25]]);
    expect(teeGaps(world.ix, top[0], -1)).toEqual([]);
  });
});

describe('auto interior dimensions', () => {
  it('gives each room its clear width and depth', () => {
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(30), y: 0 },
      { x: ft(30), y: ft(20) },
      { x: 0, y: ft(20) },
    ]);
    addWall(d, 'L1', { x: ft(12), y: 0 }, { x: ft(12), y: ft(20) }, 4.5, H);
    const store = storeOf(d);
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    const dims = autoInteriorDims(store.rooms('L1'), world.ix);
    expect(dims).toHaveLength(4);
    const widths = dims
      .filter((x) => x.kind === 'horizontal')
      .map((x) => Math.round(dist(x.a, x.b) * 100) / 100)
      .sort((p, q) => p - q);
    // 12' - 3" - 2 1/4" and 18' - 2 1/4" - 3".
    expect(widths).toEqual([ft(12) - 3 - 2.25, ft(18) - 2.25 - 3]);
    const depths = dims.filter((x) => x.kind === 'vertical').map((x) => Math.round(dist(x.a, x.b) * 100) / 100);
    expect(depths).toEqual([ft(20) - T, ft(20) - T]);
    expect(dims.every((x) => x.anchors?.every(Boolean))).toBe(true);
  });
});

describe('auto exterior: decks and set-back walls', () => {
  it('runs the rows outside a deck attached to that side', () => {
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(30), y: 0 },
      { x: ft(30), y: ft(20) },
      { x: 0, y: ft(20) },
    ]);
    const store = storeOf(d);
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    const deck = [
      { x: ft(5), y: -ft(12) },
      { x: ft(25), y: -ft(12) },
      { x: ft(25), y: -T / 2 },
      { x: ft(5), y: -T / 2 },
    ];
    const dims = autoExteriorDims(
      { levelId: 'L1', ix: world.ix, footprints: store.footprints('L1'), exteriorWallIds: new Set(store.exteriorWalls('L1').map((w) => w.id)), openings: [], decks: [deck] },
      { firstOffset: 40, separation: 20 },
    );
    const top = dims.filter((x) => x.kind === 'horizontal' && linePos(x) < 0);
    // Past the deck's outer edge, not across its boards.
    expect(top.length).toBeGreaterThan(0);
    for (const t of top) expect(linePos(t)).toBeLessThan(-ft(12) - 30);
    const bottom = dims.filter((x) => x.kind === 'horizontal' && linePos(x) > 0);
    expect(linePos(bottom[0])).toBeCloseTo(ft(20) + T / 2 + 40);
  });

  it('gives walls set back further than Reach their own rows', () => {
    // A 40' wide L: the right wing's bottom wall is 15' above the left part's.
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(40), y: 0 },
      { x: ft(40), y: ft(15) },
      { x: ft(20), y: ft(15) },
      { x: ft(20), y: ft(30) },
      { x: 0, y: ft(30) },
    ]);
    const store = storeOf(d);
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    const dims = autoExteriorDims(
      { levelId: 'L1', ix: world.ix, footprints: store.footprints('L1'), exteriorWallIds: new Set(store.exteriorWalls('L1').map((w) => w.id)), openings: [] },
      { firstOffset: 40, separation: 20, extReach: 120 },
    );
    const bottom = dims.filter((x) => x.kind === 'horizontal' && linePos(x) > 0).sort((p, q) => linePos(p) - linePos(q));
    // The set-back wall's row sits just below it; the others below the deep part.
    const setBack = bottom.filter((x) => linePos(x) < ft(30));
    expect(setBack).toHaveLength(1);
    expect(linePos(setBack[0])).toBeCloseTo(ft(15) + T / 2 + 40);
    expect(values(setBack[0])).toEqual([ft(20)]);
    const outer = bottom.filter((x) => linePos(x) > ft(30));
    expect(outer.map(values)).toEqual([[ft(20) + T], [ft(40) + T]]);
  });
});

describe('auto room dimensions', () => {
  it('dimensions each wall inside the room, with its openings, skipping repeats', () => {
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(20), y: 0 },
      { x: ft(20), y: ft(12) },
      { x: 0, y: ft(12) },
    ]);
    const top = d.walls.find((w) => w.a.y === 0 && w.b.y === 0)!;
    d.openings.push({ id: 'w1', wallId: top.id, kind: 'window', offset: Math.abs(ft(10) - top.a.x), width: 36, height: 48, sill: 32 });
    const store = storeOf(d);
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    const room = store.rooms('L1')[0];
    const dims = autoRoomDims(room, world.ix, store.data.openings, { offset: 18 });
    // Top wall (with the window sides) and the bottom wall's plain length; the right wall repeats the left.
    const h = dims.filter((x) => x.kind === 'horizontal');
    const v = dims.filter((x) => x.kind === 'vertical');
    expect(h).toHaveLength(2);
    expect(v).toHaveLength(1);
    const withWindow = h.find((x) => (x.mid?.length ?? 0) > 0)!;
    expect(values(withWindow)).toEqual([ft(10) - T / 2 - 18, 36, ft(10) - T / 2 - 18]);
    // Inside the room, 18" from the wall.
    expect(linePos(withWindow)).toBeCloseTo(T / 2 + 18);
    expect(dims.every((x) => x.auto && x.autoKind === 'room' && x.anchors?.every(Boolean))).toBe(true);
  });

  it('keeps the rows of a narrow room clear of its label, with the text on the wall side', () => {
    // A 20' x 4'-8" hall: 18" rows would run through the centred label.
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(20), y: 0 },
      { x: ft(20), y: 56 + T },
      { x: 0, y: 56 + T },
    ]);
    const store = storeOf(d);
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    const room = store.rooms('L1')[0];
    const label = roomLabelBox({ x: ft(10), y: (56 + T) / 2 }, 'Hall');
    const dims = autoRoomDims(room, world.ix, [], { offset: 18, label, textPos: 'above', allowDuplicates: true });
    const h = dims.filter((x) => x.kind === 'horizontal');
    expect(h).toHaveLength(2);
    for (const x of h) {
      const y = linePos(x);
      // The line stays outside the label box...
      expect(Math.abs(y - label.at.y)).toBeGreaterThan(label.hh);
      // ...and its text goes toward the wall it measures: above for the top wall, below for the bottom one.
      expect(x.textPos).toBe(y < label.at.y ? 'above' : 'below');
    }
    // The end walls, far from the label, keep the 18" offset (a vertical line's position is -x).
    const v = dims.filter((x) => x.kind === 'vertical');
    expect(v.map((x) => Math.round(Math.min(Math.abs(-linePos(x) - T / 2), Math.abs(-linePos(x) - (ft(20) - T / 2)))))).toEqual([18, 18]);
    expect(v.map((x) => x.textPos).sort()).toEqual(['above', 'below']);
  });
});

describe('auto refresh', () => {
  it('regenerates auto exterior dimensions in the edit that changes the model', async () => {
    const { exteriorDimsFor, autoSignature } = await import('./dim-tools');
    const d = polygonHouse([
      { x: 0, y: 0 },
      { x: ft(30), y: 0 },
      { x: ft(30), y: ft(20) },
      { x: 0, y: ft(20) },
    ]);
    const store = storeOf(d);
    store.commit((x) => {
      for (const nd of exteriorDimsFor(x, 'L1')) (x.dimensions ??= []).push({ ...nd, id: newId('dim') });
      x.settings.autoDimSig = { 'L1:ext': autoSignature(x, 'L1') };
    });
    const before = store.data.dimensions!.filter((x) => x.auto).length;
    const top = store.data.walls.find((w) => w.a.y === 0 && w.b.y === 0)!;
    store.commit((x) => {
      x.openings.push({ id: 'w1', wallId: top.id, kind: 'window', offset: Math.abs(ft(10) - top.a.x), width: 36, height: 48, sill: 32 });
    });
    const after = store.data.dimensions!.filter((x) => x.auto);
    // The window is now located (a new row on the top side).
    expect(after.length).toBe(before + 1);
    expect(after.some((x) => x.anchors?.some((an) => an?.k === 'open'))).toBe(true);
    // One undo step takes back the window and its dimensions together.
    store.undo();
    expect(store.data.dimensions!.filter((x) => x.auto).length).toBe(before);
  });
});
