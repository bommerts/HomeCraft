// Pure geometry for ceilings: room frames, ceiling height fields (flat,
// vaulted, cathedral, tray, roof-following), polygon insets, lifting a room
// polygon onto a piecewise-planar height field, coffer grids and wall top
// profiles. No DOM, no App: everything here is unit-tested.

import * as THREE from 'three';
import { add, cross, dist, dot, lineIntersect, norm, perp, pointInPolygon, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';

/** An infinite line through p with unit direction d. */
export interface Line {
  p: Vec2;
  d: Vec2;
}

const EPS = 1e-6;

// ---------------------------------------------------------------------------
// Polygons

/** Drop repeated points and vertices where the outline runs straight on. */
export function simplifyPolygon(poly: Vec2[], tol = 1e-3): Vec2[] {
  let pts: Vec2[] = [];
  for (const p of poly) {
    const last = pts[pts.length - 1];
    if (!last || dist(last, p) > tol) pts.push(p);
  }
  if (pts.length > 1 && dist(pts[0], pts[pts.length - 1]) <= tol) pts.pop();
  let changed = true;
  while (changed && pts.length > 3) {
    changed = false;
    for (let i = 0; i < pts.length; i++) {
      const a = pts[(i - 1 + pts.length) % pts.length];
      const b = pts[i];
      const c = pts[(i + 1) % pts.length];
      const ab = sub(b, a);
      const bc = sub(c, b);
      const L = Math.hypot(ab.x, ab.y) * Math.hypot(bc.x, bc.y);
      if (L < 1e-12 || (Math.abs(cross(ab, bc)) / L < 1e-6 && dot(ab, bc) > 0)) {
        pts = pts.filter((_, k) => k !== i);
        changed = true;
        break;
      }
    }
  }
  return pts;
}

/** The polygon with positive area (counter-clockwise in x/y algebra: interior on the left of each edge). */
export function ccw(poly: Vec2[]): Vec2[] {
  return polygonArea(poly) < 0 ? [...poly].reverse() : poly;
}

function segmentsCross(a: Vec2, b: Vec2, c: Vec2, d: Vec2): boolean {
  const d1 = cross(sub(b, a), sub(c, a));
  const d2 = cross(sub(b, a), sub(d, a));
  const d3 = cross(sub(d, c), sub(a, c));
  const d4 = cross(sub(d, c), sub(b, c));
  return ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS)) && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS));
}

/** True when no two non-adjacent edges cross. */
export function isSimple(poly: Vec2[]): boolean {
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    for (let j = i + 2; j < n; j++) {
      if (i === 0 && j === n - 1) continue;
      if (segmentsCross(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n])) return false;
    }
  }
  return true;
}

/**
 * Offset a polygon inward by `inset` (mitred corners). Returns the inset
 * polygon (counter-clockwise), or null when the polygon is too small for that
 * inset (edges flip over or the outline crosses itself).
 */
export function offsetPolygon(poly: Vec2[], inset: number): Vec2[] | null {
  const pts = ccw(simplifyPolygon(poly));
  const n = pts.length;
  if (n < 3) return null;
  if (inset <= 0) return pts.map((p) => ({ ...p }));
  const lines = pts.map((p, i) => {
    const d = norm(sub(pts[(i + 1) % n], p));
    return { p: add(p, scale(perp(d), inset)), d };
  });
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const prev = lines[(i - 1 + n) % n];
    const cur = lines[i];
    out.push(lineIntersect(prev.p, prev.d, cur.p, cur.d) ?? cur.p);
  }
  for (let i = 0; i < n; i++) {
    const e = sub(out[(i + 1) % n], out[i]);
    if (dot(e, lines[i].d) <= 0.01) return null;
  }
  if (polygonArea(out) < 1 || !isSimple(out)) return null;
  // Every inset point must stay inside the original outline.
  if (!out.every((p) => pointInPolygon(p, pts))) return null;
  return out;
}

/** Plan triangles of a simple polygon (any winding). */
export function triangulate(poly: Vec2[]): [Vec2, Vec2, Vec2][] {
  const pts = simplifyPolygon(poly);
  if (pts.length < 3) return [];
  const faces = THREE.ShapeUtils.triangulateShape(
    pts.map((p) => new THREE.Vector2(p.x, p.y)),
    [],
  );
  return faces.map((f) => [pts[f[0]], pts[f[1]], pts[f[2]]] as [Vec2, Vec2, Vec2]);
}

