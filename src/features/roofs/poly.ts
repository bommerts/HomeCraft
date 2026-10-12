// Pure polygon helpers for roofs: cleanup, half-plane clipping, region
// booleans (include minus exclude) through a planar arrangement, and unions
// of polygons that share edges. Plan coordinates in inches.

import { add, cross, detectFaces, dist, dot, labelPoint, lineIntersect, norm, perp, pointInPolygon, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';

export const area = polygonArea;

export function ccw(poly: Vec2[]): Vec2[] {
  return polygonArea(poly) < 0 ? [...poly].reverse() : poly;
}

/** Drop repeated points and (nearly) collinear vertices. */
export function cleanPolygon(poly: Vec2[], eps = 1e-3): Vec2[] {
  let pts = poly.filter((p, i) => dist(p, poly[(i + 1) % poly.length]) > eps);
  let changed = true;
  while (changed && pts.length > 3) {
    changed = false;
    for (let i = 0; i < pts.length; i++) {
      const p = pts[(i - 1 + pts.length) % pts.length];
      const q = pts[i];
      const r = pts[(i + 1) % pts.length];
      const d1 = sub(q, p);
      const d2 = sub(r, q);
      const l1 = Math.hypot(d1.x, d1.y);
      const l2 = Math.hypot(d2.x, d2.y);
      if (l1 < eps || l2 < eps || Math.abs(cross(d1, d2)) / (l1 * l2) < 1e-6) {
        // Collinear: only drop when it does not fold back on itself.
        if (l1 < eps || l2 < eps || dot(d1, d2) > 0) {
          pts = pts.filter((_, k) => k !== i);
          changed = true;
          break;
        }
      }
    }
  }
  return pts;
}

/** Keep the part of a polygon where dot(p, n) >= c (Sutherland–Hodgman, one half-plane). */
export function clipHalfPlane(poly: Vec2[], n: Vec2, c: number): Vec2[] {
  const out: Vec2[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const fp = dot(p, n) - c;
    const fq = dot(q, n) - c;
    if (fp >= 0) out.push(p);
    if ((fp >= 0) !== (fq >= 0)) {
      const t = fp / (fp - fq);
      out.push({ x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t });
    }
  }
  return out;
}

/** Point strictly inside a polygon (or on it) — pointInPolygon plus an edge tolerance. */
export function insideOrOn(p: Vec2, poly: Vec2[], tol = 0.01): boolean {
  if (pointInPolygon(p, poly)) return true;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    if (distToSegment(p, a, b) <= tol) return true;
  }
  return false;
}

export function distToSegment(p: Vec2, a: Vec2, b: Vec2): number {
  const ab = sub(b, a);
  const l2 = dot(ab, ab);
  const t = l2 < 1e-12 ? 0 : Math.max(0, Math.min(1, dot(sub(p, a), ab) / l2));
  return dist(p, add(a, scale(ab, t)));
}

/** Parameter intervals [t0, t1] (t along a + t*d, unit d) where the infinite line lies inside a polygon. */
export function lineInside(poly: Vec2[], a: Vec2, d: Vec2): [number, number][] {
  const n = perp(d);
  const ts: number[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const fp = dot(sub(p, a), n);
    const fq = dot(sub(q, a), n);
    if ((fp > 0) !== (fq > 0)) {
      const t = fp / (fp - fq);
      const x = add(p, scale(sub(q, p), t));
      ts.push(dot(sub(x, a), d));
    }
  }
  ts.sort((x, y) => x - y);
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < ts.length; i += 2) if (ts[i + 1] - ts[i] > 1e-6) out.push([ts[i], ts[i + 1]]);
  return out;
}

/** Offset every edge of a closed polygon outward (interior on the left) by its own distance. */
export function offsetEdges(poly: Vec2[], dists: number[]): Vec2[] {
  const n = poly.length;
  const lines = poly.map((p, i) => {
    const q = poly[(i + 1) % n];
    const d = norm(sub(q, p));
    return { p: sub(p, scale(perp(d), dists[i])), d };
  });
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const prev = lines[(i - 1 + n) % n];
    const cur = lines[i];
    out.push(lineIntersect(prev.p, prev.d, cur.p, cur.d) ?? cur.p);
  }
  return out;
}

// ---------------------------------------------------------------------------
// Unions of polygons that share edges

const key = (p: Vec2): string => `${Math.round(p.x * 1000)},${Math.round(p.y * 1000)}`;

/**
 * Union of counter-clockwise polygons whose common boundaries are made of
 * identical edges (same vertices): shared edges cancel and the rest is
 * chained into loops (counter-clockwise outers, clockwise holes).
 */
