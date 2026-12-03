// Plan drawing: foundation walls as hatched concrete with dashed footings,
// the slab's thickened edge, and pier foundations (beams, piers, pads).

import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, dist, dot, norm, perp, samePoint, scale, sub, type Vec2, type WallOutline } from '../../core/geometry';
import type { Level, PlanStore, Wall } from '../../core/model';
import type { DrawOptions } from '../../core/registry';
import { wallFrame, wallPieces } from '../walls/pieces';
import { FOUNDATION_REF, cachedFor as cached, footingOutlines, footingPolygon, padSize } from './build3d';
import { classifyRooms, footprintLoops, foundationSegments, pierLayout } from './generate';
import { BEAM_WIDTH, firstFloor, foundationLevel } from './model';

export const CONCRETE_FILL = '#e4e0d6';
export const CONCRETE_HATCH = { spacing: 4, angle: 45, color: '#a39d90' };
const LINE = '#3b3a36';
const FOOTING: Stroke = { color: '#55524b', width: 0.75, dash: [7, 4] };
const BEAM: Stroke = { color: '#6b5a44', width: 1 };

interface DrawCache {
  store: PlanStore | null;
  rev: number;
  levelId: string;
  openingsByWall: Map<string, ReturnType<PlanStore['openingsOn']>>;
  endBuckets: Map<string, Wall[]>;
  stemHosts: Map<string, Wall[]>;
}

const drawCache: DrawCache = {
  store: null,
  rev: -1,
  levelId: '',
  openingsByWall: new Map(),
  endBuckets: new Map(),
  stemHosts: new Map(),
};

function levelDrawCache(store: PlanStore, levelId: string): DrawCache {
  if (drawCache.store === store && drawCache.rev === store.revision && drawCache.levelId === levelId) return drawCache;
  drawCache.store = store;
  drawCache.rev = store.revision;
  drawCache.levelId = levelId;
  drawCache.openingsByWall = new Map();
  for (const o of store.openingsOn(levelId)) {
    let list = drawCache.openingsByWall.get(o.wallId);
    if (!list) drawCache.openingsByWall.set(o.wallId, (list = []));
    list.push(o);
  }
  drawCache.endBuckets = new Map();
  const addEnd = (p: Vec2, w: Wall): void => {
    const key = `${Math.floor(p.x)},${Math.floor(p.y)}`;
    let list = drawCache.endBuckets.get(key);
    if (!list) drawCache.endBuckets.set(key, (list = []));
    list.push(w);
  };
  for (const w of store.wallsOn(levelId)) {
    addEnd(w.a, w);
    addEnd(w.b, w);
  }
  drawCache.stemHosts = new Map();
  for (const [hostId, stems] of store.teeStems(levelId)) {
    const host = store.wall(hostId);
    if (!host) continue;
    for (const t of stems) {
      const k = `${t.stemId}:${t.stemEnd}`;
      let list = drawCache.stemHosts.get(k);
      if (!list) drawCache.stemHosts.set(k, (list = []));
      list.push(host);
    }
  }
  return drawCache;
}

/** Is a wall end joined to another wall on its level (another wall's end, or its middle: a T)? */
function joined(store: PlanStore, w: Wall, p: Vec2, end: 'a' | 'b', only?: (o: Wall) => boolean): boolean {
  const c = levelDrawCache(store, w.levelId);
  const gx = Math.floor(p.x);
  const gy = Math.floor(p.y);
  for (let dx = -1; dx <= 1; dx++) {
    for (let dy = -1; dy <= 1; dy++) {
      const list = c.endBuckets.get(`${gx + dx},${gy + dy}`);
      if (!list) continue;
      for (const o of list) {
        if (o.id !== w.id && (!only || only(o)) && (samePoint(o.a, p) || samePoint(o.b, p))) return true;
      }
    }
  }
  const hosts = c.stemHosts.get(`${w.id}:${end}`);
  if (hosts) {
    for (const host of hosts) if (!only || only(host)) return true;
  }
  return false;
}

/**
 * Where the ends of walls on a wall's middle (T's) meet its faces: per
 * side, the spans along it (from end a) between the corners of their
 * `outlines` there. A wall split at the T has none: its pieces' faces stop
 * at those corners.
 */
