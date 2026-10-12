// Classifies the edges of roof planes: eaves, rakes, ridges, hips, valleys,
// pitch breaks, edges against walls. Shared by the plan drawer (line styles),
// the 3D builder (fascia, gutters, ridge caps) and the estimator. Pure.

import { add, dist, dot, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { distToSegment } from './poly';

export type LineKind = 'eave' | 'rake' | 'ridge' | 'hip' | 'valley' | 'break' | 'wall' | 'top';

export interface RoofLine {
  a: Vec2;
  b: Vec2;
  /** Roof top heights at a and b. */
  ha: number;
  hb: number;
  kind: LineKind;
  /** The plane(s) the line bounds: one for outside edges, two for shared lines. */
  planes: RoofPlane[];
  /** Plan normal pointing away from planes[0]. */
  out: Vec2;
}

/** A wall the roof may run into: centreline, thickness and absolute bottom/top heights. */
export interface WallSpan {
  a: Vec2;
  b: Vec2;
  thickness: number;
  bottom: number;
  top: number;
  levelId: string;
}

/** A plane's outline in counter-clockwise order (the order edge kinds refer to). */
export function ccwOutline(p: RoofPlane): Vec2[] {
  const o = p.outline;
  let a = 0;
  for (let i = 0; i < o.length; i++) a += o[i].x * o[(i + 1) % o.length].y - o[(i + 1) % o.length].x * o[i].y;
  return a < 0 ? [...o].reverse() : o;
}

function alongWall(w: WallSpan, a: Vec2, b: Vec2): boolean {
  const L = dist(w.a, w.b);
  if (L < 1) return false;
  const u = scale(sub(w.b, w.a), 1 / L);
  const d = norm(sub(b, a));
  if (Math.abs(u.x * d.y - u.y * d.x) > 0.05) return false;
  const m = scale(add(a, b), 0.5);
  const off = Math.abs(dot(sub(m, w.a), perp(u)));
  if (off > w.thickness / 2 + 1.5) return false;
  const s = dot(sub(m, w.a), u);
  return s > -w.thickness && s < L + w.thickness;
}

/**
 * All edges of all planes, shared lines once. Lines shared by two planes on
 * the same level are ridges, hips, valleys or pitch breaks; outside edges
 * are eaves (level, low side), rakes (sloped), tops (level, high side) or
 * edges against a wall.
 */
export function analyzeRoof(planes: RoofPlane[], walls: WallSpan[] = []): { lines: RoofLine[]; kinds: LineKind[][] } {
  const outlines = planes.map(ccwOutline);
  const lines: RoofLine[] = [];
  const kinds: LineKind[][] = planes.map((p) => new Array<LineKind>(p.outline.length).fill('eave'));
  for (let i = 0; i < planes.length; i++) {
    const A = planes[i];
    const oa = outlines[i];
    for (let k = 0; k < oa.length; k++) {
      const p = oa[k];
      const q = oa[(k + 1) % oa.length];
      const L = dist(p, q);
      if (L < 0.01) continue;
      const d = scale(sub(q, p), 1 / L);
      const nA = perp(d);
      const ha = roofHeightAt(A, p);
      const hb = roofHeightAt(A, q);
      // Partner edge on another plane of the same level.
      let partner: { j: number; m: number } | null = null;
      for (let j = 0; j < planes.length && !partner; j++) {
        if (j === i || planes[j].levelId !== A.levelId) continue;
        const ob = outlines[j];
        for (let m = 0; m < ob.length; m++) {
          const r = ob[m];
          const s = ob[(m + 1) % ob.length];
          if (distToLine(r, p, d) > 0.05 || distToLine(s, p, d) > 0.05) continue;
          const tr = dot(sub(r, p), d);
          const ts = dot(sub(s, p), d);
          const t0 = Math.max(0, Math.min(tr, ts));
          const t1 = Math.min(L, Math.max(tr, ts));
          if (t1 - t0 < 0.9 * L) continue;
          // The two planes must meet along the edge in 3D, not just overlap in plan.
          const B = planes[j];
          const x0 = add(p, scale(d, t0));
          const x1 = add(p, scale(d, t1));
          if (Math.abs(roofHeightAt(A, x0) - roofHeightAt(B, x0)) < 0.5 && Math.abs(roofHeightAt(A, x1) - roofHeightAt(B, x1)) < 0.5) {
            partner = { j, m };
            break;
          }
        }
      }
      if (partner) {
        if (partner.j < i) {
          kinds[i][k] = kinds[partner.j][partner.m];
          continue;
        }
        const B = planes[partner.j];
        const mid = scale(add(p, q), 0.5);
        const dA = roofHeightAt(A, add(mid, scale(nA, 6))) - roofHeightAt(A, mid);
        const dB = roofHeightAt(B, sub(mid, scale(nA, 6))) - roofHeightAt(B, mid);
        let kind: LineKind = 'break';
        if (dA < -0.01 && dB < -0.01) kind = Math.abs(ha - hb) < 0.25 ? 'ridge' : 'hip';
        else if (dA > 0.01 && dB > 0.01) kind = 'valley';
        kinds[i][k] = kind;
        lines.push({ a: p, b: q, ha, hb, kind, planes: [A, B], out: scale(nA, -1) });
        continue;
      }
      const lo = Math.min(ha, hb);
      const hi = Math.max(ha, hb);
      let kind: LineKind;
      // A roof return dies into its gable wall, which rises past the plate to the roof above.
      if (walls.some((w) => (A.returnOf || (w.bottom < hi - 1 && w.top > lo + 1)) && alongWall(w, p, q))) kind = 'wall';
      else if (restsOn(planes, i, p, q)) kind = 'valley';
      else if (Math.abs(ha - hb) < 0.25) {
        const mid = scale(add(p, q), 0.5);
        const rise = roofHeightAt(A, add(mid, scale(nA, 6))) - roofHeightAt(A, mid);
        kind = A.pitch < 0.01 || rise > 0.01 ? 'eave' : 'top';
      } else kind = 'rake';
      kinds[i][k] = kind;
      lines.push({ a: p, b: q, ha, hb, kind, planes: [A], out: scale(nA, -1) });
    }
  }
  return { lines, kinds };
}

function distToLine(r: Vec2, p: Vec2, d: Vec2): number {
  return Math.abs((r.x - p.x) * d.y - (r.y - p.y) * d.x);
}

/** An outside edge lying on another plane's surface (a dormer's valley, a manual plane set on a roof). */
function restsOn(planes: RoofPlane[], i: number, p: Vec2, q: Vec2): boolean {
  const A = planes[i];
  const pts = [p, q, scale(add(p, q), 0.5)];
  return planes.some((B, j) => {
    if (j === i || B.levelId !== A.levelId) return false;
    return pts.every((x) => {
      const inside = pointInPolygon(x, B.outline) || B.outline.some((_, k) => distToSegment(x, B.outline[k], B.outline[(k + 1) % B.outline.length]) < 0.05);
      return inside && Math.abs(roofHeightAt(B, x) - roofHeightAt(A, x)) < 0.75;
    });
  });
}

/** True (3D) length of a line. */
export function lineLength(l: RoofLine): number {
  return Math.hypot(dist(l.a, l.b), l.hb - l.ha);
}

/** Sloped surface area of a plane, minus its holes. */
export function planeArea(p: RoofPlane): number {
  const plan = (poly: Vec2[]): number => {
    let a = 0;
    for (let i = 0; i < poly.length; i++) a += poly[i].x * poly[(i + 1) % poly.length].y - poly[(i + 1) % poly.length].x * poly[i].y;
    return Math.abs(a / 2);
  };
  const net = plan(p.outline) - (p.holes ?? []).reduce((s, h) => s + plan(h), 0);
  return Math.max(0, net) * Math.sqrt(1 + (p.pitch / 12) ** 2);
}

/** Plan area of a plane outline. */
export function planArea(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) a += poly[i].x * poly[(i + 1) % poly.length].y - poly[(i + 1) % poly.length].x * poly[i].y;
  return Math.abs(a / 2);
}
