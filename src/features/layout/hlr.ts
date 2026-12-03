// Hidden-line removal for Plot Lines views (elevations, sections and 3D views
// sent to layout as lines): a software depth buffer of the model's
// triangles, then every feature edge is sampled against it and only its
// visible stretches are kept. Works on already-projected data, so it is
// pure and runs without WebGL.
//
// Coordinates: x right, y UP (view plane), in any unit. Each vertex carries a
// "nearness" n that is linear in screen space and grows toward the viewer:
// -depth for orthographic views, 1/depth for perspective ones.

export interface HlrOptions {
  /** View-plane window to resolve [x0, y0, x1, y1]. */
  window: [number, number, number, number];
  /** Depth-buffer size cap (longest side, pixels). */
  maxSide?: number;
  /** Depth-buffer pixel cap. */
  maxPixels?: number;
  /** Depth from nearness: ortho = -n, perspective = 1/n. */
  perspective?: boolean;
  /** Absolute depth tolerance (model units). */
  tolerance?: number;
}

export interface HlrResult {
  /** Visible segments: x1, y1, x2, y2 per segment (view-plane units). */
  segs: Float32Array;
  /** Pixel size of the depth buffer (view-plane units). */
  px: number;
}

/**
 * Hidden-line removal.
 * @param tris  9 numbers per triangle: x, y, n for each corner.
 * @param edges 6 numbers per edge: x, y, n for each end.
 */
export function hiddenLines(tris: Float32Array | number[], edges: Float32Array | number[], opts: HlrOptions): HlrResult {
  const res = hiddenLineSets(tris, [edges], opts);
  return { segs: res.sets[0], px: res.px };
}

/** Clip segment (x1,y1)->(x2,y2) to [minX,maxX]x[minY,maxY]; returns [t0,t1] or null. */
function clipRectT(x1: number, y1: number, x2: number, y2: number, minX: number, minY: number, maxX: number, maxY: number): [number, number] | null {
  const dx = x2 - x1;
  const dy = y2 - y1;
  let t0 = 0;
  let t1 = 1;
  const clip = (p: number, q: number): boolean => {
    if (Math.abs(p) < 1e-12) return q >= 0;
    const t = q / p;
    if (p < 0) {
      if (t > t1) return false;
      if (t > t0) t0 = t;
    } else {
      if (t < t0) return false;
      if (t < t1) t1 = t;
    }
    return true;
  };
  if (!clip(-dx, x1 - minX) || !clip(dx, maxX - x1) || !clip(-dy, y1 - minY) || !clip(dy, maxY - y1)) return null;
  return [t0, t1];
}

/**
 * Hidden-line removal for multiple edge sets sharing one rasterized depth buffer.
 */
