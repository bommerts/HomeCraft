// Section caps: the solid cut faces of walls and floor platforms where a
// cross-section plane slices through them, as rectangles in the plane's own
// coordinates (t = distance along the cut line from its start, y = height).
// Pure geometry, so it is unit-tested; views.ts turns the rectangles into a
// poché mesh lying on the cut plane.

import type { Vec2 } from '../../core/geometry';
import { lineFrame, lineIntervals } from './math';

export interface CapRect {
  t0: number;
  t1: number;
  y0: number;
  y1: number;
}

export interface CapWall {
  /** Plan outline of the wall (after joins). */
  outline: Vec2[];
  a: Vec2;
  b: Vec2;
  thickness: number;
  /** Absolute bottom and top of the wall. */
  y0: number;
  y1: number;
  /** Doors and windows: distances along the wall from `a` and absolute heights of the hole. */
  holes: { s0: number; s1: number; y0: number; y1: number }[];
}

export interface CapSlab {
  poly: Vec2[];
  y0: number;
  y1: number;
  /** Openings cut through the slab (stairwells, rooms open below). */
  holes?: Vec2[][];
}

/** Ceiling finish (drywall) thickness under a ceiling platform, inches. */
export const CEILING_FINISH = 0.5;

/** Actual depth of a joist size id ('2x6' → 5.5"), or the default 2x6 for anything else. */
export function joistDepth(size: string | undefined): number {
  const m = /^\s*(\d+)\s*x\s*(\d+)\s*$/i.exec(size ?? '');
  const nominal = m ? Number(m[2]) : 6;
  // Dimensional lumber: 2x4 = 3 1/2", 2x6 = 5 1/2", 2x8 and up lose 3/4".
  return nominal <= 6 ? nominal - 0.5 : nominal - 0.75;
}

/**
 * The ceiling platform of a room with a flat ceiling at `ceiling` (absolute
 * height of the finished ceiling): the drywall finish below it and, when no
 * floor sits on it (a top floor under an attic), the ceiling joists above it.
 * A floor above brings its own floor platform from that height up.
 */
export function ceilingPlatform(poly: Vec2[], ceiling: number, floorAbove: boolean, joist: number): CapSlab {
  return { poly, y0: ceiling - CEILING_FINISH, y1: floorAbove ? ceiling : ceiling + Math.max(joist, 0) };
}

/** Remove a rectangle from a set of rectangles (each piece split into up to four). */
export function subtractRect(rects: CapRect[], h: CapRect): CapRect[] {
  const out: CapRect[] = [];
  for (const r of rects) {
    if (h.t1 <= r.t0 || h.t0 >= r.t1 || h.y1 <= r.y0 || h.y0 >= r.y1) {
      out.push(r);
      continue;
    }
    if (h.t0 > r.t0) out.push({ t0: r.t0, t1: h.t0, y0: r.y0, y1: r.y1 });
    if (h.t1 < r.t1) out.push({ t0: h.t1, t1: r.t1, y0: r.y0, y1: r.y1 });
    const t0 = Math.max(r.t0, h.t0);
    const t1 = Math.min(r.t1, h.t1);
    if (h.y0 > r.y0) out.push({ t0, t1, y0: r.y0, y1: h.y0 });
    if (h.y1 < r.y1) out.push({ t0, t1, y0: h.y1, y1: r.y1 });
  }
  return out.filter((r) => r.t1 - r.t0 > 1e-3 && r.y1 - r.y0 > 1e-3);
}

export interface SlicePlane {
  /** A point on the plane, its unit normal and two unit axes in it (u across, v up). */
  origin: [number, number, number];
  normal: [number, number, number];
  u: [number, number, number];
  v: [number, number, number];
}

export interface SlicePolygon {
  outer: Vec2[];
  holes: Vec2[][];
}

function signedArea(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) a += (poly[j].x - poly[i].x) * (poly[j].y + poly[i].y);
  return a / 2;
}

function inside(p: Vec2, poly: Vec2[]): boolean {
  let c = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const a = poly[i];
    const b = poly[j];
    if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) c = !c;
  }
  return c;
}

/**
 * The cross-section of a closed triangle mesh with a plane, as polygons
 * with holes in the plane's (u, v) coordinates. `tris` holds world
 * positions, nine numbers per triangle. Gaps in the outline up to `gap`
 * inches are bridged; an outline that stays open gives no polygon.
 */
