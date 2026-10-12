// Procedural texture generators: seamless 512 px tiles (wood, tile, stone,
// brick, roofing, siding, paving, ground, fabrics, wallpapers, metals...).
// Each generator builds a per-pixel shader over the nominal tile (tex.ts)
// that also outputs a height value, used as the material's bump map. A few
// are drawn with canvas 2D instead (damask, OSB). Generators are
// deterministic for given params (seed included) and are registered with the
// core in the Materials feature's init().
//
// Noise objects (makeFbm / makeCells) are created when a shader is built,
// never per pixel.

import { registerTextureGenerator, textureGenerators } from '../../core/registry';
import {
  chevron,
  courseUnit,
  gridUnit,
  hexagon,
  herringbone,
  newHex,
  newPlank,
  newUnit,
  randomCourses,
  type PlankHit,
} from './patterns';
import {
  clamp01,
  hash3,
  lerp,
  makeCells,
  makeFbm,
  mixRGB,
  mod,
  newCell,
  P,
  renderShader,
  rng,
  S,
  scaleRGB,
  smoothstep,
  type Out,
  type Params,
  type Rendered,
  type RGB,
  type Shader,
} from './tex';

export interface GenInfo {
  id: string;
  label: string;
  /** Param set by the material editor's "Colour" picker. */
  primary: string;
  /** Param set by the "Accent" picker (grout, mortar, grain, veins...), if any. */
  accent?: string;
  accentLabel?: string;
  /** Params for a new custom material using this pattern. */
  defaults: Params;
  /** Real-world size (inches) of one tile for a new custom material. */
  tile: [number, number];
  bump: number;
}

interface Gen extends GenInfo {
  shader?: (p: P) => Shader;
  draw?: (p: P, g: CanvasRenderingContext2D, size: number) => void;
}

const GENS = new Map<string, Gen>();
function gen(g: Gen): void {
  GENS.set(g.id, g);
}

/** Pattern generators the material editor offers, in display order. */
export function generatorList(): GenInfo[] {
  return [...GENS.values()];
}

export function generatorInfo(id: string): GenInfo | undefined {
  return GENS.get(id);
}

// ---------------------------------------------------------------------------
// Shared helpers

/** Accent colour param, defaulting to a darker version of the main colour. */
function accent(p: P, key: string, base: RGB, f: number): RGB {
  return p.has(key) ? p.col(key, '#000000') : scaleRGB(base, f);
}

/** Wood figure (0..1, light = earlywood) with the grain running along x. */
function woodGrain(seed: number, rings: number, figure: number, cathedral: number): (x: number, y: number) => number {
  const arches = 2;
  // Growth rings drift slowly along the board, with a little irregularity.
  const drift = makeFbm(1, 2, 2, seed);
  const wobble = makeFbm(2, 8, 1, seed + 5);
  const pores = makeFbm(10, 160, 2, seed + 13);
  const tone = makeFbm(1, 3, 2, seed + 29);
  // Flat-sawn "cathedral" arches, stronger in some parts of the board than others.
  const archStrength = makeFbm(1, 2, 2, seed + 41, 0.5, true);
  return (x, y) => {
    let t = (y / S) * rings + (drift(x, y) - 0.5) * figure * 3 + (wobble(x, y) - 0.5) * 0.25;
    if (cathedral > 0) t += cathedral * (0.25 + 0.75 * archStrength(x, y)) * Math.abs(Math.sin((Math.PI * x * arches) / S)) * 1.8;
    const f = t - Math.floor(t);
    const late = smoothstep(0.5, 0.78, f) * (1 - smoothstep(0.84, 1, f));
    return clamp01(0.7 - late * 0.5 + (pores(x, y) - 0.5) * 0.5 + (tone(x, y) - 0.5) * 0.3);
  };
}

function setMix(o: Out, a: RGB, b: RGB, t: number, f: number): void {
  o.r = (a[0] + (b[0] - a[0]) * t) * f;
  o.g = (a[1] + (b[1] - a[1]) * t) * f;
  o.b = (a[2] + (b[2] - a[2]) * t) * f;
}

function setCol(o: Out, c: RGB, f: number): void {
  o.r = c[0] * f;
  o.g = c[1] * f;
  o.b = c[2] * f;
}

/** Per-sample white noise in [0, 1). */
const white = (x: number, y: number, seed: number): number => hash3(Math.floor(x * 1.7), Math.floor(y * 1.7), seed);

/** Marble veining (0..1, 1 = vein centre). */
function marbleVeins(seed: number, veins: number, warp: number, sharp: number, secondary: number): (x: number, y: number) => number {
  const ky = Math.max(1, Math.round(veins));
  const turb = makeFbm(3, 3, 5, seed);
  const turb2 = makeFbm(4, 4, 4, seed + 41);
  return (x, y) => {
    const t = x / S + (y / S) * ky + (turb(x, y) - 0.5) * warp;
    let v = Math.pow(1 - Math.abs(Math.sin(Math.PI * t)), sharp);
    if (secondary > 0) {
      const t2 = (x / S) * 2 - (y / S) * (ky + 1) + (turb2(x, y) - 0.5) * warp * 1.4;
      v = Math.max(v, Math.pow(1 - Math.abs(Math.sin(Math.PI * t2)), sharp * 3) * secondary);
    }
    return v;
  };
}

type Surface = 'plain' | 'glazed' | 'stone' | 'travertine' | 'marble' | 'slate' | 'terracotta' | 'concrete' | 'wood' | 'zellige';
type SurfaceFn = (x: number, y: number, c: RGB, rnd: number, o: Out) => number;

/**
 * The face of a tile or paver: writes the colour for base colour `c` at
 * (x, y) (already offset per tile) and returns a height adjustment.
 */
function surfaceShader(kind: Surface, p: P, seed: number): SurfaceFn {
  switch (kind) {
    case 'stone': {
      const n = makeFbm(5, 5, 4, seed, 0.5, true);
      return (x, y, c, _r, o) => {
        const v = n(x, y);
        setCol(o, c, 0.9 + v * 0.18);
        return (v - 0.5) * 0.2;
      };
    }
    case 'travertine': {
      const bands = makeFbm(2, 18, 3, seed + 3);
      const mott = makeFbm(4, 4, 3, seed, 0.5, true);
      const pits = makeFbm(110, 70, 1, seed + 5);
      return (x, y, c, _r, o) => {
        let f = 0.88 + (mott(x, y) - 0.5) * 0.12 + (bands(x, y) - 0.5) * 0.3;
        let h = 0;
        if (pits(x, y) > 0.84) {
          f *= 0.74;
          h = -0.35;
        }
        setCol(o, c, f);
        return h;
      };
    }
    case 'marble': {
      const vein = p.col('vein', '#8c8c8a');
      const veins = marbleVeins(seed, p.num('veins', 2), p.num('warp', 2.2), p.num('sharp', 7), 0.5);
      const cloud = makeFbm(3, 3, 3, seed + 9);
      return (x, y, c, _r, o) => {
        setMix(o, c, vein, veins(x, y) * 0.75, 1 + (cloud(x, y) - 0.5) * 0.06);
        return 0;
      };
    }
    case 'slate': {
      const pal = p.cols('palette', ['#5f6467', '#4f5558', '#6b6559', '#585d5a']);
      const n = makeFbm(3, 14, 4, seed);
      return (x, y, _c, r, o) => {
        const c = pal[Math.floor(r * pal.length) % pal.length];
        const v = n(x, y);
        setCol(o, c, 0.82 + v * 0.38);
        return (v - 0.5) * 0.5;
      };
    }
    case 'terracotta': {
      const n = makeFbm(4, 4, 3, seed, 0.5, true);
      return (x, y, c, _r, o) => {
        const v = n(x, y);
        setCol(o, c, 0.86 + v * 0.22 + (white(x, y, seed) - 0.5) * 0.05);
        return (v - 0.5) * 0.2;
      };
    }
    case 'concrete': {
      const n = makeFbm(4, 4, 4, seed);
      return (x, y, c, _r, o) => {
        const v = n(x, y);
        setCol(o, c, 0.92 + (v - 0.5) * 0.16 + (white(x, y, seed) - 0.5) * 0.06);
        return (v - 0.5) * 0.2;
      };
    }
    case 'wood': {
      const g = woodGrain(seed, p.int('rings', 40), 1.2, 0);
      const dark = p.col('vein', '#6b4f36');
      return (x, y, c, _r, o) => {
        const v = g(x, y);
        setMix(o, dark, c, v, 1);
        return (v - 0.5) * 0.15;
      };
    }
    case 'zellige': {
      const n = makeFbm(3, 3, 3, seed, 0.5, true);
      return (x, y, c, r, o) => {
        const v = n(x + r * S, y + r * 131);
        setCol(o, c, 0.82 + v * 0.3);
        return (v - 0.5) * 0.4;
      };
    }
    case 'glazed':
    case 'plain':
    default: {
      const n = makeFbm(24, 24, 2, seed);
      return (x, y, c, _r, o) => {
        setCol(o, c, 0.975 + (n(x, y) - 0.5) * 0.05);
        return 0;
      };
    }
  }
}

/** Joint (grout, mortar, sand) shading with a little texture. */
function jointShader(c: RGB, seed: number): (o: Out, x: number, y: number) => void {
  const n = makeFbm(64, 64, 1, seed);
  return (o, x, y) => {
    setCol(o, c, 0.93 + (n(x, y) - 0.5) * 0.12 + (white(x, y, seed + 1) - 0.5) * 0.06);
    o.h = 0.08;
  };
}

// ---------------------------------------------------------------------------
// Wood

gen({
  id: 'wood-grain',
  label: 'Wood grain',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Grain',
  defaults: { color: '#b98a59', color2: '#7a5232' },
  tile: [36, 36],
  bump: 0.15,
  shader(p) {
    const c1 = p.col('color', '#b98a59');
    const c2 = accent(p, 'color2', c1, 0.6);
    const g = woodGrain(p.int('seed', 3), p.int('rings', 34), p.num('figure', 1.2), p.num('cathedral', 0));
    // Grain runs up the tile by default: on walls, doors and cabinet fronts
    // the texture's v axis is vertical.
    const vertical = p.bool('vertical', true);
    return (x, y, o) => {
      const v = vertical ? g(y, x) : g(x, y);
      setMix(o, c2, c1, v, 1);
      o.h = 0.5 + (v - 0.5) * 0.4;
    };
  },
});