export function hiddenLineSets(tris: Float32Array | number[], edgeSets: (Float32Array | number[])[], opts: HlrOptions): { sets: Float32Array[]; px: number } {
  const [wx0, wy0, wx1, wy1] = opts.window;
  const ww = Math.max(wx1 - wx0, 1e-6);
  const wh = Math.max(wy1 - wy0, 1e-6);
  const maxSide = opts.maxSide ?? 2400;
  const maxPixels = opts.maxPixels ?? 4_000_000;
  let px = Math.max(ww, wh) / maxSide;
  if ((ww / px) * (wh / px) > maxPixels) px = Math.sqrt((ww * wh) / maxPixels);
  const W = Math.max(1, Math.ceil(ww / px));
  const H = Math.max(1, Math.ceil(wh / px));
  const zbuf = new Float32Array(W * H).fill(-Infinity);
  // Screen coordinates: column = (x - wx0) / px, row = (wy1 - y) / px.
  const sx = (x: number): number => (x - wx0) / px;
  const sy = (y: number): number => (wy1 - y) / px;

  // ---- rasterize triangles (keep the nearest n per pixel centre)
  const nt = Math.floor(tris.length / 9);
  for (let t = 0; t < nt; t++) {
    const o = t * 9;
    const ax = sx(tris[o]);
    const ay = sy(tris[o + 1]);
    const an = tris[o + 2];
    const bx = sx(tris[o + 3]);
    const by = sy(tris[o + 4]);
    const bn = tris[o + 5];
    const cx = sx(tris[o + 6]);
    const cy = sy(tris[o + 7]);
    const cn = tris[o + 8];
    const area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    if (!(Math.abs(area) > 1e-12)) continue;
    const minX = Math.max(0, Math.floor(Math.min(ax, bx, cx)));
    const maxX = Math.min(W - 1, Math.ceil(Math.max(ax, bx, cx)));
    const minY = Math.max(0, Math.floor(Math.min(ay, by, cy)));
    const maxY = Math.min(H - 1, Math.ceil(Math.max(ay, by, cy)));
    if (minX > maxX || minY > maxY) continue;
    const inv = 1 / area;
    for (let py = minY; py <= maxY; py++) {
      const yc = py + 0.5;
      for (let pxi = minX; pxi <= maxX; pxi++) {
        const xc = pxi + 0.5;
        // Barycentric weights.
        let w0 = ((bx - xc) * (cy - yc) - (by - yc) * (cx - xc)) * inv;
        let w1 = ((cx - xc) * (ay - yc) - (cy - yc) * (ax - xc)) * inv;
        let w2 = 1 - w0 - w1;
        if (w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9) continue;
        if (w0 < 0) w0 = 0;
        if (w1 < 0) w1 = 0;
        if (w2 < 0) w2 = 0;
        const n = w0 * an + w1 * bn + w2 * cn;
        const i = py * W + pxi;
        if (n > zbuf[i]) zbuf[i] = n;
      }
    }
    // Thin triangles that cover no pixel centre still occlude along their spine:
    // stamp their vertices so a sliver wall seen edge-on hides what is behind it.
    if (maxX - minX <= 1 || maxY - minY <= 1) {
      for (const [x, y, n] of [
        [ax, ay, an],
        [bx, by, bn],
        [cx, cy, cn],
      ]) {
        const ix = Math.floor(x);
        const iy = Math.floor(y);
        if (ix >= 0 && iy >= 0 && ix < W && iy < H && n > zbuf[iy * W + ix]) zbuf[iy * W + ix] = n;
      }
    }
  }

  // ---- sample edges against the buffer
  const depthOf = opts.perspective ? (n: number): number => (n > 0 ? 1 / n : Infinity) : (n: number): number => -n;
  const tol = opts.tolerance ?? Math.max(0.75, px * 1.5);
  /** Farthest buffer depth in the 3x3 block around a pixel (Infinity where nothing was drawn). */
  const farthest = (c: number, r: number): number => {
    let d = -Infinity;
    for (let yy = r - 1; yy <= r + 1; yy++) {
      if (yy < 0 || yy >= H) return Infinity;
      for (let xx = c - 1; xx <= c + 1; xx++) {
        if (xx < 0 || xx >= W) return Infinity;
        const n = zbuf[yy * W + xx];
        if (n === -Infinity) return Infinity;
        const z = depthOf(n);
        if (z > d) d = z;
      }
    }
    return d;
  };
  const sampleSet = (edges: Float32Array | number[]): Float32Array => {
    if (!edges.length) return new Float32Array();
    const out: number[] = [];
    const ne = Math.floor(edges.length / 6);
    for (let e = 0; e < ne; e++) {
      const o = e * 6;
      const x1 = edges[o];
      const y1 = edges[o + 1];
      const n1 = edges[o + 2];
      const x2 = edges[o + 3];
      const y2 = edges[o + 4];
      const n2 = edges[o + 5];
      const c1 = sx(x1);
      const r1 = sy(y1);
      const c2 = sx(x2);
      const r2 = sy(y2);
      const lenPx = Math.hypot(c2 - c1, r2 - r1);
      if (lenPx < 0.35) continue;
      // Clip pixel stepping to the z-buffer bounds so huge off-screen edges resolve in O(W + H).
      const span = clipRectT(c1, r1, c2, r2, -1, -1, W + 1, H + 1);
      if (!span) {
        out.push(x1, y1, x2, y2);
        continue;
      }
      const [tIn, tOut] = span;
      const inLenPx = (tOut - tIn) * lenPx;
      const steps = Math.max(1, Math.ceil(inLenPx / 0.5));
      const dt = (tOut - tIn) / steps;
      let runStart = tIn > 0 ? 0 : -1;
      const flush = (endT: number): void => {
        if (runStart < 0) return;
        const t0 = runStart;
        runStart = -1;
        if ((endT - t0) * lenPx < 0.35) return;
        out.push(x1 + (x2 - x1) * t0, y1 + (y2 - y1) * t0, x1 + (x2 - x1) * endT, y1 + (y2 - y1) * endT);
      };
      for (let s = 0; s <= steps; s++) {
        const t = tIn + dt * s;
        const c = c1 + (c2 - c1) * t;
        const r = r1 + (r2 - r1) * t;
        const n = n1 + (n2 - n1) * t;
        const z = depthOf(n);
        const ci = Math.floor(c);
        const ri = Math.floor(r);
        let vis: boolean;
        if (ci < 0 || ri < 0 || ci >= W || ri >= H) vis = true;
        else {
          const far = farthest(ci, ri);
          const slack = opts.perspective ? tol + z * 0.004 : tol;
          vis = z <= far + slack;
        }
        if (vis && runStart < 0) runStart = t;
        else if (!vis && runStart >= 0) flush(Math.max(runStart, t - dt));
      }
      if (tOut < 1 && runStart < 0) runStart = tOut;
      flush(1);
    }
    return mergeSegments(out);
  };
  return { sets: edgeSets.map(sampleSet), px };
}

/**
 * Merge collinear, overlapping and duplicate segments (x1, y1, x2, y2 per
 * segment): edges shared by neighbouring faces or meshes come out once.
 */