/** Plan triangles of a ring: the outer polygon minus one inner polygon inside it. */
export function triangulateRing(outer: Vec2[], inner: Vec2[]): [Vec2, Vec2, Vec2][] {
  const o = ccw(simplifyPolygon(outer));
  const h = ccw(simplifyPolygon(inner)).reverse();
  if (o.length < 3 || h.length < 3) return [];
  const all = [...o, ...h];
  const faces = THREE.ShapeUtils.triangulateShape(
    o.map((p) => new THREE.Vector2(p.x, p.y)),
    [h.map((p) => new THREE.Vector2(p.x, p.y))],
  );
  return faces.map((f) => [all[f[0]], all[f[1]], all[f[2]]] as [Vec2, Vec2, Vec2]);
}

/** Signed distance of p from a line (positive on the line's left). */
function side(l: Line, p: Vec2): number {
  return cross(l.d, sub(p, l.p));
}

/** Clip a convex polygon to one side of a line (sign +1: left, -1: right). */
function clipConvex(poly: Vec2[], l: Line, sign: number): Vec2[] {
  const out: Vec2[] = [];
  const tol = 1e-7;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const dp = sign * side(l, p);
    const dq = sign * side(l, q);
    if (dp >= -tol) out.push(p);
    if ((dp > tol && dq < -tol) || (dp < -tol && dq > tol)) {
      const t = dp / (dp - dq);
      out.push({ x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t });
    }
  }
  return out;
}

/** Split triangles along a line so that none straddles it. */
export function splitTriangles(tris: [Vec2, Vec2, Vec2][], l: Line): [Vec2, Vec2, Vec2][] {
  const out: [Vec2, Vec2, Vec2][] = [];
  const tol = 1e-6;
  for (const t of tris) {
    const ds = t.map((p) => side(l, p));
    if (Math.max(...ds) <= tol || Math.min(...ds) >= -tol) {
      out.push(t);
      continue;
    }
    for (const sign of [1, -1]) {
      const piece = clipConvex(t, l, sign);
      for (let i = 1; i + 1 < piece.length; i++) {
        const tri: [Vec2, Vec2, Vec2] = [piece[0], piece[i], piece[i + 1]];
        if (Math.abs(polygonArea(tri)) > 1e-8) out.push(tri);
      }
    }
  }
  return out;
}

export function centroid(t: Vec2[]): Vec2 {
  let x = 0;
  let y = 0;
  for (const p of t) {
    x += p.x;
    y += p.y;
  }
  return { x: x / t.length, y: y / t.length };
}

/** The lines through each edge of a polygon. */
export function edgeLines(poly: Vec2[]): Line[] {
  const out: Line[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    if (dist(p, q) > 1e-6) out.push({ p, d: norm(sub(q, p)) });
  }
  return out;
}

/**
 * Parameter ranges [t0, t1] along the line p + d*t that lie inside `poly`
 * and outside every hole.
 */
export function lineIntervals(poly: Vec2[], holes: Vec2[][], l: Line): [number, number][] {
  const ts: number[] = [];
  for (const pg of [poly, ...holes]) {
    for (let i = 0; i < pg.length; i++) {
      const a = pg[i];
      const b = pg[(i + 1) % pg.length];
      const da = side(l, a);
      const db = side(l, b);
      if ((da > 0) === (db > 0) || Math.abs(da - db) < 1e-12) continue;
      const x = add(a, scale(sub(b, a), da / (da - db)));
      ts.push(dot(sub(x, l.p), l.d));
    }
  }
  ts.sort((a, b) => a - b);
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < ts.length; i++) {
    const t0 = ts[i];
    const t1 = ts[i + 1];
    if (t1 - t0 < 1e-6) continue;
    const m = add(l.p, scale(l.d, (t0 + t1) / 2));
    if (!pointInPolygon(m, poly) || holes.some((h) => pointInPolygon(m, h))) continue;
    const last = out[out.length - 1];
    if (last && Math.abs(last[1] - t0) < 1e-6) last[1] = t1;
    else out.push([t0, t1]);
  }
  return out;
}