/** Wood plank flooring / decking / butcher block: rows of boards with staggered end joints. */
gen({
  id: 'wood-planks',
  label: 'Wood planks',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Grain',
  defaults: { color: '#c09060', color2: '#80583a', rows: 16 },
  tile: [96, 96],
  bump: 0.3,
  shader(p) {
    const legacy = p.num('base', NaN);
    const fallback: RGB = Number.isFinite(legacy) ? [(legacy + 55) / 255, (legacy + 15) / 255, (legacy - 40) / 255] : [0.75, 0.56, 0.37];
    const c1 = p.has('color') ? p.col('color', '#c09060') : fallback;
    const c2 = accent(p, 'color2', c1, 0.62);
    const joint = p.col('joint', '#3b2a1d');
    const rows = p.int('rows', p.int('planks', 16));
    const seed = p.int('seed', 7);
    const variation = p.num('variation', 0.12);
    const boards = p.num('boards', 1.6);
    const jw = p.num('jointWidth', 1.6);
    const bevel = p.num('bevel', 1.5);
    const g = woodGrain(seed, p.int('rings', rows * 4), p.num('figure', 1.4), p.num('cathedral', 0.3));
    const R = rng(seed);
    const rowData: { joints: number[]; planks: { tone: number; warm: number; ox: number; oy: number }[] }[] = [];
    for (let r = 0; r < rows; r++) {
      const n = boards <= 0 ? 0 : Math.max(1, Math.round(boards * (0.6 + R() * 0.8)));
      const joints: number[] = [];
      const start = R() * S;
      for (let k = 0; k < n; k++) joints.push(mod(start + (S / n) * (k + (R() - 0.5) * 0.5), S));
      joints.sort((a, b) => a - b);
      const planks = [];
      for (let k = 0; k < Math.max(1, n); k++) planks.push({ tone: 1 + (R() * 2 - 1) * variation, warm: (R() - 0.5) * variation * 0.4, ox: R() * S, oy: R() * S });
      rowData.push({ joints, planks });
    }
    const ph = S / rows;
    return (x, y, o) => {
      const r = Math.min(rows - 1, Math.floor(y / ph));
      const ly = y - r * ph;
      const row = rowData[r];
      const J = row.joints;
      let bi = 0;
      let dj = Infinity;
      if (J.length) {
        let k = 0;
        while (k < J.length && x >= J[k]) k++;
        bi = k === 0 ? J.length - 1 : k - 1;
        dj = Math.min(mod(x - J[(k - 1 + J.length) % J.length], S), mod(J[k % J.length] - x, S));
      }
      const b = row.planks[bi];
      const edge = Math.min(ly, ph - ly, dj);
      if (edge < jw / 2) {
        setCol(o, joint, 1);
        o.h = 0.05;
        return;
      }
      const v = g(x + b.ox, ly + b.oy);
      const t = clamp01((edge - jw / 2) / Math.max(bevel, 0.01));
      setMix(o, c2, c1, v, b.tone * (0.84 + 0.16 * t));
      o.r *= 1 + b.warm;
      o.b *= 1 - b.warm;
      o.h = 0.35 + 0.55 * t + (v - 0.5) * 0.1;
    };
  },
});

gen({
  id: 'herringbone',
  label: 'Herringbone / chevron',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Grain',
  defaults: { color: '#b98a59', color2: '#7a5232' },
  tile: [33.94, 33.94],
  bump: 0.3,
  shader(p) {
    const c1 = p.col('color', '#b98a59');
    const c2 = accent(p, 'color2', c1, 0.62);
    const joint = p.col('joint', '#3b2a1d');
    const seed = p.int('seed', 5);
    const rows = p.int('rows', 8);
    const ratio = p.int('ratio', 4);
    const isChevron = p.bool('chevron', false);
    const cols = p.int('cols', 2);
    const variation = p.num('variation', 0.12);
    const jw = p.num('jointWidth', 1.6);
    const g = woodGrain(seed, p.int('rings', 60), 1.2, 0);
    const hit: PlankHit = newPlank();
    return (x, y, o) => {
      if (isChevron) chevron(x, y, rows, cols, hit);
      else herringbone(x, y, rows, ratio, hit);
      const id = hit.id;
      const edge = Math.min(hit.along, hit.length - hit.along, hit.across, hit.width - hit.across);
      if (edge < jw / 2) {
        setCol(o, joint, 1);
        o.h = 0.05;
        return;
      }
      const tone = 1 + (hash3(id, 1, seed) * 2 - 1) * variation;
      const v = g(hit.along + hash3(id, 2, seed) * S, hit.across + hash3(id, 3, seed) * S);
      const t = clamp01((edge - jw / 2) / 1.5);
      setMix(o, c2, c1, v, tone * (0.86 + 0.14 * t));
      o.h = 0.35 + 0.55 * t;
    };
  },
});

// ---------------------------------------------------------------------------
// Tile

function tileShader(p: P): Shader {
  const c1 = p.col('color', '#f2f0ea');
  const c2 = p.col('color2', '#2c2c2c');
  const seed = p.int('seed', 11);
  const joint = jointShader(p.col('joint', '#c9c4b9'), seed);
  const cols = p.int('cols', 4);
  const rows = p.int('rows', 4);
  const offset = p.num('offset', 0);
  const checker = p.bool('checker', false);
  const mixFrac = p.num('mix', 0);
  const jw = p.num('jointWidth', 4);
  const variation = p.num('variation', 0.04);
  const bevel = p.num('bevel', 2);
  const kind = p.str('surface', 'plain') as Surface;
  const glazed = kind === 'glazed' || p.bool('glaze', false);
  const surf = surfaceShader(kind, p, seed);
  const u = newUnit();
  return (x, y, o) => {
    gridUnit(x, y, cols, rows, offset, u);
    const e = Math.min(u.left, u.right, u.top, u.bottom);
    if (e < jw / 2) {
      joint(o, x, y);
      return;
    }
    const rnd = hash3(u.id, 5, seed);
    let base = c1;
    if (checker) base = (u.id % cols) % 2 === u.course % 2 ? c1 : c2;
    else if (mixFrac > 0 && hash3(u.id, 6, seed) < mixFrac) base = c2;
    const h = surf(x + hash3(u.id, 7, seed) * S, y + hash3(u.id, 8, seed) * S, base, rnd, o);
    let f = 1 + (rnd * 2 - 1) * variation;
    const t = clamp01((e - jw / 2) / Math.max(bevel, 0.01));
    if (glazed) {
      // Glaze pools at the rounded edges: lighter toward the light (top-left), darker away.
      const lit = u.top < u.bottom ? (u.left < u.right ? 1 : 0.4) : u.left < u.right ? 0.2 : -0.6;
      f *= 1 + (1 - t) * 0.12 * lit;
    } else f *= 0.88 + 0.12 * t;
    o.r *= f;
    o.g *= f;
    o.b *= f;
    o.h = 0.55 + 0.35 * t + h;
  };
}

gen({
  id: 'tile-grid',
  label: 'Tile grid',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Grout',
  defaults: { color: '#eeebe4', joint: '#c9c4b9', cols: 2, rows: 2, surface: 'stone', jointWidth: 3 },
  tile: [24, 24],
  bump: 0.35,
  shader: tileShader,
});

gen({
  id: 'subway',
  label: 'Subway tile',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Grout',
  defaults: { color: '#f4f3ef', joint: '#d9d6cf' },
  tile: [24, 24],
  bump: 0.35,
  shader: (p) => tileShader(new P({ cols: 4, rows: 8, offset: 0.5, surface: 'glazed', bevel: 4, jointWidth: 3, ...p.raw() })),
});

gen({
  id: 'checker',
  label: 'Checkerboard tile',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Second colour',
  defaults: { color: '#f1efe9', color2: '#2b2b2b' },
  tile: [24, 24],
  bump: 0.25,
  shader: (p) => tileShader(new P({ cols: 2, rows: 2, checker: true, jointWidth: 2, surface: 'plain', ...p.raw() })),
});

gen({
  id: 'hex-tile',
  label: 'Hexagon tile',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Grout',
  defaults: { color: '#f3f2ee', joint: '#cdc9c0' },
  tile: [12, 12.12],
  bump: 0.35,
  shader(p) {
    const c1 = p.col('color', '#f3f2ee');
    const c2 = p.col('color2', '#3a3a3a');
    const seed = p.int('seed', 13);
    const joint = jointShader(p.col('joint', '#cdc9c0'), seed);
    const pairs = p.int('pairs', 4);
    const jw = p.num('jointWidth', 3);
    const mixFrac = p.num('mix', 0);
    const variation = p.num('variation', 0.03);
    const surf = surfaceShader(p.str('surface', 'plain') as Surface, p, seed);
    const h = newHex();
    return (x, y, o) => {
      hexagon(x, y, pairs, h);
      const e = h.apothem - h.norm;
      if (e < jw / 2) {
        joint(o, x, y);
        return;
      }
      const base = mixFrac > 0 && hash3(h.id, 4, seed) < mixFrac ? c2 : c1;
      const hh = surf(x + hash3(h.id, 7, seed) * S, y + hash3(h.id, 8, seed) * S, base, hash3(h.id, 9, seed), o);
      const t = clamp01((e - jw / 2) / 3);
      const f = (1 + (hash3(h.id, 5, seed) * 2 - 1) * variation) * (0.88 + 0.12 * t);
      o.r *= f;
      o.g *= f;
      o.b *= f;
      o.h = 0.55 + 0.35 * t + hh;
    };
  },
});

gen({
  id: 'penny-tile',
  label: 'Penny round tile',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Grout',
  defaults: { color: '#f3f2ee', joint: '#bfbab0' },
  tile: [12, 12.12],
  bump: 0.4,
  shader(p) {
    const c1 = p.col('color', '#f3f2ee');
    const c2 = p.col('color2', '#3a3a3a');
    const seed = p.int('seed', 17);
    const joint = jointShader(p.col('joint', '#bfbab0'), seed);
    const pairs = p.int('pairs', 8);
    const size = p.num('size', 0.84);
    const mixFrac = p.num('mix', 0);
    const variation = p.num('variation', 0.04);
    const h = newHex();
    return (x, y, o) => {
      hexagon(x, y, pairs, h);
      const R = h.apothem * size;
      const d = Math.hypot(h.dx, h.dy);
      if (d > R) {
        joint(o, x, y);
        return;
      }
      const base = mixFrac > 0 && hash3(h.id, 4, seed) < mixFrac ? c2 : c1;
      const t = clamp01((R - d) / (R * 0.35));
      // Domed glaze: light from the top-left.
      const lit = 1 + ((-h.dx - h.dy) / (R * 1.4)) * 0.1 * (1 - t);
      setCol(o, base, (1 + (hash3(h.id, 5, seed) * 2 - 1) * variation) * (0.86 + 0.14 * t) * lit);
      o.h = 0.4 + 0.5 * Math.sqrt(t);
    };
  },
});

