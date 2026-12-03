// Terrain math (pure, no DOM or three.js): elevation interpolation from
// points and lines (a thin-plate spline, which reproduces planes exactly and
// passes through every control sample), terrain modifiers (hills, valleys,
// raised/lowered/flat regions) with smooth falloff, the flattened building
// pad, the elevation grid, and contour lines by marching squares.
//
// Two height scales are used:
//   elevation  — site elevation in the user's datum (what elevation points,
//                lines and contour labels show, e.g. 100'-0").
//   height     — absolute 3D height (Floor 1 = 0). The building pad sits at
//                finished grade: height = grade + (elevation - datum).
//
// Also: Chief's surface smoothing (spline, TIN or a blend), terrain breaks
// (regions interpolated separately), elevation regions (flat inside),
// terrain holes, the Absolute Elevation anchor (reference point / contour
// 0) and grade bands that keep straight driveways level across their width.

import { closestOnSegment, labelPoint, pointInPolygon, type Vec2 } from '../../core/geometry';
import { makeTinInterpolator } from './tin';

export interface Sample {
  x: number;
  y: number;
  z: number;
}

/** Terrain modifiers; a 'hole' is a Terrain Hole (cuts the surface, no height change). */
export type ModifierKind = 'hill' | 'valley' | 'flat' | 'raised' | 'lowered' | 'hole';

export interface ModifierShape {
  kind: ModifierKind;
  /** Closed polygon, or a circle (c + r). */
  pts?: Vec2[];
  c?: Vec2;
  r?: number;
  /** Rise (hill/raised) or depth (valley/lowered), positive inches. */
  height: number;
  /** Flat regions: level elevation (datum); null/absent = the average of the terrain inside. */
  elevation?: number | null;
}

export const smoothstep = (e0: number, e1: number, x: number): number => {
  if (e1 <= e0) return x < e0 ? 0 : 1;
  const t = Math.max(0, Math.min(1, (x - e0) / (e1 - e0)));
  return t * t * (3 - 2 * t);
};

// ---------------------------------------------------------------------------
// Interpolation

/** Merge samples closer than `tol` (averaging their z) so the spline system stays well conditioned. */
function mergeClose(samples: Sample[], tol: number): Sample[] {
  const cells = new Map<string, Sample & { n: number }>();
  const out: (Sample & { n: number })[] = [];
  for (const s of samples) {
    if (!Number.isFinite(s.x) || !Number.isFinite(s.y) || !Number.isFinite(s.z)) continue;
    const key = `${Math.round(s.x / tol)},${Math.round(s.y / tol)}`;
    const hit = cells.get(key);
    if (hit) {
      hit.z = (hit.z * hit.n + s.z) / (hit.n + 1);
      hit.n += 1;
    } else {
      const m = { ...s, n: 1 };
      cells.set(key, m);
      out.push(m);
    }
  }
  return out.map(({ x, y, z }) => ({ x, y, z }));
}

/** Solve A x = b in place (Gaussian elimination, partial pivoting). Returns null when singular. */
export function solveLinear(A: Float64Array, b: Float64Array, n: number): Float64Array | null {
  for (let c = 0; c < n; c++) {
    let piv = c;
    let best = Math.abs(A[c * n + c]);
    for (let r = c + 1; r < n; r++) {
      const v = Math.abs(A[r * n + c]);
      if (v > best) {
        best = v;
        piv = r;
      }
    }
    if (best < 1e-14) return null;
    if (piv !== c) {
      for (let k = 0; k < n; k++) {
        const t = A[c * n + k];
        A[c * n + k] = A[piv * n + k];
        A[piv * n + k] = t;
      }
      const t = b[c];
      b[c] = b[piv];
      b[piv] = t;
    }
    const d = A[c * n + c];
    for (let r = c + 1; r < n; r++) {
      const f = A[r * n + c] / d;
      if (f === 0) continue;
      for (let k = c; k < n; k++) A[r * n + k] -= f * A[c * n + k];
      b[r] -= f * b[c];
    }
  }
  const x = new Float64Array(n);
  for (let r = n - 1; r >= 0; r--) {
    let s = b[r];
    for (let k = r + 1; k < n; k++) s -= A[r * n + k] * x[k];
    x[r] = s / A[r * n + r];
  }
  for (let i = 0; i < n; i++) if (!Number.isFinite(x[i])) return null;
  return x;
}

const tpsU = (r2: number): number => (r2 > 1e-20 ? 0.5 * r2 * Math.log(r2) : 0);

/**
 * A smooth surface z(x, y) through the samples. No samples: 0. One sample or
 * equal heights: flat. Collinear samples: piecewise linear along the line,
 * constant across it. Otherwise a thin-plate spline (exact at the samples,
 * planar data stays planar).
 */
