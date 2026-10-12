import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import { buildAnchorWorld, resolveAnchor } from './anchors';
import { locateAlong } from './locate';
import { dimFromLocated } from './dimlocate';
import { insertDimPoint, removeDimPoint } from './dimedit';
import { linearLayout, measureAxis } from './dimgeom';
import { DEFAULT_LOCATE, type Dimension } from './types';
import './data';

const T = 6;
const ft = (n: number): number => n * 12;

/** A 30' x 20' house with an interior wall at 12' and a window in the top wall. */
function house(): { d: PlanData; store: PlanStore } {
  const d = emptyPlan();
  const pts = [
    { x: 0, y: 0 },
    { x: ft(30), y: 0 },
    { x: ft(30), y: ft(20) },
    { x: 0, y: ft(20) },
  ];
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], T, 96);
  addWall(d, 'L1', { x: ft(12), y: 0 }, { x: ft(12), y: ft(20) }, 4, 96);
  const store = new PlanStore();
  store.load(d);
  const top = store.data.walls.find((w) => w.a.y === 0 && w.b.y === 0 && Math.max(w.a.x, w.b.x) > ft(12))!;
  store.commit((x) => {
    x.openings.push({ id: 'win', wallId: top.id, kind: 'window', offset: Math.abs(ft(20) - top.a.x), width: 36, height: 48, sill: 32 });
  });
  return { d: store.data, store };
}

function input(store: PlanStore) {
  const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
  const exterior = new Map<string, 1 | -1>();
  for (const w of store.exteriorWalls('L1')) {
    const n = { x: -(w.b.y - w.a.y), y: w.b.x - w.a.x };
    const L = Math.hypot(n.x, n.y);
    const mid = { x: (w.a.x + w.b.x) / 2 + (n.x / L) * (T / 2 + 3), y: (w.a.y + w.b.y) / 2 + (n.y / L) * (T / 2 + 3) };
    exterior.set(w.id, store.roomAt('L1', mid) ? -1 : 1);
  }
  return { world, exterior };
}

describe('locating along a drawn dimension line (Manual Dimension)', () => {
  it('locates every wall surface the line crosses', () => {
    const { store } = house();
    const found = locateAlong(input(store), { x: -24, y: ft(10) }, { x: ft(30) + 24, y: ft(10) }, DEFAULT_LOCATE.manual, 24);
    const xs = found.map((l) => Math.round(l.p.x * 100) / 100);
    expect(xs).toEqual([-3, 3, ft(12) - 2, ft(12) + 2, ft(30) - 3, ft(30) + 3]);
    expect(found.every((l) => l.anchor)).toBe(true);
  });

  it('locates openings in walls along the line within Reach, and not beyond it', () => {
    const { store } = house();
    const near = locateAlong(input(store), { x: -24, y: -20 }, { x: ft(30) + 24, y: -20 }, DEFAULT_LOCATE.manual, 24);
    expect(near.some((l) => l.anchor?.k === 'open')).toBe(true);
    const far = locateAlong(input(store), { x: -24, y: -60 }, { x: ft(30) + 24, y: -60 }, DEFAULT_LOCATE.manual, 24);
    expect(far.some((l) => l.anchor?.k === 'open')).toBe(false);
  });

  it('follows the Locate settings (no interior walls, opening sides)', () => {
    const { store } = house();
    const o = { ...DEFAULT_LOCATE.manual, intPrimary: false, intSecondary: false, openCenters: false, openSides: true };
    const found = locateAlong(input(store), { x: -24, y: -20 }, { x: ft(30) + 24, y: -20 }, o, 24);
    const opens = found.filter((l) => l.anchor?.k === 'open');
    expect(opens.map((l) => Math.round(l.p.x))).toEqual([ft(20) - 18, ft(20) + 18]);
    const crossing = locateAlong(input(store), { x: -24, y: ft(10) }, { x: ft(30) + 24, y: ft(10) }, o, 24);
    expect(crossing.map((l) => Math.round(l.p.x))).toEqual([-3, 3, ft(30) - 3, ft(30) + 3]);
  });

  it('makes an associative string whose line is where it was drawn', () => {
    const { store } = house();
    const found = locateAlong(input(store), { x: -24, y: ft(10) }, { x: ft(30) + 24, y: ft(10) }, DEFAULT_LOCATE.manual, 24);
    const dim = dimFromLocated('L1', found, { x: 1, y: 0 }, { x: -24, y: ft(10) }, 'manual')!;
    expect(dim.kind).toBe('horizontal');
    expect(dim.mid).toHaveLength(4);
    const pts = [dim.a, ...(dim.mid ?? []), dim.b];
    const L = linearLayout(pts, measureAxis(dim.kind, dim.a, dim.b), dim.offset, { textSize: 6, arrow: 'tick', extGap: 3, extOver: 3 }, String, 0);
    expect(L.texts.map((t) => Math.round(t.value * 100) / 100)).toEqual([6, ft(12) - 5, 4, ft(18) - 5, 6]);
    // The anchors resolve back onto the walls.
    const world = buildAnchorWorld(store.data, 'L1', store.outlines('L1'));
    dim.anchors!.forEach((an, i) => expect(resolveAnchor(world, an!, pts[i])!.x).toBeCloseTo(pts[i].x));
  });
});

describe('editing a dimension string', () => {
  const base = (): Dimension => ({ id: 'd', levelId: 'L1', kind: 'aligned', a: { x: 0, y: 0 }, b: { x: 100, y: 0 }, offset: 20 });

  it('adds an extension without moving the line, fixing an aligned axis first', () => {
    const d = base();
    insertDimPoint(d, { x: 40, y: 0 }, { k: 'cad', id: 'c', i: 0 });
    expect(d.kind).toBe('horizontal');
    expect(d.mid).toEqual([{ x: 40, y: 0 }]);
    expect(d.anchors).toEqual([null, { k: 'cad', id: 'c', i: 0 }, null]);
    expect(d.offset).toBe(20);
  });

  it('removes an end extension and keeps the line in place', () => {
    const d: Dimension = { ...base(), kind: 'horizontal', a: { x: 0, y: 10 }, mid: [{ x: 50, y: 0 }], b: { x: 100, y: 0 }, offset: 30, exts: [null, { center: true }, null] };
    // The line is at y = 10 + 30 = 40.
    expect(removeDimPoint(d, 0)).toBe(true);
    expect(d.a).toEqual({ x: 50, y: 0 });
    expect(d.mid).toBeUndefined();
    expect(d.offset).toBe(40);
    expect(d.exts).toEqual([{ center: true }, null]);
    // Two points left: nothing more is removed.
    expect(removeDimPoint(d, 0)).toBe(false);
  });
});