function mouths(store: PlanStore, w: Wall, outlines: Map<string, WallOutline>): Record<'left' | 'right', [number, number][]> {
  const out: Record<'left' | 'right', [number, number][]> = { left: [], right: [] };
  const u = norm(sub(w.b, w.a));
  for (const t of store.teeStems(w.levelId).get(w.id) ?? []) {
    const o = outlines.get(t.stemId);
    if (!o) continue;
    const [c1, c2] = t.stemEnd === 'a' ? [o.aLeft, o.aRight] : [o.bLeft, o.bRight];
    const s1 = dot(sub(c1, w.a), u);
    const s2 = dot(sub(c2, w.a), u);
    out[t.side].push([Math.min(s1, s2), Math.max(s1, s2)]);
  }
  for (const k of ['left', 'right'] as const) out[k].sort((m, n) => m[0] - n[0]);
  return out;
}

/** Line p -> q along wall w, broken where `gaps` (spans along w from end a) cover it. */
function lineAround(d: DrawingBuilder, w: Wall, p: Vec2, q: Vec2, gaps: [number, number][], stroke: Stroke): void {
  const u = norm(sub(w.b, w.a));
  const tp = dot(sub(p, w.a), u);
  const tq = dot(sub(q, w.a), u);
  const lo = Math.min(tp, tq);
  const hi = Math.max(tp, tq);
  const cut = gaps.filter(([g0, g1]) => g1 > lo + 1e-6 && g0 < hi - 1e-6);
  if (!cut.length || Math.abs(tq - tp) < 1e-9) {
    d.line(p, q, stroke);
    return;
  }
  const at = (t: number): Vec2 => (t === tp ? p : t === tq ? q : add(p, scale(sub(q, p), (t - tp) / (tq - tp))));
  let cur = lo;
  for (const [g0, g1] of cut) {
    if (g0 > cur + 1e-6) d.line(at(cur), at(g0), stroke);
    cur = Math.max(cur, g1);
  }
  if (hi > cur + 1e-6) d.line(at(cur), at(hi), stroke);
}

/** The 'foundation' wall kind's plan symbol. */
export function drawFoundationWall(app: App, d: DrawingBuilder, w: Wall, outline: WallOutline, opts: DrawOptions): void {
  // The floor above shows its own walls; a ghost of the stem walls under them is just noise.
  if (opts.ghost) return;
  const store = app.store;
  const openings = levelDrawCache(store, w.levelId).openingsByWall.get(w.id) ?? [];
  const { pieces } = wallPieces(w, outline, openings);
  const { at } = wallFrame(w);
  const capA = !joined(store, w, w.a, 'a');
  const capB = !joined(store, w, w.b, 'b');
  // The faces stay open where walls end on this one's middle, as the pieces of a wall split there do.
  const gaps = mouths(store, w, store.outlines(w.levelId));
  d.with({ layer: 'foundation' }, () => {
    for (const p of pieces) d.polygon(p.poly, { fill: CONCRETE_FILL, hatch: CONCRETE_HATCH });
    // Face lines (no lines across mitred joints, so joined walls read as one).
    for (const p of pieces) {
      const fromEnd = p.poly.includes(outline.aLeft);
      const toEnd = p.poly.includes(outline.bLeft);
      const l0 = fromEnd ? outline.aLeft : at(p.s0, 1);
      const r0 = fromEnd ? outline.aRight : at(p.s0, -1);
      const l1 = toEnd ? outline.bLeft : at(p.s1, 1);
      const r1 = toEnd ? outline.bRight : at(p.s1, -1);
      const s: Stroke = { color: LINE, width: 1.25 };
      lineAround(d, w, l0, l1, gaps.left, s);
      lineAround(d, w, r0, r1, gaps.right, s);
      if (!fromEnd || capA) d.poly(fromEnd ? [outline.aLeft, w.a, outline.aRight] : [l0, r0], { stroke: s });
      if (!toEnd || capB) d.poly(toEnd ? [outline.bLeft, w.b, outline.bRight] : [l1, r1], { stroke: s });
    }
  });
  const footings = cached(store, `footings:${w.levelId}`, () => footingOutlines(store, w.levelId));
  const fo = footings.get(w.id);
  if (!fo) return;
  // A footing end stays open where another wall's footing continues it (or runs on through it).
  const hasFooting = (o: Wall): boolean => footings.has(o.id);
  const footingGaps = mouths(store, w, footings);
  d.with({ layer: 'footings' }, () => {
    lineAround(d, w, fo.aLeft, fo.bLeft, footingGaps.left, FOOTING);
    lineAround(d, w, fo.aRight, fo.bRight, footingGaps.right, FOOTING);
    const poly = footingPolygon(store, w, fo);
    if (!joined(store, w, w.a, 'a', hasFooting)) d.poly([fo.aLeft, poly[5], fo.aRight], { stroke: FOOTING });
    if (!joined(store, w, w.b, 'b', hasFooting)) d.poly([fo.bLeft, poly[2], fo.bRight], { stroke: FOOTING });
  });
}