export function unionByEdges(polys: Vec2[][], oriented = false): Vec2[][] {
  const edges = new Map<string, { a: Vec2; b: Vec2; ka: string; kb: string }>();
  for (const poly of polys) {
    const pts = oriented ? poly : ccw(poly);
    for (let i = 0; i < pts.length; i++) {
      const a = pts[i];
      const b = pts[(i + 1) % pts.length];
      const ka = key(a);
      const kb = key(b);
      if (ka === kb) continue;
      const rev = `${kb}>${ka}`;
      if (edges.has(rev)) edges.delete(rev);
      else edges.set(`${ka}>${kb}`, { a, b, ka, kb });
    }
  }
  const from = new Map<string, { a: Vec2; b: Vec2; ka: string; kb: string }[]>();
  for (const e of edges.values()) {
    const list = from.get(e.ka) ?? [];
    list.push(e);
    from.set(e.ka, list);
  }
  const used = new Set<object>();
  const loops: Vec2[][] = [];
  for (const start of edges.values()) {
    if (used.has(start)) continue;
    const loop: Vec2[] = [];
    let e = start;
    let guard = 0;
    while (!used.has(e) && guard++ < 100000) {
      used.add(e);
      loop.push(e.a);
      const options = (from.get(e.kb) ?? []).filter((x) => !used.has(x));
      if (!options.length) break;
      if (options.length === 1) {
        e = options[0];
        continue;
      }
      // Pinch point: take the sharpest right turn so loops stay separate.
      const din = norm(sub(e.b, e.a));
      let best = options[0];
      let bestAng = Infinity;
      for (const o of options) {
        const dout = norm(sub(o.b, o.a));
        const ang = Math.atan2(cross(din, dout), dot(din, dout));
        if (ang < bestAng) {
          bestAng = ang;
          best = o;
        }
      }
      e = best;
    }
    if (loop.length >= 3) loops.push(cleanPolygon(loop));
  }
  return loops.filter((l) => l.length >= 3 && Math.abs(polygonArea(l)) > 1);
}

// ---------------------------------------------------------------------------
// Region booleans through a planar arrangement

export interface Region {
  /** Counter-clockwise outer boundary. */
  outer: Vec2[];
  /** Clockwise holes. */
  holes: Vec2[][];
}

