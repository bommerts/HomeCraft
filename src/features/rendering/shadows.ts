// Sun shadow polylines for plan view (Chief Architect: a Sun Angle's "Make
// Shadow"). The model's triangles are projected along the sunlight onto the
// ground plane, rasterised into a fine grid, and the outlines of the shaded
// regions are traced and simplified into polygons. Pure functions (no DOM,
// no three.js) so they can be unit tested.

import type { Vec2 } from '../../core/geometry';

export interface ShadowOptions {
  /** Grid cell size in inches (accuracy of the outline). */
  cell?: number;
  /** Lowest sun elevation that still casts a plan shadow, degrees (Chief: none when the shadow would be extremely long). */
  minElevation?: number;
  /** Cap on the grid size (cells); the cell grows to fit. */
  maxCells?: number;
}

/**
 * Plan polygons (x, y = world x, z) of the shadow cast by `tris` (world
 * positions, 9 numbers per triangle, Y up) on the plane y = `groundY`, for
 * sunlight coming from `toSun` (a unit vector toward the sun). Holes are
 * filled; outlines are simplified to about one cell.
 */
export function shadowPolygons(tris: ArrayLike<number>, toSun: { x: number; y: number; z: number }, groundY: number, opts: ShadowOptions = {}): Vec2[][] {
  const minEl = ((opts.minElevation ?? 3) * Math.PI) / 180;
  if (toSun.y <= Math.sin(minEl)) return [];
  const n = tris.length - (tris.length % 9);
  if (!n) return [];
  // Project every vertex onto the ground along the light.
  const px = new Float64Array(n / 3);
  const py = new Float64Array(n / 3);
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0, v = 0; i < n; i += 3, v++) {
    const y = tris[i + 1];
    const t = Math.max(0, (y - groundY) / toSun.y);
    const x = tris[i] - toSun.x * t;
    const z = tris[i + 2] - toSun.z * t;
    px[v] = x;
    py[v] = z;
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (z < minY) minY = z;
    if (z > maxY) maxY = z;
  }
  if (!Number.isFinite(minX)) return [];
  let cell = opts.cell ?? 2;
  const maxCells = opts.maxCells ?? 4_000_000;
  while (((maxX - minX) / cell + 3) * ((maxY - minY) / cell + 3) > maxCells) cell *= 1.5;
  const ox = minX - cell;
  const oy = minY - cell;
  const W = Math.ceil((maxX - minX) / cell) + 3;
  const H = Math.ceil((maxY - minY) / cell) + 3;
  const grid = new Uint8Array(W * H);
  // Rasterise each projected triangle (cells whose centres are inside).
  for (let v = 0; v + 2 < px.length; v += 3) {
    fillTriangle(grid, W, H, (px[v] - ox) / cell, (py[v] - oy) / cell, (px[v + 1] - ox) / cell, (py[v + 1] - oy) / cell, (px[v + 2] - ox) / cell, (py[v + 2] - oy) / cell);
  }
  close(grid, W, H);
  const loops = traceOutlines(grid, W, H);
  const out: Vec2[][] = [];
  for (const loop of loops) {
    const pts = loop.map((p) => ({ x: ox + p.x * cell, y: oy + p.y * cell }));
    const simple = simplifyClosed(pts, cell * 0.8);
    if (simple.length >= 3 && Math.abs(signedArea(simple)) >= cell * cell * 4) out.push(simple);
  }
  return out;
}

/** Mark grid cells whose centres lie inside a triangle (coordinates in cells). */
export function fillTriangle(grid: Uint8Array, W: number, H: number, ax: number, ay: number, bx: number, by: number, cx: number, cy: number): void {
  const area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
  if (Math.abs(area) < 1e-9) return;
  const y0 = Math.max(0, Math.ceil(Math.min(ay, by, cy) - 0.5));
  const y1 = Math.min(H - 1, Math.floor(Math.max(ay, by, cy) - 0.5));
  const xs: number[] = [];
  for (let j = y0; j <= y1; j++) {
    const yc = j + 0.5;
    xs.length = 0;
    const edge = (x0: number, y0e: number, x1: number, y1e: number): void => {
      if ((y0e <= yc && y1e > yc) || (y1e <= yc && y0e > yc)) xs.push(x0 + ((yc - y0e) / (y1e - y0e)) * (x1 - x0));
    };
    edge(ax, ay, bx, by);
    edge(bx, by, cx, cy);
    edge(cx, cy, ax, ay);
    if (xs.length < 2) continue;
    const lo = Math.min(xs[0], xs[1]);
    const hi = Math.max(xs[0], xs[1]);
    const i0 = Math.max(0, Math.ceil(lo - 0.5));
    const i1 = Math.min(W - 1, Math.floor(hi - 0.5));
    const row = j * W;
    for (let i = i0; i <= i1; i++) grid[row + i] = 1;
  }
}

