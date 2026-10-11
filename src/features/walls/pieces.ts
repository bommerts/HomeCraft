// Splits a wall into solid pieces around its openings. Used by the plan
// drawer (so door/window gaps are truly empty) and the 3D builder.

import { add, dot, perp, scale, sub, type Vec2, type WallOutline } from '../../core/geometry';
import { wallDir, wallLength, type Opening, type Wall } from '../../core/model';

export interface WallPiece {
  /** Closed plan polygon of the piece (mitred at the wall's own ends). */
  poly: Vec2[];
  /** Range along the wall (from end a) the piece covers. */
  s0: number;
  s1: number;
}

export interface WallGap {
  opening: Opening;
  s0: number;
  s1: number;
  /** Rectangle through the full wall thickness. */
  rect: Vec2[];
}

export function wallFrame(w: Wall): { u: Vec2; n: Vec2; h: number; at: (s: number, side: number) => Vec2 } {
  const u = wallDir(w);
  const n = perp(u);
  const h = w.thickness / 2;
  return { u, n, h, at: (s, side) => add(add(w.a, scale(u, s)), scale(n, side * h)) };
}

/**
 * Clip a plan polygon to the strip of a wall between distances s0..s1 along
 * it (measured from end a). Used to cut wall pieces where a sloped top
 * profile bends.
 */
export function clipToStrip(poly: Vec2[], w: Wall, s0: number, s1: number): Vec2[] {
  const u = wallDir(w);
  const s = (p: Vec2): number => dot(sub(p, w.a), u);
  const clip = (pts: Vec2[], keep: (p: Vec2) => number): Vec2[] => {
    const out: Vec2[] = [];
    for (let i = 0; i < pts.length; i++) {
      const p = pts[i];
      const q = pts[(i + 1) % pts.length];
      const fp = keep(p);
      const fq = keep(q);
      if (fp >= 0) out.push(p);
      if ((fp >= 0) !== (fq >= 0)) {
        const t = fp / (fp - fq);
        out.push({ x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t });
      }
    }
    return out;
  };
  return clip(clip(poly, (p) => s(p) - s0), (p) => s1 - s(p));
}

/** The mitred outline as a closed polygon (a hexagon through the centerline ends). */
export function outlinePolygon(w: Wall, o: WallOutline): Vec2[] {
  return [o.aLeft, o.bLeft, w.b, o.bRight, o.aRight, w.a];
}

export function wallPieces(w: Wall, outline: WallOutline, openings: Opening[]): { pieces: WallPiece[]; gaps: WallGap[] } {
  const { u, at } = wallFrame(w);
  const L = wallLength(w);
  const sorted = [...openings].sort((p, q) => p.offset - q.offset);
  const pieces: WallPiece[] = [];
  const gaps: WallGap[] = [];
  const startMin = Math.min(dot(sub(outline.aLeft, w.a), u), dot(sub(outline.aRight, w.a), u), 0);
  const endMax = Math.max(dot(sub(outline.bLeft, w.a), u), dot(sub(outline.bRight, w.a), u), L);
  const solid = (startS: number | null, endS: number | null): void => {
    const poly: Vec2[] = [];
    if (startS === null) poly.push(outline.aRight, w.a, outline.aLeft);
    else poly.push(at(startS, -1), at(startS, 1));
    if (endS === null) poly.push(outline.bLeft, w.b, outline.bRight);
    else poly.push(at(endS, 1), at(endS, -1));
    pieces.push({ poly, s0: startS ?? startMin, s1: endS ?? endMax });
  };
  let cursor: number | null = null;
  for (const o of sorted) {
    const s0 = Math.max(0, o.offset - o.width / 2);
    const s1 = Math.min(L, o.offset + o.width / 2);
    if (s1 - s0 < 0.01) continue;
    if (cursor === null || s0 > cursor + 0.01) solid(cursor, s0);
    gaps.push({ opening: o, s0, s1, rect: [at(s0, -1), at(s0, 1), at(s1, 1), at(s1, -1)] });
    cursor = cursor === null ? s1 : Math.max(cursor, s1);
  }
  solid(cursor, null);
  return { pieces, gaps };
}