export function makeInterpolator(input: Sample[]): (x: number, y: number) => number {
  const s = mergeClose(input, 1);
  const n = s.length;
  if (n === 0) return () => 0;
  let zmin = Infinity;
  let zmax = -Infinity;
  for (const p of s) {
    zmin = Math.min(zmin, p.z);
    zmax = Math.max(zmax, p.z);
  }
  if (n === 1 || zmax - zmin < 1e-9) {
    const z = s.reduce((a, p) => a + p.z, 0) / n;
    return () => z;
  }
  let cx = 0;
  let cy = 0;
  for (const p of s) {
    cx += p.x;
    cy += p.y;
  }
  cx /= n;
  cy /= n;
  let scale = 1;
  for (const p of s) scale = Math.max(scale, Math.abs(p.x - cx), Math.abs(p.y - cy));
  // Principal axes: are the samples (nearly) on one line?
  let sxx = 0;
  let syy = 0;
  let sxy = 0;
  for (const p of s) {
    const dx = (p.x - cx) / scale;
    const dy = (p.y - cy) / scale;
    sxx += dx * dx;
    syy += dy * dy;
    sxy += dx * dy;
  }
  const tr = sxx + syy;
  const det = sxx * syy - sxy * sxy;
  const disc = Math.sqrt(Math.max(0, (tr * tr) / 4 - det));
  const l1 = tr / 2 + disc;
  const l2 = tr / 2 - disc;
  if (n < 3 || l2 < 1e-6 * l1) {
    // Along the major axis.
    let ax = 1;
    let ay = 0;
    if (Math.abs(sxy) > 1e-12) {
      ax = l1 - syy;
      ay = sxy;
    } else if (syy > sxx) {
      ax = 0;
      ay = 1;
    }
    const L = Math.hypot(ax, ay) || 1;
    ax /= L;
    ay /= L;
    const pts = s.map((p) => ({ t: (p.x - cx) * ax + (p.y - cy) * ay, z: p.z })).sort((a, b) => a.t - b.t);
    return (x, y) => {
      const t = (x - cx) * ax + (y - cy) * ay;
      if (t <= pts[0].t) return pts[0].z;
      const last = pts[pts.length - 1];
      if (t >= last.t) return last.z;
      let lo = 0;
      let hi = pts.length - 1;
      while (hi - lo > 1) {
        const mid = (lo + hi) >> 1;
        if (pts[mid].t <= t) lo = mid;
        else hi = mid;
      }
      const a = pts[lo];
      const b = pts[hi];
      return b.t - a.t < 1e-12 ? a.z : a.z + ((b.z - a.z) * (t - a.t)) / (b.t - a.t);
    };
  }
  // Thin-plate spline in normalized coordinates.
  const u = s.map((p) => (p.x - cx) / scale);
  const v = s.map((p) => (p.y - cy) / scale);
  const m = n + 3;
  const A = new Float64Array(m * m);
  const b = new Float64Array(m);
  for (let i = 0; i < n; i++) {
    for (let j = 0; j < n; j++) {
      const du = u[i] - u[j];
      const dv = v[i] - v[j];
      A[i * m + j] = tpsU(du * du + dv * dv);
    }
    A[i * m + i] += 1e-10;
    A[i * m + n] = 1;
    A[i * m + n + 1] = u[i];
    A[i * m + n + 2] = v[i];
    A[n * m + i] = 1;
    A[(n + 1) * m + i] = u[i];
    A[(n + 2) * m + i] = v[i];
    b[i] = s[i].z;
  }
  const sol = solveLinear(A, b, m);
  if (!sol) return idw(s);
  const w = sol.subarray(0, n);
  const a0 = sol[n];
  const a1 = sol[n + 1];
  const a2 = sol[n + 2];
  return (x, y) => {
    const px = (x - cx) / scale;
    const py = (y - cy) / scale;
    let z = a0 + a1 * px + a2 * py;
    for (let i = 0; i < n; i++) {
      const du = px - u[i];
      const dv = py - v[i];
      z += w[i] * tpsU(du * du + dv * dv);
    }
    return z;
  };
}

/** Inverse-distance weighting fallback. */
function idw(s: Sample[]): (x: number, y: number) => number {
  return (x, y) => {
    let num = 0;
    let den = 0;
    for (const p of s) {
      const d2 = (p.x - x) ** 2 + (p.y - y) ** 2;
      if (d2 < 1e-6) return p.z;
      const w = 1 / d2;
      num += w * p.z;
      den += w;
    }
    return den > 0 ? num / den : 0;
  };
}

/** Control samples from elevation points and lines (lines sampled along their length), at most `max`. */
export function elevationSamples(points: { p: Vec2; z: number }[], lines: { pts: Vec2[]; z: number; closed?: boolean }[], max = 320): Sample[] {
  const out: Sample[] = [];
  const pts = points.length > max ? points.filter((_, i) => i % Math.ceil(points.length / max) === 0) : points;
  for (const e of pts) out.push({ x: e.p.x, y: e.p.y, z: e.z });
  let total = 0;
  for (const l of lines) {
    const n = l.closed ? l.pts.length : l.pts.length - 1;
    for (let i = 0; i < n; i++) total += Math.hypot(l.pts[(i + 1) % l.pts.length].x - l.pts[i].x, l.pts[(i + 1) % l.pts.length].y - l.pts[i].y);
  }
  const budget = Math.max(8, max - out.length);
  const spacing = Math.max(24, total / budget);
  const lineSamples: Sample[] = [];
  for (const l of lines) {
    if (l.pts.length === 0) continue;
    if (l.pts.length === 1) {
      lineSamples.push({ x: l.pts[0].x, y: l.pts[0].y, z: l.z });
      continue;
    }
    const n = l.closed ? l.pts.length : l.pts.length - 1;
    let carry = 0;
    lineSamples.push({ x: l.pts[0].x, y: l.pts[0].y, z: l.z });
    for (let i = 0; i < n; i++) {
      const a = l.pts[i];
      const b = l.pts[(i + 1) % l.pts.length];
      const L = Math.hypot(b.x - a.x, b.y - a.y);
      if (L < 1e-6) continue;
      let d = spacing - carry;
      while (d <= L + 1e-6) {
        const t = Math.min(1, d / L);
        // Avoid duplicating the closing vertex on closed loops or the very end point added below.
        if (!(i === n - 1 && t > 1 - 1e-6)) {
          lineSamples.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, z: l.z });
        }
        d += spacing;
      }
      carry = L - (d - spacing);
    }
    if (!l.closed) {
      const e = l.pts[l.pts.length - 1];
      const prev = lineSamples[lineSamples.length - 1];
      if (!prev || Math.hypot(e.x - prev.x, e.y - prev.y) > 1e-6) lineSamples.push({ x: e.x, y: e.y, z: l.z });
    }
  }
  const rem = Math.max(0, max - out.length);
  if (lineSamples.length <= rem) {
    out.push(...lineSamples);
  } else if (rem > 0) {
    const step = lineSamples.length / rem;
    for (let i = 0; i < rem; i++) out.push(lineSamples[Math.floor(i * step)]);
  }
  return out;
}

// ---------------------------------------------------------------------------
// Grid

/** A regular grid: nx × ny cells of size `cell`, nodes (nx+1) × (ny+1), origin at (x0, y0). */
export interface GridSpec {
  x0: number;
  y0: number;
  cell: number;
  nx: number;
  ny: number;
}