// ---------------------------------------------------------------------------
// Masonry and stone

gen({
  id: 'brick',
  label: 'Brick (running bond)',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Mortar',
  defaults: { color: '#9a4a37', color2: '#7b3a2b', joint: '#bdb5a6' },
  tile: [32, 32],
  bump: 0.6,
  shader(p) {
    const painted = p.bool('painted', false);
    const c1 = p.col('color', '#9a4a37');
    const c2 = painted ? c1 : accent(p, 'color2', c1, 0.8);
    const seed = p.int('seed', 19);
    const joint = jointShader(painted ? scaleRGB(c1, 0.93) : p.col('joint', '#bdb5a6'), seed);
    const courses = p.int('courses', 12);
    const cols = p.int('cols', 4);
    const stack = p.str('bond', 'running') === 'stack';
    const jw = p.num('jointWidth', 5);
    const variation = painted ? 0.015 : p.num('variation', 0.12);
    const flash = painted ? 0 : p.num('flash', 0.25);
    const cmu = p.str('surface', 'clay') === 'cmu';
    const wobble = makeFbm(96, 96, 1, seed + 3);
    const sand = makeFbm(cmu ? 96 : 48, cmu ? 96 : 48, 2, seed + 9);
    const u = newUnit();
    const cw = S / cols;
    return (x, y, o) => {
      gridUnit(x, y, cols, courses, stack ? 0 : 0.5, u);
      const e = Math.min(u.left, u.right, u.top, u.bottom) + (wobble(x, y) - 0.5) * (cmu ? 1 : 2.4);
      if (e < jw / 2) {
        joint(o, x, y);
        return;
      }
      const rnd = hash3(u.id, 7, seed);
      const base = mixRGB(c1, c2, hash3(u.id, 8, seed));
      const sandy = sand(x, y);
      let f = (1 + (rnd * 2 - 1) * variation) * (0.9 + 0.2 * sandy) + (white(x, y, seed) - 0.5) * (cmu ? 0.12 : 0.07);
      if (cmu && white(x * 0.5, y * 0.5, seed + 4) > 0.94) f *= 0.75;
      if (flash > 0) {
        const end = Math.min(u.left, u.right) / (cw / 2);
        f *= 1 - flash * (1 - smoothstep(0, 0.7, end)) * hash3(u.id, 11, seed);
      }
      const t = clamp01((e - jw / 2) / 3);
      setCol(o, base, f * (0.86 + 0.14 * t));
      o.h = 0.45 + 0.35 * t + sandy * 0.2;
    };
  },
});

gen({
  id: 'ashlar',
  label: 'Cut stone (ashlar)',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Mortar',
  defaults: { color: '#b9ad98', color2: '#9a8d78', joint: '#cfc8bb' },
  tile: [72, 72],
  bump: 0.6,
  shader(p) {
    const c1 = p.col('color', '#b9ad98');
    const c2 = accent(p, 'color2', c1, 0.82);
    const pal = p.has('palette') ? p.cols('palette', []) : null;
    const seed = p.int('seed', 23);
    const joint = jointShader(p.col('joint', '#cfc8bb'), seed);
    const courses = randomCourses(seed, p.int('courses', 6), p.num('heightVar', 0.35), p.num('aspect', 2.2), p.num('widthVar', 0.45));
    const jw = p.num('jointWidth', 6);
    const variation = p.num('variation', 0.1);
    const rough = p.num('rough', 1);
    const pillow = p.num('pillow', 0.5);
    const wobble = makeFbm(48, 48, 2, seed + 3);
    const grain = makeFbm(8, 8, 4, seed + 5, 0.5, true);
    const u = newUnit();
    return (x, y, o) => {
      courseUnit(courses, x, y, u);
      const e = Math.min(u.left, u.right, u.top, u.bottom) + (wobble(x, y) - 0.5) * 4 * rough;
      if (e < jw / 2) {
        joint(o, x, y);
        return;
      }
      const base = pal ? pal[Math.floor(u.rand * pal.length) % pal.length] : mixRGB(c1, c2, u.rand);
      const n = grain(x + u.rand * S, y);
      const t = clamp01((e - jw / 2) / 12);
      const f = (1 + (hash3(u.id, 3, seed) * 2 - 1) * variation) * (0.86 + 0.24 * n * rough) * (1 - pillow * 0.25 * (1 - t));
      setCol(o, base, f);
      o.h = 0.3 + 0.5 * t * (0.5 + pillow * 0.5) + n * 0.2 * rough;
    };
  },
});

gen({
  id: 'fieldstone',
  label: 'Fieldstone / flagstone',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Mortar',
  defaults: { color: '#a59a88', joint: '#c6beb0' },
  tile: [60, 60],
  bump: 0.8,
  shader(p) {
    const c1 = p.col('color', '#a59a88');
    const pal = p.cols('palette', ['#a59a88', '#8f8577', '#b7ab96', '#7d776d', '#a89276']);
    const seed = p.int('seed', 29);
    const joint = jointShader(p.col('joint', '#c6beb0'), seed);
    const n = p.int('cells', 6);
    const stretch = p.num('stretch', 1.25);
    const jw = p.num('jointWidth', 9);
    const pillow = p.num('pillow', 0.8);
    const variation = p.num('variation', 0.12);
    const m = Math.max(1, Math.round(n * stretch));
    const cells = makeCells(n, m, seed, 0.8);
    const wobble = makeFbm(32, 32, 2, seed + 3);
    const rough = makeFbm(10, 10, 4, seed + 5, 0.5, true);
    const cell = newCell();
    return (x, y, o) => {
      cells(x, y, cell);
      const e = cell.edge + (wobble(x, y) - 0.5) * 6;
      if (e < jw / 2) {
        joint(o, x, y);
        o.h = 0.02;
        return;
      }
      const base = mixRGB(c1, pal[Math.floor(cell.r * pal.length) % pal.length], 0.8);
      const t = clamp01((e - jw / 2) / 22);
      const rv = rough(x + cell.r * S, y + cell.r * 97);
      const f = (1 + (hash3(cell.id, 3, seed) * 2 - 1) * variation) * (0.8 + 0.25 * rv) * (1 - pillow * 0.3 * (1 - t));
      setCol(o, base, f);
      o.h = 0.2 + 0.6 * Math.sqrt(t) * pillow + rv * 0.2;
    };
  },
});

gen({
  id: 'ledgestone',
  label: 'Ledgestone',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Shadow joints',
  defaults: { color: '#9d9384', joint: '#2a2622' },
  tile: [48, 48],
  bump: 1,
  shader(p) {
    const c1 = p.col('color', '#9d9384');
    const pal = p.cols('palette', ['#a69c8c', '#8c8273', '#b2a793', '#7a7268', '#9b8a74', '#c0b7a6']);
    const joint = p.col('joint', '#2a2622');
    const seed = p.int('seed', 31);
    const courses = randomCourses(seed, p.int('courses', 20), 0.45, p.num('aspect', 7), 0.6);
    const jw = p.num('jointWidth', 3);
    const wobble = makeFbm(64, 64, 1, seed);
    const rough = makeFbm(8, 30, 3, seed + 5);
    const u = newUnit();
    return (x, y, o) => {
      courseUnit(courses, x, y, u);
      const e = Math.min(u.left, u.right, u.top, u.bottom) + (wobble(x, y) - 0.5) * 2;
      if (e < jw / 2) {
        setCol(o, joint, 0.9 + white(x, y, seed) * 0.2);
        o.h = 0;
        return;
      }
      const depth = hash3(u.id, 3, seed);
      const base = mixRGB(c1, pal[Math.floor(u.rand * pal.length) % pal.length], 0.85);
      const rv = rough(x, y);
      let f = (0.72 + 0.36 * depth) * (0.85 + 0.3 * rv);
      if (u.top < jw / 2 + 2) f *= 1.18;
      else if (u.bottom < jw / 2 + 3) f *= 0.7;
      setCol(o, base, f);
      o.h = 0.25 + 0.6 * depth + rv * 0.15;
    };
  },
});

// ---------------------------------------------------------------------------
// Roofing

gen({
  id: 'shingles',
  label: 'Asphalt shingles',
  primary: 'color',
  defaults: { color: '#45464a' },
  tile: [36, 40],
  bump: 0.7,
  shader(p) {
    const c1 = p.col('color', '#45464a');
    const pal = p.cols('palette', ['#5b5d61', '#34353a', '#6a655c']);
    const rows = p.int('rows', 8);
    const tabs = p.int('tabs', 3);
    const arch = p.str('style', 'architectural') !== '3tab';
    const variation = p.num('variation', 0.1);
    const shadow = p.num('shadow', 0.55);
    const seed = p.int('seed', 37);
    const rh = S / rows;
    const tw = S / tabs;
    const courses = arch ? randomCourses(seed, rows, 0, (S / tabs / rh) * 0.55, 0.55) : null;
    const u = newUnit();
    return (x, y, o) => {
      const r = Math.min(rows - 1, Math.floor(y / rh));
      const ly = y - r * rh;
      let id: number;
      let gap = false;
      let drop = 0;
      if (courses) {
        courseUnit(courses, x, y, u);
        id = u.id;
        gap = Math.min(u.left, u.right) < 1.2;
        drop = hash3(id, 4, seed) < 0.55 ? 0.12 + hash3(id, 5, seed) * 0.3 : 0;
      } else {
        const lx = mod(x - (r % 2) * (tw / 2), S);
        const k = Math.floor(lx / tw);
        id = r * tabs + k;
        gap = Math.min(lx - k * tw, (k + 1) * tw - lx) < 1.6;
      }
      const tint = pal[Math.floor(hash3(id, 2, seed) * pal.length) % pal.length];
      const base = mixRGB(c1, tint, 0.3 + hash3(id, 3, seed) * 0.25);
      const g = white(x, y, seed);
      let f = 1 + (hash3(id, 1, seed) * 2 - 1) * variation + (g - 0.5) * 0.3;
      if (g < 0.06) f *= 1.35;
      else if (g > 0.95) f *= 0.6;
      const sh = rh * 0.14;
      if (ly < sh) f *= lerp(1 - shadow, 1, ly / sh);
      if (drop > 0 && ly > rh * (1 - drop)) f *= 0.66;
      if (gap && ly > sh * 0.4) f *= 0.32;
      setCol(o, base, f);
      o.h = gap ? 0.1 : 0.25 + 0.65 * (ly / rh) + (g - 0.5) * 0.08;
    };
  },
});

