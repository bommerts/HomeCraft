// Feature edges for line-drawing techniques, found across many meshes at
// once (unlike THREE.EdgesGeometry, which works per mesh and per shared
// vertex). The model is built from separate pieces — wall segments meeting
// end to end, wall parts beside, below and above windows — whose end caps
// would otherwise draw seam lines across continuous surfaces.
//
// Every triangle edge is placed on its supporting line; edges on the same
// line are split at each other's end points (so partial overlaps match).
// Along each resulting interval, faces that exactly oppose each other (the
// back-to-back caps of two pieces) cancel out, and a line is drawn only
// where the remaining faces meet at a crease or a surface has an open edge.
//
// Also here: hashing triangle soups (so unchanged parts of the model reuse
// their edges after a rebuild) and the sketchy strokes of Hand Drawn Lines.

/** Matching tolerance for positions (1/32 inch) and directions. */
const Q = 32;
const QD = 2000;

interface LineGroup {
  /** Quantized key (direction and the line's point nearest the origin). */
  k0: number;
  k1: number;
  k2: number;
  k3: number;
  k4: number;
  k5: number;
  /** Unit direction and the line's point nearest the origin. */
  dx: number;
  dy: number;
  dz: number;
  ox: number;
  oy: number;
  oz: number;
  /** Edges on this line: t0, t1, nx, ny, nz per edge. */
  e: number[];
}

/**
 * Line segments (x0 y0 z0 x1 y1 z1 ...) of the feature edges of a triangle
 * soup given as world-space positions (9 numbers per triangle).
 * `thresholdDeg`: faces meeting at a smaller angle are treated as smooth.
 */
