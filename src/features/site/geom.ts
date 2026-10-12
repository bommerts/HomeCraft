// Polyline and polygon helpers for site objects (pure).

import { closestOnSegment, type Vec2 } from '../../core/geometry';
import type { Paved } from './model';
import { smoothPolyline } from './terrain-math';

/** A spline's drawn curve (elevation splines, spline driveways, round features). */
export function splineOf(pts: Vec2[], closed: boolean): Vec2[] {
  if (pts.length < 3) return pts;
  if (!closed) return smoothPolyline(pts, 3);
  const ring = smoothPolyline([...pts, pts[0]], 3);
  return ring.slice(0, -1);
}

/** The centreline a line paving follows (smoothed for spline driveways). */
export function pavedCentreline(p: Pick<Paved, 'pts' | 'spline'>): Vec2[] {
  return p.spline ? splineOf(p.pts, false) : p.pts;
}

/** The outline of an area paving or terrain feature (smoothed for round and kidney features). */
export function pavedRing(p: Pick<Paved, 'pts' | 'spline'>): Vec2[] {
  return p.spline ? splineOf(p.pts, true) : p.pts;
}

export function polylineLength(pts: Vec2[], closed = false): number {
  let s = 0;
  const n = closed ? pts.length : pts.length - 1;
  for (let i = 0; i < n; i++) s += Math.hypot(pts[(i + 1) % pts.length].x - pts[i].x, pts[(i + 1) % pts.length].y - pts[i].y);
  return s;
}

export function signedArea(pts: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

export function centroidOf(pts: Vec2[]): Vec2 {
  const a = signedArea(pts);
  if (Math.abs(a) < 1e-9) {
    const s = pts.reduce((acc, p) => ({ x: acc.x + p.x, y: acc.y + p.y }), { x: 0, y: 0 });
    return { x: s.x / Math.max(pts.length, 1), y: s.y / Math.max(pts.length, 1) };
  }
  let cx = 0;
  let cy = 0;
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    const f = p.x * q.y - q.x * p.y;
    cx += (p.x + q.x) * f;
    cy += (p.y + q.y) * f;
  }
  return { x: cx / (6 * a), y: cy / (6 * a) };
}

function lineIntersection(p: Vec2, d: Vec2, q: Vec2, e: Vec2): Vec2 | null {
  const den = d.x * e.y - d.y * e.x;
  if (Math.abs(den) < 1e-9) return null;
  const s = ((q.x - p.x) * e.y - (q.y - p.y) * e.x) / den;
  return { x: p.x + d.x * s, y: p.y + d.y * s };
}

/** Drop consecutive duplicate points (and a closing duplicate when `closed`). */
export function cleanPoints(pts: Vec2[], closed = false, eps = 1e-6): Vec2[] {
  const out: Vec2[] = [];
  for (const p of pts) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(last.x - p.x, last.y - p.y) > eps) out.push(p);
  }
  if (closed && out.length > 2 && Math.hypot(out[0].x - out[out.length - 1].x, out[0].y - out[out.length - 1].y) <= eps) out.pop();
  return out;
}

/**
 * Offset a polyline (or a closed ring) by d to its left (the core's perp
 * direction), with mitred corners (bevelled beyond 4× the offset).
 */