/** Remove the spans `cuts` from a list of sorted intervals. */
export function subtractIntervals(list: [number, number][], cuts: [number, number][]): [number, number][] {
  let cur = list.map((r) => [...r] as [number, number]);
  for (const [c0, c1] of cuts) {
    const next: [number, number][] = [];
    for (const [a, b] of cur) {
      if (c1 <= a || c0 >= b) {
        next.push([a, b]);
        continue;
      }
      if (c0 > a) next.push([a, c0]);
      if (c1 < b) next.push([c1, b]);
    }
    cur = next;
  }
  return cur.filter(([a, b]) => b - a > 0.25);
}

// ---------------------------------------------------------------------------
// Room frame

/**
 * A room's local axes: `u` (the ridge / long direction) and `v` across it,
 * with the room's extents along each. Local coordinates: s = p·u, t = p·v.
 */
export interface RoomFrame {
  u: Vec2;
  v: Vec2;
  s0: number;
  s1: number;
  t0: number;
  t1: number;
}

/** The room's dominant wall direction, folded to the axis nearest plan x (angle in [-45°, 45°)). */
export function dominantAxis(poly: Vec2[]): Vec2 {
  let cx = 0;
  let cy = 0;
  for (let i = 0; i < poly.length; i++) {
    const e = sub(poly[(i + 1) % poly.length], poly[i]);
    const L = Math.hypot(e.x, e.y);
    if (L < 1e-9) continue;
    const a = Math.atan2(e.y, e.x) * 4;
    cx += L * Math.cos(a);
    cy += L * Math.sin(a);
  }
  if (Math.hypot(cx, cy) < 1e-9) return { x: 1, y: 0 };
  let ang = Math.atan2(cy, cx) / 4;
  if (ang >= Math.PI / 4) ang -= Math.PI / 2;
  const r = (x: number): number => (Math.abs(x) < 1e-12 ? 0 : x);
  return { x: r(Math.cos(ang)), y: r(Math.sin(ang)) };
}

export function extents(poly: Vec2[], axis: Vec2): [number, number] {
  let lo = Infinity;
  let hi = -Infinity;
  for (const p of poly) {
    const s = dot(p, axis);
    lo = Math.min(lo, s);
    hi = Math.max(hi, s);
  }
  return [lo, hi];
}

/**
 * The frame for a ceiling: `u` runs along the room's x axis ('x'), its y axis
 * ('y'), or its longer side ('auto'); `v` points toward +x/+y.
 */
export function roomFrame(poly: Vec2[], direction: 'auto' | 'x' | 'y'): RoomFrame {
  const ax = dominantAxis(poly);
  const ay = perp(ax);
  const [xs0, xs1] = extents(poly, ax);
  const [ys0, ys1] = extents(poly, ay);
  const along = direction === 'x' ? ax : direction === 'y' ? ay : xs1 - xs0 >= ys1 - ys0 - 1e-6 ? ax : ay;
  let v = perp(along);
  if (v.x + v.y < 0) v = scale(v, -1);
  const u = along;
  const [s0, s1] = extents(poly, u);
  const [t0, t1] = extents(poly, v);
  return { u, v, s0, s1, t0, t1 };
}

/** A line of constant t (running along u) in a frame. */
export function lineAlongU(f: RoomFrame, t: number): Line {
  return { p: scale(f.v, t), d: f.u };
}

/** A line of constant s (running along v) in a frame. */
export function lineAlongV(f: RoomFrame, s: number): Line {
  return { p: scale(f.u, s), d: f.v };
}

// ---------------------------------------------------------------------------
// Height fields

/**
 * A ceiling surface over a room: the finished ceiling height above the floor
 * at any plan point. Fields are planar between their `creases`. Fields with
 * steps (vertical trays) pick the piece by `region`, a point inside the
 * piece being evaluated (e.g. a triangle's centroid).
 */
export interface CeilingField {
  at(p: Vec2, region?: Vec2): number;
  creases: Line[];
  /** True when the surface steps (vertical tray sides) rather than bends. */
  stepped?: boolean;
}

export function flatField(h: number): CeilingField {
  return { at: () => h, creases: [] };
}

/**
 * The plane of a shed vault: height `h` along the low wall (at t0, or t1
 * when `lowAtMax`), rising at `pitch` / 12 across the room.
 */
export function vaultedPiece(f: RoomFrame, h: number, pitch: number, lowAtMax: boolean): PlanePiece {
  const k = pitch / 12;
  return lowAtMax ? { c: h + k * f.t1, g: scale(f.v, -k) } : { c: h - k * f.t0, g: scale(f.v, k) };
}

