// Pure geometry for CAD shapes: circles through three points, arc sweeps,
// sampling, lengths and transforms, and the pieces CAD editing needs:
// a shape's segments (lines and arcs), intersections, nearest points,
// trimming, extending, fillets, chamfers, offsets, splines and ellipses.
// No DOM.

import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { CadShape } from './types';

const TAU = Math.PI * 2;

/** Wrap an angle into [0, 2π). */
export function wrap(a: number): number {
  return ((a % TAU) + TAU) % TAU;
}

/** Centre of the circle through three points, or null when they are (nearly) collinear. */
export function circumcenter(p: Vec2, q: Vec2, r: Vec2): Vec2 | null {
  const d = 2 * (p.x * (q.y - r.y) + q.x * (r.y - p.y) + r.x * (p.y - q.y));
  const scaleRef = Math.max(dist(p, q), dist(q, r), dist(p, r), 1e-9);
  if (Math.abs(d) < 1e-6 * scaleRef * scaleRef) return null;
  const p2 = p.x * p.x + p.y * p.y;
  const q2 = q.x * q.x + q.y * q.y;
  const r2 = r.x * r.x + r.y * r.y;
  return {
    x: (p2 * (q.y - r.y) + q2 * (r.y - p.y) + r2 * (p.y - q.y)) / d,
    y: (p2 * (r.x - q.x) + q2 * (p.x - r.x) + r2 * (q.x - p.x)) / d,
  };
}

export interface ArcDef {
  c: Vec2;
  r: number;
  a0: number;
  a1: number;
  /** True when the angle increases from a0 to a1 (x/y algebra; clockwise on screen). */
  ccw: boolean;
}

/**
 * The arc of centre c from angle a0 to a1 that passes through angle `via`
 * (choosing the sweep direction that contains it).
 */
export function arcVia(c: Vec2, r: number, a0: number, a1: number, via: number): ArcDef {
  const sweepUp = wrap(a1 - a0);
  const viaUp = wrap(via - a0);
  const ccw = viaUp <= sweepUp;
  return { c, r, a0, a1: ccw ? a0 + sweepUp : a0 - wrap(a0 - a1), ccw };
}

/** The arc from p through q to r, or null when the points are collinear. */
export function arcThrough(p: Vec2, q: Vec2, r: Vec2): ArcDef | null {
  const c = circumcenter(p, q, r);
  if (!c) return null;
  const ang = (v: Vec2): number => Math.atan2(v.y - c.y, v.x - c.x);
  return arcVia(c, dist(c, p), ang(p), ang(r), ang(q));
}

/** Points along an arc (inclusive of both ends). */
export function sampleArc(a: ArcDef, segments = 32): Vec2[] {
  const out: Vec2[] = [];
  for (let i = 0; i <= segments; i++) {
    const t = a.a0 + ((a.a1 - a.a0) * i) / segments;
    out.push({ x: a.c.x + Math.cos(t) * a.r, y: a.c.y + Math.sin(t) * a.r });
  }
  return out;
}

/** The point of an arc at angle t. */
export function arcPoint(a: { c: Vec2; r: number }, t: number): Vec2 {
  return { x: a.c.x + Math.cos(t) * a.r, y: a.c.y + Math.sin(t) * a.r };
}

/** The mid-sweep point of an arc (a point "on" it). */
export function arcMid(a: ArcDef): Vec2 {
  return arcPoint(a, (a.a0 + a.a1) / 2);
}

/** Is angle t within the sweep of an arc? */
export function inSweep(a: ArcDef, t: number, eps = 1e-6): boolean {
  const sweep = Math.abs(a.a1 - a.a0);
  if (sweep >= TAU - eps) return true;
  const rel = a.ccw ? wrap(t - a.a0) : wrap(a.a0 - t);
  return rel <= sweep + eps || rel >= TAU - eps;
}

export function polylineLength(pts: Vec2[], closed = false): number {
  let s = 0;
  for (let i = 0; i + 1 < pts.length; i++) s += dist(pts[i], pts[i + 1]);
  if (closed && pts.length > 2) s += dist(pts[pts.length - 1], pts[0]);
  return s;
}