export function sliceMesh(tris: ArrayLike<number>, plane: SlicePlane, gap = 1): SlicePolygon[] {
  const [ox, oy, oz] = plane.origin;
  const [nx, ny, nz] = plane.normal;
  const [ux, uy, uz] = plane.u;
  const [vx, vy, vz] = plane.v;
  const eps = 1e-7;
  const segs: [Vec2, Vec2][] = [];
  const d = [0, 0, 0];
  const P: number[][] = [[], [], []];
  for (let i = 0; i + 8 < tris.length; i += 9) {
    let pos = 0;
    let neg = 0;
    for (let k = 0; k < 3; k++) {
      const x = tris[i + k * 3] - ox;
      const y = tris[i + k * 3 + 1] - oy;
      const z = tris[i + k * 3 + 2] - oz;
      P[k] = [x, y, z];
      // A vertex exactly on the plane counts as in front of it (consistently, so loops still close).
      let s = x * nx + y * ny + z * nz;
      if (Math.abs(s) < eps) s = eps;
      d[k] = s;
      if (s > 0) pos++;
      else neg++;
    }
    if (!pos || !neg) continue;
    const pts: Vec2[] = [];
    for (let k = 0; k < 3; k++) {
      const k2 = (k + 1) % 3;
      if (d[k] > 0 === d[k2] > 0) continue;
      const f = d[k] / (d[k] - d[k2]);
      const x = P[k][0] + (P[k2][0] - P[k][0]) * f;
      const y = P[k][1] + (P[k2][1] - P[k][1]) * f;
      const z = P[k][2] + (P[k2][2] - P[k][2]) * f;
      pts.push({ x: x * ux + y * uy + z * uz, y: x * vx + y * vy + z * vz });
    }
    if (pts.length === 2) segs.push([pts[0], pts[1]]);
  }
  if (!segs.length) return [];
  // Join the segments into closed loops (endpoints welded to 1/100").
  const key = (p: Vec2): string => `${Math.round(p.x * 100)},${Math.round(p.y * 100)}`;
  const at = new Map<string, number[]>();
  segs.forEach(([a, b], i) => {
    for (const p of [a, b]) {
      const k = key(p);
      const list = at.get(k);
      if (list) list.push(i);
      else at.set(k, [i]);
    }
  });
  const used = new Uint8Array(segs.length);
  const loops: Vec2[][] = [];
  const near = (p: Vec2, q: Vec2): number => Math.hypot(p.x - q.x, p.y - q.y);
  for (let s = 0; s < segs.length; s++) {
    if (used[s]) continue;
    used[s] = 1;
    const start = segs[s][0];
    const loop: Vec2[] = [start];
    const startKey = key(start);
    let cur = segs[s][1];
    let closed = false;
    for (let guard = 0; guard < segs.length + 2; guard++) {
      const k = key(cur);
      if (k === startKey) {
        closed = true;
        break;
      }
      loop.push(cur);
      let next = (at.get(k) ?? []).find((j) => !used[j]);
      let flip = false;
      if (next === undefined) {
        // Built meshes are not always watertight (a trim face set in by 1/4"): bridge small gaps.
        if (loop.length >= 3 && near(cur, start) <= gap) {
          closed = true;
          break;
        }
        let best = gap;
        for (let j = 0; j < segs.length; j++) {
          if (used[j]) continue;
          const da = near(segs[j][0], cur);
          const db = near(segs[j][1], cur);
          if (da < best) {
            best = da;
            next = j;
            flip = false;
          }
          if (db < best) {
            best = db;
            next = j;
            flip = true;
          }
        }
        if (next === undefined) break;
        used[next] = 1;
        cur = flip ? segs[next][0] : segs[next][1];
        continue;
      }
      used[next] = 1;
      const [a, b] = segs[next];
      cur = key(a) === k ? b : a;
    }
    if (closed && loop.length >= 3 && Math.abs(signedArea(loop)) > 1e-4) loops.push(loop);
  }
  // Even-odd nesting: loops inside an odd number of others are holes of the smallest loop around them.
  const areas = loops.map((l) => Math.abs(signedArea(l)));
  const parents = loops.map((l, i) => loops.map((o, j) => (j !== i && areas[j] > areas[i] && inside(l[0], o) ? j : -1)).filter((j) => j >= 0));
  const out: SlicePolygon[] = [];
  const index = new Map<number, SlicePolygon>();
  loops.forEach((l, i) => {
    if (parents[i].length % 2 === 0) {
      const poly = { outer: l, holes: [] as Vec2[][] };
      index.set(i, poly);
      out.push(poly);
    }
  });
  loops.forEach((l, i) => {
    if (parents[i].length % 2 === 1) {
      const parent = parents[i].reduce((best, j) => (best < 0 || areas[j] < areas[best] ? j : best), -1);
      index.get(parent)?.holes.push(l);
    }
  });
  return out;
}

/** The cut faces of walls (minus their door and window holes) and slabs on the plane through a-b. */
export function sectionCaps(a: Vec2, b: Vec2, walls: CapWall[], slabs: CapSlab[]): CapRect[] {
  const out: CapRect[] = [];
  for (const w of walls) {
    let rects: CapRect[] = lineIntervals(a, b, w.outline).map(([t0, t1]) => ({ t0, t1, y0: w.y0, y1: w.y1 }));
    if (!rects.length) continue;
    const { u, n } = lineFrame(w.a, w.b);
    const half = w.thickness / 2 + 1;
    for (const h of w.holes) {
      const c0 = { x: w.a.x + u.x * h.s0, y: w.a.y + u.y * h.s0 };
      const c1 = { x: w.a.x + u.x * h.s1, y: w.a.y + u.y * h.s1 };
      const foot = [
        { x: c0.x + n.x * half, y: c0.y + n.y * half },
        { x: c1.x + n.x * half, y: c1.y + n.y * half },
        { x: c1.x - n.x * half, y: c1.y - n.y * half },
        { x: c0.x - n.x * half, y: c0.y - n.y * half },
      ];
      for (const [t0, t1] of lineIntervals(a, b, foot)) rects = subtractRect(rects, { t0, t1, y0: h.y0, y1: h.y1 });
    }
    out.push(...rects);
  }
  for (const s of slabs) {
    if (s.y1 - s.y0 <= 1e-3) continue;
    let rects: CapRect[] = lineIntervals(a, b, s.poly).map(([t0, t1]) => ({ t0, t1, y0: s.y0, y1: s.y1 }));
    for (const h of s.holes ?? []) {
      if (!rects.length) break;
      if (h.length < 3) continue;
      for (const [t0, t1] of lineIntervals(a, b, h)) rects = subtractRect(rects, { t0, t1, y0: s.y0 - 1, y1: s.y1 + 1 });
    }
    out.push(...rects);
  }
  return out;
}
