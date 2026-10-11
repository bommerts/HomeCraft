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

import { closestOnSegment, labelPoint, pointInPolygon, type Vec2 } from '../../core/geometry';

export interface Sample {
  x: number;
  y: number;
  z: number;
}

export type ModifierKind = 'hill' | 'valley' | 'flat' | 'raised' | 'lowered';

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
  for (const l of lines) {
    if (l.pts.length === 0) continue;
    if (l.pts.length === 1) {
      out.push({ x: l.pts[0].x, y: l.pts[0].y, z: l.z });
      continue;
    }
    const n = l.closed ? l.pts.length : l.pts.length - 1;
    for (let i = 0; i < n; i++) {
      const a = l.pts[i];
      const b = l.pts[(i + 1) % l.pts.length];
      const L = Math.hypot(b.x - a.x, b.y - a.y);
      const k = Math.max(1, Math.ceil(L / spacing));
      for (let j = 0; j < k; j++) out.push({ x: a.x + ((b.x - a.x) * j) / k, y: a.y + ((b.y - a.y) * j) / k, z: l.z });
    }
    if (!l.closed) {
      const e = l.pts[l.pts.length - 1];
      out.push({ x: e.x, y: e.y, z: l.z });
    }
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

export interface FieldInput {
  perimeter: Vec2[];
  points: { p: Vec2; z: number }[];
  lines: { pts: Vec2[]; z: number; closed?: boolean }[];
  modifiers: ModifierShape[];
  /** Building footprints (outer wall faces) on the site level. */
  footprints: Vec2[][];
  /** Absolute height of finished grade (the building pad). */
  grade: number;
  /** Flatten the pad around the buildings. */
  pad: boolean;
  /** Flat margin around the footprints, and the blend width beyond it. */
  padMargin: number;
  padBlend: number;
  /** Elevation (datum) that sits at grade; null = automatic (average along the footprints). */
  datum: number | null;
  targetCells: number;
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
  perimeter: Vec2[];
  holes: Vec2[][];
  /** Ranges over nodes inside the perimeter. */
  minElev: number;
  maxElev: number;
  minH: number;
  maxH: number;
  heightAt(x: number, y: number): number;
  elevAt(x: number, y: number): number;
  /** Inside the perimeter and outside the building holes. */
  inside(x: number, y: number): boolean;
}

let rawCache: { key: string; raw: Float64Array; interp: (x: number, y: number) => number } | null = null;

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

  // Natural surface from the elevation data (cached: it only depends on the data and the grid).
  const samples = elevationSamples(input.points, input.lines);
  const key = JSON.stringify([spec, samples]);
  if (!rawCache || rawCache.key !== key) {
    const interp = makeInterpolator(samples);
    const raw = new Float64Array(count);
    for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) raw[j * W + i] = interp(nodeX(i), nodeY(j));
    rawCache = { key, raw, interp };
  }
  const { raw, interp } = rawCache;
  const elev = new Float64Array(raw);

  // Datum: the elevation that sits at grade.
  let datum = input.datum;
  if (datum === null || !Number.isFinite(datum)) {
    let sum = 0;
    let n = 0;
    for (const fp of input.footprints) {
      for (let i = 0; i < fp.length; i++) {
        const a = fp[i];
        const b = fp[(i + 1) % fp.length];
        const L = Math.hypot(b.x - a.x, b.y - a.y);
        const k = Math.max(1, Math.ceil(L / 24));
        for (let s = 0; s < k; s++) {
          sum += interp(a.x + ((b.x - a.x) * s) / k, a.y + ((b.y - a.y) * s) / k);
          n += 1;
        }
      }
    }
    if (n) datum = sum / n;
    else {
      const c = labelPoint(per);
      datum = interp(c.x, c.y);
    }
  }

  // Modifiers: additive ones first, then flat regions.
  const ordered = [...input.modifiers].sort((a, b) => (a.kind === 'flat' ? 1 : 0) - (b.kind === 'flat' ? 1 : 0));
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
        level = n ? s / n : interp(c.x, c.y);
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

  // The building pad: flat at the datum under and around the buildings.
  const fps = input.footprints.filter((fp) => fp.length >= 3);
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

  const h = new Float64Array(count);
  for (let k = 0; k < count; k++) h[k] = input.grade + (elev[k] - datum);

  const holes = fps;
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
    perimeter: per,
    holes,
    minElev,
    maxElev,
    minH: g + minElev - d0,
    maxH: g + maxElev - d0,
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
    for (;;) {
      const start = chain[0];
      const n = nextFrom(start);
      if (n < 0) break;
      used[n] = 1;
      chain.unshift(segs[n][0] === start ? segs[n][1] : segs[n][0]);
    }
    lines.push(chain.map(edgePoint));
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

/**
 * The automatic terrain perimeter: the buildings' bounds plus a 25' yard on
 * every side, at least 100' x 50' (Chief Architect's default), whole feet.
 */
export function autoPerimeter(bounds: BBox | null): Vec2[] {
  const FT = 12;
  const margin = 25 * FT;
  let cx = 0;
  let cy = 0;
  let w = 100 * FT;
  let h = 50 * FT;
  if (bounds && Number.isFinite(bounds.minX)) {
    cx = (bounds.minX + bounds.maxX) / 2;
    cy = (bounds.minY + bounds.maxY) / 2;
    const bw = bounds.maxX - bounds.minX + 2 * margin;
    const bh = bounds.maxY - bounds.minY + 2 * margin;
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
  const x0 = Math.round((cx - w / 2) / FT) * FT;
  const y0 = Math.round((cy - h / 2) / FT) * FT;
  return [
    { x: x0, y: y0 },
    { x: x0 + w, y: y0 },
    { x: x0 + w, y: y0 + h },
    { x: x0, y: y0 + h },
  ];
}