// ---------------------------------------------------------------------------
// Splines and ellipses (stored as their control points; drawn sampled)

/** A smooth curve through the points (Catmull-Rom), `per` samples per span. */
export function splinePoints(p: Vec2[], closed = false, per = 12): Vec2[] {
  if (p.length < 3) return [...p];
  const n = p.length;
  const get = (i: number): Vec2 => (closed ? p[((i % n) + n) % n] : p[Math.max(0, Math.min(n - 1, i))]);
  const out: Vec2[] = [];
  const spans = closed ? n : n - 1;
  for (let i = 0; i < spans; i++) {
    const p0 = get(i - 1);
    const p1 = get(i);
    const p2 = get(i + 1);
    const p3 = get(i + 2);
    for (let k = 0; k < per; k++) {
      const t = k / per;
      const t2 = t * t;
      const t3 = t2 * t;
      const f = (a0: number, a1: number, a2: number, a3: number): number =>
        0.5 * (2 * a1 + (-a0 + a2) * t + (2 * a0 - 5 * a1 + 4 * a2 - a3) * t2 + (-a0 + 3 * a1 - 3 * a2 + a3) * t3);
      out.push({ x: f(p0.x, p1.x, p2.x, p3.x), y: f(p0.y, p1.y, p2.y, p3.y) });
    }
  }
  out.push(closed ? p[0] : p[n - 1]);
  return out;
}

/** An ellipse (centre, semi-axes rx/ry, rotation) as points. */
export function ellipsePoints(c: Vec2, rx: number, ry: number, rot = 0, segments = 64): Vec2[] {
  const cs = Math.cos(rot);
  const sn = Math.sin(rot);
  const out: Vec2[] = [];
  for (let i = 0; i < segments; i++) {
    const t = (i / segments) * TAU;
    const x = Math.cos(t) * rx;
    const y = Math.sin(t) * ry;
    out.push({ x: c.x + x * cs - y * sn, y: c.y + x * sn + y * cs });
  }
  return out;
}

/** An oval (a box with fully rounded ends) inside the rectangle a-b. */
export function ovalPoints(a: Vec2, b: Vec2, per = 16): Vec2[] {
  const x0 = Math.min(a.x, b.x);
  const x1 = Math.max(a.x, b.x);
  const y0 = Math.min(a.y, b.y);
  const y1 = Math.max(a.y, b.y);
  const w = x1 - x0;
  const h = y1 - y0;
  const r = Math.min(w, h) / 2;
  const out: Vec2[] = [];
  const corner = (cx: number, cy: number, s: number): void => {
    for (let i = 0; i <= per; i++) {
      const t = s + (i / per) * (Math.PI / 2);
      out.push({ x: cx + Math.cos(t) * r, y: cy + Math.sin(t) * r });
    }
  };
  corner(x1 - r, y1 - r, 0);
  corner(x0 + r, y1 - r, Math.PI / 2);
  corner(x0 + r, y0 + r, Math.PI);
  corner(x1 - r, y0 + r, Math.PI * 1.5);
  return out.filter((p, i) => i === 0 || dist(p, out[i - 1]) > 1e-6);
}

/** Points that make up a shape's outline (open polylines are not closed). */
export function shapeOutline(s: CadShape): Vec2[] {
  switch (s.kind) {
    case 'circle':
      return sampleArc({ c: s.pts[0], r: s.r ?? 0, a0: 0, a1: TAU, ccw: true }, 64);
    case 'arc': {
      const a = s.pts.length === 3 ? arcThrough(s.pts[0], s.pts[1], s.pts[2]) : null;
      return a ? sampleArc(a) : [...s.pts];
    }
    case 'spline':
      return splinePoints(s.pts, !!s.closed);
    case 'ellipse': {
      if (!s.oval) return ellipsePoints(s.pts[0], s.rx ?? 1, s.ry ?? 1, s.rot ?? 0);
      const c = s.pts[0];
      const rx = s.rx ?? 1;
      const ry = s.ry ?? 1;
      const cs = Math.cos(s.rot ?? 0);
      const sn = Math.sin(s.rot ?? 0);
      return ovalPoints({ x: -rx, y: -ry }, { x: rx, y: ry }).map((p) => ({ x: c.x + p.x * cs - p.y * sn, y: c.y + p.x * sn + p.y * cs }));
    }
    case 'point':
      return [...s.pts];
    default:
      return s.closed ? [...s.pts, s.pts[0]] : [...s.pts];
  }
}