function bbox(poly: Vec2[]): { x0: number; y0: number; x1: number; y1: number } {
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

function boxesOverlap(a: Vec2[], b: Vec2[], pad = 0.5): boolean {
  const p = bbox(a);
  const q = bbox(b);
  return p.x0 < q.x1 + pad && q.x0 < p.x1 + pad && p.y0 < q.y1 + pad && q.y0 < p.y1 + pad;
}

/** Split segments wherever they cross or touch each other. */
function splitSegments(segs: [Vec2, Vec2][], tol = 0.02): [Vec2, Vec2][] {
  const cuts: { t: number; p: Vec2 }[][] = segs.map(() => []);
  for (let i = 0; i < segs.length; i++) {
    const [a, b] = segs[i];
    const ab = sub(b, a);
    const L = Math.hypot(ab.x, ab.y);
    if (L < 1e-9) continue;
    const u = scale(ab, 1 / L);
    for (let j = 0; j < segs.length; j++) {
      if (i === j) continue;
      const [c, e] = segs[j];
      // Endpoints of j on segment i.
      for (const q of [c, e]) {
        const t = dot(sub(q, a), u);
        if (t <= tol || t >= L - tol) continue;
        if (Math.abs(cross(u, sub(q, a))) <= tol) cuts[i].push({ t, p: q });
      }
      // Proper crossings.
      const ce = sub(e, c);
      const den = cross(ab, ce);
      if (Math.abs(den) < 1e-12) continue;
      const s = cross(sub(c, a), ce) / den;
      const r = cross(sub(c, a), ab) / den;
      if (s * L > tol && s * L < L - tol && r > 1e-9 && r < 1 - 1e-9) cuts[i].push({ t: s * L, p: add(a, scale(ab, s)) });
    }
  }
  const out: [Vec2, Vec2][] = [];
  segs.forEach(([a, b], i) => {
    const pts = [{ t: 0, p: a }, ...cuts[i].sort((x, y) => x.t - y.t), { t: Infinity, p: b }];
    let prev = pts[0];
    for (let k = 1; k < pts.length; k++) {
      const cur = pts[k];
      if (dist(prev.p, cur.p) < tol) continue;
      out.push([prev.p, cur.p]);
      prev = cur;
    }
  });
  // Remove duplicates (shared boundaries of different polygons).
  const seen = new Set<string>();
  return out.filter(([a, b]) => {
    const ka = key(a);
    const kb = key(b);
    const k = ka < kb ? `${ka}|${kb}` : `${kb}|${ka}`;
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

/**
 * The parts of the `include` polygons not covered by any `exclude` polygon,
 * as regions with holes. Slivers narrower than `minWidth` (e.g. the strip
 * between a thin upper wall and a thicker wall below) are dropped.
 */
export function regionsOf(include: Vec2[][], exclude: Vec2[][], minWidth = 4, minArea = 144): Region[] {
  const inc = include.filter((p) => p.length >= 3 && Math.abs(polygonArea(p)) > Math.min(1, minArea)).map(ccw);
  const exc = exclude.filter((p) => p.length >= 3 && Math.abs(polygonArea(p)) > 1).map(ccw);
  if (!inc.length) return [];
  const relevant = exc.filter((x) => inc.some((p) => boxesOverlap(p, x)));
  // With nothing to cut away, separate polygons are their own regions (a union needs the arrangement).
  const touching = minArea < 144 && inc.some((p, i) => inc.some((q, j) => j > i && boxesOverlap(p, q)));
  if (!relevant.length && !touching) return inc.map((outer) => ({ outer, holes: [] }));
  const segs: [Vec2, Vec2][] = [];
  for (const poly of [...inc, ...relevant]) for (let i = 0; i < poly.length; i++) segs.push([poly[i], poly[(i + 1) % poly.length]]);
  const pieces = splitSegments(segs);
  const { rooms } = detectFaces(pieces.map(([a, b], i) => ({ id: `s${i}`, a, b, thickness: 0 })));
  const faces = rooms.map((r) => ({ poly: r.center, area: Math.abs(polygonArea(r.center)), inner: labelPoint(r.center), children: [] as Vec2[][] }));
  // Outlines that don't touch (an upper floor set back on every side) nest: a face's
  // parent is the smallest other face around it, and the children are its holes.
  for (const f of faces) {
    let parent: (typeof faces)[number] | null = null;
    for (const g of faces) {
      if (g === f || g.area <= f.area || !pointInPolygon(f.inner, g.poly)) continue;
      if (!parent || g.area < parent.area) parent = g;
    }
    parent?.children.push(f.poly);
  }
  const insideFace = (p: Vec2, f: (typeof faces)[number]): boolean => pointInPolygon(p, f.poly) && !f.children.some((c) => pointInPolygon(p, c));
  /** A point inside the face but outside its holes. */
  const samplePoint = (f: (typeof faces)[number]): Vec2 | null => {
    if (insideFace(f.inner, f)) return f.inner;
    const n = f.poly.length;
    for (let i = 0; i < n; i++) {
      const p = f.poly[i];
      const q = f.poly[(i + 1) % n];
      const d = norm(sub(q, p));
      const c = add(scale(add(p, q), 0.5), scale(perp(d), 1));
      if (insideFace(c, f)) return c;
    }
    return null;
  };
  const kept: Vec2[][] = [];
  for (const f of faces) {
    const a = f.area - f.children.reduce((s, c) => s + Math.abs(polygonArea(c)), 0);
    let perim = 0;
    for (let i = 0; i < f.poly.length; i++) perim += dist(f.poly[i], f.poly[(i + 1) % f.poly.length]);
    if (a < minArea || (2 * a) / Math.max(perim, 1e-9) < minWidth) continue;
    const p = samplePoint(f);
    if (!p) continue;
    if (!inc.some((q) => pointInPolygon(p, q))) continue;
    if (relevant.some((q) => pointInPolygon(p, q))) continue;
    kept.push(ccw(f.poly));
    // Holes go in reversed; a kept child adds its own edges, which cancel them.
    for (const c of f.children) kept.push([...ccw(c)].reverse());
  }
  const loops = unionByEdges(kept, true);
  const outers = loops.filter((l) => polygonArea(l) > 0);
  const holes = loops.filter((l) => polygonArea(l) < 0);
  const regions: Region[] = outers.map((outer) => ({ outer, holes: [] }));
  for (const h of holes) {
    const p = labelPoint([...h].reverse());
    const host = regions.find((r) => pointInPolygon(p, r.outer)) ?? regions.find((r) => pointInPolygon(h[0], r.outer));
    host?.holes.push(h);
  }
  return regions;
}

/** The union of overlapping or touching polygons (counter-clockwise outer loops), keeping thin parts. */
export function unionPolygons(polys: Vec2[][]): Vec2[][] {
  return regionsOf(polys, [], 0, 0.25).map((r) => r.outer);
}