export function featureEdges(triangles: ArrayLike<number>, thresholdDeg = 30): number[] {
  const cosT = Math.cos((thresholdDeg * Math.PI) / 180);
  // Numeric hash -> groups with that hash (exact key compared on lookup).
  const groups = new Map<number, LineGroup | LineGroup[]>();
  const list: LineGroup[] = [];
  const n = triangles.length - (triangles.length % 9);
  const addEdge = (ax: number, ay: number, az: number, bx: number, by: number, bz: number, nx: number, ny: number, nz: number): void => {
    let dx = bx - ax;
    let dy = by - ay;
    let dz = bz - az;
    const len = Math.sqrt(dx * dx + dy * dy + dz * dz);
    if (len < 1 / Q) return;
    dx /= len;
    dy /= len;
    dz /= len;
    // Canonical direction so both orientations of an edge share a line.
    const eps = 1e-6;
    if (dx < -eps || (dx <= eps && dx >= -eps && (dy < -eps || (dy <= eps && dy >= -eps && dz < 0)))) {
      dx = -dx;
      dy = -dy;
      dz = -dz;
    }
    const ta = ax * dx + ay * dy + az * dz;
    const tb = bx * dx + by * dy + bz * dz;
    const ox = ax - ta * dx;
    const oy = ay - ta * dy;
    const oz = az - ta * dz;
    const k0 = Math.round(dx * QD);
    const k1 = Math.round(dy * QD);
    const k2 = Math.round(dz * QD);
    const k3 = Math.round(ox * Q);
    const k4 = Math.round(oy * Q);
    const k5 = Math.round(oz * Q);
    const h =
      (Math.imul(k0, 73856093) ^ Math.imul(k1, 19349663) ^ Math.imul(k2, 83492791) ^ Math.imul(k3, -1640531535) ^ Math.imul(k4, 40503) ^ Math.imul(k5, -2048144777)) | 0;
    const slot = groups.get(h);
    let g: LineGroup | undefined;
    if (slot) {
      if (Array.isArray(slot)) {
        for (const c of slot) if (c.k0 === k0 && c.k1 === k1 && c.k2 === k2 && c.k3 === k3 && c.k4 === k4 && c.k5 === k5) g = c;
      } else if (slot.k0 === k0 && slot.k1 === k1 && slot.k2 === k2 && slot.k3 === k3 && slot.k4 === k4 && slot.k5 === k5) g = slot;
    }
    if (!g) {
      g = { k0, k1, k2, k3, k4, k5, dx, dy, dz, ox, oy, oz, e: [] };
      list.push(g);
      if (!slot) groups.set(h, g);
      else if (Array.isArray(slot)) slot.push(g);
      else groups.set(h, [slot, g]);
    }
    g.e.push(ta < tb ? ta : tb, ta < tb ? tb : ta, nx, ny, nz);
  };
  for (let i = 0; i < n; i += 9) {
    const ax = triangles[i];
    const ay = triangles[i + 1];
    const az = triangles[i + 2];
    const bx = triangles[i + 3];
    const by = triangles[i + 4];
    const bz = triangles[i + 5];
    const cx = triangles[i + 6];
    const cy = triangles[i + 7];
    const cz = triangles[i + 8];
    const ux = bx - ax;
    const uy = by - ay;
    const uz = bz - az;
    const vx = cx - ax;
    const vy = cy - ay;
    const vz = cz - az;
    let nx = uy * vz - uz * vy;
    let ny = uz * vx - ux * vz;
    let nz = ux * vy - uy * vx;
    const len = Math.sqrt(nx * nx + ny * ny + nz * nz);
    if (len < 1e-9) continue;
    nx /= len;
    ny /= len;
    nz /= len;
    addEdge(ax, ay, az, bx, by, bz, nx, ny, nz);
    addEdge(bx, by, bz, cx, cy, cz, nx, ny, nz);
    addEdge(cx, cy, cz, ax, ay, az, nx, ny, nz);
  }

  const out: number[] = [];
  const tol = 1 / Q;
  const normals: number[] = [];
  const ts: number[] = [];
  const cuts: number[] = [];
  for (const g of list) {
    const e = g.e;
    const count = e.length / 5;
    // Fast paths: a lone edge is an open boundary; two edges over the same span are one crease test.
    if (count === 1) {
      out.push(g.ox + g.dx * e[0], g.oy + g.dy * e[0], g.oz + g.dz * e[0], g.ox + g.dx * e[1], g.oy + g.dy * e[1], g.oz + g.dz * e[1]);
      continue;
    }
    if (count === 2 && Math.abs(e[0] - e[5]) <= tol && Math.abs(e[1] - e[6]) <= tol) {
      normals.length = 0;
      normals.push(e[2], e[3], e[4], e[7], e[8], e[9]);
      if (isFeature(normals, cosT)) out.push(g.ox + g.dx * e[0], g.oy + g.dy * e[0], g.oz + g.dz * e[0], g.ox + g.dx * e[1], g.oy + g.dy * e[1], g.oz + g.dz * e[1]);
      continue;
    }
    // Elementary intervals between all end points on this line.
    ts.length = 0;
    for (let i = 0; i < e.length; i += 5) ts.push(e[i], e[i + 1]);
    ts.sort((a, b) => a - b);
    cuts.length = 0;
    for (const t of ts) if (!cuts.length || t - cuts[cuts.length - 1] > tol) cuts.push(t);
    if (cuts.length < 2) continue;
    let runStart: number | null = null;
    const flush = (end: number): void => {
      if (runStart === null) return;
      out.push(g.ox + g.dx * runStart, g.oy + g.dy * runStart, g.oz + g.dz * runStart, g.ox + g.dx * end, g.oy + g.dy * end, g.oz + g.dz * end);
      runStart = null;
    };
    for (let k = 0; k + 1 < cuts.length; k++) {
      const lo = cuts[k];
      const hi = cuts[k + 1];
      normals.length = 0;
      for (let i = 0; i < e.length; i += 5) if (e[i] <= lo + tol && e[i + 1] >= hi - tol) normals.push(e[i + 2], e[i + 3], e[i + 4]);
      const draw = isFeature(normals, cosT);
      if (draw && runStart === null) runStart = lo;
      else if (!draw) flush(lo);
    }
    flush(cuts[cuts.length - 1]);
  }
  return out;
}

/** Do faces with these normals (x, y, z triples) along an edge make a visible line? */
function isFeature(nr: number[], cosT: number): boolean {
  const count = nr.length / 3;
  if (count === 0) return false;
  if (count === 1) return true;
  const alive = new Array<boolean>(count).fill(true);
  // Back-to-back faces (e.g. the end caps of two wall pieces meeting) cancel.
  for (let i = 0; i < count; i++) {
    if (!alive[i]) continue;
    for (let j = i + 1; j < count; j++) {
      if (!alive[j]) continue;
      const d = nr[i * 3] * nr[j * 3] + nr[i * 3 + 1] * nr[j * 3 + 1] + nr[i * 3 + 2] * nr[j * 3 + 2];
      if (d < -0.9995) {
        alive[i] = false;
        alive[j] = false;
        break;
      }
    }
  }
  const live: number[] = [];
  for (let i = 0; i < count; i++) if (alive[i]) live.push(i);
  if (live.length === 1) return true; // an open boundary
  for (let a = 0; a < live.length; a++) {
    for (let b = a + 1; b < live.length; b++) {
      const i = live[a];
      const j = live[b];
      const d = nr[i * 3] * nr[j * 3] + nr[i * 3 + 1] * nr[j * 3 + 1] + nr[i * 3 + 2] * nr[j * 3 + 2];
      if (d < cosT) return true;
    }
  }
  return false;
}