/** Length of a CAD shape's outline (circumference for circles). */
export function shapeLength(s: CadShape): number {
  if (s.kind === 'circle') return TAU * (s.r ?? 0);
  if (s.kind === 'arc' && s.pts.length === 3) {
    const a = arcThrough(s.pts[0], s.pts[1], s.pts[2]);
    if (a) return Math.abs(a.a1 - a.a0) * a.r;
  }
  if (s.kind === 'spline' || s.kind === 'ellipse') return polylineLength(shapeOutline(s), s.kind === 'ellipse');
  return polylineLength(s.pts, s.kind === 'polyline' && !!s.closed);
}

function shoelace(pts: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    a += p.x * q.y - q.x * p.y;
  }
  return Math.abs(a / 2);
}

/** Enclosed area of a closed shape in square inches (0 for open ones). */
export function shapeArea(s: CadShape): number {
  if (s.kind === 'circle') return Math.PI * (s.r ?? 0) ** 2;
  if (s.kind === 'ellipse') {
    const rx = Math.abs(s.rx ?? 0);
    const ry = Math.abs(s.ry ?? 0);
    if (s.oval) {
      const r = Math.min(rx, ry);
      return Math.PI * r * r + 4 * r * (Math.max(rx, ry) - r);
    }
    return Math.PI * rx * ry;
  }
  if (s.kind === 'spline' && s.closed) return shoelace(splinePoints(s.pts, true));
  if (s.kind !== 'polyline' || !s.closed || s.pts.length < 3) return 0;
  return shoelace(s.pts);
}

/** Is the shape closed (fillable)? */
export function shapeClosed(s: CadShape): boolean {
  return s.kind === 'circle' || s.kind === 'ellipse' || ((s.kind === 'polyline' || s.kind === 'spline') && !!s.closed);
}

/** The four corners of the axis-aligned rectangle with opposite corners a and b. */
export function rectCorners(a: Vec2, b: Vec2): Vec2[] {
  return [
    { x: a.x, y: a.y },
    { x: b.x, y: a.y },
    { x: b.x, y: b.y },
    { x: a.x, y: b.y },
  ];
}

/** Rotate p about `about` by angle (radians, clockwise on screen). */
export function rotateAbout(p: Vec2, about: Vec2, angle: number): Vec2 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
}

/** Mirror p across the line through a and b. */
export function reflectPoint(p: Vec2, a: Vec2, b: Vec2): Vec2 {
  const u = norm(sub(b, a));
  const d = sub(p, a);
  const along = scale(u, dot(d, u));
  const q = add(a, sub(scale(along, 2), d));
  return { x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 };
}

// ---------------------------------------------------------------------------
// Segments, intersections and nearest points

export type Piece =
  | { kind: 'line'; a: Vec2; b: Vec2; /** index of the shape edge (from vertex i to i+1) */ edge: number }
  | { kind: 'arc'; arc: ArcDef; edge: number };