/** The two planes of a cathedral: height `h` at both long walls, rising at `pitch` / 12 to a ridge down the middle. */
export function cathedralPieces(f: RoomFrame, h: number, pitch: number): PlanePiece[] {
  const k = pitch / 12;
  return [
    { c: h - k * f.t0, g: scale(f.v, k) },
    { c: h + k * f.t1, g: scale(f.v, -k) },
  ];
}

/**
 * A shed vault: height `h` along the low wall (at t0, or t1 when `lowAtMax`),
 * rising at `pitch` / 12 across the room.
 */
export function vaultedField(f: RoomFrame, h: number, pitch: number, lowAtMax: boolean): CeilingField {
  return envelopeField([vaultedPiece(f, h, pitch, lowAtMax)], h);
}

/** A cathedral: height `h` at both long walls, rising at `pitch` / 12 to a ridge down the middle. */
export function cathedralField(f: RoomFrame, h: number, pitch: number): CeilingField {
  return envelopeField(cathedralPieces(f, h, pitch), h);
}

/** Peak height of a vault or cathedral. */
export function slopedPeak(f: RoomFrame, h: number, pitch: number, kind: 'vaulted' | 'cathedral'): number {
  const w = f.t1 - f.t0;
  return h + (pitch / 12) * (kind === 'vaulted' ? w : w / 2);
}

export interface TrayLayout {
  /** Inner edge of the flat perimeter band (where the tray starts). */
  inner: Vec2[];
  /** Outline of the tray's flat top (equal to `inner` for vertical sides). */
  top: Vec2[];
  /** Heights (above the floor) of the perimeter band and of the tray's top. */
  bandY: number;
  topY: number;
  sloped: boolean;
}

/**
 * A tray ceiling in a room: a flat band of width `inset` around the walls and
 * a centre `rise` higher (raised into the ceiling when `recess`, else the band
 * drops below the ceiling height `h`). Sloped sides run at 45°. Null when the
 * room is too small for the inset.
 */
export function trayLayout(
  poly: Vec2[],
  h: number,
  opts: { inset: number; rise: number; sides: 'vertical' | 'sloped'; recess: boolean },
): TrayLayout | null {
  const inner = offsetPolygon(poly, opts.inset);
  if (!inner) return null;
  let top = inner;
  let sloped = false;
  if (opts.sides === 'sloped') {
    const t = offsetPolygon(poly, opts.inset + opts.rise);
    if (t) {
      top = t;
      sloped = true;
    }
  }
  const bandY = opts.recess ? h : h - opts.rise;
  const topY = opts.recess ? h + opts.rise : h;
  return { inner, top, bandY, topY, sloped };
}

export function trayField(t: TrayLayout): CeilingField {
  const n = t.inner.length;
  if (!t.sloped) {
    return {
      at: (p, region) => (pointInPolygon(region ?? p, t.inner) ? t.topY : t.bandY),
      creases: edgeLines(t.inner),
      stepped: true,
    };
  }
  const rise = t.topY - t.bandY;
  const run = Math.max(1e-6, distToLine(t.top[0], { p: t.inner[0], d: norm(sub(t.inner[1 % n], t.inner[0])) }));
  const wedges = t.inner.map((p, i) => [p, t.inner[(i + 1) % n], t.top[(i + 1) % n], t.top[i]]);
  const lines: Line[] = t.inner.map((p, i) => ({ p, d: norm(sub(t.inner[(i + 1) % n], p)) }));
  const slope = (p: Vec2, i: number): number => {
    const a = t.inner[i];
    const d = norm(sub(t.inner[(i + 1) % n], a));
    const off = cross(d, sub(p, a));
    return t.bandY + rise * Math.min(1, Math.max(0, off / run));
  };
  return {
    at: (p, region) => {
      const r = region ?? p;
      if (!pointInPolygon(r, t.inner)) return t.bandY;
      if (pointInPolygon(r, t.top)) return t.topY;
      let best = 0;
      let bestD = Infinity;
      for (let i = 0; i < n; i++) {
        if (pointInPolygon(r, wedges[i])) return slope(p, i);
        const d = distToLine(r, lines[i]);
        if (d < bestD) {
          bestD = d;
          best = i;
        }
      }
      return slope(p, best);
    },
    creases: [...edgeLines(t.inner), ...edgeLines(t.top), ...t.inner.map((p, i) => ({ p, d: norm(sub(t.top[i], p)) }))],
  };
}

