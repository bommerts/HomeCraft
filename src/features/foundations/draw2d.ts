// Plan drawing: foundation walls as hatched concrete with dashed footings,
// the slab's thickened edge, and pier foundations (beams, piers, pads).

import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, dist, norm, perp, samePoint, scale, sub, type Vec2, type WallOutline } from '../../core/geometry';
import type { Level, PlanStore, Wall } from '../../core/model';
import type { DrawOptions } from '../../core/registry';
import { wallFrame, wallPieces } from '../walls/pieces';
import { FOUNDATION_REF, footingOutlines, footingPolygon, padSize } from './build3d';
import { classifyRooms, footprintLoops, foundationSegments, pierLayout } from './generate';
import { BEAM_WIDTH, firstFloor, foundationLevel } from './model';

export const CONCRETE_FILL = '#e4e0d6';
export const CONCRETE_HATCH = { spacing: 4, angle: 45, color: '#a39d90' };
const LINE = '#3b3a36';
const FOOTING: Stroke = { color: '#55524b', width: 0.75, dash: [7, 4] };
const BEAM: Stroke = { color: '#6b5a44', width: 1 };

/** Per-revision cache of derived plan data (footing outlines, pier layouts). */
const cache = new Map<string, { rev: number; value: unknown }>();
function cached<T>(store: PlanStore, key: string, make: () => T): T {
  const hit = cache.get(key);
  if (hit && hit.rev === store.revision) return hit.value as T;
  const value = make();
  cache.set(key, { rev: store.revision, value });
  return value;
}

/** Is a wall end joined to another wall on its level? */
function joined(store: PlanStore, w: Wall, p: Vec2): boolean {
  return store.wallsOn(w.levelId).some((o) => o.id !== w.id && (samePoint(o.a, p) || samePoint(o.b, p)));
}

/** The 'foundation' wall kind's plan symbol. */
export function drawFoundationWall(app: App, d: DrawingBuilder, w: Wall, outline: WallOutline, opts: DrawOptions): void {
  // The floor above shows its own walls; a ghost of the stem walls under them is just noise.
  if (opts.ghost) return;
  const store = app.store;
  const openings = store.openingsOn(w.levelId).filter((o) => o.wallId === w.id);
  const { pieces } = wallPieces(w, outline, openings);
  const { at } = wallFrame(w);
  const capA = !joined(store, w, w.a);
  const capB = !joined(store, w, w.b);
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
      d.line(l0, l1, s);
      d.line(r0, r1, s);
      if (!fromEnd || capA) d.poly(fromEnd ? [outline.aLeft, w.a, outline.aRight] : [l0, r0], { stroke: s });
      if (!toEnd || capB) d.poly(toEnd ? [outline.bLeft, w.b, outline.bRight] : [l1, r1], { stroke: s });
    }
  });
  const footings = cached(store, `footings:${w.levelId}`, () => footingOutlines(store, w.levelId));
  const fo = footings.get(w.id);
  if (!fo) return;
  // A footing end stays open where another wall's footing continues it.
  const footingAt = (p: Vec2): boolean => store.wallsOn(w.levelId).some((o) => o.id !== w.id && footings.has(o.id) && (samePoint(o.a, p) || samePoint(o.b, p)));
  d.with({ layer: 'footings' }, () => {
    d.line(fo.aLeft, fo.bLeft, FOOTING);
    d.line(fo.aRight, fo.bRight, FOOTING);
    const poly = footingPolygon(store, w, fo);
    if (!footingAt(w.a)) d.poly([fo.aLeft, poly[5], fo.aRight], { stroke: FOOTING });
    if (!footingAt(w.b)) d.poly([fo.bLeft, poly[2], fo.bRight], { stroke: FOOTING });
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