/** A shape as straight edges and arcs (splines and ellipses as their sampled edges). */
export function shapePieces(s: CadShape): Piece[] {
  switch (s.kind) {
    case 'circle':
      return [{ kind: 'arc', arc: { c: s.pts[0], r: s.r ?? 0, a0: 0, a1: TAU, ccw: true }, edge: 0 }];
    case 'arc': {
      const a = s.pts.length === 3 ? arcThrough(s.pts[0], s.pts[1], s.pts[2]) : null;
      return a ? [{ kind: 'arc', arc: a, edge: 0 }] : s.pts.length >= 2 ? [{ kind: 'line', a: s.pts[0], b: s.pts[s.pts.length - 1], edge: 0 }] : [];
    }
    case 'point':
      return [];
    case 'spline':
    case 'ellipse': {
      const pts = shapeOutline(s);
      const closed = s.kind === 'ellipse' || !!s.closed;
      const out: Piece[] = [];
      const m = closed ? pts.length : pts.length - 1;
      for (let i = 0; i < m; i++) out.push({ kind: 'line', a: pts[i], b: pts[(i + 1) % pts.length], edge: -1 });
      return out;
    }
    default: {
      const out: Piece[] = [];
      const m = s.closed ? s.pts.length : s.pts.length - 1;
      for (let i = 0; i < m; i++) out.push({ kind: 'line', a: s.pts[i], b: s.pts[(i + 1) % s.pts.length], edge: i });
      return out;
    }
  }
}

/** Intersections of the infinite lines/circles of two pieces, filtered to points on both pieces (unless `infinite`). */
export function intersectPieces(p: Piece, q: Piece, infinite = false): Vec2[] {
  const out: Vec2[] = [];
  if (p.kind === 'line' && q.kind === 'line') {
    const d = sub(p.b, p.a);
    const e = sub(q.b, q.a);
    const den = d.x * e.y - d.y * e.x;
    if (Math.abs(den) < 1e-9) return out;
    const w = sub(q.a, p.a);
    const t = (w.x * e.y - w.y * e.x) / den;
    const s = (w.x * d.y - w.y * d.x) / den;
    if (infinite || (t >= -1e-6 && t <= 1 + 1e-6 && s >= -1e-6 && s <= 1 + 1e-6)) out.push(add(p.a, scale(d, t)));
    return out;
  }
  if (p.kind === 'arc' && q.kind === 'line') return intersectPieces(q, p, infinite);
  if (p.kind === 'line' && q.kind === 'arc') {
    const d = sub(p.b, p.a);
    const f = sub(p.a, q.arc.c);
    const A = dot(d, d);
    const B = 2 * dot(f, d);
    const C = dot(f, f) - q.arc.r * q.arc.r;
    const disc = B * B - 4 * A * C;
    if (A < 1e-12 || disc < 0) return out;
    const sq = Math.sqrt(disc);
    for (const t of disc < 1e-12 ? [-B / (2 * A)] : [(-B - sq) / (2 * A), (-B + sq) / (2 * A)]) {
      const x = add(p.a, scale(d, t));
      const ang = Math.atan2(x.y - q.arc.c.y, x.x - q.arc.c.x);
      if (infinite || (t >= -1e-6 && t <= 1 + 1e-6 && inSweep(q.arc, ang))) out.push(x);
    }
    return out;
  }
  if (p.kind === 'arc' && q.kind === 'arc') {
    const c0 = p.arc.c;
    const c1 = q.arc.c;
    const D = dist(c0, c1);
    const r0 = p.arc.r;
    const r1 = q.arc.r;
    if (D < 1e-9 || D > r0 + r1 + 1e-9 || D < Math.abs(r0 - r1) - 1e-9) return out;
    const a = (r0 * r0 - r1 * r1 + D * D) / (2 * D);
    const h = Math.sqrt(Math.max(0, r0 * r0 - a * a));
    const u = scale(sub(c1, c0), 1 / D);
    const m = add(c0, scale(u, a));
    const cands = h < 1e-9 ? [m] : [add(m, scale(perp(u), h)), sub(m, scale(perp(u), h))];
    for (const x of cands) {
      const t0 = Math.atan2(x.y - c0.y, x.x - c0.x);
      const t1 = Math.atan2(x.y - c1.y, x.x - c1.x);
      if (infinite || (inSweep(p.arc, t0) && inSweep(q.arc, t1))) out.push(x);
    }
  }
  return out;
}

