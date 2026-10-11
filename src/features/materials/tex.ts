// Building blocks for the procedural textures: deterministic hashing and
// random numbers, tileable value noise / fbm / Worley (cellular) noise, colour
// helpers and a tiny per-pixel "shader" renderer.
//
// Every texture is described in the coordinates of a nominal 512 px tile
// (x, y in [0, 512)); the renderer can sample it at any resolution (512 for
// 3D, 128 for library thumbnails) and every noise function wraps at the tile
// edge, so the textures repeat seamlessly.

/** Nominal tile size in pixels. */
export const S = 512;

export type RGB = [number, number, number];

// ---------------------------------------------------------------------------
// Random numbers

/** Integer hash of (x, y, seed) to [0, 1). */
export function hash3(x: number, y: number, seed: number): number {
  let h = Math.imul(x | 0, 0x27d4eb2d) ^ Math.imul(y | 0, 0x165667b1) ^ Math.imul((seed | 0) + 0x3c6ef372, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  h ^= h >>> 16;
  return (h >>> 0) / 4294967296;
}

/** A small deterministic PRNG (mulberry32), returning [0, 1). */
export function rng(seed: number): () => number {
  let a = (Math.floor(seed) * 2654435761) >>> 0 || 1;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const mod = (a: number, n: number): number => ((a % n) + n) % n;
export const clamp01 = (x: number): number => (x < 0 ? 0 : x > 1 ? 1 : x);
export const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;
export function smoothstep(e0: number, e1: number, x: number): number {
  const t = clamp01((x - e0) / (e1 - e0));
  return t * t * (3 - 2 * t);
}

// ---------------------------------------------------------------------------
// Noise
//
// Noise objects are built once per texture (when its shader is created) with
// their lattice hashes and cell sites precomputed, so sampling them per pixel
// costs a few table reads.

/** Precomputed hashes of a periodic cx × cy lattice. */
export interface Lattice {
  cx: number;
  cy: number;
  t: Float32Array;
}

export function lattice(cx: number, cy: number, seed: number): Lattice {
  cx = Math.max(1, Math.round(cx));
  cy = Math.max(1, Math.round(cy));
  const t = new Float32Array(cx * cy);
  for (let j = 0; j < cy; j++) for (let i = 0; i < cx; i++) t[j * cx + i] = hash3(i, j, seed);
  return { cx, cy, t };
}

/** Smoothly interpolated lattice value at (u, v) in lattice units (wraps). Returns [0, 1). */
export function sampleLattice(L: Lattice, u: number, v: number): number {
  const cx = L.cx;
  const cy = L.cy;
  const x0 = Math.floor(u);
  const y0 = Math.floor(v);
  let fx = u - x0;
  let fy = v - y0;
  fx = fx * fx * fx * (fx * (fx * 6 - 15) + 10);
  fy = fy * fy * fy * (fy * (fy * 6 - 15) + 10);
  let i0 = x0 % cx;
  if (i0 < 0) i0 += cx;
  let j0 = y0 % cy;
  if (j0 < 0) j0 += cy;
  const i1 = i0 + 1 === cx ? 0 : i0 + 1;
  const r0 = j0 * cx;
  const r1 = (j0 + 1 === cy ? 0 : j0 + 1) * cx;
  const t = L.t;
  const a = t[r0 + i0];
  const b = t[r0 + i1];
  const c = t[r1 + i0];
  const d = t[r1 + i1];
  return a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy;
}

/** A noise function of the nominal tile position (x, y in [0, 512)), roughly [0, 1]. */
export type Noise = (x: number, y: number) => number;

/**
 * Fractal value noise over the tile: `cellsX` × `cellsY` lattice cells across
 * the tile at the first octave, doubling per octave. With `contrast`, the
 * result is stretched to use more of [0, 1] (sums of octaves cluster around 0.5).
 */
export function makeFbm(cellsX: number, cellsY: number, octaves: number, seed: number, gain = 0.5, contrast = false): Noise {
  const ls: Lattice[] = [];
  const amps: number[] = [];
  let amp = 1;
  let norm = 0;
  for (let o = 0; o < octaves; o++) {
    ls.push(lattice(Math.max(1, Math.round(cellsX)) << o, Math.max(1, Math.round(cellsY)) << o, seed + o * 1013));
    amps.push(amp);
    norm += amp;
    amp *= gain;
  }
  for (let o = 0; o < octaves; o++) amps[o] /= norm;
  const k = 1 / S;
  if (octaves === 1) {
    const L = ls[0];
    return contrast ? (x, y) => clamp01(0.5 + (sampleLattice(L, x * k * L.cx, y * k * L.cy) - 0.5) * 2.2) : (x, y) => sampleLattice(L, x * k * L.cx, y * k * L.cy);
  }
  const f: Noise = (x, y) => {
    let sum = 0;
    for (let o = 0; o < ls.length; o++) {
      const L = ls[o];
      sum += amps[o] * sampleLattice(L, x * k * L.cx, y * k * L.cy);
    }
    return sum;
  };
  return contrast ? (x, y) => clamp01(0.5 + (f(x, y) - 0.5) * 2.2) : f;
}

/** One-off fbm sample (builds the noise each call: for tests, not for shaders). */
export function fbm(x: number, y: number, cellsX: number, cellsY: number, octaves: number, seed: number, gain = 0.5): number {
  return makeFbm(cellsX, cellsY, octaves, seed, gain)(x, y);
}

/** One-off periodic value noise on a cx × cy lattice at (u, v) lattice units (tests). */
export function vnoise(u: number, v: number, cx: number, cy: number, seed: number): number {
  return sampleLattice(lattice(cx, cy, seed), u, v);
}

export interface Cell {
  /** Distance (px) to the nearest site. */
  f1: number;
  /** Exact distance (px) to the border of the nearest site's cell. */
  edge: number;
  /** Wrapped index of the nearest cell, and a random number for it. */
  id: number;
  r: number;
  /** Offset from the nearest site to the sample point (px). */
  dx: number;
  dy: number;
}

export function newCell(): Cell {
  return { f1: 0, edge: 0, id: 0, r: 0, dx: 0, dy: 0 };
}

/** Tileable Worley (cellular) noise sampler: fills `out` for (x, y). `stretch` scales distances along y. */
export type CellNoise = (x: number, y: number, out: Cell, stretch?: number) => Cell;

/** Worley noise with one jittered site in each of n × m grid cells across the tile. */
export function makeCells(n: number, m: number, seed: number, jitter: number): CellNoise {
  n = Math.max(1, Math.round(n));
  m = Math.max(1, Math.round(m));
  const cw = S / n;
  const ch = S / m;
  const ox = new Float32Array(n * m);
  const oy = new Float32Array(n * m);
  const rr = new Float32Array(n * m);
  for (let j = 0; j < m; j++) {
    for (let i = 0; i < n; i++) {
      const k = j * n + i;
      ox[k] = (0.5 + (hash3(i, j, seed) - 0.5) * jitter) * cw;
      oy[k] = (0.5 + (hash3(i, j, seed + 1) - 0.5) * jitter) * ch;
      rr[k] = hash3(i, j, seed + 2);
    }
  }
  const xs = new Float64Array(9);
  const ys = new Float64Array(9);
  return (x, y, out, stretch = 1) => {
    const ci = Math.floor(x / cw);
    const cj = Math.floor(y / ch);
    let best = Infinity;
    let bi = 0;
    let bk = 0;
    let k = 0;
    for (let dj = -1; dj <= 1; dj++) {
      const j = cj + dj;
      let wj = j % m;
      if (wj < 0) wj += m;
      for (let di = -1; di <= 1; di++) {
        const i = ci + di;
        let wi = i % n;
        if (wi < 0) wi += n;
        const w = wj * n + wi;
        const px = i * cw + ox[w];
        const py = j * ch + oy[w];
        xs[k] = px;
        ys[k] = py;
        const ddx = x - px;
        const ddy = (y - py) * stretch;
        const d = ddx * ddx + ddy * ddy;
        if (d < best) {
          best = d;
          bi = k;
          bk = w;
        }
        k++;
      }
    }
    out.f1 = Math.sqrt(best);
    out.id = bk;
    out.r = rr[bk];
    out.dx = x - xs[bi];
    out.dy = y - ys[bi];
    // Distance to the cell border: the nearest bisector with any other site.
    const ax = xs[bi];
    const ay = ys[bi] * stretch;
    const sy = y * stretch;
    const da = (x - ax) * (x - ax) + (sy - ay) * (sy - ay);
    let edge = Infinity;
    for (let q = 0; q < 9; q++) {
      if (q === bi) continue;
      const bx = xs[q];
      const by = ys[q] * stretch;
      const lx = bx - ax;
      const ly = by - ay;
      const len = Math.sqrt(lx * lx + ly * ly);
      if (len < 1e-6) continue;
      const db = (x - bx) * (x - bx) + (sy - by) * (sy - by);
      const e = (db - da) / (2 * len);
      if (e < edge) edge = e;
    }
    out.edge = edge;
    return out;
  };
}

/** One-off Worley sample (tests). */
export function worley(x: number, y: number, n: number, m: number, seed: number, jitter: number, out: Cell, stretch = 1): Cell {
  return makeCells(n, m, seed, jitter)(x, y, out, stretch);
}

// ---------------------------------------------------------------------------
// Colours

/** '#rrggbb' (or '#rgb') to [r, g, b] in 0..1. Invalid input gives mid grey. */
export function hex(c: string): RGB {
  let s = String(c ?? '').trim().replace(/^#/, '');
  if (s.length === 3) s = s.replace(/./g, (ch) => ch + ch);
  if (!/^[0-9a-f]{6}$/i.test(s)) return [0.5, 0.5, 0.5];
  const n = parseInt(s, 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

export function toHex(c: RGB): string {
  const b = (x: number): string =>
    Math.round(clamp01(x) * 255)
      .toString(16)
      .padStart(2, '0');
  return `#${b(c[0])}${b(c[1])}${b(c[2])}`;
}

export function mixRGB(a: RGB, b: RGB, t: number): RGB {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

export function scaleRGB(a: RGB, f: number): RGB {
  return [a[0] * f, a[1] * f, a[2] * f];
}

/** Relative luminance-ish brightness (0..1) of a colour. */
export function luma(c: RGB): number {
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}

// ---------------------------------------------------------------------------
// Parameters

export type Params = Record<string, unknown>;

/** Typed access to generator parameters with defaults. */
export class P {
  constructor(private p: Params) {}
  /** Is the param given (not undefined, null or '')? */
  has(k: string): boolean {
    const v = this.p[k];
    return v !== undefined && v !== null && v !== '';
  }
  raw(): Params {
    return this.p;
  }
  num(k: string, d: number): number {
    const v = Number(this.p[k]);
    return this.p[k] === undefined || this.p[k] === null || !Number.isFinite(v) ? d : v;
  }
  int(k: string, d: number, min = 1): number {
    return Math.max(min, Math.round(this.num(k, d)));
  }
  col(k: string, d: string): RGB {
    const v = this.p[k];
    return hex(typeof v === 'string' ? v : d);
  }
  str(k: string, d: string): string {
    const v = this.p[k];
    return typeof v === 'string' ? v : d;
  }
  bool(k: string, d: boolean): boolean {
    const v = this.p[k];
    return typeof v === 'boolean' ? v : d;
  }
  /** A list of colours ('#a,#b' or an array). */
  cols(k: string, d: string[]): RGB[] {
    const v = this.p[k];
    const list = Array.isArray(v) ? v.map(String) : typeof v === 'string' ? v.split(',') : d;
    const out = list.map((s) => hex(s.trim()));
    return out.length ? out : d.map(hex);
  }
}

// ---------------------------------------------------------------------------
// Rendering

/** Output of a shader for one sample: colour (0..1) and height (0..1, light = raised). */
export interface Out {
  r: number;
  g: number;
  b: number;
  h: number;
}

/** Shade the sample at nominal tile position (x, y), x/y in [0, 512). */
export type Shader = (x: number, y: number, o: Out) => void;

export interface Rendered {
  size: number;
  rgba: Uint8ClampedArray;
  height: Uint8ClampedArray;
}

/** Evaluate a shader over a size × size raster (pure: no DOM). */
export function renderShader(size: number, shader: Shader): Rendered {
  const rgba = new Uint8ClampedArray(size * size * 4);
  const height = new Uint8ClampedArray(size * size);
  const o: Out = { r: 0, g: 0, b: 0, h: 0.5 };
  const k = S / size;
  let p = 0;
  for (let j = 0; j < size; j++) {
    const y = (j + 0.5) * k;
    for (let i = 0; i < size; i++) {
      o.r = 0;
      o.g = 0;
      o.b = 0;
      o.h = 0.5;
      shader((i + 0.5) * k, y, o);
      rgba[p * 4] = o.r * 255;
      rgba[p * 4 + 1] = o.g * 255;
      rgba[p * 4 + 2] = o.b * 255;
      rgba[p * 4 + 3] = 255;
      height[p] = o.h * 255;
      p++;
    }
  }
  return { size, rgba, height };
}

/** Write a colour into an Out, multiplied by f. */
export function put(o: Out, c: RGB, f = 1): void {
  o.r = c[0] * f;
  o.g = c[1] * f;
  o.b = c[2] * f;
}