function distToLine(p: Vec2, l: Line): number {
  return Math.abs(cross(l.d, sub(p, l.p)));
}

/**
 * A planar surface h = c + g·p (heights above the room's floor), limited to
 * the plan polygon `outline` when there is one (roof planes, the rooms of
 * the floor above) or covering everything (a vault's own slope).
 */
export interface PlanePiece {
  outline?: Vec2[];
  c: number;
  g: Vec2;
}

export function pieceHeight(pl: PlanePiece, p: Vec2): number {
  return pl.c + dot(pl.g, p);
}

type Box = { x0: number; y0: number; x1: number; y1: number } | null;

function boxOf(poly: Vec2[] | undefined): Box {
  if (!poly) return null;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const p of poly) {
    x0 = Math.min(x0, p.x);
    y0 = Math.min(y0, p.y);
    x1 = Math.max(x1, p.x);
    y1 = Math.max(y1, p.y);
  }
  return { x0, y0, x1, y1 };
}

const boxesMeet = (a: Box, b: Box): boolean => !a || !b || (a.x0 <= b.x1 + 1e-6 && b.x0 <= a.x1 + 1e-6 && a.y0 <= b.y1 + 1e-6 && b.y0 <= a.y1 + 1e-6);

/**
 * The lower envelope of planar pieces, never below `h`: at each point the
 * lowest piece covering it (`h` where none does). This is a cathedral that
 * follows the underside of the roof planes, a vault capped by the roof and
 * the floor structure above it, or both slopes of a plain cathedral.
 */
export function envelopeField(pieces: PlanePiece[], h: number): CeilingField {
  const pick = (r: Vec2): PlanePiece | null => {
    let best: PlanePiece | null = null;
    let bestH = Infinity;
    for (const pl of pieces) {
      if (pl.outline && !pointInPolygon(r, pl.outline)) continue;
      const y = pieceHeight(pl, r);
      if (y < bestH) {
        bestH = y;
        best = pl;
      }
    }
    return best;
  };
  const boxes = pieces.map((pl) => boxOf(pl.outline));
  const creases: Line[] = [];
  for (let i = 0; i < pieces.length; i++) {
    const a = pieces[i];
    if (a.outline) creases.push(...edgeLines(a.outline));
    // Where the plane reaches the flat ceiling height.
    const gl = Math.hypot(a.g.x, a.g.y);
    if (gl > 1e-9) creases.push({ p: scale(a.g, (h - a.c) / (gl * gl)), d: norm(perp(a.g)) });
    for (let j = i + 1; j < pieces.length; j++) {
      if (!boxesMeet(boxes[i], boxes[j])) continue;
      const b = pieces[j];
      const n = sub(a.g, b.g);
      const nl = Math.hypot(n.x, n.y);
      if (nl < 1e-9) continue;
      creases.push({ p: scale(n, (b.c - a.c) / (nl * nl)), d: norm(perp(n)) });
    }
  }
  return {
    at: (p, region) => {
      const r = region ?? p;
      const pl = pick(r);
      if (!pl) return h;
      return pieceHeight(pl, r) > h ? Math.max(h, pieceHeight(pl, p)) : h;
    },
    creases,
  };
}

/**
 * The underside of roof planes over the room (a cathedral that follows the
 * roof): at each point the lowest plane covering it, never below `h`; `h`
 * where no plane covers the point.
 */
export function roofField(planes: PlanePiece[], h: number): CeilingField {
  return envelopeField(planes, h);
}

// ---------------------------------------------------------------------------
// Lifting a room onto a field

/** A plan triangle with the ceiling height at each corner. */
export interface LiftedTri {
  p: [Vec2, Vec2, Vec2];
  h: [number, number, number];
}

/**
 * Triangulate the room polygon, split the triangles along the field's creases
 * and the holes' edges, drop the pieces inside holes, and give every corner
 * its height. Each resulting triangle is planar on the field.
 */
export function liftTriangles(poly: Vec2[], holes: Vec2[][], field: CeilingField): LiftedTri[] {
  let tris = triangulate(poly);
  const lines = [...field.creases, ...holes.flatMap((h) => edgeLines(h))];
  for (const l of lines) tris = splitTriangles(tris, l);
  const out: LiftedTri[] = [];
  for (const t of tris) {
    const c = centroid(t);
    if (holes.some((h) => pointInPolygon(c, h))) continue;
    out.push({ p: t, h: [field.at(t[0], c), field.at(t[1], c), field.at(t[2], c)] });
  }
  return out;
}

