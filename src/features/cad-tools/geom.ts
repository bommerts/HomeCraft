// Pure geometry for CAD shapes: circles through three points, arc sweeps,
// sampling, lengths and transforms. No DOM.

import { dist, type Vec2 } from '../../core/geometry';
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

export function polylineLength(pts: Vec2[], closed = false): number {
  let s = 0;
  for (let i = 0; i + 1 < pts.length; i++) s += dist(pts[i], pts[i + 1]);
  if (closed && pts.length > 2) s += dist(pts[pts.length - 1], pts[0]);
  return s;
}

/** Length of a CAD shape's outline (circumference for circles). */
export function shapeLength(s: CadShape): number {
  if (s.kind === 'circle') return TAU * (s.r ?? 0);
  if (s.kind === 'arc' && s.pts.length === 3) {
    const a = arcThrough(s.pts[0], s.pts[1], s.pts[2]);
    if (a) return Math.abs(a.a1 - a.a0) * a.r;
  }
  return polylineLength(s.pts, s.kind === 'polyline' && !!s.closed);
}

/** Enclosed area of a closed shape in square inches (0 for open ones). */
export function shapeArea(s: CadShape): number {
  if (s.kind === 'circle') return Math.PI * (s.r ?? 0) ** 2;
  if (s.kind !== 'polyline' || !s.closed || s.pts.length < 3) return 0;
  let a = 0;
  for (let i = 0; i < s.pts.length; i++) {
    const p = s.pts[i];
    const q = s.pts[(i + 1) % s.pts.length];
    a += p.x * q.y - q.x * p.y;
  }
  return Math.abs(a / 2);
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

/** Snap points of a shape: vertices, segment midpoints, circle/arc centres. */
export function shapeSnapPoints(s: CadShape): Vec2[] {
  if (s.kind === 'circle') {
    const c = s.pts[0];
    const r = s.r ?? 0;
    return [c, { x: c.x + r, y: c.y }, { x: c.x - r, y: c.y }, { x: c.x, y: c.y + r }, { x: c.x, y: c.y - r }];
  }
  if (s.kind === 'arc') {
    const a = s.pts.length === 3 ? arcThrough(s.pts[0], s.pts[1], s.pts[2]) : null;
    return a ? [s.pts[0], s.pts[2], a.c] : [...s.pts];
  }
  const out = [...s.pts];
  const n = s.kind === 'polyline' && s.closed ? s.pts.length : s.pts.length - 1;
  for (let i = 0; i < n; i++) {
    const p = s.pts[i];
    const q = s.pts[(i + 1) % s.pts.length];
    out.push({ x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 });
  }
  return out;
}