export interface BBox {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export function bboxOf(pts: Vec2[]): BBox {
  const b = { minX: Infinity, minY: Infinity, maxX: -Infinity, maxY: -Infinity };
  for (const p of pts) {
    b.minX = Math.min(b.minX, p.x);
    b.minY = Math.min(b.minY, p.y);
    b.maxX = Math.max(b.maxX, p.x);
    b.maxY = Math.max(b.maxY, p.y);
  }
  return b;
}

/** A grid covering a box with about `targetCells` cells (at most maxPerAxis per side). */
export function gridSpecFor(b: BBox, targetCells: number, maxPerAxis = 250, minCell = 6): GridSpec {
  const w = Math.max(b.maxX - b.minX, 1);
  const h = Math.max(b.maxY - b.minY, 1);
  let cell = Math.sqrt((w * h) / Math.max(targetCells, 1));
  cell = Math.max(cell, minCell, w / maxPerAxis, h / maxPerAxis);
  const nx = Math.max(1, Math.ceil(w / cell - 1e-9));
  const ny = Math.max(1, Math.ceil(h / cell - 1e-9));
  return { x0: b.minX - (nx * cell - w) / 2, y0: b.minY - (ny * cell - h) / 2, cell, nx, ny };
}

/** Bilinear sample of node values (clamped to the grid). */
export function sampleGrid(spec: GridSpec, values: ArrayLike<number>, x: number, y: number): number {
  const fx = Math.max(0, Math.min(spec.nx, (x - spec.x0) / spec.cell));
  const fy = Math.max(0, Math.min(spec.ny, (y - spec.y0) / spec.cell));
  const i = Math.min(spec.nx - 1, Math.floor(fx));
  const j = Math.min(spec.ny - 1, Math.floor(fy));
  const tx = fx - i;
  const ty = fy - j;
  const W = spec.nx + 1;
  const v00 = values[j * W + i];
  const v10 = values[j * W + i + 1];
  const v01 = values[(j + 1) * W + i];
  const v11 = values[(j + 1) * W + i + 1];
  return v00 * (1 - tx) * (1 - ty) + v10 * tx * (1 - ty) + v01 * (1 - tx) * ty + v11 * tx * ty;
}

/** Distance from p to a polygon's boundary. */
export function distToBoundary(p: Vec2, poly: Vec2[]): number {
  let best = Infinity;
  for (let i = 0; i < poly.length; i++) {
    const d = closestOnSegment(p, poly[i], poly[(i + 1) % poly.length]).d;
    if (d < best) best = d;
  }
  return best;
}

// ---------------------------------------------------------------------------
// Field

let rawCache: { key: string; raw: Float64Array } | null = null;

/** Where the terrain is anchored in height (Chief: Absolute Elevation). */
export type FieldAnchor =
  /** Automatic: the average elevation along the buildings' footprints sits at grade. */
  | { kind: 'auto' }
  /** The terrain surface at plan point p sits at grade (Retain Surface Elevation At: Reference Point). */
  | { kind: 'point'; p: Vec2 }
  /** Elevation z sits at grade (Contour 0 → z = 0; an explicit pad elevation). */
  | { kind: 'elevation'; z: number };

/** A centreline whose cross-sections are held level (straight driveways, sidewalks): the terrain is graded to it. */
export interface GradeBand {
  id: string;
  line: Vec2[];
  width: number;
  /** Blend distance beyond the edges. */
  margin: number;
}

/** Elevation along a band's centreline (s = arc length). */
export interface BandProfile {
  s: Float64Array;
  z: Float64Array;
}

export interface FieldInput {
  perimeter: Vec2[];
  points: { p: Vec2; z: number }[];
  lines: { pts: Vec2[]; z: number; closed?: boolean }[];
  modifiers: ModifierShape[];
  /** Building footprints (outer wall faces) on the site level. */
  footprints: Vec2[][];
  /** Absolute height at which the anchor sits (finished grade or Chief's Surface At). */
  grade: number;
  /** Flatten the pad around the buildings. */
  pad: boolean;
  /** Flat margin around the footprints, and the blend width beyond it. */
  padMargin: number;
  padBlend: number;
  /** Legacy: elevation (datum) that sits at grade; null = automatic. Ignored when `anchor` is given. */
  datum: number | null;
  anchor?: FieldAnchor;
  targetCells: number;
  /** Chief's Terrain Surface Smoothing (default 'high': a thin-plate spline). */
  smoothing?: 'low' | 'medium' | 'high' | 'linear';
  /** Cut the terrain where the buildings stand (default true). */
  clipBuilding?: boolean;
  /** Terrain breaks: data on one side doesn't shape the other side. */
  breaks?: Vec2[][];
  /** Level cross-sections for line paving. */
  bands?: GradeBand[];
}

export interface TerrainField {
  spec: GridSpec;
  /** Site elevation (datum units) per node. */
  elev: Float64Array;
  /** Absolute 3D height per node. */
  h: Float64Array;
  /** Elevation that sits at grade (the building pad). */
  datum: number;
  grade: number;
  /** The Terrain Elevation Reference Point used (automatic: the footprint corner nearest the average). */
  refPoint: Vec2 | null;
  perimeter: Vec2[];
  holes: Vec2[][];
  /** Ranges over nodes inside the perimeter. */
  minElev: number;
  maxElev: number;
  minH: number;
  maxH: number;
  /** Level-section profiles of the grade bands by id. */
  bands: Map<string, BandProfile>;
  heightAt(x: number, y: number): number;
  elevAt(x: number, y: number): number;
  /** Inside the perimeter and outside the building holes. */
  inside(x: number, y: number): boolean;
}

/** Elevation of a band profile at arc length s. */
export function profileAt(p: BandProfile, s: number): number {
  const n = p.s.length;
  if (!n) return 0;
  if (s <= p.s[0]) return p.z[0];
  if (s >= p.s[n - 1]) return p.z[n - 1];
  let lo = 0;
  let hi = n - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (p.s[mid] <= s) lo = mid;
    else hi = mid;
  }
  const t = (s - p.s[lo]) / Math.max(1e-9, p.s[hi] - p.s[lo]);
  return p.z[lo] + (p.z[hi] - p.z[lo]) * t;
}

/** Closest point of a polyline: arc length s and distance d. */
export function nearestOnLine(line: Vec2[], p: Vec2): { s: number; d: number } {
  let acc = 0;
  let best = { s: 0, d: Infinity };
  for (let i = 0; i + 1 < line.length; i++) {
    const a = line[i];
    const b = line[i + 1];
    const L = Math.hypot(b.x - a.x, b.y - a.y);
    const c = closestOnSegment(p, a, b);
    if (c.d < best.d) best = { s: acc + c.t * L, d: c.d };
    acc += L;
  }
  return best;
}

function polylineLen(line: Vec2[]): number {
  let L = 0;
  for (let i = 0; i + 1 < line.length; i++) L += Math.hypot(line[i + 1].x - line[i].x, line[i + 1].y - line[i].y);
  return L;
}

/** Point at arc length s of a polyline, with the unit normal (left of the direction of travel). */
function arcPoint(line: Vec2[], s: number): { p: Vec2; n: Vec2 } {
  let acc = 0;
  for (let i = 0; i + 1 < line.length; i++) {
    const a = line[i];
    const b = line[i + 1];
    const L = Math.hypot(b.x - a.x, b.y - a.y);
    if (acc + L >= s || i + 2 === line.length) {
      const t = L > 0 ? Math.max(0, Math.min(1, (s - acc) / L)) : 0;
      const ux = L > 0 ? (b.x - a.x) / L : 1;
      const uy = L > 0 ? (b.y - a.y) / L : 0;
      return { p: { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }, n: { x: -uy, y: ux } };
    }
    acc += L;
  }
  return { p: { ...line[0] }, n: { x: 0, y: 1 } };
}

