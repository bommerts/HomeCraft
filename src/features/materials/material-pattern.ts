// Material patterns: Chief Architect's PATTERN panel of the Define Material
// dialog [M p.1117-1119]. A pattern is the line drawing that represents a
// material in Vector Views and Technical Illustrations (brick coursing,
// tile joints, siding laps...), separate from the rendered texture. In
// plan view Chief uses fill styles instead, so patterns are not drawn there.
//
// Every material has one: an explicit `pattern` on its definition (set in
// Define Material), else a default derived from its texture (a brick
// texture gets a Brick pattern with the same brick size, and so on).
//
// Pattern space is in inches, x to the right and y down, repeating every
// patternRepeat(p) inches; patternDistance() is the distance from a point
// to the nearest pattern line (negative inside filled dots), which both the
// Pattern Preview and pattern textures turn into anti-aliased lines.
// patternTile() / patternTexture() are for any view that draws patterns
// (the Define Material and Plan Materials previews' Vector View here).

import type { MaterialDef } from '../../core/registry';
import { herringbone, newPlank } from './patterns';
import { hex, makeCells, mod, newCell, S, type CellNoise } from './tex';

export type PatternType =
  | 'none'
  | 'lines'
  | 'crosshatch'
  | 'grid'
  | 'grid-offset'
  | 'grid-step'
  | 'brick'
  | 'tile'
  | 'shingles'
  | 'siding'
  | 'herringbone'
  | 'stone'
  | 'concrete'
  | 'sand';

export interface PatternTypeInfo {
  id: PatternType;
  label: string;
  /** Has a Height (Chief: Brick, Tile, Shingles and the grids). */
  height?: boolean;
  /** Has a Row Offset (Grid, Offset and Grid, Step). */
  rowOffset?: boolean;
  /** Width is the overall Spacing (Concrete and Sand). */
  spacing?: boolean;
}

export const PATTERN_TYPES: PatternTypeInfo[] = [
  { id: 'none', label: 'No Pattern' },
  { id: 'lines', label: 'Parallel Lines' },
  { id: 'crosshatch', label: 'Crosshatch' },
  { id: 'grid', label: 'Grid', height: true },
  { id: 'grid-offset', label: 'Grid, Offset', height: true, rowOffset: true },
  { id: 'grid-step', label: 'Grid, Step', height: true, rowOffset: true },
  { id: 'brick', label: 'Brick', height: true },
  { id: 'tile', label: 'Tile', height: true },
  { id: 'shingles', label: 'Shingles', height: true },
  { id: 'siding', label: 'Siding' },
  { id: 'herringbone', label: 'Herringbone', height: true },
  { id: 'stone', label: 'Stone' },
  { id: 'concrete', label: 'Concrete', spacing: true },
  { id: 'sand', label: 'Sand', spacing: true },
];

const TYPE_IDS = new Set<string>(PATTERN_TYPES.map((t) => t.id));

export function patternTypeInfo(type: PatternType): PatternTypeInfo {
  return PATTERN_TYPES.find((t) => t.id === type) ?? PATTERN_TYPES[0];
}

export interface MaterialPattern {
  type: PatternType;
  /** Width of one unit (brick, tile, board exposure, line spacing...) in inches; Concrete and Sand: the Spacing. */
  width: number;
  /** Height of one unit in inches (types with a Height; others ignore it). */
  height: number;
  /** Row Offset as a fraction of the width (Grid, Offset and Grid, Step). */
  rowOffset?: number;
  /** Horizontal and Vertical Offset of the pattern origin (inches). */
  offset?: [number, number];
  /** Angle in degrees, counterclockwise. */
  angle?: number;
  /** Pattern Line Color (default black). */
  lineColor?: string;
  /** Line Weight (1 = thinnest). */
  lineWeight?: number;
  /** Shading Contrast between faces at different angles in Vector Views, 0-100 %. */
  shading?: number;
}

declare module '../../core/registry' {
  interface MaterialDef {
    /** Chief's material pattern (Vector Views); absent = derived from the texture (materialPattern). */
    pattern?: MaterialPattern;
  }
}

export const PATTERN_DEFAULTS = { lineColor: '#000000', lineWeight: 1, shading: 50 } as const;

export const NO_PATTERN: MaterialPattern = { type: 'none', width: 12, height: 12 };

const num = (v: unknown, d: number): number => {
  const n = Number(v);
  return Number.isFinite(n) ? n : d;
};
const clamp = (v: unknown, lo: number, hi: number, d: number): number => Math.max(lo, Math.min(hi, num(v, d)));
const round3 = (v: number): number => Math.round(v * 1000) / 1000;