/** 3D area of lifted triangles (the ceiling's surface area, square inches). */
export function liftedArea(tris: LiftedTri[]): number {
  let a = 0;
  for (const t of tris) {
    const [p, q, r] = t.p;
    const A = [p.x, t.h[0], p.y];
    const B = [q.x, t.h[1], q.y];
    const C = [r.x, t.h[2], r.y];
    const e1 = [B[0] - A[0], B[1] - A[1], B[2] - A[2]];
    const e2 = [C[0] - A[0], C[1] - A[1], C[2] - A[2]];
    const cx = e1[1] * e2[2] - e1[2] * e2[1];
    const cy = e1[2] * e2[0] - e1[0] * e2[2];
    const cz = e1[0] * e2[1] - e1[1] * e2[0];
    a += Math.hypot(cx, cy, cz) / 2;
  }
  return a;
}

export function maxHeight(tris: LiftedTri[], fallback: number): number {
  let m = -Infinity;
  for (const t of tris) for (const h of t.h) m = Math.max(m, h);
  return m === -Infinity ? fallback : m;
}

/** Perimeter of a closed polygon. */
export function perimeter(poly: Vec2[]): number {
  let s = 0;
  for (let i = 0; i < poly.length; i++) s += dist(poly[i], poly[(i + 1) % poly.length]);
  return s;
}

// ---------------------------------------------------------------------------
// Coffers

export interface CofferBeam {
  a: Vec2;
  b: Vec2;
}

export interface CofferLayout {
  /** Inner edge of the perimeter beam (null when the room is too small). */
  band: Vec2[] | null;
  /** Centre lines of the grid beams. */
  beams: CofferBeam[];
  /** Coffers along u and v, and in total. */
  nu: number;
  nv: number;
  count: number;
}

/** How many coffers fit along each side at (about) `spacing` on centre. */
export function cofferGrid(lenU: number, lenV: number, spacing: number): { nu: number; nv: number; count: number } {
  const n = (L: number): number => Math.max(1, Math.round(L / Math.max(spacing, 1)));
  const nu = n(lenU);
  const nv = n(lenV);
  return { nu, nv, count: nu * nv };
}

/**
 * A coffered ceiling: a perimeter beam `beamWidth` wide around the room and a
 * grid of beams dividing the room into coffers of about `spacing`. The beams
 * running along u are continuous; the ones along v stop at them.
 */
export function cofferLayout(poly: Vec2[], holes: Vec2[][], f: RoomFrame, spacing: number, beamWidth: number): CofferLayout {
  const band = offsetPolygon(poly, beamWidth);
  const S = f.s1 - f.s0;
  const T = f.t1 - f.t0;
  const { nu, nv, count } = cofferGrid(S, T, spacing);
  if (!band) return { band: null, beams: [], nu: 1, nv: 1, count: 1 };
  const beams: CofferBeam[] = [];
  const ts: number[] = [];
  for (let k = 1; k < nv; k++) ts.push(f.t0 + (k * T) / nv);
  const ss: number[] = [];
  for (let j = 1; j < nu; j++) ss.push(f.s0 + (j * S) / nu);
  const half = beamWidth / 2;
  for (const t of ts) {
    const l = lineAlongU(f, t);
    for (const [a, b] of subtractIntervals(lineIntervals(band, holes, l), [])) beams.push({ a: add(l.p, scale(l.d, a)), b: add(l.p, scale(l.d, b)) });
  }
  for (const s of ss) {
    const l = lineAlongV(f, s);
    const cuts = ts.map((t) => [t - half, t + half] as [number, number]);
    for (const [a, b] of subtractIntervals(lineIntervals(band, holes, l), cuts)) beams.push({ a: add(l.p, scale(l.d, a)), b: add(l.p, scale(l.d, b)) });
  }
  return { band, beams, nu, nv, count };
}

/** The rectangle of a beam of `width` centred on segment a-b. */
export function beamRect(a: Vec2, b: Vec2, width: number): Vec2[] {
  const n = scale(perp(norm(sub(b, a))), width / 2);
  return [add(a, n), add(b, n), sub(b, n), sub(a, n)];
}

// ---------------------------------------------------------------------------
// Wall top profiles

/** Height y at distance s along a wall (from end a). */
export interface ProfilePoint {
  s: number;
  y: number;
}