export function offsetPolyline(input: Vec2[], d: number, closed = false): Vec2[] {
  const pts = cleanPoints(input, closed);
  const n = pts.length;
  if (n < 2) return pts.map((p) => ({ ...p }));
  const segs: { p: Vec2; dir: Vec2; nrm: Vec2 }[] = [];
  const m = closed ? n : n - 1;
  for (let i = 0; i < m; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % n];
    const L = Math.hypot(b.x - a.x, b.y - a.y) || 1;
    const dir = { x: (b.x - a.x) / L, y: (b.y - a.y) / L };
    const nrm = { x: -dir.y, y: dir.x };
    segs.push({ p: { x: a.x + nrm.x * d, y: a.y + nrm.y * d }, dir, nrm });
  }
  const out: Vec2[] = [];
  const limit = Math.abs(d) * 4;
  const join = (s0: (typeof segs)[number], s1: (typeof segs)[number], at: Vec2): void => {
    const hit = lineIntersection(s0.p, s0.dir, s1.p, s1.dir);
    if (hit && Math.hypot(hit.x - at.x, hit.y - at.y) <= limit) out.push(hit);
    else {
      out.push({ x: at.x + s0.nrm.x * d, y: at.y + s0.nrm.y * d });
      out.push({ x: at.x + s1.nrm.x * d, y: at.y + s1.nrm.y * d });
    }
  };
  if (closed) {
    for (let i = 0; i < n; i++) join(segs[(i - 1 + n) % n], segs[i], pts[i]);
    return out;
  }
  out.push({ x: pts[0].x + segs[0].nrm.x * d, y: pts[0].y + segs[0].nrm.y * d });
  for (let i = 1; i < n - 1; i++) join(segs[i - 1], segs[i], pts[i]);
  const last = segs[segs.length - 1];
  out.push({ x: pts[n - 1].x + last.nrm.x * d, y: pts[n - 1].y + last.nrm.y * d });
  return out;
}

/** The outline of a band of `width` centred on a polyline. */
export function ribbonPolygon(line: Vec2[], width: number): Vec2[] {
  const left = offsetPolyline(line, width / 2);
  const right = offsetPolyline(line, -width / 2);
  return [...left, ...right.reverse()];
}

/** Move a closed polygon's edges toward its interior by d (negative = outward). */
export function insetPolygon(poly: Vec2[], d: number): Vec2[] {
  const sign = signedArea(poly) > 0 ? 1 : -1;
  return offsetPolyline(poly, d * sign, true);
}

/** Point at arc length s along a polyline, with the segment direction. */
export function pointAt(pts: Vec2[], s: number, closed = false): { p: Vec2; dir: Vec2; seg: number } {
  const n = closed ? pts.length : pts.length - 1;
  let acc = 0;
  for (let i = 0; i < n; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % pts.length];
    const L = Math.hypot(b.x - a.x, b.y - a.y);
    if (s <= acc + L || i === n - 1) {
      const t = L > 0 ? Math.max(0, Math.min(1, (s - acc) / L)) : 0;
      const dir = L > 0 ? { x: (b.x - a.x) / L, y: (b.y - a.y) / L } : { x: 1, y: 0 };
      return { p: { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }, dir, seg: i };
    }
    acc += L;
  }
  return { p: { ...(pts[0] ?? { x: 0, y: 0 }) }, dir: { x: 1, y: 0 }, seg: 0 };
}

/** Closest point on a polyline: arc length s, the point and the distance. */
export function projectOnPolyline(pts: Vec2[], p: Vec2, closed = false): { s: number; point: Vec2; d: number; seg: number } {
  const n = closed ? pts.length : pts.length - 1;
  let best = { s: 0, point: pts[0] ?? p, d: Infinity, seg: 0 };
  let acc = 0;
  for (let i = 0; i < n; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % pts.length];
    const L = Math.hypot(b.x - a.x, b.y - a.y);
    const c = closestOnSegment(p, a, b);
    if (c.d < best.d) best = { s: acc + c.t * L, point: c.point, d: c.d, seg: i };
    acc += L;
  }
  return best;
}

/** Rotate a point about a centre (radians, clockwise on screen). */
export function rotatePoint(p: Vec2, about: Vec2, angle: number): Vec2 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
}

/** Text angle along a direction that keeps text upright (radians, plan). */
export function readableAngle(dir: Vec2): number {
  let a = Math.atan2(dir.y, dir.x);
  if (a > Math.PI / 2) a -= Math.PI;
  if (a <= -Math.PI / 2) a += Math.PI;
  return a;
}