/** Validate a stored pattern (null when it is not one). */
export function sanitizePattern(raw: unknown): MaterialPattern | null {
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Partial<MaterialPattern>;
  if (typeof r.type !== 'string' || !TYPE_IDS.has(r.type)) return null;
  const p: MaterialPattern = { type: r.type, width: clamp(r.width, 0.05, 10000, 12), height: clamp(r.height, 0.05, 10000, 12) };
  if (r.rowOffset !== undefined) p.rowOffset = clamp(r.rowOffset, 0, 1, 0.5);
  if (Array.isArray(r.offset) && r.offset.length === 2) p.offset = [clamp(r.offset[0], -1e5, 1e5, 0), clamp(r.offset[1], -1e5, 1e5, 0)];
  if (r.angle !== undefined) p.angle = clamp(r.angle, -360, 360, 0);
  if (typeof r.lineColor === 'string' && /^#[0-9a-f]{6}$/i.test(r.lineColor)) p.lineColor = r.lineColor.toLowerCase();
  if (r.lineWeight !== undefined) p.lineWeight = clamp(r.lineWeight, 0.25, 20, 1);
  if (r.shading !== undefined) p.shading = clamp(r.shading, 0, 100, 50);
  return p;
}

type TextureSide = Pick<MaterialDef, 'texture' | 'textureParams' | 'tile' | 'offset' | 'angle'>;

/**
 * The pattern Chief's library would give a material with this texture: the
 * same layout and unit size as the texture's tiles (No Pattern for images,
 * plain colours and organic textures).
 */
export function defaultPattern(def: TextureSide): MaterialPattern {
  const id = def.texture;
  if (!id || id.startsWith('asset:')) return { ...NO_PATTERN };
  const t: [number, number] = def.tile ?? [48, 48];
  const par = def.textureParams ?? {};
  const n = (k: string, d: number): number => Math.max(1, Math.round(num(par[k], d)));
  const base = (type: PatternType, width: number, height: number, extra: Partial<MaterialPattern> = {}): MaterialPattern => {
    const p: MaterialPattern = { type, width: round3(width), height: round3(height), ...extra };
    if (def.offset && (def.offset[0] || def.offset[1])) p.offset = [def.offset[0], def.offset[1]];
    if (def.angle) p.angle = def.angle;
    return p;
  };
  switch (id) {
    case 'brick': {
      const stack = par.bond === 'stack';
      return base(stack ? 'grid' : 'brick', t[0] / n('cols', 4), t[1] / n('courses', 12));
    }
    case 'subway':
      return base('brick', t[0] / n('cols', 4), t[1] / n('rows', 8));
    case 'tile-grid':
      return base('tile', t[0] / n('cols', 2), t[1] / n('rows', 2));
    case 'checker':
      return base('tile', t[0] / n('cols', 2), t[1] / n('rows', 2));
    case 'hex-tile':
    case 'penny-tile':
      return base('tile', t[0] / 4, t[1] / 4);
    case 'ashlar':
      return base('grid-offset', (t[1] / n('courses', 6)) * 2.2, t[1] / n('courses', 6), { rowOffset: 0.5 });
    case 'fieldstone':
      return base('stone', t[0] / n('cells', 6), t[0] / n('cells', 6));
    case 'ledgestone':
      return base('grid-offset', (t[1] / n('courses', 20)) * 7, t[1] / n('courses', 20), { rowOffset: 0.37 });
    case 'shingles':
      return base('shingles', t[0] / n('tabs', 3), t[1] / n('rows', 8));
    case 'slate':
      return base('shingles', t[0] / n('cols', 4), t[1] / n('rows', 8));
    case 'cedar-shake':
      return base('shingles', t[0] / 6, t[1] / n('rows', 8));
    case 'barrel-tile':
      return base('grid', t[0] / n('cols', 6), t[1] / n('rows', 5));
    case 'standing-seam':
      return base('lines', t[0] / n('panels', 3), t[0] / n('panels', 3), { angle: mod((def.angle ?? 0) + 90, 360) });
    case 'lap-siding':
      return base('siding', t[1] / n('boards', 8), t[1] / n('boards', 8));
    case 'log':
      return base('siding', t[1] / n('rows', 6), t[1] / n('rows', 6));
    case 'board-batten':
      return base('lines', t[0] / n('battens', 3), t[0] / n('battens', 3), { angle: mod((def.angle ?? 0) + 90, 360) });
    case 'wood-planks': {
      const rows = n('planks', n('rows', 16));
      return base('grid-offset', t[0] / 2, t[1] / rows, { rowOffset: 0.37 });
    }
    case 'herringbone': {
      const rows = Math.max(1, n('rows', 8));
      const ratio = Math.max(1, n('ratio', 4));
      const w = t[1] / (rows * Math.SQRT2);
      return base('herringbone', w * ratio, w);
    }
    case 'pavers': {
      const rows = n('rows', 8);
      if (par.pattern === 'herringbone') {
        const w = t[1] / (rows * Math.SQRT2);
        return base('herringbone', w * 2, w);
      }
      return base('brick', t[0] / n('cols', 4), t[1] / rows);
    }
    case 'concrete':
    case 'broom':
    case 'stucco':
    case 'asphalt':
    case 'terrazzo':
      return base('concrete', 6, 6);
    case 'gravel':
    case 'soil':
      return base('sand', 3, 3);
    default:
      return { ...NO_PATTERN };
  }
}

/** A material's pattern: its own, else the default for its texture. */
export function materialPattern(def: TextureSide & Pick<MaterialDef, 'pattern'>): MaterialPattern {
  return def.pattern ? { ...def.pattern } : defaultPattern(def);
}

/** Rows in one repeat of Grid, Step for a row offset (the offset is rounded to 1/n). */
function stepRows(rowOffset: number): number {
  const f = mod(rowOffset, 1);
  if (f < 1e-6) return 1;
  return Math.max(1, Math.min(24, Math.round(1 / f)));
}

const herringboneRatio = (p: MaterialPattern): number => Math.max(1, Math.min(12, Math.round(p.width / Math.max(p.height, 1e-6))));

/** The size of one repeat of the pattern, in inches [x, y]. */
export function patternRepeat(p: MaterialPattern): [number, number] {
  const w = Math.max(p.width, 0.05);
  const h = Math.max(p.height, 0.05);
  switch (p.type) {
    case 'lines':
    case 'crosshatch':
    case 'siding':
      return [w, w];
    case 'grid':
    case 'tile':
      return [w, h];
    case 'brick':
    case 'grid-offset':
      return [w, 2 * h];
    case 'grid-step':
      return [w, stepRows(p.rowOffset ?? 0.25) * h];
    case 'shingles':
      return [w, 3 * h];
    case 'herringbone': {
      const b = herringboneRatio(p) * h * Math.SQRT2;
      return [b, b];
    }
    case 'stone':
      return [4 * w, 4 * w];
    case 'concrete':
      return [8 * w, 8 * w];
    case 'sand':
      return [6 * w, 6 * w];
    default:
      return [w, h];
  }
}

/** The horizontal shift of a row's joints (fraction of the width) in the coursed patterns. */
function rowShift(p: MaterialPattern, row: number): number {
  switch (p.type) {
    case 'brick':
      return row % 2 ? 0.5 : 0;
    case 'grid-offset':
      return row % 2 ? (p.rowOffset ?? 0.5) : 0;
    case 'grid-step':
      return mod(row * (1 / stepRows(p.rowOffset ?? 0.25)), 1);
    case 'shingles':
      return mod(row / 3, 1);
    default:
      return 0;
  }
}

/** Distance from p to the segment a-b. */
function segDist(px: number, py: number, ax: number, ay: number, bx: number, by: number): number {
  const dx = bx - ax;
  const dy = by - ay;
  const l2 = dx * dx + dy * dy;
  const t = l2 > 0 ? Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / l2)) : 0;
  return Math.hypot(px - (ax + t * dx), py - (ay + t * dy));
}