export function profileAt(profile: ProfilePoint[], s: number): number {
  if (!profile.length) return 0;
  if (s <= profile[0].s) return profile[0].y;
  for (let i = 1; i < profile.length; i++) {
    const p = profile[i - 1];
    const q = profile[i];
    if (s <= q.s) return q.s - p.s < 1e-9 ? q.y : p.y + ((q.y - p.y) * (s - p.s)) / (q.s - p.s);
  }
  return profile[profile.length - 1].y;
}

function dedupe(profile: ProfilePoint[]): ProfilePoint[] {
  const sorted = [...profile].sort((a, b) => a.s - b.s);
  const out: ProfilePoint[] = [];
  for (const p of sorted) {
    const last = out[out.length - 1];
    if (last && Math.abs(last.s - p.s) < 1e-6) last.y = Math.max(last.y, p.y);
    else out.push({ ...p });
  }
  return out;
}

/** The pointwise maximum of two profiles (with the points where they cross). */
export function mergeProfiles(a: ProfilePoint[], b: ProfilePoint[]): ProfilePoint[] {
  if (!a.length) return dedupe(b);
  if (!b.length) return dedupe(a);
  const ss = [...new Set([...a, ...b].map((p) => p.s))].sort((x, y) => x - y);
  const pts: ProfilePoint[] = [];
  for (let i = 0; i < ss.length; i++) {
    const s = ss[i];
    pts.push({ s, y: Math.max(profileAt(a, s), profileAt(b, s)) });
    if (i + 1 < ss.length) {
      const s2 = ss[i + 1];
      const d0 = profileAt(a, s) - profileAt(b, s);
      const d1 = profileAt(a, s2) - profileAt(b, s2);
      if ((d0 > 1e-9 && d1 < -1e-9) || (d0 < -1e-9 && d1 > 1e-9)) {
        const sx = s + ((s2 - s) * d0) / (d0 - d1);
        pts.push({ s: sx, y: Math.max(profileAt(a, sx), profileAt(b, sx)) });
      }
    }
  }
  return simplifyProfile(dedupe(pts));
}

/** Drop points that lie on the straight line between their neighbours. */
export function simplifyProfile(profile: ProfilePoint[]): ProfilePoint[] {
  if (profile.length <= 2) return profile;
  const out: ProfilePoint[] = [profile[0]];
  for (let i = 1; i + 1 < profile.length; i++) {
    const a = out[out.length - 1];
    const b = profile[i];
    const c = profile[i + 1];
    const yAt = a.y + ((c.y - a.y) * (b.s - a.s)) / Math.max(c.s - a.s, 1e-9);
    if (Math.abs(yAt - b.y) > 1e-4) out.push(b);
  }
  out.push(profile[profile.length - 1]);
  return out;
}

/**
 * The top of a wall (a -> b, `thickness`) that follows a ceiling field
 * between distances s0..s1 along it: at each point the higher of the
 * ceiling's heights over the wall's two faces (so the wall always reaches the
 * ceiling; any extra is hidden above it), sampled at the ends and wherever
 * the field bends, and just either side of a bend: where the field steps
 * (the edge of a roof plane capping a vault) the bend itself may fall on
 * either side, so the step comes out the same whatever stretch of the wall
 * is profiled. Fields never drop below their wall height beyond the room.
 */
export function fieldProfile(a: Vec2, b: Vec2, thickness: number, s0: number, s1: number, field: CeilingField): ProfilePoint[] {
  const u = norm(sub(b, a));
  const n = perp(u);
  const half = thickness / 2;
  const ss = new Set<number>([s0, s1]);
  for (const off of [-half, 0, half]) {
    const base = add(a, scale(n, off));
    for (const l of field.creases) {
      const den = cross(u, l.d);
      if (Math.abs(den) < 1e-9) continue;
      const s = cross(sub(l.p, base), l.d) / den;
      for (const x of [s - 0.01, s, s + 0.01]) if (x > s0 + 1e-6 && x < s1 - 1e-6) ss.add(x);
    }
  }
  const pts = [...ss]
    .sort((x, y) => x - y)
    .map((s) => {
      const c = add(a, scale(u, s));
      const y = Math.max(field.at(add(c, scale(n, half))), field.at(sub(c, scale(n, half))));
      return { s, y };
    });
  return simplifyProfile(dedupe(pts));
}
