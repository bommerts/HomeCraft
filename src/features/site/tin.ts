// A triangulated irregular network (pure): Delaunay triangulation of the
// elevation samples (Bowyer–Watson) and linear interpolation over its
// triangles, for Chief's "Linear" Terrain Surface Smoothing. Outside the
// samples' convex hull the value of the nearest hull edge is used.

export interface TinSample {
  x: number;
  y: number;
  z: number;
}

interface Tri {
  a: number;
  b: number;
  c: number;
  /** Circumcircle centre and squared radius. */
  cx: number;
  cy: number;
  r2: number;
}

function circum(pts: TinSample[], a: number, b: number, c: number): Tri | null {
  const A = pts[a];
  const B = pts[b];
  const C = pts[c];
  // Shift relative to A to avoid catastrophic cancellation at large site coordinates.
  const bx = B.x - A.x;
  const by = B.y - A.y;
  const cx0 = C.x - A.x;
  const cy0 = C.y - A.y;
  const d = 2 * (bx * cy0 - by * cx0);
  if (Math.abs(d) < 1e-12) return null;
  const b2 = bx * bx + by * by;
  const c2 = cx0 * cx0 + cy0 * cy0;
  const ox = (cy0 * b2 - by * c2) / d;
  const oy = (bx * c2 - cx0 * b2) / d;
  return { a, b, c, cx: A.x + ox, cy: A.y + oy, r2: ox * ox + oy * oy };
}

/** Delaunay triangles (index triples into `samples`). Duplicate points must be merged first. */
export function delaunay(samples: TinSample[]): [number, number, number][] {
  const n = samples.length;
  if (n < 3) return [];
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of samples) {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  const span = Math.max(maxX - minX, maxY - minY, 1);
  const mx = (minX + maxX) / 2;
  const my = (minY + maxY) / 2;
  // A super triangle well outside the samples.
  const pts: TinSample[] = [...samples, { x: mx - 30 * span, y: my - 30 * span, z: 0 }, { x: mx + 30 * span, y: my - 30 * span, z: 0 }, { x: mx, y: my + 30 * span, z: 0 }];
  const superTri = circum(pts, n, n + 1, n + 2);
  if (!superTri) return [];
  let tris: Tri[] = [superTri];
  const stride = n + 3;
  const edges = new Map<number, [number, number]>();
  for (let i = 0; i < n; i++) {
    const p = pts[i];
    const bad: Tri[] = [];
    const keep: Tri[] = [];
    for (const t of tris) {
      const dx = p.x - t.cx;
      const dy = p.y - t.cy;
      if (dx * dx + dy * dy < t.r2 * (1 + 1e-12)) bad.push(t);
      else keep.push(t);
    }
    // The boundary of the cavity: edges used by exactly one bad triangle.
    edges.clear();
    const toggle = (u: number, v: number): void => {
      const key = u < v ? u * stride + v : v * stride + u;
      if (edges.has(key)) edges.delete(key);
      else edges.set(key, [u, v]);
    };
    for (const t of bad) {
      toggle(t.a, t.b);
      toggle(t.b, t.c);
      toggle(t.c, t.a);
    }
    for (const [u, v] of edges.values()) {
      const t = circum(pts, u, v, i);
      if (t) keep.push(t);
    }
    tris = keep;
  }
  return tris.filter((t) => t.a < n && t.b < n && t.c < n).map((t) => [t.a, t.b, t.c]);
}

function hullEdges(tris: [number, number, number][]): [number, number][] {
  const count = new Map<string, [number, number, number]>();
  for (const [a, b, c] of tris) {
    for (const [u, v] of [
      [a, b],
      [b, c],
      [c, a],
    ] as [number, number][]) {
      const key = u < v ? `${u},${v}` : `${v},${u}`;
      const e = count.get(key);
      if (e) e[2] += 1;
      else count.set(key, [u, v, 1]);
    }
  }
  return [...count.values()].filter((e) => e[2] === 1).map(([u, v]) => [u, v]);
}

/** A linear (TIN) interpolator through the samples; null when they don't span an area. */
export function makeTinInterpolator(samples: TinSample[]): ((x: number, y: number) => number) | null {
  const tris = delaunay(samples);
  if (!tris.length) return null;
  const P = samples;
  // Bucket the triangles on a coarse grid for fast lookup.
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of P) {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  const N = Math.max(1, Math.min(64, Math.round(Math.sqrt(tris.length))));
  const cw = Math.max((maxX - minX) / N, 1e-6);
  const ch = Math.max((maxY - minY) / N, 1e-6);
  const buckets: number[][] = Array.from({ length: N * N }, () => []);
  tris.forEach(([a, b, c], k) => {
    const x0 = Math.min(P[a].x, P[b].x, P[c].x);
    const x1 = Math.max(P[a].x, P[b].x, P[c].x);
    const y0 = Math.min(P[a].y, P[b].y, P[c].y);
    const y1 = Math.max(P[a].y, P[b].y, P[c].y);
    const i0 = Math.max(0, Math.min(N - 1, Math.floor((x0 - minX) / cw)));
    const i1 = Math.max(0, Math.min(N - 1, Math.floor((x1 - minX) / cw)));
    const j0 = Math.max(0, Math.min(N - 1, Math.floor((y0 - minY) / ch)));
    const j1 = Math.max(0, Math.min(N - 1, Math.floor((y1 - minY) / ch)));
    for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) buckets[j * N + i].push(k);
  });
  const hull = hullEdges(tris);
  const inTri = (x: number, y: number, k: number): number | null => {
    const [a, b, c] = tris[k];
    const A = P[a];
    const B = P[b];
    const C = P[c];
    const d = (B.y - C.y) * (A.x - C.x) + (C.x - B.x) * (A.y - C.y);
    if (Math.abs(d) < 1e-12) return null;
    const l1 = ((B.y - C.y) * (x - C.x) + (C.x - B.x) * (y - C.y)) / d;
    const l2 = ((C.y - A.y) * (x - C.x) + (A.x - C.x) * (y - C.y)) / d;
    const l3 = 1 - l1 - l2;
    const eps = -1e-9;
    if (l1 < eps || l2 < eps || l3 < eps) return null;
    return l1 * A.z + l2 * B.z + l3 * C.z;
  };
  return (x, y) => {
    if (x >= minX && x <= maxX && y >= minY && y <= maxY) {
      const i = Math.max(0, Math.min(N - 1, Math.floor((x - minX) / cw)));
      const j = Math.max(0, Math.min(N - 1, Math.floor((y - minY) / ch)));
      for (const k of buckets[j * N + i]) {
        const z = inTri(x, y, k);
        if (z !== null) return z;
      }
    }
    // Outside the hull: the nearest hull edge's value.
    let best = Infinity;
    let z = P[0].z;
    for (const [u, v] of hull) {
      const A = P[u];
      const B = P[v];
      const dx = B.x - A.x;
      const dy = B.y - A.y;
      const L2 = dx * dx + dy * dy;
      const t = L2 > 0 ? Math.max(0, Math.min(1, ((x - A.x) * dx + (y - A.y) * dy) / L2)) : 0;
      const d2 = (A.x + dx * t - x) ** 2 + (A.y + dy * t - y) ** 2;
      if (d2 < best) {
        best = d2;
        z = A.z + (B.z - A.z) * t;
      }
    }
    return z;
  };
}