/**
 * A distance function for a pattern in its own (unrotated) space: inches
 * from (x, y) to the nearest pattern line, negative inside filled dots,
 * Infinity for No Pattern. Built once per pattern (the stone, concrete and
 * sand cell layouts are precomputed).
 */
export function patternDistance(p: MaterialPattern): (x: number, y: number) => number {
  const [rx, ry] = patternRepeat(p);
  const w = Math.max(p.width, 0.05);
  const h = Math.max(p.height, 0.05);
  switch (p.type) {
    case 'none':
      return () => Infinity;
    case 'lines':
      return (_x, y) => {
        const v = mod(y, ry);
        return Math.min(v, ry - v);
      };
    case 'crosshatch':
      return (x, y) => {
        const u = mod(x - y, rx);
        const v = mod(x + y, rx);
        return Math.min(Math.min(u, rx - u), Math.min(v, rx - v)) / Math.SQRT2;
      };
    case 'grid':
    case 'tile':
      return (x, y) => {
        const u = mod(x, rx);
        const v = mod(y, ry);
        return Math.min(u, rx - u, v, ry - v);
      };
    case 'brick':
    case 'grid-offset':
    case 'grid-step':
    case 'shingles':
      return (x, y) => {
        const yy = mod(y, ry);
        const row = Math.floor(yy / h);
        const v = yy - row * h;
        const u = mod(x - rowShift(p, row) * w, w);
        return Math.min(v, h - v, u, w - u);
      };
    case 'siding': {
      // A lap line and the board's shadow line just below it.
      const gap = Math.min(0.75, w * 0.12);
      return (_x, y) => {
        const v = mod(y, ry);
        return Math.min(v, ry - v, Math.abs(v - gap));
      };
    }
    case 'herringbone': {
      const ratio = herringboneRatio(p);
      const k = S / rx;
      const hit = newPlank();
      return (x, y) => {
        herringbone(mod(x, rx) * k, mod(y, ry) * k, ratio, ratio, hit);
        return Math.min(hit.along, hit.length - hit.along, hit.across, hit.width - hit.across) / k;
      };
    }
    case 'stone': {
      const cells: CellNoise = makeCells(4, 4, 23, 0.9);
      const k = S / rx;
      const c = newCell();
      return (x, y) => cells(mod(x, rx) * k, mod(y, ry) * k, c).edge / k;
    }
    case 'concrete':
    case 'sand': {
      const n = p.type === 'concrete' ? 8 : 12;
      const cells: CellNoise = makeCells(n, n, p.type === 'concrete' ? 31 : 37, 0.95);
      const k = S / rx;
      const c = newCell();
      const unit = rx / n;
      return (x, y) => {
        cells(mod(x, rx) * k, mod(y, ry) * k, c);
        const dx = c.dx / k;
        const dy = c.dy / k;
        if (p.type === 'sand') return c.r < 0.8 ? Math.hypot(dx, dy) - unit * (0.04 + c.r * 0.04) : Infinity;
        if (c.r < 0.4) return Math.hypot(dx, dy) - unit * (0.03 + c.r * 0.1);
        if (c.r < 0.75) {
          // A small aggregate triangle, turned at random.
          const a = c.r * 40;
          const rr = unit * 0.2;
          let best = Infinity;
          for (let i = 0; i < 3; i++) {
            const a0 = a + (i * 2 * Math.PI) / 3;
            const a1 = a + ((i + 1) * 2 * Math.PI) / 3;
            best = Math.min(best, segDist(dx, dy, Math.cos(a0) * rr, Math.sin(a0) * rr, Math.cos(a1) * rr, Math.sin(a1) * rr));
          }
          return best;
        }
        return Infinity;
      };
    }
  }
}