/** Nearest point of a piece to p. */
export function nearestOnPiece(pc: Piece, p: Vec2): { point: Vec2; d: number } {
  if (pc.kind === 'line') {
    const ab = sub(pc.b, pc.a);
    const l2 = dot(ab, ab);
    const t = l2 < 1e-12 ? 0 : Math.max(0, Math.min(1, dot(sub(p, pc.a), ab) / l2));
    const q = add(pc.a, scale(ab, t));
    return { point: q, d: dist(p, q) };
  }
  const a = pc.arc;
  const t = Math.atan2(p.y - a.c.y, p.x - a.c.x);
  if (inSweep(a, t)) {
    const q = arcPoint(a, t);
    return { point: q, d: dist(p, q) };
  }
  const e0 = arcPoint(a, a.a0);
  const e1 = arcPoint(a, a.a1);
  return dist(p, e0) <= dist(p, e1) ? { point: e0, d: dist(p, e0) } : { point: e1, d: dist(p, e1) };
}

/** Foot of the perpendicular from p onto the line (or circle) of a piece, when it lies on the piece. */
export function perpendicularFoot(pc: Piece, from: Vec2): Vec2 | null {
  if (pc.kind === 'line') {
    const ab = sub(pc.b, pc.a);
    const l2 = dot(ab, ab);
    if (l2 < 1e-12) return null;
    const t = dot(sub(from, pc.a), ab) / l2;
    if (t < -1e-6 || t > 1 + 1e-6) return null;
    return add(pc.a, scale(ab, t));
  }
  const a = pc.arc;
  const t = Math.atan2(from.y - a.c.y, from.x - a.c.x);
  if (dist(from, a.c) < 1e-9) return null;
  if (inSweep(a, t)) return arcPoint(a, t);
  if (inSweep(a, t + Math.PI)) return arcPoint(a, t + Math.PI);
  return null;
}

/** Snap points of a shape: vertices, segment midpoints, circle/arc centres and quadrants. */
export function shapeSnapPoints(s: CadShape): Vec2[] {
  if (s.kind === 'circle') {
    const c = s.pts[0];
    const r = s.r ?? 0;
    return [c, { x: c.x + r, y: c.y }, { x: c.x - r, y: c.y }, { x: c.x, y: c.y + r }, { x: c.x, y: c.y - r }];
  }
  if (s.kind === 'ellipse') return [s.pts[0], ...ellipsePoints(s.pts[0], s.rx ?? 1, s.ry ?? 1, s.rot ?? 0, 4)];
  if (s.kind === 'arc') {
    const a = s.pts.length === 3 ? arcThrough(s.pts[0], s.pts[1], s.pts[2]) : null;
    return a ? [s.pts[0], s.pts[2], a.c, arcMid(a)] : [...s.pts];
  }
  if (s.kind === 'point' || s.kind === 'spline') return [...s.pts];
  const out = [...s.pts];
  const n = s.kind === 'polyline' && s.closed ? s.pts.length : s.pts.length - 1;
  for (let i = 0; i < n; i++) {
    const p = s.pts[i];
    const q = s.pts[(i + 1) % s.pts.length];
    out.push({ x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 });
  }
  return out;
}

// ---------------------------------------------------------------------------
// Editing (Fillet, Chamfer, Trim, Extend, Offset, Break, Join)

/** Intersection of the infinite lines a1-a2 and b1-b2. */
export function lineLineX(a1: Vec2, a2: Vec2, b1: Vec2, b2: Vec2): Vec2 | null {
  const r = intersectPieces({ kind: 'line', a: a1, b: a2, edge: 0 }, { kind: 'line', a: b1, b: b2, edge: 0 }, true);
  return r[0] ?? null;
}

export interface LineEnds {
  a: Vec2;
  b: Vec2;
}

/**
 * Fillet two lines (Chief: Fillet Two Lines): trim or extend both to meet,
 * joined by an arc of `radius` (0 = a sharp corner). `pickA`/`pickB` are
 * points on the parts of each line that are kept. Returns the new lines
 * and the arc (start, a point on it, end), or null when they are parallel.
 */