gen({
  id: 'standing-seam',
  label: 'Standing seam metal',
  primary: 'color',
  defaults: { color: '#2f3134' },
  tile: [48, 48],
  bump: 0.6,
  shader(p) {
    const c1 = p.col('color', '#2f3134');
    const panels = p.int('panels', 3);
    const seam = p.num('seam', 6);
    const ribs = p.int('ribs', 0, 0);
    const seed = p.int('seed', 41);
    const pw = S / panels;
    const canning = makeFbm(panels * 2, 2, 2, seed);
    const streak = makeFbm(2, 220, 2, seed + 3);
    return (x, y, o) => {
      const lx = mod(x, pw);
      let f: number;
      let h: number;
      if (lx < seam) {
        f = lx / seam < 0.5 ? 1.32 : 0.62;
        h = 1;
      } else if (lx < seam + 3) {
        f = 0.8;
        h = 0.2;
      } else {
        const can = canning(x, y);
        f = 0.96 + (can - 0.5) * 0.12;
        h = 0.25 + can * 0.1;
        if (ribs > 0) {
          const rp = (pw - seam) / (ribs + 1);
          const q = mod(lx - seam, rp);
          if (q < 2) {
            f *= q < 1 ? 1.12 : 0.88;
            h = 0.45;
          }
        }
      }
      f += (streak(x, y) - 0.5) * 0.04;
      setCol(o, c1, f);
      o.h = h;
    };
  },
});

gen({
  id: 'barrel-tile',
  label: 'Clay barrel tile',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Second colour',
  defaults: { color: '#b45f3c', color2: '#c98454' },
  tile: [48, 48],
  bump: 0.8,
  shader(p) {
    const c1 = p.col('color', '#b45f3c');
    const c2 = accent(p, 'color2', c1, 1.15);
    const cols = p.int('cols', 6);
    const rows = p.int('rows', 5);
    const variation = p.num('variation', 0.1);
    const seed = p.int('seed', 43);
    const cw = S / cols;
    const ch = S / rows;
    const mott = makeFbm(16, 16, 3, seed + 5);
    return (x, y, o) => {
      const i = Math.floor(x / cw);
      const j = Math.floor(y / ch);
      const lx = (x - i * cw) / cw;
      const ly = (y - j * ch) / ch;
      const id = mod(j, rows) * cols + mod(i, cols);
      const cap = mod(i, 2) === 0;
      const s = Math.sin(Math.PI * lx);
      // Caps are convex and lit on top; pans are concave and sit lower.
      let f = cap ? 0.62 + 0.5 * Math.pow(s, 0.7) - (lx - 0.5) * 0.25 : 0.55 + 0.25 * (1 - s) + (lx - 0.5) * 0.2;
      if (ly < 0.12) f *= lerp(0.5, 1, ly / 0.12);
      const base = mixRGB(c1, c2, hash3(id, 2, seed));
      f *= 1 + (hash3(id, 1, seed) * 2 - 1) * variation + (mott(x, y) - 0.5) * 0.12;
      setCol(o, base, f);
      o.h = cap ? 0.45 + 0.55 * s : 0.3 * (1 - s);
    };
  },
});

gen({
  id: 'slate',
  label: 'Slate shingles',
  primary: 'color',
  defaults: { color: '#55595e' },
  tile: [48, 48],
  bump: 0.6,
  shader(p) {
    const c1 = p.col('color', '#55595e');
    const pal = p.cols('palette', ['#4c5156', '#5d6166', '#585560', '#4f5652', '#62656a']);
    const rows = p.int('rows', 8);
    const cols = p.int('cols', 4);
    const variation = p.num('variation', 0.12);
    const seed = p.int('seed', 47);
    const ragged = makeFbm(48, 1, 1, seed + 2);
    const cleftN = makeFbm(4, 18, 4, seed + 5);
    const u = newUnit();
    const rh = S / rows;
    return (x, y, o) => {
      // Ragged butts: shift the sample a little per column.
      gridUnit(x, y + (ragged(x, 0) - 0.5) * 3, cols, rows, 0.5, u);
      const base = mixRGB(c1, pal[Math.floor(hash3(u.id, 2, seed) * pal.length) % pal.length], 0.7);
      const cleft = cleftN(x + hash3(u.id, 9, seed) * S, y);
      let f = (1 + (hash3(u.id, 1, seed) * 2 - 1) * variation) * (0.82 + 0.36 * cleft);
      const gap = Math.min(u.left, u.right) < 1.5;
      const sh = rh * 0.12;
      if (u.top < sh) f *= lerp(0.45, 1, u.top / sh);
      if (gap) f *= 0.35;
      setCol(o, base, f);
      o.h = gap ? 0.05 : 0.25 + 0.6 * (u.top / rh) + cleft * 0.15;
    };
  },
});

gen({
  id: 'cedar-shake',
  label: 'Cedar shakes',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Grain',
  defaults: { color: '#a8794e', color2: '#7c5636' },
  tile: [48, 56],
  bump: 0.8,
  shader(p) {
    const c1 = p.col('color', '#a8794e');
    const c2 = accent(p, 'color2', c1, 0.7);
    const weathered = p.num('weathered', 0);
    const gray: RGB = [0.56, 0.54, 0.5];
    const rows = p.int('rows', 8);
    const variation = p.num('variation', 0.18);
    const gap = p.num('gap', 2.5);
    const seed = p.int('seed', 53);
    const rh = S / rows;
    const courses = randomCourses(seed, rows, 0, p.num('aspect', 0.85), 0.6);
    const streaks = makeFbm(110, 5, 2, seed + 7);
    const u = newUnit();
    return (x, y, o) => {
      courseUnit(courses, x, y, u);
      if (Math.min(u.left, u.right) < gap / 2) {
        setCol(o, c2, 0.35);
        o.h = 0.05;
        return;
      }
      const streak = streaks(x + u.rand * S, y);
      let base = mixRGB(c2, c1, 0.35 + streak * 0.65);
      if (weathered > 0) base = mixRGB(base, gray, weathered * (0.7 + hash3(u.id, 6, seed) * 0.3));
      let f = 1 + (hash3(u.id, 1, seed) * 2 - 1) * variation;
      const sh = rh * 0.16;
      if (u.top < sh) f *= lerp(0.5, 1, u.top / sh);
      if (u.bottom < 2) f *= 1.12;
      setCol(o, base, f);
      o.h = 0.2 + 0.7 * (u.top / rh) + streak * 0.1;
    };
  },
});

// ---------------------------------------------------------------------------
// Siding and wall finishes

gen({
  id: 'lap-siding',
  label: 'Lap siding',
  primary: 'color',
  defaults: { color: '#e9e6df' },
  tile: [48, 48],
  bump: 0.6,
  shader(p) {
    const c1 = p.col('color', '#e9e6df');
    const boards = p.int('boards', 8);
    const profile = p.str('profile', 'lap');
    const grain = p.num('grain', 0.5);
    const shadow = p.num('shadow', 0.5);
    const seed = p.int('seed', 59);
    const bh = S / boards;
    const grainN = makeFbm(4, 120, 2, seed);
    const vinyl = makeFbm(2, 60, 2, seed + 3);
    return (x, y, o) => {
      const ly = mod(y, bh) / bh;
      let f: number;
      let h: number;
      if (profile === 'dutch' && ly < 0.42) {
        const t = ly / 0.42;
        f = 1 - shadow * 0.55 * (1 - smoothstep(0, 1, t)) - 0.08 * Math.sin(Math.PI * t);
        h = 0.15 + 0.35 * t * t;
      } else {
        const sh = 0.13;
        f = ly < sh ? lerp(1 - shadow, 0.94, ly / sh) : 0.94 + 0.08 * ly;
        h = 0.15 + 0.8 * ly;
      }
      if (ly > 0.965) f *= 1.08;
      const g = grainN(x, y);
      f += (g - 0.5) * 0.09 * grain;
      if (profile === 'vinyl') f += (vinyl(x, y) - 0.5) * 0.04;
      setCol(o, c1, f);
      o.h = h + (g - 0.5) * 0.04 * grain;
    };
  },
});

gen({
  id: 'board-batten',
  label: 'Board and batten',
  primary: 'color',
  defaults: { color: '#f0eee8' },
  tile: [48, 48],
  bump: 0.6,
  shader(p) {
    const c1 = p.col('color', '#f0eee8');
    const battens = p.int('battens', 3);
    const width = p.num('width', 0.18);
    const grain = p.num('grain', 0.3);
    const seed = p.int('seed', 61);
    const pw = S / battens;
    const bw = pw * width;
    const grainN = makeFbm(110, 4, 2, seed);
    return (x, y, o) => {
      const lx = mod(x, pw);
      let f: number;
      let h: number;
      if (lx < bw) {
        f = lx < 2 ? 1.08 : lx > bw - 3 ? 0.78 : 1.02;
        h = 1;
      } else if (lx < bw + 5) {
        f = lerp(0.8, 0.97, (lx - bw) / 5);
        h = 0.3;
      } else {
        f = 0.97;
        h = 0.35;
      }
      f += (grainN(x, y) - 0.5) * 0.08 * grain;
      setCol(o, c1, f);
      o.h = h;
    };
  },
});

gen({
  id: 'stucco',
  label: 'Stucco',
  primary: 'color',
  defaults: { color: '#e6dfd1' },
  tile: [36, 36],
  bump: 0.7,
  shader(p) {
    const c1 = p.col('color', '#e6dfd1');
    const cells = p.int('cells', 22);
    const rough = p.num('roughness', 0.6);
    const seed = p.int('seed', 67);
    const bumps = makeFbm(cells * 2, cells * 2, 3, seed, 0.55, true);
    const low = makeFbm(3, 3, 3, seed + 5);
    return (x, y, o) => {
      const n = bumps(x, y);
      const blob = smoothstep(0.55, 0.85, n);
      // The relief lives in the bump map; the colour only varies a little.
      const f = 0.96 + (low(x, y) - 0.5) * 0.05 + (n - 0.5) * 0.05 * rough + (white(x, y, seed) - 0.5) * 0.06;
      setCol(o, c1, f);
      o.h = 0.3 + n * 0.4 * rough + blob * 0.3;
    };
  },
});