/** Width of a pattern line in inches when patterns are drawn to scale (textures). */
export function lineWidthInches(p: MaterialPattern): number {
  return 0.15 * (p.lineWeight ?? PATTERN_DEFAULTS.lineWeight);
}

// ---------------------------------------------------------------------------
// Drawing

export interface PatternPaint {
  /** Pixels per inch. */
  ppi: number;
  /** Line width in pixels. */
  linePx: number;
  /** Fill colour behind the lines (the Material Color), or null for transparent. */
  background: string | null;
  /** Override the pattern's Line Color. */
  lineColor?: string;
}

/** Write a pattern into RGBA pixels; `toPattern` maps a pixel centre to pattern space. */
function paintPixels(data: Uint8ClampedArray, w: number, hgt: number, p: MaterialPattern, paint: PatternPaint, toPattern: (px: number, py: number) => [number, number]): void {
  const dist = patternDistance(p);
  const line = hex(paint.lineColor ?? p.lineColor ?? PATTERN_DEFAULTS.lineColor);
  const bg = paint.background ? hex(paint.background) : null;
  const half = paint.linePx / 2;
  for (let y = 0; y < hgt; y++) {
    for (let x = 0; x < w; x++) {
      const [u, v] = toPattern(x + 0.5, y + 0.5);
      const d = dist(u, v) * paint.ppi;
      const cover = d === Infinity ? 0 : Math.max(0, Math.min(1, half - d + 0.5));
      const i = (y * w + x) * 4;
      if (bg) {
        data[i] = Math.round((bg[0] * (1 - cover) + line[0] * cover) * 255);
        data[i + 1] = Math.round((bg[1] * (1 - cover) + line[1] * cover) * 255);
        data[i + 2] = Math.round((bg[2] * (1 - cover) + line[2] * cover) * 255);
        data[i + 3] = 255;
      } else {
        data[i] = Math.round(line[0] * 255);
        data[i + 1] = Math.round(line[1] * 255);
        data[i + 2] = Math.round(line[2] * 255);
        data[i + 3] = Math.round(cover * 255);
      }
    }
  }
}