/** Morphological closing (dilate then erode by one cell): seals pin holes and hairline gaps. */
function close(grid: Uint8Array, W: number, H: number): void {
  const tmp = new Uint8Array(grid.length);
  for (let j = 1; j < H - 1; j++) {
    for (let i = 1; i < W - 1; i++) {
      const k = j * W + i;
      tmp[k] = grid[k] | grid[k - 1] | grid[k + 1] | grid[k - W] | grid[k + W];
    }
  }
  for (let j = 1; j < H - 1; j++) {
    for (let i = 1; i < W - 1; i++) {
      const k = j * W + i;
      grid[k] = tmp[k] & tmp[k - 1] & tmp[k + 1] & tmp[k - W] & tmp[k + W] ? 1 : grid[k];
    }
  }
}

/**
 * Outer outlines of the filled regions, as loops of grid corner points
 * (clockwise on screen, y down). Holes are dropped.
 */
export function traceOutlines(grid: Uint8Array, W: number, H: number): Vec2[][] {
  const filled = (i: number, j: number): boolean => i >= 0 && j >= 0 && i < W && j < H && grid[j * W + i] === 1;
  // Directed boundary edges with the filled cell on the right (clockwise on screen).
  const out = new Map<number, number[]>(); // start corner -> list of edge ids
  const ex0: number[] = [];
  const ey0: number[] = [];
  const ex1: number[] = [];
  const ey1: number[] = [];
  const key = (x: number, y: number): number => y * (W + 1) + x;
  const add = (x0: number, y0: number, x1: number, y1: number): void => {
    const id = ex0.length;
    ex0.push(x0);
    ey0.push(y0);
    ex1.push(x1);
    ey1.push(y1);
    const k = key(x0, y0);
    const l = out.get(k);
    if (l) l.push(id);
    else out.set(k, [id]);
  };
  for (let j = 0; j < H; j++) {
    for (let i = 0; i < W; i++) {
      if (!filled(i, j)) continue;
      if (!filled(i, j - 1)) add(i, j, i + 1, j);
      if (!filled(i + 1, j)) add(i + 1, j, i + 1, j + 1);
      if (!filled(i, j + 1)) add(i + 1, j + 1, i, j + 1);
      if (!filled(i - 1, j)) add(i, j + 1, i, j);
    }
  }
  const used = new Uint8Array(ex0.length);
  const loops: Vec2[][] = [];
  for (let s = 0; s < ex0.length; s++) {
    if (used[s]) continue;
    const loop: Vec2[] = [];
    let e = s;
    let guard = ex0.length + 1;
    while (guard-- > 0) {
      used[e] = 1;
      loop.push({ x: ex0[e], y: ey0[e] });
      const dx = ex1[e] - ex0[e];
      const dy = ey1[e] - ey0[e];
      const cands = out.get(key(ex1[e], ey1[e])) ?? [];
      let best = -1;
      let bestTurn = -Infinity;
      for (const c of cands) {
        if (used[c] && c !== s) continue;
        const cx = ex1[c] - ex0[c];
        const cy = ey1[c] - ey0[c];
        // Prefer the right turn (keeps regions that touch at a corner apart).
        const turn = dx * cy - dy * cx;
        if (turn > bestTurn) {
          bestTurn = turn;
          best = c;
        }
      }
      if (best < 0 || best === s) break;
      e = best;
    }
    // Drop corners on straight runs.
    const pts = loop.filter((p, i) => {
      const a = loop[(i + loop.length - 1) % loop.length];
      const b = loop[(i + 1) % loop.length];
      return (p.x - a.x) * (b.y - p.y) - (p.y - a.y) * (b.x - p.x) !== 0;
    });
    if (pts.length >= 3 && signedArea(pts) > 0) loops.push(pts);
  }
  return loops;
}

/** Shoelace area (positive for clockwise on screen with y down). */
export function signedArea(pts: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

/** Douglas–Peucker simplification of a closed loop. */
export function simplifyClosed(pts: Vec2[], tol: number): Vec2[] {
  if (pts.length < 5) return pts;
  // Split at the point farthest from the first one so both halves are open runs.
  let far = 0;
  let fd = -1;
  for (let i = 1; i < pts.length; i++) {
    const d = (pts[i].x - pts[0].x) ** 2 + (pts[i].y - pts[0].y) ** 2;
    if (d > fd) {
      fd = d;
      far = i;
    }
  }
  const a = simplifyOpen(pts.slice(0, far + 1), tol);
  const b = simplifyOpen([...pts.slice(far), pts[0]], tol);
  return [...a.slice(0, -1), ...b.slice(0, -1)];
}

function simplifyOpen(pts: Vec2[], tol: number): Vec2[] {
  if (pts.length <= 2) return pts;
  const keep = new Uint8Array(pts.length);
  keep[0] = keep[pts.length - 1] = 1;
  const stack: [number, number][] = [[0, pts.length - 1]];
  while (stack.length) {
    const [i0, i1] = stack.pop()!;
    const a = pts[i0];
    const b = pts[i1];
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const len = Math.hypot(dx, dy) || 1;
    let best = -1;
    let bd = tol;
    for (let i = i0 + 1; i < i1; i++) {
      const d = Math.abs((pts[i].x - a.x) * dy - (pts[i].y - a.y) * dx) / len;
      if (d > bd) {
        bd = d;
        best = i;
      }
    }
    if (best >= 0) {
      keep[best] = 1;
      stack.push([i0, best], [best, i1]);
    }
  }
  return pts.filter((_, i) => keep[i]);
}