/** A fast 32-bit hash of a float array's exact bit patterns (FNV-1a). */
export function hashFloats(a: Float32Array, seed = 0x811c9dc5): number {
  const u = new Uint32Array(a.buffer, a.byteOffset, a.length);
  let h = seed | 0;
  for (let i = 0; i < u.length; i++) h = Math.imul(h ^ u[i], 16777619);
  return h >>> 0;
}

/** Deterministic pseudo-random numbers in [0, 1). */
function mulberry(seed: number): () => number {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export interface SketchOptions {
  /** Overshoot past each end, inches. */
  extend: number;
  /** Squiggle amplitude, inches. */
  amplitude: number;
  /** Squiggles per 10 feet. */
  frequency: number;
  /** Two strokes per edge, like a quick pencil sketch. */
  doubleStroke?: boolean;
  seed?: number;
}

/**
 * Hand Drawn Lines: each straight edge becomes a slightly wavy stroke that
 * overshoots its corners (and, optionally, a second stroke a little off the
 * first). Input and output are line segments (6 numbers each).
 */
export function sketchSegments(segs: ArrayLike<number>, o: SketchOptions): number[] {
  const out: number[] = [];
  const rnd = mulberry(o.seed ?? 1);
  const strokes = o.doubleStroke === false ? 1 : 2;
  for (let i = 0; i + 5 < segs.length; i += 6) {
    const ax = segs[i];
    const ay = segs[i + 1];
    const az = segs[i + 2];
    let dx = segs[i + 3] - ax;
    let dy = segs[i + 4] - ay;
    let dz = segs[i + 5] - az;
    const len = Math.sqrt(dx * dx + dy * dy + dz * dz);
    if (len < 1e-6) continue;
    dx /= len;
    dy /= len;
    dz /= len;
    // Two directions across the stroke.
    let px = -dz;
    let py = 0;
    let pz = dx;
    if (Math.abs(dy) > 0.9) {
      px = 1;
      py = 0;
      pz = 0;
    }
    const pl = Math.sqrt(px * px + py * py + pz * pz) || 1;
    px /= pl;
    py /= pl;
    pz /= pl;
    const qx = dy * pz - dz * py;
    const qy = dz * px - dx * pz;
    const qz = dx * py - dy * px;
    const pieces = Math.max(1, Math.min(32, Math.ceil((len / 120) * o.frequency * 3)));
    for (let s = 0; s < strokes; s++) {
      // Each stroke overshoots by its own amount and starts a little off the corner.
      const e0 = o.extend * (0.4 + 0.8 * rnd()) * (s ? 0.6 : 1);
      const e1 = o.extend * (0.4 + 0.8 * rnd()) * (s ? 0.6 : 1);
      const t0 = -Math.min(e0, len * 0.25);
      const t1 = len + Math.min(e1, len * 0.25);
      const amp = o.amplitude * (s ? 1.3 : 1);
      const phase = rnd() * Math.PI * 2;
      const phase2 = rnd() * Math.PI * 2;
      const drift = (rnd() - 0.5) * o.amplitude * 0.8 * s;
      let lx = 0;
      let ly = 0;
      let lz = 0;
      for (let k = 0; k <= pieces; k++) {
        const f = k / pieces;
        const t = t0 + (t1 - t0) * f;
        // Wobble fades at the ends of the stroke.
        const w = amp * Math.sin(Math.PI * f) * (o.frequency > 0 ? 1 : 0);
        const a = w * Math.sin(phase + f * Math.PI * 2 * Math.max(0.5, (len / 120) * o.frequency)) + drift;
        const b = w * 0.5 * Math.sin(phase2 + f * Math.PI * 3);
        const x = ax + dx * t + px * a + qx * b;
        const y = ay + dy * t + py * a + qy * b;
        const z = az + dz * t + pz * a + qz * b;
        if (k > 0) out.push(lx, ly, lz, x, y, z);
        lx = x;
        ly = y;
        lz = z;
      }
    }
  }
  return out;
}