/** Slab edges (Floor 1) and pier foundations (the foundation level). */
export function drawFoundation(app: App, d: DrawingBuilder, level: Level, opts: DrawOptions): void {
  if (opts.ghost) return;
  const store = app.store;
  const data = store.data;
  const f = data.foundation;
  if (!f?.built) return;
  const floor1 = firstFloor(data);
  if (!floor1) return;
  if (f.type === 'slab' && level.id === floor1.id) {
    const inner = cached(store, 'slab-inner', () => footprintLoops(data, floor1.id, f.footingWidth));
    const bearing = cached(store, 'slab-bearing', () => foundationSegments(data, floor1.id, f.footingWidth).filter((s) => !s.exterior && !s.garage));
    d.with({ layer: 'footings', ref: FOUNDATION_REF, pick: 0.5 }, () => {
      for (const loop of inner) d.polygon(loop, { stroke: FOOTING });
      // Thickened footings under interior bearing walls.
      for (const s of bearing) {
        if (dist(s.a, s.b) < 1) continue;
        const n = scale(perp(norm(sub(s.b, s.a))), f.footingWidth / 2);
        d.line(add(s.a, n), add(s.b, n), FOOTING);
        d.line(sub(s.a, n), sub(s.b, n), FOOTING);
      }
    });
    return;
  }
  if (f.type === 'piers' && foundationLevel(data)?.id === level.id) {
    const layout = cached(store, 'piers', () => {
      const rooms = classifyRooms(data, floor1.id);
      const lines = foundationSegments(data, floor1.id, BEAM_WIDTH, { rooms });
      return pierLayout(lines, footprintLoops(data, floor1.id, 0, rooms), f.pierSpacing, BEAM_WIDTH);
    });
    const axis = layout.beams.length
      ? norm(sub(layout.beams[0].b, layout.beams[0].a))
      : { x: 1, y: 0 };
    d.with({ layer: 'foundation', ref: FOUNDATION_REF, pick: 1 }, () => {
      for (const b of layout.beams) {
        if (dist(b.a, b.b) < 1) continue;
        const n = scale(perp(norm(sub(b.b, b.a))), BEAM_WIDTH / 2);
        d.polygon([add(b.a, n), add(b.b, n), sub(b.b, n), sub(b.a, n)], { fill: 'rgba(196, 170, 130, 0.35)', stroke: BEAM });
      }
      for (const p of layout.piers) {
        d.circle(p, f.pierDiameter / 2, { fill: CONCRETE_FILL, stroke: { color: LINE, width: 1 } });
        d.polygon(square(p, 5.5, axis), { fill: '#8c7458', stroke: { color: LINE, width: 0.75 } });
      }
    });
    const pad = padSize(f.pierDiameter);
    d.with({ layer: 'footings', ref: FOUNDATION_REF, pick: 0.5 }, () => {
      for (const p of layout.piers) d.polygon(square(p, pad, axis), { stroke: FOOTING });
    });
  }
}

function square(c: Vec2, size: number, axis: Vec2): Vec2[] {
  const u = scale(axis, size / 2);
  const v = scale(perp(axis), size / 2);
  return [add(add(c, u), v), add(sub(c, u), v), sub(sub(c, u), v), sub(add(c, u), v)];
}
