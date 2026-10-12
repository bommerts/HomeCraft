// Plan geometry for drawing wall layers: the solid stretches of a wall
// between its openings, clipped to bands and lines parallel to the wall.

import { add, dot, norm, perp, scale, sub, type Vec2, type WallOutline } from '../../core/geometry';

export interface WallLine {
  a: Vec2;
  b: Vec2;
  thickness: number;
}

export interface Gap {
  /** Range along the wall (from end a) the opening removes. */
  s0: number;
  s1: number;
}

export interface SolidPiece {
  /** Polygon through the outline's corners (mitred at the wall's own ends). */
  poly: Vec2[];
  s0: number;
  s1: number;
}

export function frameOf(w: WallLine): { u: Vec2; n: Vec2; L: number; at: (s: number, o: number) => Vec2 } {
  const d = sub(w.b, w.a);
  const L = Math.hypot(d.x, d.y);
  const u = norm(d);
  const n = perp(u);
  return { u, n, L, at: (s, o) => add(add(w.a, scale(u, s)), scale(n, o)) };
}

/** Openings of a wall as gaps along it, merged and sorted. */
export function gapsOf(L: number, openings: { offset: number; width: number }[]): Gap[] {
  const raw = openings
    .map((o) => ({ s0: Math.max(0, o.offset - o.width / 2), s1: Math.min(L, o.offset + o.width / 2) }))
    .filter((g) => g.s1 - g.s0 > 0.01)
    .sort((p, q) => p.s0 - q.s0);
  const out: Gap[] = [];
  for (const g of raw) {
    const last = out[out.length - 1];
    if (last && g.s0 <= last.s1 + 0.01) last.s1 = Math.max(last.s1, g.s1);
    else out.push({ ...g });
  }
  return out;
}

/**
 * The solid stretches of a wall between `gaps`. Unlike the walls feature's
 * pieces they leave out the centerline node at the wall's ends, so lines
 * clipped to them stop at the faces of walls they butt into.
 */
export function solidPieces(w: WallLine, outline: WallOutline, gaps: Gap[]): SolidPiece[] {
  const { u, at } = frameOf(w);
  const h = w.thickness / 2;
  const sOf = (p: Vec2): number => dot(sub(p, w.a), u);
  const pieces: SolidPiece[] = [];
  const solid = (startS: number | null, endS: number | null): void => {
    const poly: Vec2[] = [];
    if (startS === null) poly.push(outline.aRight, outline.aLeft);
    else poly.push(at(startS, -h), at(startS, h));
    if (endS === null) poly.push(outline.bLeft, outline.bRight);
    else poly.push(at(endS, h), at(endS, -h));
    const s0 = startS ?? Math.min(sOf(outline.aLeft), sOf(outline.aRight));
    const s1 = endS ?? Math.max(sOf(outline.bLeft), sOf(outline.bRight));
    if (s1 - s0 > 0.01) pieces.push({ poly, s0, s1 });
  };
  let cursor: number | null = null;
  for (const g of gaps) {
    if (cursor === null || g.s0 > cursor + 0.01) solid(cursor, g.s0);
    cursor = cursor === null ? g.s1 : Math.max(cursor, g.s1);
  }
  solid(cursor, null);
  return pieces;
}

/** Keep the part of a polygon where dot(p - origin, normal) >= c (Sutherland–Hodgman). */
export function clipHalfPlane(poly: Vec2[], origin: Vec2, normal: Vec2, c: number): Vec2[] {
  const f = (p: Vec2): number => dot(sub(p, origin), normal) - c;
  const out: Vec2[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const fp = f(p);
    const fq = f(q);
    if (fp >= 0) out.push(p);
    if ((fp >= 0) !== (fq >= 0)) {
      const t = fp / (fp - fq);
      out.push({ x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t });
    }
  }
  return out;
}

/** The part of a polygon between two lines parallel to a wall: lo <= dot(p - origin, n) <= hi. */
export function clipBand(poly: Vec2[], origin: Vec2, n: Vec2, lo: number, hi: number): Vec2[] {
  const a = clipHalfPlane(poly, origin, n, Math.min(lo, hi));
  if (a.length < 3) return [];
  const b = clipHalfPlane(a, origin, scale(n, -1), -Math.max(lo, hi));
  return b.length >= 3 ? b : [];
}

/**
 * Where the line { origin + u*s + n*o } runs inside a polygon: a list of
 * [s0, s1] ranges along u (even–odd, so it works for concave polygons).
 */
export function lineInPolygon(poly: Vec2[], origin: Vec2, u: Vec2, n: Vec2, o: number): [number, number][] {
  const ts: number[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const dp = dot(sub(p, origin), n) - o;
    const dq = dot(sub(q, origin), n) - o;
    if (dp > 0 === dq > 0) continue;
    const t = dp / (dp - dq);
    const x = { x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t };
    ts.push(dot(sub(x, origin), u));
  }
  ts.sort((x, y) => x - y);
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < ts.length; i += 2) if (ts[i + 1] - ts[i] > 1e-3) out.push([ts[i], ts[i + 1]]);
  return out;
}