export function filletLines(l1: LineEnds, pickA: Vec2, l2: LineEnds, pickB: Vec2, radius: number): { l1: LineEnds; l2: LineEnds; arc: [Vec2, Vec2, Vec2] | null } | null {
  const X = lineLineX(l1.a, l1.b, l2.a, l2.b);
  if (!X) return null;
  // Which end of each line stays: the end on the picked side of the corner.
  const keep = (l: LineEnds, pick: Vec2): Vec2 => {
    const u = norm(sub(l.b, l.a));
    const side = dot(sub(pick, X), u);
    const ta = dot(sub(l.a, X), u);
    const tb = dot(sub(l.b, X), u);
    if (Math.sign(ta) === Math.sign(side) && Math.sign(tb) === Math.sign(side)) return Math.abs(ta) >= Math.abs(tb) ? l.a : l.b;
    return Math.sign(ta) === Math.sign(side) ? l.a : l.b;
  };
  const k1 = keep(l1, pickA);
  const k2 = keep(l2, pickB);
  const d1 = norm(sub(k1, X));
  const d2 = norm(sub(k2, X));
  if (radius <= 1e-6) return { l1: { a: k1, b: X }, l2: { a: k2, b: X }, arc: null };
  const cosT = Math.max(-1, Math.min(1, dot(d1, d2)));
  const theta = Math.acos(cosT);
  if (theta < 1e-6 || Math.PI - theta < 1e-6) return null;
  const t = radius / Math.tan(theta / 2);
  if (t > dist(k1, X) + 1e-6 || t > dist(k2, X) + 1e-6) return null;
  const t1 = add(X, scale(d1, t));
  const t2 = add(X, scale(d2, t));
  const bis = norm(add(d1, d2));
  const c = add(X, scale(bis, radius / Math.sin(theta / 2)));
  const mid = sub(c, scale(bis, radius));
  return { l1: { a: k1, b: t1 }, l2: { a: k2, b: t2 }, arc: [t1, mid, t2] };
}

/** Chamfer two lines: trim/extend both to the corner, then cut it back by d1 and d2. */
export function chamferLines(l1: LineEnds, pickA: Vec2, l2: LineEnds, pickB: Vec2, d1: number, d2: number): { l1: LineEnds; l2: LineEnds; cut: [Vec2, Vec2] | null } | null {
  const f = filletLines(l1, pickA, l2, pickB, 0);
  if (!f) return null;
  const X = f.l1.b;
  const e1 = norm(sub(f.l1.a, X));
  const e2 = norm(sub(f.l2.a, X));
  if (d1 <= 1e-6 && d2 <= 1e-6) return { l1: f.l1, l2: f.l2, cut: null };
  if (d1 > dist(f.l1.a, X) || d2 > dist(f.l2.a, X)) return null;
  const c1 = add(X, scale(e1, d1));
  const c2 = add(X, scale(e2, d2));
  return { l1: { a: f.l1.a, b: c1 }, l2: { a: f.l2.a, b: c2 }, cut: [c1, c2] };
}

/** Points where a segment a-b crosses any of the boundary pieces, as parameters t in (0,1). */
export function crossings(a: Vec2, b: Vec2, boundary: Piece[]): number[] {
  const seg: Piece = { kind: 'line', a, b, edge: 0 };
  const L2 = dot(sub(b, a), sub(b, a));
  const ts: number[] = [];
  for (const pc of boundary) {
    for (const x of intersectPieces(seg, pc)) {
      const t = L2 > 1e-12 ? dot(sub(x, a), sub(b, a)) / L2 : 0;
      if (t > 1e-6 && t < 1 - 1e-6) ts.push(t);
    }
  }
  return ts.sort((x, y) => x - y);
}

/**
 * Trim a line at the boundaries: remove the part between the boundary
 * crossings around `pick` (or from the end to the nearest crossing).
 * Returns the remaining pieces (zero, one or two).
 */