gen({
  id: 'log',
  label: 'Logs',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Chinking',
  defaults: { color: '#b58650', joint: '#d8d0c0' },
  tile: [72, 48],
  bump: 0.9,
  shader(p) {
    const c1 = p.col('color', '#b58650');
    const c2 = accent(p, 'color2', c1, 0.62);
    const seed = p.int('seed', 71);
    const joint = jointShader(p.col('joint', '#d8d0c0'), seed);
    const rows = p.int('rows', 6);
    const chink = p.num('chink', 0.1);
    const g = woodGrain(seed, rows * 5, 2, 0);
    const checks = makeFbm(6, 80, 1, seed + 11);
    const rh = S / rows;
    return (x, y, o) => {
      const j = Math.floor(y / rh);
      const ly = (y - j * rh) / rh;
      if (ly < chink / 2 || ly > 1 - chink / 2) {
        joint(o, x, y);
        return;
      }
      const t = (ly - chink / 2) / (1 - chink);
      const round = Math.sin(Math.PI * t);
      const lit = 0.55 + 0.45 * Math.pow(round, 0.6) + (0.5 - t) * 0.18;
      const ox = hash3(j, 1, seed) * S;
      const v = g(x + ox, y);
      let f = lit * (1 + (hash3(j, 2, seed) - 0.5) * 0.12);
      if (checks(x + ox, y) > 0.92) f *= 0.7;
      setMix(o, c2, c1, v, f);
      o.h = round;
    };
  },
});

// ---------------------------------------------------------------------------
// Concrete, paving and ground

function concreteShader(p: P): Shader {
  const c1 = p.col('color', '#b8b4ab');
  const stain = p.num('stain', 0.1);
  const pits = p.num('pits', 0.5);
  const joints = p.bool('joints', false);
  const joint = p.col('joint', '#6d6a64');
  const broom = p.num('broom', 0);
  const seed = p.int('seed', 73);
  const low = makeFbm(3, 3, 4, seed);
  const mid = makeFbm(16, 16, 3, seed + 3);
  const pitN = makeFbm(140, 140, 1, seed + 5);
  const broomN = makeFbm(2, 230, 2, seed + 7);
  return (x, y, o) => {
    if (joints && (Math.min(x, S - x) < 1.5 || Math.min(y, S - y) < 1.5)) {
      setCol(o, joint, 1);
      o.h = 0;
      return;
    }
    const m = mid(x, y);
    let f = 1 + (low(x, y) - 0.5) * stain * 2 + (m - 0.5) * 0.06 + (white(x, y, seed) - 0.5) * 0.06;
    let h = 0.5 + (m - 0.5) * 0.3;
    if (pits > 0 && pitN(x, y) > 1 - 0.06 * pits) {
      f *= 0.8;
      h -= 0.3;
    }
    if (broom > 0) {
      const s = broomN(x, y);
      f += (s - 0.5) * 0.2 * broom;
      h += (s - 0.5) * 0.5 * broom;
    }
    setCol(o, c1, f);
    o.h = h;
  };
}

gen({
  id: 'concrete',
  label: 'Concrete',
  primary: 'color',
  defaults: { color: '#b8b4ab' },
  tile: [60, 60],
  bump: 0.35,
  shader: concreteShader,
});

gen({
  id: 'broom',
  label: 'Broom-finish concrete',
  primary: 'color',
  defaults: { color: '#bdb8ae' },
  tile: [60, 60],
  bump: 0.4,
  shader: (p) => concreteShader(new P({ broom: 1, stain: 0.07, ...p.raw() })),
});

gen({
  id: 'asphalt',
  label: 'Asphalt',
  primary: 'color',
  accent: 'aggregate',
  accentLabel: 'Aggregate',
  defaults: { color: '#3d3d3e', aggregate: '#8f8c86' },
  tile: [48, 48],
  bump: 0.4,
  shader(p) {
    const c1 = p.col('color', '#3d3d3e');
    const agg = p.col('aggregate', '#8f8c86');
    const density = p.num('density', 0.3);
    const seed = p.int('seed', 79);
    const stones = makeCells(110, 110, seed, 0.8);
    const low = makeFbm(4, 4, 3, seed + 3);
    const cell = newCell();
    return (x, y, o) => {
      stones(x, y, cell);
      if (cell.r < density && cell.edge > 0.8) {
        setCol(o, agg, 0.7 + hash3(cell.id, 2, seed) * 0.5);
        o.h = 0.7;
        return;
      }
      setCol(o, c1, 0.9 + (low(x, y) - 0.5) * 0.2 + (white(x, y, seed) - 0.5) * 0.12);
      o.h = 0.35 + white(x, y, seed + 1) * 0.2;
    };
  },
});

gen({
  id: 'pavers',
  label: 'Pavers',
  primary: 'color',
  accent: 'joint',
  accentLabel: 'Joints',
  defaults: { color: '#9b5843', joint: '#cbbd9e', pattern: 'herringbone' },
  tile: [45.25, 45.25],
  bump: 0.6,
  shader(p) {
    const c1 = p.col('color', '#9b5843');
    const pal = p.has('palette') ? p.cols('palette', []) : null;
    const seed = p.int('seed', 83);
    const joint = jointShader(p.col('joint', '#cbbd9e'), seed);
    const pattern = p.str('pattern', 'herringbone');
    const rows = p.int('rows', 8);
    const cols = p.int('cols', 4);
    const jw = p.num('jointWidth', 3.5);
    const variation = p.num('variation', 0.12);
    const surf = surfaceShader(p.str('surface', 'terracotta') as Surface, p, seed);
    const courses = pattern === 'random' ? randomCourses(seed, rows, 0.5, 1.3, 0.55) : null;
    const hit = newPlank();
    const u = newUnit();
    return (x, y, o) => {
      let id: number;
      let e: number;
      if (pattern === 'herringbone') {
        herringbone(x, y, rows, 2, hit);
        id = hit.id;
        e = Math.min(hit.along, hit.length - hit.along, hit.across, hit.width - hit.across);
      } else if (pattern === 'basket') {
        const b = S / cols;
        const bi = Math.floor(x / b);
        const bj = Math.floor(y / b);
        const lx = x - bi * b;
        const ly = y - bj * b;
        const horiz = mod(bi + bj, 2) === 0;
        const half = horiz ? (ly < b / 2 ? 0 : 1) : lx < b / 2 ? 0 : 1;
        id = (mod(bj, cols) * cols + mod(bi, cols)) * 2 + half;
        e = horiz ? Math.min(lx, b - lx, ly - half * (b / 2), (half + 1) * (b / 2) - ly) : Math.min(ly, b - ly, lx - half * (b / 2), (half + 1) * (b / 2) - lx);
      } else if (courses) {
        courseUnit(courses, x, y, u);
        id = u.id;
        e = Math.min(u.left, u.right, u.top, u.bottom);
      } else {
        gridUnit(x, y, cols, rows, pattern === 'stack' ? 0 : 0.5, u);
        id = u.id;
        e = Math.min(u.left, u.right, u.top, u.bottom);
      }
      if (e < jw / 2) {
        joint(o, x, y);
        return;
      }
      const base = pal ? pal[Math.floor(hash3(id, 2, seed) * pal.length) % pal.length] : c1;
      const h = surf(x + hash3(id, 7, seed) * S, y + hash3(id, 8, seed) * S, base, hash3(id, 9, seed), o);
      const t = clamp01((e - jw / 2) / 4);
      const f = (1 + (hash3(id, 1, seed) * 2 - 1) * variation) * (0.8 + 0.2 * t);
      o.r *= f;
      o.g *= f;
      o.b *= f;
      o.h = 0.4 + 0.45 * t + h;
    };
  },
});

gen({
  id: 'gravel',
  label: 'Gravel',
  primary: 'color',
  defaults: { color: '#9d978c' },
  tile: [30, 30],
  bump: 0.9,
  shader(p) {
    const c1 = p.col('color', '#9d978c');
    const pal = p.cols('palette', ['#a8a196', '#8a8379', '#c2bbb0', '#77716a', '#b09d84', '#d3cdc2']);
    const n = p.int('cells', 60);
    const seed = p.int('seed', 89);
    const stones = makeCells(n, n, seed, 0.85);
    const cell = newCell();
    const rr = (S / n) * 0.42;
    return (x, y, o) => {
      stones(x, y, cell);
      const base = mixRGB(c1, pal[Math.floor(cell.r * pal.length) % pal.length], 0.75);
      if (cell.edge < 1.1) {
        setCol(o, base, 0.28);
        o.h = 0;
        return;
      }
      const dome = Math.sqrt(clamp01(cell.edge / rr));
      const lit = 1 + ((-cell.dx - cell.dy) / (rr * 2.5)) * 0.35;
      setCol(o, base, (0.55 + 0.5 * dome) * lit * (0.92 + white(x, y, seed) * 0.16));
      o.h = dome;
    };
  },
});

gen({
  id: 'mulch',
  label: 'Mulch',
  primary: 'color',
  defaults: { color: '#5a3b26' },
  tile: [30, 30],
  bump: 0.9,
  shader(p) {
    const c1 = p.col('color', '#5a3b26');
    const pal = p.cols('palette', ['#6b4429', '#4d3220', '#7d5434', '#3f291b', '#8a6142']);
    const n = p.int('cells', 36);
    const seed = p.int('seed', 97);
    const third = Math.max(1, Math.round(n / 3));
    const horiz = makeCells(third, n, seed, 0.85);
    const vert = makeCells(third, n, seed + 1, 0.85);
    const tone = makeCells(n, n, seed + 9, 0.9);
    const patches = makeFbm(4, 4, 2, seed + 5);
    const fibre = makeFbm(4, 160, 2, seed + 13);
    const a = newCell();
    const b = newCell();
    return (x, y, o) => {
      const isVert = patches(x, y) > 0.5;
      // Shreds: cells stretched along x or along y, by patch.
      if (isVert) vert(y, x, a);
      else horiz(x, y, a);
      tone(x, y, b);
      const base = mixRGB(c1, pal[Math.floor(hash3(a.id * 2 + (isVert ? 1 : 0), 2, seed) * pal.length) % pal.length], 0.8);
      if (a.edge < 1.4) {
        setCol(o, base, 0.25);
        o.h = 0;
        return;
      }
      const t = clamp01(a.edge / 7);
      const fib = isVert ? fibre(y, x) : fibre(x, y);
      setCol(o, base, (0.6 + 0.4 * t) * (0.85 + fib * 0.3) * (0.9 + b.r * 0.2));
      o.h = t * 0.8 + fib * 0.2;
    };
  },
});