/**
 * Draw the pattern as seen on a surface (with its offsets and angle) into a
 * canvas: `span` inches across, centred on the pattern origin. Chief's
 * square Pattern Preview.
 */
export function drawPatternPreview(canvas: HTMLCanvasElement, p: MaterialPattern, materialColor: string, span?: number): void {
  const g = canvas.getContext('2d');
  if (!g) return;
  const w = canvas.width;
  const hh = canvas.height;
  if (p.type === 'none') {
    g.fillStyle = materialColor;
    g.fillRect(0, 0, w, hh);
    return;
  }
  const [rx, ry] = patternRepeat(p);
  const across = span ?? Math.max(12, Math.min(480, Math.max(rx, ry) * 4));
  const ppi = w / across;
  const a = ((p.angle ?? 0) * Math.PI) / 180;
  const ca = Math.cos(a);
  const sa = Math.sin(a);
  const [ox, oy] = p.offset ?? [0, 0];
  const img = g.createImageData(w, hh);
  const lineWeight = p.lineWeight ?? PATTERN_DEFAULTS.lineWeight;
  paintPixels(img.data, w, hh, p, { ppi, linePx: Math.max(1, lineWeight), background: materialColor }, (px, py) => {
    // Surface inches (y up, like a wall seen from outside), less the offset, turned back by the angle.
    const sx = (px - w / 2) / ppi - ox;
    const sy = (hh / 2 - py) / ppi - oy;
    const u = ca * sx + sa * sy;
    const v = -sa * sx + ca * sy;
    return [u, -v];
  });
  g.putImageData(img, 0, 0);
}

const tileCache = new Map<string, HTMLCanvasElement>();

/**
 * One repeat of the pattern drawn to scale on the Material Color, for use
 * as a repeating texture (repeat = patternRepeat(p) inches; offsets and
 * angle are left to the texture transform). Cached.
 */
export function patternTile(p: MaterialPattern, materialColor: string, maxPx = 512): HTMLCanvasElement | null {
  if (p.type === 'none' || typeof document === 'undefined') return null;
  const [rx, ry] = patternRepeat(p);
  const key = JSON.stringify([p.type, p.width, p.height, p.rowOffset, p.lineColor, p.lineWeight, materialColor, maxPx]);
  const hit = tileCache.get(key);
  if (hit) return hit;
  const ppi = Math.min(maxPx / rx, maxPx / ry, 96);
  const W = Math.max(8, Math.round(rx * ppi));
  const H = Math.max(8, Math.round(ry * ppi));
  const c = document.createElement('canvas');
  c.width = W;
  c.height = H;
  const g = c.getContext('2d');
  if (!g) return null;
  const img = g.createImageData(W, H);
  const sx = rx / W;
  const sy = ry / H;
  paintPixels(img.data, W, H, p, { ppi: W / rx, linePx: Math.max(2, lineWidthInches(p) * (W / rx)), background: materialColor }, (px, py) => [px * sx, py * sy]);
  g.putImageData(img, 0, 0);
  if (tileCache.size > 64) tileCache.delete(tileCache.keys().next().value!);
  tileCache.set(key, c);
  return c;
}

/** A typical unit size for each type (a new pattern type starts from it). */
const TYPE_SIZES: Record<PatternType, [number, number, number?]> = {
  none: [12, 12],
  lines: [6, 6],
  crosshatch: [6, 6],
  grid: [12, 12],
  'grid-offset': [12, 6, 0.25],
  'grid-step': [12, 6, 0.25],
  brick: [8, 2.667],
  tile: [12, 12],
  shingles: [12, 5],
  siding: [6, 6],
  herringbone: [12, 3],
  stone: [12, 12],
  concrete: [6, 6],
  sand: [3, 3],
};

/** The pattern with another Pattern Type: the type's typical size; colours, offsets and angle kept. */
export function withPatternType(p: MaterialPattern, type: PatternType): MaterialPattern {
  if (type === p.type) return { ...p };
  const [width, height, rowOffset] = TYPE_SIZES[type];
  const out: MaterialPattern = { ...p, type, width, height };
  if (rowOffset !== undefined) out.rowOffset = rowOffset;
  else delete out.rowOffset;
  return out;
}

/** Scale a pattern's size (Keep Pattern/Texture in Sync follows a texture scale change). */
export function scalePattern(p: MaterialPattern, kx: number, ky: number): MaterialPattern {
  const out = { ...p };
  if (Number.isFinite(kx) && kx > 0) out.width = round3(p.width * kx);
  if (Number.isFinite(ky) && ky > 0) out.height = round3(p.height * (patternTypeInfo(p.type).height ? ky : kx));
  return out;
}