/**
 * Closest point of a polyline to p: arc length s, distance d, the side
 * (+1 left of the direction of travel, -1 right, 0 on it) and whether p
 * lies beyond one of its ends.
 */
export function projectSigned(line: Vec2[], p: Vec2): { s: number; d: number; sign: number; beyond: boolean } {
  let acc = 0;
  let best = { s: 0, d: Infinity, sign: 0, beyond: false };
  const last = line.length - 2;
  for (let i = 0; i + 1 < line.length; i++) {
    const a = line[i];
    const b = line[i + 1];
    const L = Math.hypot(b.x - a.x, b.y - a.y);
    const c = closestOnSegment(p, a, b);
    if (c.d < best.d) {
      const cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
      const raw = L > 0 ? ((p.x - a.x) * (b.x - a.x) + (p.y - a.y) * (b.y - a.y)) / (L * L) : 0;
      best = { s: acc + c.t * L, d: c.d, sign: Math.abs(cross) < 1e-9 ? 0 : cross > 0 ? 1 : -1, beyond: (i === 0 && raw < 0) || (i === last && raw > 1) };
    }
    acc += L;
  }
  return best;
}

/** Inner distance (to the boundary, positive inside) and its maximum, for a modifier. */
function modifierFrame(m: ModifierShape): { inner: (p: Vec2) => number; max: number; box: BBox } | null {
  if (m.c && m.r && m.r > 0) {
    const c = m.c;
    const r = m.r;
    return {
      inner: (p) => r - Math.hypot(p.x - c.x, p.y - c.y),
      max: r,
      box: { minX: c.x - r, minY: c.y - r, maxX: c.x + r, maxY: c.y + r },
    };
  }
  const poly = m.pts;
  if (!poly || poly.length < 3) return null;
  const box = bboxOf(poly);
  const inner = (p: Vec2): number => (pointInPolygon(p, poly) ? distToBoundary(p, poly) : -distToBoundary(p, poly));
  // Largest inner distance: sample a small grid plus the label point.
  let max = Math.max(0, inner(labelPoint(poly)));
  const N = 14;
  for (let a = 0; a <= N; a++) {
    for (let b = 0; b <= N; b++) {
      const p = { x: box.minX + ((box.maxX - box.minX) * a) / N, y: box.minY + ((box.maxY - box.minY) * b) / N };
      max = Math.max(max, inner(p));
    }
  }
  if (max <= 0) return null;
  return { inner, max, box };
}

/** The outline of a modifier (a circle as a polygon). */
export function modifierPolygon(m: ModifierShape, segments = 48): Vec2[] {
  if (m.c && m.r) {
    const out: Vec2[] = [];
    for (let i = 0; i < segments; i++) {
      const a = (i / segments) * Math.PI * 2;
      out.push({ x: m.c.x + Math.cos(a) * m.r, y: m.c.y + Math.sin(a) * m.r });
    }
    return out;
  }
  return m.pts ?? [];
}

/** Weight of a modifier at inner distance d (0 outside). */
function modifierWeight(kind: ModifierKind, d: number, max: number): number {
  if (d <= 0) return 0;
  if (kind === 'hill' || kind === 'valley') {
    const t = Math.min(1, d / max);
    return (1 - Math.cos(Math.PI * t)) / 2;
  }
  // Plateaus (raised, lowered, flat): ramp over a border band.
  const band = Math.min(max, Math.max(18, max * 0.35));
  return smoothstep(0, band, d);
}

/**
 * An interpolator for the chosen smoothing: the spline (high), a TIN
 * (linear), or a blend of both (low leans to the TIN, medium half and half).
 * The spline uses a thinned sample set; the TIN can take every sample.
 */
export function makeSurface(samples: Sample[], smoothing: FieldInput['smoothing'] = 'high', dense: Sample[] = samples): (x: number, y: number) => number {
  if (smoothing === 'linear' && dense.length >= 3) {
    const tin = makeTinInterpolator(mergeClose(dense, 1));
    if (tin) return tin;
  }
  const tps = makeInterpolator(samples);
  if (smoothing === 'high' || smoothing === 'linear' || dense.length < 3) return tps;
  const tin = makeTinInterpolator(mergeClose(dense, 1));
  if (!tin) return tps;
  const k = smoothing === 'low' ? 0.8 : 0.5;
  return (x, y) => tin(x, y) * k + tps(x, y) * (1 - k);
}

/**
 * Does segment a-b cross segment c-d? Points exactly on a line count as
 * being on its negative side, so a grid node lying on a break still has
 * its links on one side cut.
 */