gen({
  id: 'grass',
  label: 'Grass',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Dry patches',
  defaults: { color: '#5f8a3a', color2: '#9a9a52' },
  tile: [72, 72],
  bump: 0.5,
  shader(p) {
    const c1 = p.col('color', '#5f8a3a');
    const c2 = accent(p, 'color2', c1, 1.25);
    const seed = p.int('seed', 101);
    // Low-contrast detail so the lawn doesn't show its repeat from a distance.
    const patch = makeFbm(3, 3, 4, seed);
    const clumps = makeFbm(24, 24, 3, seed + 9);
    const blades = makeFbm(170, 44, 1, seed + 3);
    const blades2 = makeFbm(60, 190, 1, seed + 5);
    return (x, y, o) => {
      const w = white(x, y, seed + 7);
      // Patches and clumps kept faint: a stronger tile-sized blotch repeats visibly across a large lawn.
      const base = mixRGB(c1, c2, smoothstep(0.5, 0.85, patch(x, y)) * 0.08);
      const b = Math.max(blades(x, y), blades2(x, y));
      setCol(o, base, 0.86 + 0.16 * b + (clumps(x, y) - 0.5) * 0.035 + (w - 0.5) * 0.08);
      o.h = b * 0.7 + clumps(x, y) * 0.3;
    };
  },
});

gen({
  id: 'soil',
  label: 'Soil / sand',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Second colour',
  defaults: { color: '#7a5c42', color2: '#64492f' },
  tile: [48, 48],
  bump: 0.5,
  shader(p) {
    const c1 = p.col('color', '#7a5c42');
    const c2 = accent(p, 'color2', c1, 0.82);
    const pebbles = p.num('pebbles', 0.25);
    const grain = p.num('grain', 0.14);
    const ripples = p.num('ripples', 0);
    const seed = p.int('seed', 103);
    const mott = makeFbm(6, 6, 4, seed, 0.5, true);
    const warp = makeFbm(3, 3, 3, seed + 9);
    const stones = makeCells(40, 40, seed + 5, 0.85);
    const stone: RGB = [0.72, 0.68, 0.62];
    const cell = newCell();
    return (x, y, o) => {
      const m = mott(x, y);
      let f = 0.92 + (white(x, y, seed) - 0.5) * grain * 2;
      let h = 0.4 + m * 0.3;
      if (ripples > 0) {
        const r = Math.sin(((y / S) * 14 + (warp(x, y) - 0.5) * 3) * Math.PI * 2);
        f += r * 0.05 * ripples;
        h += r * 0.2 * ripples;
      }
      if (pebbles > 0) {
        stones(x, y, cell);
        if (cell.r < pebbles * 0.35 && cell.edge > 1) {
          const t = clamp01(cell.edge / 4);
          setMix(o, c1, stone, 0.5, 0.65 + 0.4 * t);
          o.h = 0.6 + 0.4 * t;
          return;
        }
      }
      setMix(o, c2, c1, m, f);
      o.h = h;
    };
  },
});

gen({
  id: 'water',
  label: 'Water',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Depth',
  defaults: { color: '#4d8fae', color2: '#2c5f7c' },
  tile: [96, 96],
  bump: 0.5,
  shader(p) {
    const c1 = p.col('color', '#4d8fae');
    const c2 = accent(p, 'color2', c1, 0.6);
    const seed = p.int('seed', 107);
    const depth = makeFbm(4, 4, 4, seed);
    const warp = makeFbm(3, 3, 3, seed + 3);
    const fine = makeFbm(12, 12, 3, seed + 7);
    return (x, y, o) => {
      const w = depth(x, y);
      const ripple = Math.sin(((x / S) * 3 + (y / S) * 9 + (warp(x, y) - 0.5) * 4) * Math.PI * 2);
      const glint = smoothstep(0.6, 1, ripple) * 0.08 + (fine(x, y) - 0.5) * 0.08;
      setMix(o, c2, c1, clamp01(0.3 + w * 0.8), 1 + glint);
      o.h = 0.5 + ripple * 0.15 + (fine(x, y) - 0.5) * 0.4;
    };
  },
});

// ---------------------------------------------------------------------------
// Stone slabs, solid surfaces

gen({
  id: 'granite',
  label: 'Granite',
  primary: 'color',
  defaults: { color: '#2a2a2b' },
  tile: [24, 24],
  bump: 0.05,
  shader(p) {
    const c1 = p.col('color', '#2a2a2b');
    const pal = p.cols('palette', ['#8a8780', '#121212', '#5a5650', '#c9c4bb']);
    const n = p.int('cells', 110);
    const flecks = p.num('flecks', 0.45);
    const big = p.num('big', 0);
    const seed = p.int('seed', 109);
    const crystals = makeCells(n, n, seed, 0.9);
    const nb = Math.max(4, Math.round(n / 4));
    const large = makeCells(nb, nb, seed + 3, 0.9);
    const a = newCell();
    const b = newCell();
    return (x, y, o) => {
      if (big > 0) {
        large(x, y, b);
        if (b.r < big && b.edge > 1.2) {
          setCol(o, pal[Math.floor(hash3(b.id, 2, seed) * pal.length) % pal.length], 0.9 + hash3(b.id, 3, seed) * 0.2 + (white(x, y, seed) - 0.5) * 0.06);
          o.h = 0.5;
          return;
        }
      }
      crystals(x, y, a);
      const base = a.r < flecks ? pal[Math.floor(hash3(a.id, 2, seed) * pal.length) % pal.length] : c1;
      setCol(o, base, 0.88 + hash3(a.id, 3, seed) * 0.24 + (white(x, y, seed) - 0.5) * 0.05);
      o.h = 0.5;
    };
  },
});

gen({
  id: 'marble',
  label: 'Marble',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Veins',
  defaults: { color: '#efede8', color2: '#8e8d89' },
  tile: [48, 48],
  bump: 0.02,
  shader(p) {
    const c1 = p.col('color', '#efede8');
    const c2 = p.col('color2', '#8e8d89');
    const seed = p.int('seed', 113);
    const veins = marbleVeins(seed, p.num('veins', 2), p.num('warp', 2.2), p.num('sharp', 8), p.num('secondary', 0.45));
    const cloud = p.num('cloud', 0.06);
    const gold = p.has('color3') ? p.col('color3', '#b49a6a') : null;
    const cloudN = makeFbm(2, 2, 4, seed + 7);
    const goldN = makeFbm(2, 2, 2, seed + 11);
    return (x, y, o) => {
      const v = veins(x, y);
      const vein = gold && goldN(x, y) > 0.55 ? gold : c2;
      setMix(o, c1, vein, v * 0.85, 1 + (cloudN(x, y) - 0.5) * cloud * 2);
      o.h = 0.5 - v * 0.05;
    };
  },
});

gen({
  id: 'terrazzo',
  label: 'Terrazzo',
  primary: 'color',
  defaults: { color: '#e8e4dc' },
  tile: [24, 24],
  bump: 0.03,
  shader(p) {
    const c1 = p.col('color', '#e8e4dc');
    const pal = p.cols('palette', ['#2f2f2f', '#8c8a85', '#c7b9a1', '#a5523f', '#f6f4ef', '#6e7d73']);
    const n = p.int('cells', 44);
    const density = p.num('density', 0.5);
    const big = p.num('big', 0.18);
    const seed = p.int('seed', 127);
    const nb = Math.max(4, Math.round(n / 3));
    const small = makeCells(n, n, seed, 0.9);
    const large = makeCells(nb, nb, seed + 3, 0.9);
    const cloud = makeFbm(4, 4, 2, seed + 5);
    const a = newCell();
    const b = newCell();
    return (x, y, o) => {
      large(x, y, b);
      if (b.r < big && b.edge > 2.5 && b.f1 < (S / nb) * 0.42) {
        setCol(o, pal[Math.floor(hash3(b.id, 2, seed) * pal.length) % pal.length], 0.92 + hash3(b.id, 3, seed) * 0.16);
        o.h = 0.5;
        return;
      }
      small(x, y, a);
      if (a.r < density && a.edge > 1.6) {
        setCol(o, pal[Math.floor(hash3(a.id, 2, seed) * pal.length) % pal.length], 0.9 + hash3(a.id, 3, seed) * 0.2);
        o.h = 0.5;
        return;
      }
      const w = white(x, y, seed);
      setCol(o, w > 0.97 ? pal[Math.floor(w * 1000) % pal.length] : c1, 0.97 + (cloud(x, y) - 0.5) * 0.06);
      o.h = 0.5;
    };
  },
});

gen({
  id: 'speckle',
  label: 'Speckled solid surface',
  primary: 'color',
  defaults: { color: '#ece9e3' },
  tile: [24, 24],
  bump: 0.02,
  shader(p) {
    const c1 = p.col('color', '#ece9e3');
    const pal = p.cols('palette', ['#bdb8ae', '#8d8982', '#f8f7f4']);
    const density = p.num('density', 0.25);
    const n = p.int('cells', 150);
    const cloud = p.num('cloud', 0.04);
    const seed = p.int('seed', 131);
    const specks = makeCells(n, n, seed, 0.9);
    const cloudN = makeFbm(3, 3, 3, seed + 5);
    const a = newCell();
    const fr = (S / n) * 0.32;
    return (x, y, o) => {
      specks(x, y, a);
      if (a.r < density && a.f1 < fr) setCol(o, pal[Math.floor(hash3(a.id, 2, seed) * pal.length) % pal.length], 1);
      else setCol(o, c1, 1 + (cloudN(x, y) - 0.5) * cloud * 2);
      o.h = 0.5;
    };
  },
});

// ---------------------------------------------------------------------------
// Soft goods