export function mergeSegments(flat: number[] | Float32Array, angleTol = 0.002, offsetTol = 0.02): Float32Array {
  interface Line {
    dx: number;
    dy: number;
    off: number;
    spans: [number, number][];
  }
  const lines = new Map<string, Line>();
  const n = Math.floor(flat.length / 4);
  for (let i = 0; i < n; i++) {
    const x1 = flat[i * 4];
    const y1 = flat[i * 4 + 1];
    const x2 = flat[i * 4 + 2];
    const y2 = flat[i * 4 + 3];
    const len = Math.hypot(x2 - x1, y2 - y1);
    if (!(len > 1e-6)) continue;
    let dx = (x2 - x1) / len;
    let dy = (y2 - y1) / len;
    // Canonical direction (half-plane) so reversed duplicates share a key.
    if (dx < -1e-9 || (Math.abs(dx) <= 1e-9 && dy < 0)) {
      dx = -dx;
      dy = -dy;
    }
    const ang = Math.atan2(dy, dx);
    const off = -dy * x1 + dx * y1;
    const ka = Math.round(ang / angleTol);
    const ko = Math.round(off / offsetTol);
    const key = `${ka}|${ko}`;
    let line = lines.get(key);
    if (!line) lines.set(key, (line = { dx: Math.cos(ka * angleTol), dy: Math.sin(ka * angleTol), off: ko * offsetTol, spans: [] }));
    const t1 = x1 * line.dx + y1 * line.dy;
    const t2 = x2 * line.dx + y2 * line.dy;
    line.spans.push(t1 < t2 ? [t1, t2] : [t2, t1]);
  }
  const out: number[] = [];
  for (const line of lines.values()) {
    line.spans.sort((a, b) => a[0] - b[0]);
    let [a, b] = line.spans[0];
    const emit = (): void => {
      // Point = t * dir + off * normal, normal = (-dy, dx).
      out.push(a * line.dx - line.off * line.dy, a * line.dy + line.off * line.dx, b * line.dx - line.off * line.dy, b * line.dy + line.off * line.dx);
    };
    for (let i = 1; i < line.spans.length; i++) {
      const s = line.spans[i];
      if (s[0] <= b + offsetTol) b = Math.max(b, s[1]);
      else {
        emit();
        [a, b] = s;
      }
    }
    emit();
  }
  return new Float32Array(out);
}

/** Bounds of segments [x0, y0, x1, y1], or null. */
export function segBounds(segs: Float32Array | number[]): [number, number, number, number] | null {
  if (segs.length < 4) return null;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (let i = 0; i + 1 < segs.length; i += 2) {
    const x = segs[i];
    const y = segs[i + 1];
    if (x < x0) x0 = x;
    if (x > x1) x1 = x;
    if (y < y0) y0 = y;
    if (y > y1) y1 = y;
  }
  return [x0, y0, x1, y1];
}

/**
 * Clip a triangle (3 points of [x, y, z]) to the half-space s(p) >= 0 where
 * s(p) = a·p + d. Returns 0, 1 or 2 triangles (flattened 9 numbers each).
 */
export function clipTriangle(p: number[], a: [number, number, number], d: number): number[] {
  const side = (i: number): number => a[0] * p[i * 3] + a[1] * p[i * 3 + 1] + a[2] * p[i * 3 + 2] + d;
  const s = [side(0), side(1), side(2)];
  if (s[0] >= 0 && s[1] >= 0 && s[2] >= 0) return p.slice(0, 9);
  if (s[0] < 0 && s[1] < 0 && s[2] < 0) return [];
  const poly: number[][] = [];
  for (let i = 0; i < 3; i++) {
    const j = (i + 1) % 3;
    const pi = [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]];
    const pj = [p[j * 3], p[j * 3 + 1], p[j * 3 + 2]];
    if (s[i] >= 0) poly.push(pi);
    if (s[i] >= 0 !== s[j] >= 0) {
      const t = s[i] / (s[i] - s[j]);
      poly.push([pi[0] + (pj[0] - pi[0]) * t, pi[1] + (pj[1] - pi[1]) * t, pi[2] + (pj[2] - pi[2]) * t]);
    }
  }
  const out: number[] = [];
  for (let k = 1; k + 1 < poly.length; k++) out.push(...poly[0], ...poly[k], ...poly[k + 1]);
  return out;
}

/** Where a triangle crosses the plane s(p) = 0: a segment [x1, y1, z1, x2, y2, z2] or null. */
export function triangleCut(p: number[], a: [number, number, number], d: number): number[] | null {
  const s = [0, 1, 2].map((i) => a[0] * p[i * 3] + a[1] * p[i * 3 + 1] + a[2] * p[i * 3 + 2] + d);
  const pts: number[][] = [];
  for (let i = 0; i < 3; i++) {
    const j = (i + 1) % 3;
    if (s[i] > 0 !== s[j] > 0) {
      const t = s[i] / (s[i] - s[j]);
      pts.push([p[i * 3] + (p[j * 3] - p[i * 3]) * t, p[i * 3 + 1] + (p[j * 3 + 1] - p[i * 3 + 1]) * t, p[i * 3 + 2] + (p[j * 3 + 2] - p[i * 3 + 2]) * t]);
    }
  }
  return pts.length === 2 ? [...pts[0], ...pts[1]] : null;
}
