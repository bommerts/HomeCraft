// What a dimension line locates as it is drawn (Chief's LOCATE panels):
// every wall surface, wall center, door/window side or centre, library
// object side or centre and CAD line or corner that lies between the start
// and end of the line and within its Reach. Walls and objects are located
// only when they are parallel to each other (perpendicular to the line),
// like Chief. Every located point carries an anchor so the dimension stays
// associative. Pure (no DOM).

import { add, dist, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { Wall } from '../../core/model';
import { faceAnchor, objectAxes, resolveAnchor, walkRun, wallU, type AnchorWorld } from './anchors';
import type { DimAnchor, LocateSettings } from './types';

export interface Located {
  p: Vec2;
  anchor: DimAnchor | null;
  /** A centre mark (wall, opening or object centre): Centerline dimensions mark these. */
  center?: boolean;
}

/** A stretch of an exterior wall (along it from end a) and its outside side (+1 = left of a->b, -1 = right). */
export interface ExteriorSide {
  s0: number;
  s1: number;
  side: 1 | -1;
}

export interface LocateInput {
  world: AnchorWorld;
  /**
   * Exterior walls: the stretches of each that are exterior and their
   * outside side (a wall others tee into can be exterior along part of its
   * length only).
   */
  exterior: Map<string, ExteriorSide[]>;
}

/** Walls within this angle of perpendicular to the dimension line are located (Chief: parallel objects only). */
const PERP_TOL = 0.035;
const ALONG_TOL = 0.5;
/** Rough opening allowance on each side of a door or window. */
export const RO_ALLOWANCE = 1;

/** Is a wall face (normal nf) the primary side of an interior wall (its left or bottom side)? */
function primaryInterior(nf: Vec2): boolean {
  return nf.x < -0.5 || (Math.abs(nf.x) <= 0.5 && nf.y > 0);
}

/** Wall faces and centers allowed by the settings, where the wall is `s` along from its end a. */
function wallMarks(w: Wall, s: number, exterior: Map<string, ExteriorSide[]>, o: LocateSettings): (-1 | 0 | 1)[] {
  if (o.walls === 'none') return [];
  const out: (-1 | 0 | 1)[] = [];
  const outside = exterior.get(w.id)?.find((x) => s >= x.s0 - 0.01 && s <= x.s1 + 0.01)?.side;
  const u = wallU(w);
  for (const side of [1, -1] as const) {
    if (outside) {
      if (side === outside ? o.extPrimary : o.extSecondary) out.push(side);
    } else if (primaryInterior(scale(perp(u), side)) ? o.intPrimary : o.intSecondary) out.push(side);
  }
  if (!outside && o.intCenters) out.push(0);
  return out;
}

/**
 * Everything located along the line from S toward E (measuring along S->E),
 * between them (inclusive) and within `reach` of the line, sorted along the
 * line with points at the same position merged (the first kept).
 */
export function locateAlong(input: LocateInput, S: Vec2, E: Vec2, o: LocateSettings, reach: number): Located[] {
  const L = dist(S, E);
  if (L < 0.5) return [];
  const u = scale(sub(E, S), 1 / L);
  const n = perp(u);
  const s0 = dot(S, u) - ALONG_TOL;
  const s1 = dot(E, u) + ALONG_TOL;
  const along = (p: Vec2): number => dot(p, u);
  const across = (p: Vec2): number => dot(sub(p, S), n);
  const inRange = (p: Vec2): boolean => along(p) >= s0 && along(p) <= s1;
  /** Distance from the line to an interval [t0, t1] across it. */
  const gapTo = (t0: number, t1: number): number => (t0 <= 0 && t1 >= 0 ? 0 : Math.min(Math.abs(t0), Math.abs(t1)));
  const out: Located[] = [];
  const { world } = input;
  // Walls crossing (or reaching toward) the line.
  for (const w of world.ix.walls.values()) {
    const wu = wallU(w);
    const c = dot(wu, u);
    const ol = world.ix.outlines.get(w.id);
    if (Math.abs(c) < PERP_TOL) {
      const len = dist(w.a, w.b);
      const dn = dot(wu, n);
      // Each stretch between the wall's ends and its T's on its own (exterior or not), as the pieces of a wall split at its T's.
      const cuts = [0, ...(world.ix.tees.get(w.id) ?? []).map((p) => dot(sub(p, w.a), wu)), len];
      for (let k = 0; k + 1 < cuts.length; k++) {
        const [s0, s1] = [cuts[k], cuts[k + 1]];
        const ta = across(k === 0 ? w.a : add(w.a, scale(wu, s0)));
        const tb = across(k + 2 === cuts.length ? w.b : add(w.a, scale(wu, s1)));
        if (gapTo(Math.min(ta, tb), Math.max(ta, tb)) > reach) continue;
        // The point of a face (or the centerline, from base) nearest the dimension line, along the wall.
        const target = Math.max(Math.min(ta, tb), Math.min(Math.max(ta, tb), 0));
        const sigmaOf = (base: Vec2): number => Math.max(s0, Math.min(s1, Math.abs(dn) > 1e-9 ? (target - across(base)) / dn : 0));
        for (const side of wallMarks(w, (s0 + s1) / 2, input.exterior, o)) {
          const base = add(w.a, scale(perp(wu), (side * w.thickness) / 2));
          const q = add(base, scale(wu, sigmaOf(base)));
          if (!inRange(q)) continue;
          const p = { x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 };
          out.push({ p, anchor: faceAnchor(w, side, p), center: side === 0 || undefined });
        }
      }
    } else if (Math.abs(c) > 1 - PERP_TOL * PERP_TOL && o.walls !== 'none') {
      // A wall along the line: its free ends (nothing else meets them, it tees into no wall) are located.
      const t = Math.abs(across(w.a));
      if (t - w.thickness / 2 > reach) continue;
      for (const end of ['a', 'b'] as const) {
        if (world.ix.at(w[end]).length > 1 || world.ix.hostsAt(w[end]).length) continue;
        if (walkRun(world.ix, w, end, 0).wall.id !== w.id) continue;
        const side: 1 | -1 = dot(sub(S, w.a), perp(wu)) >= 0 ? 1 : -1;
        const corner = ol ? (end === 'a' ? (side > 0 ? ol.aLeft : ol.aRight) : side > 0 ? ol.bLeft : ol.bRight) : w[end];
        if (!inRange(corner)) continue;
        out.push({ p: { ...corner }, anchor: { k: 'wend', w: w.id, end, side } });
      }
    }
  }
  // Doors and windows in walls along the line.
  if (o.openings) {
    for (const op of world.openings.values()) {
      const w = world.ix.walls.get(op.wallId);
      if (!w) continue;
      const wu = wallU(w);
      if (Math.abs(dot(wu, u)) < 1 - PERP_TOL * PERP_TOL) continue;
      const tc = across(w.a);
      if (Math.abs(tc) - w.thickness / 2 > reach) continue;
      const sc = dot(sub(S, w.a), perp(wu));
      const side: -1 | 0 | 1 = Math.abs(sc) <= w.thickness / 2 ? 0 : sc > 0 ? 1 : -1;
      const marks: { at: 'c' | 's0' | 's1'; d?: number; center?: boolean }[] = [];
      if (o.openCenters) marks.push({ at: 'c', center: true });
      if (o.openSides) marks.push({ at: 's0' }, { at: 's1' });
      if (o.openRough) marks.push({ at: 's0', d: RO_ALLOWANCE }, { at: 's1', d: RO_ALLOWANCE });
      for (const m of marks) {
        const anchor: DimAnchor = { k: 'open', o: op.id, at: m.at, side, ...(m.d ? { d: m.d } : {}) };
        const p = resolveAnchor(world, anchor);
        if (p && inRange(p)) out.push({ p, anchor, center: m.center });
      }
    }
  }
  // Library objects with a side perpendicular to the line.
  if (o.objects) {
    for (const ob of world.objects.values()) {
      const { ux, uy } = objectAxes(ob);
      const alongX = Math.abs(dot(ux, u)) > 1 - PERP_TOL * PERP_TOL;
      const alongY = !alongX && Math.abs(dot(uy, u)) > 1 - PERP_TOL * PERP_TOL;
      const c = { x: ob.x, y: ob.y };
      const halfAcross = alongX ? ob.depth / 2 : ob.width / 2;
      if (Math.abs(across(c)) - halfAcross > reach) continue;
      const toward = (axis: Vec2): number => (dot(axis, scale(n, -Math.sign(across(c)) || 1)) >= 0 ? 1 : -1);
      const anchors: { an: DimAnchor; center?: boolean }[] = [];
      if (o.objCenters) anchors.push({ an: { k: 'obj', o: ob.id, lx: 0, ly: 0 }, center: true });
      if (o.objSides && (alongX || alongY)) {
        for (const sgn of [-1, 1]) {
          const mx = ob.mirrored ? -1 : 1;
          anchors.push({ an: alongX ? { k: 'obj', o: ob.id, lx: sgn * mx, ly: toward(uy) } : { k: 'obj', o: ob.id, lx: toward(ux) * mx, ly: sgn } });
        }
      }
      for (const a of anchors) {
        const p = resolveAnchor(world, a.an);
        if (p && inRange(p)) out.push({ p, anchor: a.an, center: a.center });
      }
    }
  }
  // CAD lines perpendicular to the line, and CAD corners.
  if (o.cad) {
    for (const sh of world.cad.values()) {
      if (sh.kind === 'circle') continue;
      const pts = sh.kind === 'arc' && sh.pts.length === 3 ? [sh.pts[0], sh.pts[2]] : sh.pts;
      const idx = sh.kind === 'arc' && sh.pts.length === 3 ? [0, 2] : pts.map((_, i) => i);
      const add1 = (k: number): void => {
        const p = pts[k];
        if (Math.abs(across(p)) <= reach && inRange(p)) out.push({ p: { ...p }, anchor: { k: 'cad', id: sh.id, i: idx[k] } });
      };
      if (o.cadEnds) for (let k = 0; k < pts.length; k++) add1(k);
      if (o.cadLines && sh.kind !== 'arc') {
        const m = sh.kind === 'polyline' && sh.closed ? pts.length : pts.length - 1;
        for (let k = 0; k < m; k++) {
          const p = pts[k];
          const q = pts[(k + 1) % pts.length];
          const e = sub(q, p);
          const el = Math.hypot(e.x, e.y);
          if (el < 0.25 || Math.abs(dot(e, u)) / el > PERP_TOL) continue;
          const tp = across(p);
          const tq = across(q);
          if (gapTo(Math.min(tp, tq), Math.max(tp, tq)) > reach) continue;
          // The end of the side nearer the line.
          const near = Math.abs(tp) <= Math.abs(tq) ? k : (k + 1) % pts.length;
          const pt = pts[near];
          if (inRange(pt)) out.push({ p: { ...pt }, anchor: { k: 'cad', id: sh.id, i: idx[near] } });
        }
      }
    }
  }
  // Of one wall line, the part the line crosses (not a part ending short of it, as a wall split at a T has).
  return dedupeAlong(out, u, (p) => Math.abs(across(p)));
}

/**
 * Sort along u and merge points at the same position (keeping the first
 * met, preferring anchored ones; with `away`, of two of one kind, the one
 * nearest the line).
 */
export function dedupeAlong(list: Located[], u: Vec2, away?: (p: Vec2) => number): Located[] {
  const sorted = list.map((l, i) => ({ l, i })).sort((a, b) => dot(a.l.p, u) - dot(b.l.p, u) || a.i - b.i);
  const out: Located[] = [];
  for (const { l } of sorted) {
    const prev = out[out.length - 1];
    if (prev && Math.abs(dot(prev.p, u) - dot(l.p, u)) < 0.25) {
      if ((!prev.anchor && l.anchor) || (away && prev.anchor?.k === l.anchor?.k && away(l.p) < away(prev.p) - 0.01)) out[out.length - 1] = l;
      continue;
    }
    out.push(l);
  }
  return out;
}