export function trimLine(a: Vec2, b: Vec2, pick: Vec2, boundary: Piece[]): [Vec2, Vec2][] | null {
  const ts = crossings(a, b, boundary);
  if (!ts.length) return null;
  const ab = sub(b, a);
  const L2 = dot(ab, ab);
  const tp = L2 > 1e-12 ? dot(sub(pick, a), ab) / L2 : 0;
  let lo = 0;
  let hi = 1;
  for (const t of ts) {
    if (t <= tp) lo = t;
    else {
      hi = t;
      break;
    }
  }
  const at = (t: number): Vec2 => add(a, scale(ab, t));
  const out: [Vec2, Vec2][] = [];
  if (lo > 1e-6) out.push([a, at(lo)]);
  if (hi < 1 - 1e-6) out.push([at(hi), b]);
  return out;
}

/** Extend the end of a line nearer `pick` to the nearest boundary it would reach. */
export function extendLine(a: Vec2, b: Vec2, pick: Vec2, boundary: Piece[]): { a: Vec2; b: Vec2 } | null {
  const endB = dist(pick, b) <= dist(pick, a);
  const from = endB ? a : b;
  const to = endB ? b : a;
  const u = norm(sub(to, from));
  const ray: Piece = { kind: 'line', a: to, b: add(to, scale(u, 1e6)), edge: 0 };
  let best: Vec2 | null = null;
  let bestD = Infinity;
  for (const pc of boundary) {
    for (const x of intersectPieces(ray, pc)) {
      const d = dot(sub(x, to), u);
      if (d > 1e-6 && d < bestD) {
        bestD = d;
        best = x;
      }
    }
  }
  if (!best) return null;
  return endB ? { a, b: best } : { a: best, b };
}

/** Offset a polyline (open or closed) by distance d to the left of its direction (negative = right). */
export function offsetPolyline(pts: Vec2[], d: number, closed: boolean): Vec2[] {
  const n = pts.length;
  if (n < 2) return [...pts];
  const seg = (i: number): [Vec2, Vec2] => {
    const a = pts[i];
    const b = pts[(i + 1) % n];
    const nn = perp(norm(sub(b, a)));
    return [add(a, scale(nn, d)), add(b, scale(nn, d))];
  };
  const m = closed ? n : n - 1;
  const segs = Array.from({ length: m }, (_, i) => seg(i));
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    if (!closed && i === 0) {
      out.push(segs[0][0]);
      continue;
    }
    if (!closed && i === n - 1) {
      out.push(segs[m - 1][1]);
      continue;
    }
    const prev = segs[(i - 1 + m) % m];
    const next = segs[i % m];
    const x = lineLineX(prev[0], prev[1], next[0], next[1]);
    out.push(x ?? next[0]);
  }
  return out.map((p) => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 }));
}

/** Join two open polylines/lines that share an end (within tol) into one point list, or null. */
export function joinChains(p: Vec2[], q: Vec2[], tol = 0.5): Vec2[] | null {
  const pe = p[p.length - 1];
  const ps = p[0];
  const qs = q[0];
  const qe = q[q.length - 1];
  if (dist(pe, qs) <= tol) return [...p, ...q.slice(1)];
  if (dist(pe, qe) <= tol) return [...p, ...[...q].reverse().slice(1)];
  if (dist(ps, qe) <= tol) return [...q, ...p.slice(1)];
  if (dist(ps, qs) <= tol) return [...[...q].reverse(), ...p.slice(1)];
  return null;
}

/** Drop interior vertices where the path goes straight on. */
export function dropCollinear(pts: Vec2[], closed = false): Vec2[] {
  if (pts.length < 3) return pts;
  const out: Vec2[] = [];
  const n = pts.length;
  for (let i = 0; i < n; i++) {
    if (!closed && (i === 0 || i === n - 1)) {
      out.push(pts[i]);
      continue;
    }
    const a = pts[(i - 1 + n) % n];
    const b = pts[i];
    const c = pts[(i + 1) % n];
    const u = norm(sub(b, a));
    const v = norm(sub(c, b));
    if (Math.abs(u.x * v.y - u.y * v.x) < 1e-6 && dot(u, v) > 0) continue;
    out.push(b);
  }
  return out;
}