function segmentsCross(a: Vec2, b: Vec2, c: Vec2, d: Vec2): boolean {
  const o = (p: Vec2, q: Vec2, r: Vec2): number => (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
  return o(c, d, a) > 0 !== o(c, d, b) > 0 && o(a, b, c) > 0 !== o(a, b, d) > 0;
}

/**
 * Label grid nodes by the region of the terrain they are in when terrain
 * breaks cut the links between neighbouring nodes. Returns one label per
 * node (0..count-1).
 */
export function breakRegions(spec: GridSpec, breaks: Vec2[][]): { label: Int32Array; count: number } {
  const W = spec.nx + 1;
  const H = spec.ny + 1;
  const n = W * H;
  const parent = new Int32Array(n);
  for (let k = 0; k < n; k++) parent[k] = k;
  const find = (k: number): number => {
    while (parent[k] !== k) {
      parent[k] = parent[parent[k]];
      k = parent[k];
    }
    return k;
  };
  const segs: [Vec2, Vec2][] = [];
  for (const b of breaks) for (let i = 0; i + 1 < b.length; i++) segs.push([b[i], b[i + 1]]);
  const node = (i: number, j: number): Vec2 => ({ x: spec.x0 + i * spec.cell, y: spec.y0 + j * spec.cell });
  const cut = (p: Vec2, q: Vec2): boolean => {
    for (const [a, b] of segs) {
      if (Math.max(a.x, b.x) < Math.min(p.x, q.x) || Math.min(a.x, b.x) > Math.max(p.x, q.x) || Math.max(a.y, b.y) < Math.min(p.y, q.y) || Math.min(a.y, b.y) > Math.max(p.y, q.y)) continue;
      if (segmentsCross(p, q, a, b)) return true;
    }
    return false;
  };
  for (let j = 0; j < H; j++) {
    for (let i = 0; i < W; i++) {
      const k = j * W + i;
      if (i + 1 < W && !cut(node(i, j), node(i + 1, j))) parent[find(k)] = find(k + 1);
      if (j + 1 < H && !cut(node(i, j), node(i, j + 1))) parent[find(k)] = find(k + W);
    }
  }
  const label = new Int32Array(n);
  const ids = new Map<number, number>();
  for (let k = 0; k < n; k++) {
    const r = find(k);
    let id = ids.get(r);
    if (id === undefined) {
      id = ids.size;
      ids.set(r, id);
    }
    label[k] = id;
  }
  return { label, count: ids.size };
}

/** Build the terrain field on a grid over the perimeter. */
export function computeField(input: FieldInput): TerrainField {
  const per = input.perimeter;
  const pb = bboxOf(per);
  const spec = gridSpecFor(pb, input.targetCells);
  const W = spec.nx + 1;
  const H = spec.ny + 1;
  const count = W * H;
  const nodeX = (i: number): number => spec.x0 + i * spec.cell;
  const nodeY = (j: number): number => spec.y0 + j * spec.cell;
  const nodeOf = (p: Vec2): number => {
    const i = Math.max(0, Math.min(spec.nx, Math.round((p.x - spec.x0) / spec.cell)));
    const j = Math.max(0, Math.min(spec.ny, Math.round((p.y - spec.y0) / spec.cell)));
    return j * W + i;
  };

  // Natural surface from the elevation data (cached: it only depends on the data, the grid, smoothing and breaks).
  const samples = elevationSamples(input.points, input.lines);
  const smoothing = input.smoothing ?? 'high';
  const dense = smoothing === 'high' ? samples : elevationSamples(input.points, input.lines, 6000);
  const breaks = (input.breaks ?? []).filter((b) => b.length >= 2);
  const key = JSON.stringify([spec, dense, smoothing, breaks]);
  if (!rawCache || rawCache.key !== key) {
    const raw = new Float64Array(count);
    const whole = makeSurface(samples, smoothing, dense);
    if (breaks.length) {
      // Each region the breaks cut off is interpolated from its own data.
      const { label, count: regions } = breakRegions(spec, breaks);
      const bySide: Sample[][] = Array.from({ length: regions }, () => []);
      const denseBySide: Sample[][] = Array.from({ length: regions }, () => []);
      for (const s of samples) bySide[label[nodeOf(s)]].push(s);
      for (const s of dense) denseBySide[label[nodeOf(s)]].push(s);
      const fns = bySide.map((list, r) => (list.length ? makeSurface(list, smoothing, denseBySide[r]) : whole));
      for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) raw[j * W + i] = fns[label[j * W + i]](nodeX(i), nodeY(j));
      // A break that doesn't divide the terrain: near it each side follows its own data,
      // blended back into the whole surface toward its ends and away from it (Chief).
      for (const b of breaks) {
        const L = polylineLen(b);
        if (L < 1) continue;
        const probe = arcPoint(b, L / 2);
        const off = spec.cell * 1.5;
        if (label[nodeOf({ x: probe.p.x + probe.n.x * off, y: probe.p.y + probe.n.y * off })] !== label[nodeOf({ x: probe.p.x - probe.n.x * off, y: probe.p.y - probe.n.y * off })]) continue;
        const sideOf = (s: Sample): number => projectSigned(b, s).sign;
        const keep = (list: Sample[], drop: number): Sample[] => list.filter((s) => sideOf(s) !== drop);
        const left = keep(samples, -1);
        const right = keep(samples, 1);
        const fL = left.length ? makeSurface(left, smoothing, keep(dense, -1)) : whole;
        const fR = right.length ? makeSurface(right, smoothing, keep(dense, 1)) : whole;
        const reach = Math.max(120, L / 2);
        const endBlend = Math.max(12, Math.min(120, L / 4));
        const bb = bboxOf(b);
        const i0 = Math.max(0, Math.floor((bb.minX - reach - spec.x0) / spec.cell));
        const i1 = Math.min(spec.nx, Math.ceil((bb.maxX + reach - spec.x0) / spec.cell));
        const j0 = Math.max(0, Math.floor((bb.minY - reach - spec.y0) / spec.cell));
        const j1 = Math.min(spec.ny, Math.ceil((bb.maxY + reach - spec.y0) / spec.cell));
        for (let j = j0; j <= j1; j++) {
          for (let i = i0; i <= i1; i++) {
            const p = { x: nodeX(i), y: nodeY(j) };
            const q = projectSigned(b, p);
            if (q.d >= reach || q.beyond) continue;
            const e = Math.min(q.s, L - q.s);
            const w = smoothstep(0, endBlend, e) * (1 - smoothstep(reach * 0.5, reach, q.d));
            if (w <= 0) continue;
            const f = q.sign >= 0 ? fL : fR;
            const k = j * W + i;
            raw[k] += (f(p.x, p.y) - raw[k]) * w;
          }
        }
      }
    } else for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) raw[j * W + i] = whole(nodeX(i), nodeY(j));
    // Elevation regions are flat inside.
    for (const l of input.lines) {
      if (!l.closed || l.pts.length < 3) continue;
      const b = bboxOf(l.pts);
      const i0 = Math.max(0, Math.floor((b.minX - spec.x0) / spec.cell));
      const i1 = Math.min(spec.nx, Math.ceil((b.maxX - spec.x0) / spec.cell));
      const j0 = Math.max(0, Math.floor((b.minY - spec.y0) / spec.cell));
      const j1 = Math.min(spec.ny, Math.ceil((b.maxY - spec.y0) / spec.cell));
      for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) if (pointInPolygon({ x: nodeX(i), y: nodeY(j) }, l.pts)) raw[j * W + i] = l.z;
    }
    rawCache = { key, raw };
  }
  const elev = new Float64Array(rawCache.raw);
  const rawAt = (p: Vec2): number => sampleGrid(spec, rawCache!.raw, p.x, p.y);

  // Modifiers: additive ones first, then flat regions. Holes don't change the surface.
  const ordered = input.modifiers.filter((m) => m.kind !== 'hole').sort((a, b) => (a.kind === 'flat' ? 1 : 0) - (b.kind === 'flat' ? 1 : 0));
  for (const m of ordered) {
    const f = modifierFrame(m);
    if (!f) continue;
    const i0 = Math.max(0, Math.floor((f.box.minX - spec.x0) / spec.cell));
    const i1 = Math.min(spec.nx, Math.ceil((f.box.maxX - spec.x0) / spec.cell));
    const j0 = Math.max(0, Math.floor((f.box.minY - spec.y0) / spec.cell));
    const j1 = Math.min(spec.ny, Math.ceil((f.box.maxY - spec.y0) / spec.cell));
    if (m.kind === 'flat') {
      let level = m.elevation;
      if (level === null || level === undefined || !Number.isFinite(level)) {
        let s = 0;
        let n = 0;
        for (let j = j0; j <= j1; j++) {
          for (let i = i0; i <= i1; i++) {
            if (f.inner({ x: nodeX(i), y: nodeY(j) }) > 0) {
              s += elev[j * W + i];
              n += 1;
            }
          }
        }
        const c = m.c ?? labelPoint(m.pts!);
        level = n ? s / n : rawAt(c);
      }
      for (let j = j0; j <= j1; j++) {
        for (let i = i0; i <= i1; i++) {
          const w = modifierWeight('flat', f.inner({ x: nodeX(i), y: nodeY(j) }), f.max);
          if (w > 0) elev[j * W + i] += (level - elev[j * W + i]) * w;
        }
      }
      continue;
    }
    const sign = m.kind === 'valley' || m.kind === 'lowered' ? -1 : 1;
    const amount = sign * Math.abs(m.height);
    for (let j = j0; j <= j1; j++) {
      for (let i = i0; i <= i1; i++) {
        const w = modifierWeight(m.kind, f.inner({ x: nodeX(i), y: nodeY(j) }), f.max);
        if (w > 0) elev[j * W + i] += amount * w;
      }
    }
  }
  const surfaceAt = (p: Vec2): number => sampleGrid(spec, elev, p.x, p.y);

  // Datum: the elevation that sits at grade, and the reference point.
  const fps = input.footprints.filter((fp) => fp.length >= 3);
  const anchor: FieldAnchor = input.anchor ?? (input.datum === null || !Number.isFinite(input.datum) ? { kind: 'auto' } : { kind: 'elevation', z: input.datum });
  let datum: number;
  let refPoint: Vec2 | null = null;
  if (anchor.kind === 'elevation') datum = anchor.z;
  else if (anchor.kind === 'point') {
    datum = surfaceAt(anchor.p);
    refPoint = { ...anchor.p };
  } else {
    let sum = 0;
    let n = 0;
    for (const fp of fps) {
      for (let i = 0; i < fp.length; i++) {
        const a = fp[i];
        const b = fp[(i + 1) % fp.length];
        const L = Math.hypot(b.x - a.x, b.y - a.y);
        const k = Math.max(1, Math.ceil(L / 24));
        for (let s = 0; s < k; s++) {
          sum += surfaceAt({ x: a.x + ((b.x - a.x) * s) / k, y: a.y + ((b.y - a.y) * s) / k });
          n += 1;
        }
      }
    }
    if (n) {
      datum = sum / n;
      // Chief's reference point: the footprint corner whose elevation is closest to that average.
      let best = Infinity;
      for (const fp of fps) {
        for (const c of fp) {
          const d = Math.abs(surfaceAt(c) - datum);
          if (d < best) {
            best = d;
            refPoint = { ...c };
          }
        }
      }
    } else {
      const c = labelPoint(per);
      datum = surfaceAt(c);
      refPoint = c;
    }
  }

  // The building pad: flat at the datum under and around the buildings.
  if (input.pad && fps.length) {
    const reach = input.padMargin + input.padBlend;
    const fb = bboxOf(fps.flat());
    for (let j = 0; j < H; j++) {
      const y = nodeY(j);
      if (y < fb.minY - reach || y > fb.maxY + reach) continue;
      for (let i = 0; i < W; i++) {
        const x = nodeX(i);
        if (x < fb.minX - reach || x > fb.maxX + reach) continue;
        const p = { x, y };
        let d = Infinity;
        for (const fp of fps) {
          if (pointInPolygon(p, fp)) {
            d = 0;
            break;
          }
          d = Math.min(d, distToBoundary(p, fp));
        }
        const w = smoothstep(input.padMargin, reach, d);
        const k = j * W + i;
        elev[k] = datum + (elev[k] - datum) * w;
      }
    }
  }

  // Grade bands: each cross-section level at the (smoothed) centreline elevation; the terrain is cut and filled to meet it.
  const bands = new Map<string, BandProfile>();
  for (const band of input.bands ?? []) {
    const line = band.line;
    if (line.length < 2 || band.width <= 0) continue;
    let L = 0;
    for (let i = 0; i + 1 < line.length; i++) L += Math.hypot(line[i + 1].x - line[i].x, line[i + 1].y - line[i].y);
    if (L < 1) continue;
    const step = Math.max(6, Math.min(24, spec.cell / 2));
    const n = Math.max(2, Math.ceil(L / step) + 1);
    const s = new Float64Array(n);
    const z0 = new Float64Array(n);
    let seg = 0;
    let acc = 0;
    for (let k = 0; k < n; k++) {
      const target = (L * k) / (n - 1);
      while (seg < line.length - 2 && acc + Math.hypot(line[seg + 1].x - line[seg].x, line[seg + 1].y - line[seg].y) < target) {
        acc += Math.hypot(line[seg + 1].x - line[seg].x, line[seg + 1].y - line[seg].y);
        seg += 1;
      }
      const a = line[seg];
      const b = line[seg + 1];
      const sl = Math.hypot(b.x - a.x, b.y - a.y);
      const t = sl > 0 ? Math.max(0, Math.min(1, (target - acc) / sl)) : 0;
      s[k] = target;
      z0[k] = surfaceAt({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
    }
    // Smooth the profile over about the band's width so it doesn't follow every bump.
    const win = Math.max(1, Math.round(band.width / 2 / (L / (n - 1))));
    const z = new Float64Array(n);
    for (let k = 0; k < n; k++) {
      let sum = 0;
      let c = 0;
      for (let q = Math.max(0, k - win); q <= Math.min(n - 1, k + win); q++) {
        sum += z0[q];
        c += 1;
      }
      z[k] = sum / c;
    }
    const profile = { s, z };
    bands.set(band.id, profile);
    const half = band.width / 2;
    const reach = half + Math.max(0, band.margin);
    const lb = bboxOf(line);
    const i0 = Math.max(0, Math.floor((lb.minX - reach - spec.x0) / spec.cell));
    const i1 = Math.min(spec.nx, Math.ceil((lb.maxX + reach - spec.x0) / spec.cell));
    const j0 = Math.max(0, Math.floor((lb.minY - reach - spec.y0) / spec.cell));
    const j1 = Math.min(spec.ny, Math.ceil((lb.maxY + reach - spec.y0) / spec.cell));
    for (let j = j0; j <= j1; j++) {
      for (let i = i0; i <= i1; i++) {
        const near = nearestOnLine(line, { x: nodeX(i), y: nodeY(j) });
        if (near.d >= reach) continue;
        const w = near.d <= half ? 1 : 1 - smoothstep(half, reach, near.d);
        const k = j * W + i;
        elev[k] += (profileAt(profile, near.s) - elev[k]) * w;
      }
    }
  }

  const h = new Float64Array(count);
  for (let k = 0; k < count; k++) h[k] = input.grade + (elev[k] - datum);

  const holes = [...(input.clipBuilding === false ? [] : fps), ...input.modifiers.filter((m) => m.kind === 'hole').map((m) => modifierPolygon(m)).filter((p) => p.length >= 3)];
  const inside = (x: number, y: number): boolean => {
    const p = { x, y };
    if (!pointInPolygon(p, per)) return false;
    for (const fp of holes) if (pointInPolygon(p, fp)) return false;
    return true;
  };
  let minElev = Infinity;
  let maxElev = -Infinity;
  for (let j = 0; j < H; j++) {
    for (let i = 0; i < W; i++) {
      if (!pointInPolygon({ x: nodeX(i), y: nodeY(j) }, per)) continue;
      const e = elev[j * W + i];
      minElev = Math.min(minElev, e);
      maxElev = Math.max(maxElev, e);
    }
  }
  if (minElev === Infinity) {
    for (let k = 0; k < count; k++) {
      minElev = Math.min(minElev, elev[k]);
      maxElev = Math.max(maxElev, elev[k]);
    }
  }
  const g = input.grade;
  const d0 = datum;
  return {
    spec,
    elev,
    h,
    datum: d0,
    grade: g,
    refPoint,
    perimeter: per,
    holes,
    minElev,
    maxElev,
    minH: g + minElev - d0,
    maxH: g + maxElev - d0,
    bands,
    heightAt: (x, y) => sampleGrid(spec, h, x, y),
    elevAt: (x, y) => sampleGrid(spec, elev, x, y),
    inside,
  };
}

// ---------------------------------------------------------------------------
// Contours (marching squares)

/**
 * Contour polylines of node values at `level`. Cells with a NaN corner are
 * skipped. Each polyline is open or closed (first point repeated at the end).
 */
export function contourLines(spec: GridSpec, values: ArrayLike<number>, level: number): Vec2[][] {
  const W = spec.nx + 1;
  const hCount = spec.nx * (spec.ny + 1);
  const val = (i: number, j: number): number => values[j * W + i];
  const pointCache = new Map<number, Vec2>();
  // Edge ids: horizontal (i,j)-(i+1,j) -> j*nx + i; vertical (i,j)-(i,j+1) -> hCount + j*W + i.
  const edgePoint = (id: number): Vec2 => {
    let p = pointCache.get(id);
    if (p) return p;
    let ax: number;
    let ay: number;
    let bx: number;
    let by: number;
    let va: number;
    let vb: number;
    if (id < hCount) {
      const j = Math.floor(id / spec.nx);
      const i = id - j * spec.nx;
      ax = i;
      ay = j;
      bx = i + 1;
      by = j;
      va = val(i, j);
      vb = val(i + 1, j);
    } else {
      const k = id - hCount;
      const j = Math.floor(k / W);
      const i = k - j * W;
      ax = i;
      ay = j;
      bx = i;
      by = j + 1;
      va = val(i, j);
      vb = val(i, j + 1);
    }
    const t = vb === va ? 0.5 : Math.max(0, Math.min(1, (level - va) / (vb - va)));
    p = { x: spec.x0 + (ax + (bx - ax) * t) * spec.cell, y: spec.y0 + (ay + (by - ay) * t) * spec.cell };
    pointCache.set(id, p);
    return p;
  };
  const segs: [number, number][] = [];
  for (let j = 0; j < spec.ny; j++) {
    for (let i = 0; i < spec.nx; i++) {
      const v0 = val(i, j);
      const v1 = val(i + 1, j);
      const v2 = val(i + 1, j + 1);
      const v3 = val(i, j + 1);
      if (Number.isNaN(v0) || Number.isNaN(v1) || Number.isNaN(v2) || Number.isNaN(v3)) continue;
      const c = (v0 >= level ? 1 : 0) | (v1 >= level ? 2 : 0) | (v2 >= level ? 4 : 0) | (v3 >= level ? 8 : 0);
      if (c === 0 || c === 15) continue;
      const eB = j * spec.nx + i; // (i,j)-(i+1,j)
      const eT = (j + 1) * spec.nx + i; // (i,j+1)-(i+1,j+1)
      const eL = hCount + j * W + i; // (i,j)-(i,j+1)
      const eR = hCount + j * W + i + 1; // (i+1,j)-(i+1,j+1)
      switch (c) {
        case 1:
        case 14:
          segs.push([eL, eB]);
          break;
        case 2:
        case 13:
          segs.push([eB, eR]);
          break;
        case 3:
        case 12:
          segs.push([eL, eR]);
          break;
        case 4:
        case 11:
          segs.push([eR, eT]);
          break;
        case 6:
        case 9:
          segs.push([eB, eT]);
          break;
        case 7:
        case 8:
          segs.push([eL, eT]);
          break;
        case 5:
        case 10: {
          const centerAbove = (v0 + v1 + v2 + v3) / 4 >= level;
          // c=5: corners 0 and 2 above. Connect around the corners that are "inside".
          if ((c === 5) === centerAbove) {
            segs.push([eL, eT]);
            segs.push([eB, eR]);
          } else {
            segs.push([eL, eB]);
            segs.push([eR, eT]);
          }
          break;
        }
      }
    }
  }
  // Join segments that share edge points into polylines.
  const byEdge = new Map<number, number[]>();
  segs.forEach(([a, b], k) => {
    for (const e of [a, b]) {
      const l = byEdge.get(e);
      if (l) l.push(k);
      else byEdge.set(e, [k]);
    }
  });
  const used = new Uint8Array(segs.length);
  const lines: Vec2[][] = [];
  const nextFrom = (edge: number): number => {
    const l = byEdge.get(edge);
    if (!l) return -1;
    for (const k of l) if (!used[k]) return k;
    return -1;
  };
  for (let k = 0; k < segs.length; k++) {
    if (used[k]) continue;
    used[k] = 1;
    const chain: number[] = [segs[k][0], segs[k][1]];
    // Extend forward from the end, then backward from the start.
    for (;;) {
      const end = chain[chain.length - 1];
      const n = nextFrom(end);
      if (n < 0) break;
      used[n] = 1;
      chain.push(segs[n][0] === end ? segs[n][1] : segs[n][0]);
    }
    const back: number[] = [];
    let start = chain[0];
    for (;;) {
      const n = nextFrom(start);
      if (n < 0) break;
      used[n] = 1;
      start = segs[n][0] === start ? segs[n][1] : segs[n][0];
      back.push(start);
    }
    const full = back.length ? [...back.reverse(), ...chain] : chain;
    lines.push(full.map(edgePoint));
  }
  return lines;
}

/** Chaikin corner cutting (keeps the ends of open lines). */
export function smoothPolyline(pts: Vec2[], passes = 1): Vec2[] {
  let cur = pts;
  for (let p = 0; p < passes; p++) {
    if (cur.length < 3) return cur;
    const closed = Math.hypot(cur[0].x - cur[cur.length - 1].x, cur[0].y - cur[cur.length - 1].y) < 1e-6;
    const out: Vec2[] = [];
    if (closed) {
      const ring = cur.slice(0, -1);
      for (let i = 0; i < ring.length; i++) {
        const a = ring[i];
        const b = ring[(i + 1) % ring.length];
        out.push({ x: 0.75 * a.x + 0.25 * b.x, y: 0.75 * a.y + 0.25 * b.y }, { x: 0.25 * a.x + 0.75 * b.x, y: 0.25 * a.y + 0.75 * b.y });
      }
      out.push(out[0]);
    } else {
      out.push(cur[0]);
      for (let i = 0; i + 1 < cur.length; i++) {
        const a = cur[i];
        const b = cur[i + 1];
        out.push({ x: 0.75 * a.x + 0.25 * b.x, y: 0.75 * a.y + 0.25 * b.y }, { x: 0.25 * a.x + 0.75 * b.x, y: 0.25 * a.y + 0.75 * b.y });
      }
      out.push(cur[cur.length - 1]);
    }
    cur = out;
  }
  return cur;
}

/** Intersection parameter t on a-b with c-d (both in [0,1]), or null. */
function segParam(a: Vec2, b: Vec2, c: Vec2, d: Vec2): number | null {
  const rx = b.x - a.x;
  const ry = b.y - a.y;
  const sx = d.x - c.x;
  const sy = d.y - c.y;
  const den = rx * sy - ry * sx;
  if (Math.abs(den) < 1e-12) return null;
  const t = ((c.x - a.x) * sy - (c.y - a.y) * sx) / den;
  const u = ((c.x - a.x) * ry - (c.y - a.y) * rx) / den;
  return t > 1e-9 && t < 1 - 1e-9 && u >= -1e-9 && u <= 1 + 1e-9 ? t : null;
}

/** Split a polyline into the pieces that lie inside a region bounded by `rings` (inside() decides). */
export function clipPolyline(pts: Vec2[], rings: Vec2[][], inside: (p: Vec2) => boolean): Vec2[][] {
  const out: Vec2[][] = [];
  let cur: Vec2[] = [];
  const flush = (): void => {
    if (cur.length >= 2) out.push(cur);
    cur = [];
  };
  for (let i = 0; i + 1 < pts.length; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    const ts = [0, 1];
    for (const ring of rings) {
      for (let k = 0; k < ring.length; k++) {
        const t = segParam(a, b, ring[k], ring[(k + 1) % ring.length]);
        if (t !== null) ts.push(t);
      }
    }
    ts.sort((x, y) => x - y);
    for (let k = 0; k + 1 < ts.length; k++) {
      const t0 = ts[k];
      const t1 = ts[k + 1];
      if (t1 - t0 < 1e-9) continue;
      const pa = { x: a.x + (b.x - a.x) * t0, y: a.y + (b.y - a.y) * t0 };
      const pb = { x: a.x + (b.x - a.x) * t1, y: a.y + (b.y - a.y) * t1 };
      const mid = { x: (pa.x + pb.x) / 2, y: (pa.y + pb.y) / 2 };
      if (inside(mid)) {
        if (!cur.length) cur.push(pa);
        cur.push(pb);
      } else flush();
    }
  }
  flush();
  return out;
}

// ---------------------------------------------------------------------------
// Perimeter

const grow = (b: BBox | null, m: number): BBox | null =>
  b && Number.isFinite(b.minX) ? { minX: b.minX - m, minY: b.minY - m, maxX: b.maxX + m, maxY: b.maxY + m } : null;

/**
 * The automatic terrain perimeter: the buildings' bounds plus a 25' yard on
 * every side, grown to take in the site objects (property lines, fences,
 * paving) with 5' to spare, at least 100' x 50' (Chief Architect's
 * default), whole feet.
 */
export function autoPerimeter(bounds: BBox | null, site: BBox | null = null): Vec2[] {
  const FT = 12;
  const parts = [grow(bounds, 25 * FT), grow(site, 5 * FT)].filter((b): b is BBox => !!b);
  let cx = 0;
  let cy = 0;
  let w = 100 * FT;
  let h = 50 * FT;
  if (parts.length) {
    const box = {
      minX: Math.min(...parts.map((b) => b.minX)),
      minY: Math.min(...parts.map((b) => b.minY)),
      maxX: Math.max(...parts.map((b) => b.maxX)),
      maxY: Math.max(...parts.map((b) => b.maxY)),
    };
    cx = (box.minX + box.maxX) / 2;
    cy = (box.minY + box.maxY) / 2;
    const bw = box.maxX - box.minX;
    const bh = box.maxY - box.minY;
    if (bw >= bh) {
      w = Math.max(bw, 100 * FT);
      h = Math.max(bh, 50 * FT);
    } else {
      w = Math.max(bw, 50 * FT);
      h = Math.max(bh, 100 * FT);
    }
  }
  w = Math.ceil(w / FT) * FT;
  h = Math.ceil(h / FT) * FT;
  let x0 = Math.round((cx - w / 2) / FT) * FT;
  let y0 = Math.round((cy - h / 2) / FT) * FT;
  // Rounding to whole feet must not cut off what the perimeter is meant to hold.
  for (const b of parts) {
    if (x0 > b.minX) x0 = Math.floor(b.minX / FT) * FT;
    if (y0 > b.minY) y0 = Math.floor(b.minY / FT) * FT;
  }
  const x1 = Math.max(x0 + w, ...parts.map((b) => Math.ceil(b.maxX / FT) * FT));
  const y1 = Math.max(y0 + h, ...parts.map((b) => Math.ceil(b.maxY / FT) * FT));
  return [
    { x: x0, y: y0 },
    { x: x1, y: y0 },
    { x: x1, y: y1 },
    { x: x0, y: y1 },
  ];
}