gen({
  id: 'carpet',
  label: 'Carpet',
  primary: 'color',
  defaults: { color: '#bfb3a0' },
  tile: [24, 24],
  bump: 0.4,
  shader(p) {
    const c1 = p.col('color', '#bfb3a0');
    const variation = p.num('variation', 0.06);
    const pile = p.num('pile', 0.14);
    const berber = p.str('pattern', 'plain') === 'berber';
    const seed = p.int('seed', 137);
    const mottN = makeFbm(6, 6, 3, seed);
    const tuftN = makeFbm(190, 190, 1, seed + 3);
    return (x, y, o) => {
      const tuft = tuftN(x, y);
      let f = 1 + (mottN(x, y) - 0.5) * variation * 2 + (tuft - 0.5) * pile + (white(x, y, seed) - 0.5) * pile * 0.6;
      if (berber) {
        f += Math.sin((x / S) * Math.PI * 2 * 64) * Math.sin((y / S) * Math.PI * 2 * 96) * 0.06;
        if (white(x, y, seed + 9) > 0.93) f *= 0.82;
      }
      setCol(o, c1, f);
      o.h = 0.35 + tuft * 0.5;
    };
  },
});

gen({
  id: 'fabric',
  label: 'Woven fabric',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Weft colour',
  defaults: { color: '#b9b4aa' },
  tile: [4, 4],
  bump: 0.25,
  shader(p) {
    const c1 = p.col('color', '#b9b4aa');
    const c2 = p.has('color2') ? p.col('color2', '#000000') : c1;
    const threads = p.int('threads', 96);
    const weave = p.str('weave', 'plain');
    const slub = p.num('slub', 0.25);
    const variation = p.num('variation', 0.05);
    const seed = p.int('seed', 139);
    const tp = S / threads;
    // Slubs: thickness variation along each thread.
    const warpSlub = makeFbm(threads, 12, 1, seed + 3);
    const weftSlub = makeFbm(12, threads, 1, seed + 5);
    const cloud = makeFbm(3, 3, 2, seed + 9);
    return (x, y, o) => {
      const i = Math.floor(x / tp);
      const j = Math.floor(y / tp);
      const fx = (x - i * tp) / tp;
      const fy = (y - j * tp) / tp;
      const wi = mod(i, threads);
      const wj = mod(j, threads);
      let warpUp: boolean;
      if (weave === 'twill') warpUp = mod(wi + wj, 4) < 2;
      else if (weave === 'basket') warpUp = mod((wi >> 1) + (wj >> 1), 2) === 0;
      else warpUp = mod(wi + wj, 2) === 0;
      let f: number;
      let c: RGB;
      if (warpUp) {
        const s = Math.sin(Math.PI * fx);
        f = (0.7 + 0.32 * s) * (1 + (hash3(wi, 1, seed) - 0.5) * variation * 2) * (1 + (warpSlub(i * tp, y) - 0.5) * slub);
        c = c1;
        o.h = s;
      } else {
        const s = Math.sin(Math.PI * fy);
        f = (0.7 + 0.32 * s) * (1 + (hash3(wj, 2, seed) - 0.5) * variation * 2) * (1 + (weftSlub(x, j * tp) - 0.5) * slub);
        c = c2;
        o.h = s;
      }
      setCol(o, c, f * (1 + (cloud(x, y) - 0.5) * 0.06));
    };
  },
});

gen({
  id: 'velvet',
  label: 'Velvet',
  primary: 'color',
  defaults: { color: '#2f5d4a' },
  tile: [24, 24],
  bump: 0.1,
  shader(p) {
    const c1 = p.col('color', '#2f5d4a');
    const sheen = p.num('sheen', 0.18);
    const seed = p.int('seed', 149);
    const crush = makeFbm(3, 3, 4, seed);
    return (x, y, o) => {
      const m = crush(x, y);
      setCol(o, c1, 1 + (m - 0.5) * sheen * 2 + (white(x, y, seed) - 0.5) * 0.03);
      o.h = m;
    };
  },
});

gen({
  id: 'leather',
  label: 'Leather',
  primary: 'color',
  defaults: { color: '#6b4128' },
  tile: [8, 8],
  bump: 0.5,
  shader(p) {
    const c1 = p.col('color', '#6b4128');
    const n = p.int('cells', 64);
    const crease = p.num('crease', 0.5);
    const seed = p.int('seed', 151);
    const pebbles = makeCells(n, n, seed, 0.9);
    const mott = makeFbm(3, 3, 3, seed + 3);
    const a = newCell();
    const rr = (S / n) * 0.45;
    return (x, y, o) => {
      pebbles(x, y, a);
      const t = clamp01(a.edge / rr);
      setCol(o, c1, (1 - crease * 0.22 * (1 - t)) * (1 + (mott(x, y) - 0.5) * 0.14));
      o.h = Math.sqrt(t);
    };
  },
});

// ---------------------------------------------------------------------------
// Wallpapers

gen({
  id: 'wallpaper-stripes',
  label: 'Wallpaper stripes',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Stripe colour',
  defaults: { color: '#ece6d8', color2: '#d6cbb3' },
  tile: [24, 24],
  bump: 0.05,
  shader(p) {
    const c1 = p.col('color', '#ece6d8');
    const c2 = p.col('color2', '#d6cbb3');
    const stripes = p.int('stripes', 6);
    const ratio = p.num('ratio', 0.5);
    const pin = p.bool('pinstripe', false);
    const seed = p.int('seed', 157);
    const paper = makeFbm(48, 48, 2, seed);
    const sw = S / stripes;
    return (x, y, o) => {
      const lx = mod(x, sw) / sw;
      const c = pin ? (lx < 0.09 ? c2 : c1) : lx < ratio ? c2 : c1;
      setCol(o, c, 0.98 + (paper(x, y) - 0.5) * 0.05);
      o.h = 0.5;
    };
  },
});

gen({
  id: 'grasscloth',
  label: 'Grasscloth',
  primary: 'color',
  defaults: { color: '#c8b998' },
  tile: [36, 36],
  bump: 0.3,
  shader(p) {
    const c1 = p.col('color', '#c8b998');
    const seams = p.int('seams', 1);
    const seed = p.int('seed', 163);
    const fibres = makeFbm(2, 170, 3, seed);
    const bands = makeFbm(1, 24, 2, seed + 3);
    return (x, y, o) => {
      const fib = fibres(x, y);
      let f = 0.9 + (fib - 0.5) * 0.35 + (bands(x, y) - 0.5) * 0.12;
      if (mod(x, S / seams) < 1.5) f *= 0.82;
      setCol(o, c1, f);
      o.h = fib;
    };
  },
});

gen({
  id: 'damask',
  label: 'Damask wallpaper',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Pattern colour',
  defaults: { color: '#e8e1d0', color2: '#d4c7a8' },
  tile: [21, 21],
  bump: 0.05,
  draw(p, g, size) {
    const k = size / S;
    const c1 = p.str('color', '#e8e1d0');
    const c2 = p.str('color2', '#d4c7a8');
    g.fillStyle = c1;
    g.fillRect(0, 0, size, size);
    g.save();
    g.scale(k, k);
    g.fillStyle = c2;
    const motif = (cx: number, cy: number): void => {
      for (const sx of [1, -1]) {
        g.save();
        g.translate(cx, cy);
        g.scale(sx, 1);
        // Central teardrop medallion (half).
        g.beginPath();
        g.moveTo(0, -120);
        g.bezierCurveTo(30, -80, 62, -30, 46, 30);
        g.bezierCurveTo(36, 70, 14, 96, 0, 120);
        g.closePath();
        g.fill();
        // Scrolling leaf.
        g.beginPath();
        g.moveTo(40, -20);
        g.bezierCurveTo(90, -70, 130, -20, 110, 30);
        g.bezierCurveTo(98, 60, 70, 56, 72, 30);
        g.bezierCurveTo(74, 10, 96, 12, 92, 26);
        g.bezierCurveTo(100, -4, 70, -20, 52, 4);
        g.closePath();
        g.fill();
        // Lower curl and small leaves.
        g.beginPath();
        g.moveTo(20, 96);
        g.bezierCurveTo(60, 110, 92, 96, 100, 70);
        g.bezierCurveTo(80, 88, 50, 92, 20, 84);
        g.closePath();
        g.fill();
        g.beginPath();
        g.ellipse(64, -96, 14, 6, -0.7, 0, Math.PI * 2);
        g.fill();
        g.beginPath();
        g.ellipse(118, 72, 12, 5, 0.6, 0, Math.PI * 2);
        g.fill();
        g.restore();
      }
      // Finial and inner cut-out in the ground colour.
      g.beginPath();
      g.arc(cx, cy - 136, 9, 0, Math.PI * 2);
      g.fill();
      g.save();
      g.fillStyle = c1;
      g.beginPath();
      g.ellipse(cx, cy + 4, 12, 40, 0, 0, Math.PI * 2);
      g.fill();
      g.restore();
    };
    // Half-drop repeat, drawn with wrap-around copies so the tile is seamless.
    for (const [mx, my] of [
      [128, 128],
      [384, 384],
    ]) {
      for (const ox of [-S, 0, S]) for (const oy of [-S, 0, S]) motif(mx + ox, my + oy);
    }
    g.restore();
  },
});

// ---------------------------------------------------------------------------
// Metals

gen({
  id: 'brushed',
  label: 'Brushed metal',
  primary: 'color',
  defaults: { color: '#b8b6b0' },
  tile: [12, 12],
  bump: 0.05,
  shader(p) {
    const c1 = p.col('color', '#b8b6b0');
    const streak = p.num('streak', 0.1);
    const seed = p.int('seed', 167);
    const lines = makeFbm(2, 300, 2, seed);
    return (x, y, o) => {
      const s = lines(x, y);
      setCol(o, c1, 1 + (s - 0.5) * streak * 2 + (white(x, y, seed) - 0.5) * 0.02);
      o.h = s;
    };
  },
});

gen({
  id: 'spangle',
  label: 'Galvanized spangle',
  primary: 'color',
  defaults: { color: '#a9adb0' },
  tile: [18, 18],
  bump: 0.05,
  shader(p) {
    const c1 = p.col('color', '#a9adb0');
    const n = p.int('cells', 9);
    const contrast = p.num('contrast', 0.05);
    const seed = p.int('seed', 173);
    const flakes = makeCells(n, n, seed, 0.85);
    const a = newCell();
    return (x, y, o) => {
      flakes(x, y, a);
      const ang = a.r * Math.PI;
      const feather = Math.sin((a.dx * Math.cos(ang) + a.dy * Math.sin(ang)) * 0.45) * 0.025;
      setCol(o, c1, 1 + (a.r - 0.5) * contrast * 2 + feather + (a.edge < 0.8 ? -0.05 : 0));
      o.h = 0.5;
    };
  },
});

// ---------------------------------------------------------------------------
// Nature

gen({
  id: 'foliage',
  label: 'Foliage',
  primary: 'color',
  defaults: { color: '#4f7a35' },
  tile: [24, 24],
  bump: 0.8,
  shader(p) {
    const c1 = p.col('color', '#4f7a35');
    const pal = p.cols('palette', ['#4f7a35', '#3e6a2c', '#6a8f45', '#2f5524', '#7d9c4f']);
    const flowers = p.has('flowers') ? p.cols('flowers', []) : null;
    const density = p.num('density', 0.35);
    const n = p.int('cells', 34);
    const seed = p.int('seed', 179);
    const nf = Math.round(n * 1.4);
    const leaves = makeCells(n, n, seed, 0.9);
    const blossoms = makeCells(nf, nf, seed + 7, 0.9);
    const a = newCell();
    const b = newCell();
    const rr = (S / n) * 0.48;
    const fr = (S / nf) * 0.28;
    const shadow = scaleRGB(c1, 0.3);
    return (x, y, o) => {
      if (flowers) {
        blossoms(x, y, b);
        if (b.r < density && b.f1 < fr) {
          const t = 1 - b.f1 / fr;
          setCol(o, flowers[Math.floor(hash3(b.id, 2, seed) * flowers.length) % flowers.length], 0.75 + 0.35 * t);
          o.h = 0.8 + 0.2 * t;
          return;
        }
      }
      leaves(x, y, a, 1.3);
      if (a.edge < 1.3) {
        setCol(o, shadow, 1);
        o.h = 0;
        return;
      }
      const t = clamp01(a.edge / rr);
      const leaf = mixRGB(c1, pal[Math.floor(a.r * pal.length) % pal.length], 0.8);
      const lit = 0.6 + 0.45 * Math.sqrt(t) + (-a.dy / rr) * 0.12;
      const vein = Math.abs(a.dx) < 0.8 && t > 0.3 ? 1.12 : 1;
      setCol(o, leaf, lit * vein);
      o.h = Math.sqrt(t);
    };
  },
});

gen({
  id: 'bark',
  label: 'Bark',
  primary: 'color',
  accent: 'color2',
  accentLabel: 'Furrows',
  defaults: { color: '#6e5440', color2: '#3a2c21' },
  tile: [24, 36],
  bump: 1,
  shader(p) {
    const c1 = p.col('color', '#6e5440');
    const c2 = accent(p, 'color2', c1, 0.5);
    const seed = p.int('seed', 181);
    if (p.str('style', 'furrowed') === 'birch') {
      // Pale papery bark with short dark horizontal lenticels.
      const marks = makeFbm(3, 46, 2, seed);
      const tone = makeFbm(2, 6, 3, seed + 3);
      return (x, y, o) => {
        const dark = smoothstep(0.64, 0.72, marks(x, y));
        setMix(o, c1, c2, dark * 0.9, 0.9 + tone(x, y) * 0.14);
        o.h = 0.8 - dark * 0.6;
      };
    }
    const ridges = makeFbm(22, 3, 4, seed, 0.5, true);
    const platesN = makeFbm(6, 20, 2, seed + 3);
    const fine = makeFbm(64, 8, 2, seed + 7);
    return (x, y, o) => {
      const r = ridges(x, y);
      const plates = platesN(x, y);
      const furrow = smoothstep(0.36, 0.2, r);
      setMix(o, c1, c2, furrow * 0.9, (0.82 + plates * 0.25) * (0.9 + fine(x, y) * 0.2));
      o.h = 1 - furrow * 0.9 + (plates - 0.5) * 0.2;
    };
  },
});

// ---------------------------------------------------------------------------
// Building materials

gen({
  id: 'osb',
  label: 'Oriented strand board',
  primary: 'color',
  defaults: { color: '#c8a46e' },
  tile: [48, 48],
  bump: 0.3,
  draw(p, g, size) {
    const k = size / S;
    const base = p.col('color', '#c8a46e');
    const R = rng(p.int('seed', 191));
    g.fillStyle = toCss(base, 0.92);
    g.fillRect(0, 0, size, size);
    g.save();
    g.scale(k, k);
    for (let i = 0; i < 900; i++) {
      const x = R() * S;
      const y = R() * S;
      const len = 40 + R() * 90;
      const wid = 8 + R() * 14;
      const ang = (R() - 0.5) * 1.4 + (R() < 0.5 ? 0 : Math.PI / 2) * 0.25;
      g.fillStyle = toCss(base, 0.72 + R() * 0.45);
      for (const ox of [-S, 0, S]) {
        for (const oy of [-S, 0, S]) {
          const cx = x + ox;
          const cy = y + oy;
          if (cx < -len || cx > S + len || cy < -len || cy > S + len) continue;
          g.save();
          g.translate(cx, cy);
          g.rotate(ang);
          g.fillRect(-len / 2, -wid / 2, len, wid);
          g.restore();
        }
      }
    }
    g.restore();
  },
});

gen({
  id: 'fiber',
  label: 'Fibrous (insulation, wrap, paper)',
  primary: 'color',
  defaults: { color: '#f0b8b0' },
  tile: [24, 24],
  bump: 0.4,
  shader(p) {
    const c1 = p.col('color', '#f0b8b0');
    const style = p.str('style', 'batt');
    const seed = p.int('seed', 193);
    if (style === 'paper') {
      const n = makeFbm(32, 32, 3, seed);
      return (x, y, o) => {
        const v = n(x, y);
        setCol(o, c1, 0.985 + (v - 0.5) * 0.05);
        o.h = v;
      };
    }
    const wrap = style === 'wrap';
    const na = wrap ? makeFbm(70, 10, 2, seed) : makeFbm(24, 6, 3, seed);
    const nb = wrap ? makeFbm(10, 70, 2, seed + 3) : makeFbm(6, 24, 3, seed + 3);
    return (x, y, o) => {
      const v = (na(x, y) + nb(x, y)) / 2;
      if (wrap) setCol(o, c1, 0.96 + (v - 0.5) * 0.16 + (white(x, y, seed) - 0.5) * 0.03);
      else setCol(o, c1, 0.86 + v * 0.28 + (white(x, y, seed) - 0.5) * 0.08);
      o.h = v;
    };
  },
});

function toCss(c: RGB, f: number): string {
  const b = (v: number): number => Math.round(clamp01(v * f) * 255);
  return `rgb(${b(c[0])},${b(c[1])},${b(c[2])})`;
}

// ---------------------------------------------------------------------------
// Rendering, caching and registration

interface Entry {
  color: HTMLCanvasElement;
  rendered: Rendered | null;
  height: HTMLCanvasElement | null;
}

const big = new Map<string, Entry>();
const small = new Map<string, HTMLCanvasElement>();
const BIG_LIMIT = 14;
const SMALL_LIMIT = 400;

function keyOf(id: string, params: Params, size: number): string {
  return `${id}|${size}|${JSON.stringify(params ?? {})}`;
}

function canvasFrom(size: number, data: Uint8ClampedArray, gray = false): HTMLCanvasElement {
  const c = document.createElement('canvas');
  c.width = size;
  c.height = size;
  const g = c.getContext('2d')!;
  const img = g.createImageData(size, size);
  if (gray) {
    for (let i = 0; i < size * size; i++) {
      const v = data[i];
      img.data[i * 4] = v;
      img.data[i * 4 + 1] = v;
      img.data[i * 4 + 2] = v;
      img.data[i * 4 + 3] = 255;
    }
  } else img.data.set(data);
  g.putImageData(img, 0, 0);
  return c;
}

function produce(g: Gen, params: Params, size: number): Entry {
  const p = new P(params ?? {});
  if (g.draw) {
    const c = document.createElement('canvas');
    c.width = size;
    c.height = size;
    g.draw(p, c.getContext('2d')!, size);
    return { color: c, rendered: null, height: null };
  }
  const rendered = renderShader(size, g.shader!(p));
  return { color: canvasFrom(size, rendered.rgba), rendered, height: null };
}

function entry(id: string, params: Params, size: number): Entry | null {
  const g = GENS.get(id);
  if (!g) return null;
  const key = keyOf(id, params, size);
  const hit = big.get(key);
  if (hit) {
    big.delete(key);
    big.set(key, hit);
    return hit;
  }
  const e = produce(g, params, size);
  big.set(key, e);
  while (big.size > BIG_LIMIT) big.delete(big.keys().next().value!);
  return e;
}

/** A height canvas (light = raised) for a generator's tile. */
function heightCanvas(id: string, params: Params): HTMLCanvasElement {
  const e = entry(id, params, S)!;
  if (!e.height) e.height = e.rendered ? canvasFrom(S, e.rendered.height, true) : e.color;
  return e.height;
}

/**
 * A tile of a texture at the given size (for thumbnails). Uses our own
 * generators directly at that resolution; other features' generators are
 * drawn at their native size.
 */
export function textureCanvas(id: string, params: Params, size = 128): HTMLCanvasElement | null {
  if (GENS.has(id)) {
    const key = keyOf(id, params, size);
    let c = small.get(key);
    if (!c) {
      c = size >= S ? entry(id, params, size)!.color : produce(GENS.get(id)!, params, size).color;
      small.set(key, c);
      while (small.size > SMALL_LIMIT) small.delete(small.keys().next().value!);
    }
    return c;
  }
  const g = textureGenerators.get(id);
  if (!g) return null;
  try {
    return g.generate(params ?? {});
  } catch {
    return null;
  }
}

/** Evaluate a per-pixel generator without a DOM (null for canvas-drawn ones). For tests and tools. */
export function renderPattern(id: string, params: Params, size: number): Rendered | null {
  const g = GENS.get(id);
  return g?.shader ? renderShader(size, g.shader(new P(params ?? {}))) : null;
}

/** Register every generator with the core (replacing core and fallback versions of the same ids). */
export function registerGenerators(): void {
  for (const g of GENS.values()) {
    registerTextureGenerator({
      id: g.id,
      generate: (params) => entry(g.id, params, S)!.color,
      bump: (params) => heightCanvas(g.id, params),
    });
  }
}
