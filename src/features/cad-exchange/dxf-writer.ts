// AutoCAD ASCII DXF writer (AutoCAD 2000 or 2004 format) for 2D display
// lists and 3D faces.
//
// Writes the structure AutoCAD needs to open the file without repairs:
// HEADER ($ACADVER, $HANDSEED, $INSUNITS, extents), an empty CLASSES section,
// the nine symbol tables (with LTYPE Continuous/DASHED/HIDDEN and one LAYER
// per exported layer, coloured with the nearest ACI colour of its content),
// the model/paper space blocks, ENTITIES (LINE, LWPOLYLINE, ARC, CIRCLE,
// HATCH, TEXT, MTEXT, 3DFACE) and the root OBJECTS dictionary. Every table
// entry and entity has a handle and an owner.
//
// Colours follow Chief Architect's Export Drawing dialog: AutoCAD Index
// Colors (nearest ACI; black and white lines are ACI 7, which AutoCAD shows
// black on paper and white on a dark screen), or, unchecked, true colours
// (group 420, AutoCAD 2004 format). White fills are ACI 255 (true white), so
// they mask what lies below like they do in the plan instead of printing as
// black blocks.
//
// Plan coordinates are inches with y pointing down; DXF y points up, so y is
// negated and angles change sign.

import type { ArcPrim, PolyPrim, Prim, Stroke, TextPrim } from '../../core/drawing';
import { nearestAci, parseCssColor, type Rgba } from './color';
import { inchesPer, insunitsOf, type CadUnit } from './units';

/** DXF text height (cap height) as a fraction of the plan's font size. */
export const TEXT_CAP = 0.72;

export interface DxfWriterOptions {
  /** Drawing units written to $INSUNITS (coordinates are converted). Default inches. */
  units?: CadUnit;
  /** Pixels per plan inch the drawing is meant to be read at (sizes given in screen px). Default 2 (≈ 1/4" = 1'-0"). */
  zoom?: number;
  /** Export filled areas as solid HATCH entities. Default true. */
  fills?: boolean;
  /** Export hatch patterns as user-defined HATCH entities. Default true. */
  patterns?: boolean;
  /** Fills more transparent than this (room tints...) are not exported. Default 0.5. */
  minFillAlpha?: number;
  /** File format: AutoCAD 2000 (AC1015, default) or 2004 (AC1018). */
  version?: DxfVersion;
  /** Write RGB true colours (group 420) as well as the nearest ACI colour; needs AC1018. Default false. */
  trueColor?: boolean;
}

export type DxfVersion = 'AC1015' | 'AC1018';

export const DXF_VERSIONS: { id: DxfVersion; label: string }[] = [
  { id: 'AC1018', label: 'AutoCAD 2004 and later' },
  { id: 'AC1015', label: 'AutoCAD 2000/LT 2000' },
];

type Pair = [number, string | number];

interface Ent {
  type: string;
  layer: string;
  /** ACI colour of the entity. */
  aci: number;
  /** True colour (0xRRGGBB) when written. */
  rgb?: number;
  ltype?: string;
  /** Lineweight in 1/100 mm. */
  lw?: number;
  body: Pair[];
}

interface LayerAcc {
  name: string;
  counts: Map<number, number>;
}

const LINEWEIGHTS = [0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211];

/** Nearest standard lineweight (1/100 mm) for a width in screen px (1 px = 0.25 mm). */
export function lineweightForPx(px: number): number {
  const target = px * 25;
  let best = 25;
  let bestD = Infinity;
  for (const w of LINEWEIGHTS) {
    const d = Math.abs(w - target);
    if (d < bestD) {
      bestD = d;
      best = w;
    }
  }
  return best;
}

/** A valid DXF layer name. */
export function dxfLayerName(name: string): string {
  const s = name.replace(/[<>/\\":;?*|=,`]/g, '_').replace(/\s+/g, ' ').trim().slice(0, 250);
  return s || '0';
}

/** Escape text for a DXF string value (non-ASCII as \U+XXXX, as R2000 files are ANSI). */
function encodeText(s: string): string {
  let out = '';
  for (const ch of s) {
    const c = ch.codePointAt(0)!;
    if (c < 32) continue;
    out += c < 127 ? ch : `\\U+${c.toString(16).toUpperCase().padStart(4, '0')}`;
  }
  return out;
}

function fmt(n: number): string {
  if (!Number.isFinite(n) || Math.abs(n) < 1e-9) return '0.0';
  const s = n.toFixed(6).replace(/0+$/, '');
  return s.endsWith('.') ? `${s}0` : s;
}

const TAU = Math.PI * 2;
const deg = (rad: number): number => {
  const d = (rad * 180) / Math.PI;
  return ((d % 360) + 360) % 360;
};

export class DxfWriter {
  readonly units: CadUnit;
  readonly zoom: number;
  readonly version: DxfVersion;
  private readonly trueColor: boolean;
  private readonly fills: boolean;
  private readonly patterns: boolean;
  private readonly minFillAlpha: number;
  /** Plan inches -> drawing units. */
  private readonly f: number;
  private ents: Ent[] = [];
  private layers = new Map<string, LayerAcc>();
  private minX = Infinity;
  private minY = Infinity;
  private maxX = -Infinity;
  private maxY = -Infinity;
  /** Prims that could not be written (images). */
  skipped = 0;

  constructor(opts: DxfWriterOptions = {}) {
    this.units = opts.units ?? 'in';
    this.zoom = opts.zoom ?? 2;
    this.fills = opts.fills ?? true;
    this.patterns = opts.patterns ?? true;
    this.minFillAlpha = opts.minFillAlpha ?? 0.5;
    this.trueColor = !!opts.trueColor;
    // True colours need the AutoCAD 2004 format.
    this.version = this.trueColor ? 'AC1018' : (opts.version ?? 'AC1015');
    this.f = 1 / inchesPer(this.units);
  }

  /** Number of entities written so far. */
  get count(): number {
    return this.ents.length;
  }

  // ------------------------------------------------------------ coordinates

  private X(x: number): number {
    return x * this.f;
  }
  private Y(y: number): number {
    return -y * this.f;
  }
  private L(len: number): number {
    return len * this.f;
  }
  private track(x: number, y: number): void {
    const X = this.X(x);
    const Y = this.Y(y);
    if (X < this.minX) this.minX = X;
    if (X > this.maxX) this.maxX = X;
    if (Y < this.minY) this.minY = Y;
    if (Y > this.maxY) this.maxY = Y;
  }
  private xy(code: number, x: number, y: number): Pair[] {
    this.track(x, y);
    return [
      [code, fmt(this.X(x))],
      [code + 10, fmt(this.Y(y))],
      [code + 20, '0.0'],
    ];
  }

  private layer(name: string): LayerAcc {
    const n = dxfLayerName(name);
    let l = this.layers.get(n);
    if (!l) this.layers.set(n, (l = { name: n, counts: new Map() }));
    return l;
  }

  private push(e: Ent): void {
    const l = this.layer(e.layer);
    e.layer = l.name;
    l.counts.set(e.aci, (l.counts.get(e.aci) ?? 0) + 1);
    this.ents.push(e);
  }

  /**
   * ACI (and true colour) of a colour. Lines and text in black, white or
   * very dark greys are ACI 7; fills map white to ACI 255.
   */
  private colorProps(c: Rgba, fill = false): { aci: number; rgb?: number } {
    const aci = nearestAci(c.r, c.g, c.b, fill);
    if (!this.trueColor || aci === 7) return { aci };
    const rgb = (Math.round(c.r) << 16) | (Math.round(c.g) << 8) | Math.round(c.b);
    return { aci, rgb };
  }

  private strokeProps(s: Stroke | undefined, fill = false): { aci: number; rgb?: number; ltype?: string; lw?: number } {
    const c = parseCssColor(s?.color) ?? { r: 0, g: 0, b: 0, a: 1 };
    const px = s ? (s.planWidth !== undefined ? s.planWidth * this.zoom : s.width ?? 1) : 1;
    const out: { aci: number; rgb?: number; ltype?: string; lw?: number } = { ...this.colorProps(c, fill), lw: lineweightForPx(px) };
    if (s?.dash && s.dash.length >= 2 && s.dash.some((d) => d > 0)) out.ltype = s.dash[0] >= 5 ? 'DASHED' : 'HIDDEN';
    return out;
  }

  // ------------------------------------------------------------ entities (plan inches, y down)

  line(layer: string, a: { x: number; y: number }, b: { x: number; y: number }, stroke?: Stroke): void {
    this.push({ type: 'LINE', layer, ...this.strokeProps(stroke), body: [[100, 'AcDbLine'], ...this.xy(10, a.x, a.y), ...this.xy(11, b.x, b.y)] });
  }

  polyline(layer: string, pts: { x: number; y: number }[], closed: boolean, stroke?: Stroke, outlineOfFill = false): void {
    if (pts.length < 2) return;
    if (pts.length === 2 && !closed) {
      this.line(layer, pts[0], pts[1], stroke);
      return;
    }
    const body: Pair[] = [
      [100, 'AcDbPolyline'],
      [90, pts.length],
      [70, closed ? 1 : 0],
      [43, '0.0'],
    ];
    for (const p of pts) {
      this.track(p.x, p.y);
      body.push([10, fmt(this.X(p.x))], [20, fmt(this.Y(p.y))]);
    }
    this.push({ type: 'LWPOLYLINE', layer, ...this.strokeProps(stroke, outlineOfFill), body });
  }

  circle(layer: string, c: { x: number; y: number }, r: number, stroke?: Stroke, outlineOfFill = false): void {
    this.track(c.x - r, c.y - r);
    this.track(c.x + r, c.y + r);
    this.push({ type: 'CIRCLE', layer, ...this.strokeProps(stroke, outlineOfFill), body: [[100, 'AcDbCircle'], ...this.xy(10, c.x, c.y), [40, fmt(this.L(r))]] });
  }

  /**
   * An arc in plan terms: from plan angle a0 to a1 (radians), increasing when
   * `ccw` (the ArcPrim convention), else decreasing.
   */
  arc(layer: string, c: { x: number; y: number }, r: number, a0: number, a1: number, ccw: boolean, stroke?: Stroke): void {
    // Plan angle φ is DXF angle -φ, and plan-increasing is DXF-clockwise.
    const start = ccw ? -a1 : -a0;
    const end = ccw ? -a0 : -a1;
    for (const a of [a0, a1]) this.track(c.x + Math.cos(a) * r, c.y + Math.sin(a) * r);
    this.push({
      type: 'ARC',
      layer,
      ...this.strokeProps(stroke),
      body: [[100, 'AcDbCircle'], ...this.xy(10, c.x, c.y), [40, fmt(this.L(r))], [100, 'AcDbArc'], [50, fmt(deg(start))], [51, fmt(deg(end))]],
    });
  }

  /**
   * A HATCH over a closed boundary: solid fill, or a user-defined line
   * pattern (angle in degrees counter-clockwise, spacing in plan inches).
   * `bulges` (DXF convention, per vertex) make arc segments.
   */
  hatch(
    layer: string,
    pts: { x: number; y: number }[],
    color: string,
    pattern?: { angle: number; spacing: number; cross?: boolean },
    bulges?: number[],
  ): void {
    if (pts.length < 2) return;
    const c = parseCssColor(color) ?? { r: 0, g: 0, b: 0, a: 1 };
    const hasBulge = !!bulges?.some((b) => Math.abs(b) > 1e-9);
    const body: Pair[] = [
      [100, 'AcDbHatch'],
      [10, '0.0'],
      [20, '0.0'],
      [30, '0.0'],
      [210, '0.0'],
      [220, '0.0'],
      [230, '1.0'],
      [2, pattern ? '_USER' : 'SOLID'],
      [70, pattern ? 0 : 1],
      [71, 0],
      [91, 1],
      [92, 3],
      [72, hasBulge ? 1 : 0],
      [73, 1],
      [93, pts.length],
    ];
    let sx = 0;
    let sy = 0;
    pts.forEach((p, i) => {
      this.track(p.x, p.y);
      sx += p.x;
      sy += p.y;
      body.push([10, fmt(this.X(p.x))], [20, fmt(this.Y(p.y))]);
      // Bulges change sign with the y flip.
      if (hasBulge) body.push([42, fmt(-(bulges![i] ?? 0))]);
    });
    body.push([97, 0], [75, 1], [76, pattern ? 0 : 1]);
    if (pattern) {
      const spacing = this.L(pattern.spacing);
      const lines = pattern.cross ? [pattern.angle, pattern.angle + 90] : [pattern.angle];
      body.push([52, fmt(pattern.angle)], [41, fmt(spacing)], [77, pattern.cross ? 1 : 0], [78, lines.length]);
      for (const a of lines) {
        const r = (a * Math.PI) / 180;
        body.push([53, fmt(a)], [43, '0.0'], [44, '0.0'], [45, fmt(-Math.sin(r) * spacing)], [46, fmt(Math.cos(r) * spacing)], [79, 0]);
      }
    }
    body.push([98, 1], [10, fmt(this.X(sx / pts.length))], [20, fmt(this.Y(sy / pts.length))]);
    // Solid fills keep white as white (ACI 255); pattern lines are linework.
    this.push({ type: 'HATCH', layer, ...this.colorProps(c, !pattern), body });
  }

  /**
   * Text at a plan point. `height` is the cap height in plan inches, `angle`
   * the plan rotation (radians, clockwise on screen). Multi-line text is
   * written as MTEXT.
   */
  text(
    layer: string,
    at: { x: number; y: number },
    text: string,
    height: number,
    opts: { angle?: number; align?: 'left' | 'center' | 'right'; baseline?: 'top' | 'middle' | 'bottom'; color?: string } = {},
  ): void {
    const c = parseCssColor(opts.color) ?? { r: 42, g: 41, b: 37, a: 1 };
    const colour = this.colorProps(c);
    const h = this.L(height);
    const rot = -(opts.angle ?? 0);
    const align = opts.align ?? 'center';
    const base = opts.baseline ?? 'middle';
    this.track(at.x, at.y);
    if (text.includes('\n')) {
      const col = align === 'left' ? 0 : align === 'center' ? 1 : 2;
      const row = base === 'top' ? 0 : base === 'middle' ? 1 : 2;
      const mt = text
        .split('\n')
        .map((l) => encodeText(l).replace(/\\(?!U\+)/g, '\\\\').replace(/[{}]/g, (m) => `\\${m}`))
        .join('\\P');
      const body: Pair[] = [[100, 'AcDbMText'], ...this.xy(10, at.x, at.y), [40, fmt(h)], [41, '0.0'], [71, row * 3 + col + 1], [72, 1]];
      // Long strings go in 250-character chunks (group 3) before the last part (group 1).
      let rest = mt;
      while (rest.length > 250) {
        body.push([3, rest.slice(0, 250)]);
        rest = rest.slice(250);
      }
      body.push([1, rest], [7, 'Standard'], [11, fmt(Math.cos(rot))], [21, fmt(Math.sin(rot))], [31, '0.0']);
      this.push({ type: 'MTEXT', layer, ...colour, body });
      return;
    }
    const h72 = align === 'left' ? 0 : align === 'center' ? 1 : 2;
    const v73 = base === 'top' ? 3 : base === 'middle' ? 2 : 1;
    const p = this.xy(10, at.x, at.y);
    const q = this.xy(11, at.x, at.y);
    this.push({
      type: 'TEXT',
      layer,
      ...colour,
      body: [[100, 'AcDbText'], ...p, [40, fmt(h)], [1, encodeText(text)], [50, fmt(deg(rot))], [7, 'Standard'], [72, h72], ...q, [100, 'AcDbText'], [73, v73]],
    });
  }

  /**
   * A 3DFACE (a triangle or quad) with corners already in drawing units
   * (x, y, z with z up), in a colour (white stays white).
   */
  face3d(layer: string, pts: [number, number, number][], color: string): void {
    if (pts.length < 3) return;
    const c = parseCssColor(color) ?? { r: 200, g: 200, b: 200, a: 1 };
    const q = pts.length === 3 ? [pts[0], pts[1], pts[2], pts[2]] : pts.slice(0, 4);
    const body: Pair[] = [[100, 'AcDbFace']];
    q.forEach((p, i) => {
      if (p[0] < this.minX) this.minX = p[0];
      if (p[0] > this.maxX) this.maxX = p[0];
      if (p[1] < this.minY) this.minY = p[1];
      if (p[1] > this.maxY) this.maxY = p[1];
      body.push([10 + i, fmt(p[0])], [20 + i, fmt(p[1])], [30 + i, fmt(p[2])]);
    });
    this.push({ type: '3DFACE', layer, ...this.colorProps(c, true), body });
  }

  // ------------------------------------------------------------ display-list prims

  /** Write display-list primitives; `layerOf` names the DXF layer of each. */
  addPrims(prims: Prim[], layerOf: (p: Prim) => string): void {
    for (const p of prims) {
      const layer = layerOf(p);
      if (p.k === 'poly') this.addPoly(layer, p);
      else if (p.k === 'arc') this.addArc(layer, p);
      else if (p.k === 'text') this.addText(layer, p);
      else this.skipped += 1;
    }
  }

  private addPoly(layer: string, p: PolyPrim): void {
    const closed = !!p.closed && p.pts.length >= 3;
    const fill = parseCssColor(p.fill);
    const filled = closed && !!fill && fill.a >= this.minFillAlpha;
    if (filled && this.fills) this.hatch(layer, p.pts, p.fill!);
    if (closed && p.hatch && this.patterns) this.hatch(layer, p.pts, p.hatch.color, { angle: p.hatch.angle, spacing: p.hatch.spacing, cross: p.hatch.cross });
    if (p.stroke) this.polyline(layer, p.pts, !!p.closed, p.stroke);
    // A fill without a stroke still gets an outline (in the fill's colour) so it reads in wireframe views.
    else if (filled) this.polyline(layer, p.pts, true, { color: p.fill!, width: 0.5 }, true);
  }

  private addArc(layer: string, p: ArcPrim): void {
    const full = Math.abs(p.a1 - p.a0) >= TAU - 1e-9;
    const fill = parseCssColor(p.fill);
    if (full && fill && fill.a >= this.minFillAlpha && this.fills && p.r > 0) {
      // A disc: a closed two-vertex polyline boundary with half-circle bulges.
      this.hatch(layer, [{ x: p.c.x - p.r, y: p.c.y }, { x: p.c.x + p.r, y: p.c.y }], p.fill!, undefined, [1, 1]);
    }
    const outline = !p.stroke && !!fill && fill.a >= this.minFillAlpha;
    const stroke = p.stroke ?? (outline ? { color: p.fill!, width: 0.5 } : undefined);
    if (!stroke) return;
    if (full) this.circle(layer, p.c, p.r, stroke, outline);
    else this.arc(layer, p.c, p.r, p.a0, p.a1, !!p.ccw, stroke);
  }

  private addText(layer: string, t: TextPrim): void {
    if (!t.text.trim()) return;
    const size = t.px !== undefined ? t.px / this.zoom : t.size;
    this.text(layer, t.at, t.text, size * TEXT_CAP, { angle: t.angle, align: t.align, baseline: t.baseline, color: t.color });
  }

  // ------------------------------------------------------------ output

  toString(): string {
    const out: string[] = [];
    const g = (code: number, value: string | number): void => {
      out.push(String(code).padStart(3, ' '), typeof value === 'number' ? String(value) : value);
    };
    let next = 1;
    const H = (): string => (next++).toString(16).toUpperCase();

    const hasExt = this.minX <= this.maxX;
    const ext = hasExt ? { x0: this.minX, y0: this.minY, x1: this.maxX, y1: this.maxY } : { x0: 0, y0: 0, x1: 0, y1: 0 };
    const unitScale = 1 / this.f; // inches per drawing unit
    const ltScale = 2 / this.zoom / unitScale; // pattern lengths below are inches at 1/4" = 1'-0"

    // Layers: '0' plus every used layer, coloured by their most common content colour.
    const layerList = [...this.layers.values()];
    if (!this.layers.has('0')) layerList.unshift({ name: '0', counts: new Map([[7, 1]]) });
    const layerAci = new Map<string, number>();
    for (const l of layerList) {
      let best = 7;
      let bestN = -1;
      for (const [aci, n] of l.counts) {
        if (n > bestN) {
          best = aci;
          bestN = n;
        }
      }
      layerAci.set(l.name, best);
    }

    // Handles of the fixed structure.
    const h = {
      vportT: H(),
      vport: H(),
      ltypeT: H(),
      ltByBlock: H(),
      ltByLayer: H(),
      ltCont: H(),
      ltDashed: H(),
      ltHidden: H(),
      layerT: H(),
      layers: layerList.map(() => H()),
      styleT: H(),
      style: H(),
      viewT: H(),
      ucsT: H(),
      appidT: H(),
      appid: H(),
      dimT: H(),
      dim: H(),
      brT: H(),
      brModel: H(),
      brPaper: H(),
      blkModel: H(),
      endModel: H(),
      blkPaper: H(),
      endPaper: H(),
      dictRoot: H(),
      dictGroup: H(),
    };
    const entHandles = this.ents.map(() => H());
    const seed = next.toString(16).toUpperCase();

    // HEADER
    g(0, 'SECTION');
    g(2, 'HEADER');
    g(9, '$ACADVER');
    g(1, this.version);
    g(9, '$DWGCODEPAGE');
    g(3, 'ANSI_1252');
    g(9, '$INSBASE');
    g(10, '0.0');
    g(20, '0.0');
    g(30, '0.0');
    g(9, '$EXTMIN');
    g(10, fmt(ext.x0));
    g(20, fmt(ext.y0));
    g(30, '0.0');
    g(9, '$EXTMAX');
    g(10, fmt(ext.x1));
    g(20, fmt(ext.y1));
    g(30, '0.0');
    g(9, '$LIMMIN');
    g(10, fmt(ext.x0));
    g(20, fmt(ext.y0));
    g(9, '$LIMMAX');
    g(10, fmt(ext.x1));
    g(20, fmt(ext.y1));
    g(9, '$LTSCALE');
    g(40, '1.0');
    g(9, '$TEXTSTYLE');
    g(7, 'Standard');
    g(9, '$CLAYER');
    g(8, '0');
    g(9, '$LUNITS');
    g(70, this.units === 'in' || this.units === 'ft' ? 4 : 2);
    g(9, '$INSUNITS');
    g(70, insunitsOf(this.units));
    g(9, '$MEASUREMENT');
    g(70, this.units === 'in' || this.units === 'ft' || this.units === 'yd' ? 0 : 1);
    g(9, '$HANDSEED');
    g(5, seed);
    g(0, 'ENDSEC');

    // CLASSES
    g(0, 'SECTION');
    g(2, 'CLASSES');
    g(0, 'ENDSEC');

    // TABLES
    g(0, 'SECTION');
    g(2, 'TABLES');
    const table = (name: string, handle: string, count: number): void => {
      g(0, 'TABLE');
      g(2, name);
      g(5, handle);
      g(330, '0');
      g(100, 'AcDbSymbolTable');
      g(70, count);
    };
    const record = (type: string, handle: string, owner: string, sub: string): void => {
      g(0, type);
      g(5, handle);
      g(330, owner);
      g(100, 'AcDbSymbolTableRecord');
      g(100, sub);
    };

    table('VPORT', h.vportT, 1);
    record('VPORT', h.vport, h.vportT, 'AcDbViewportTableRecord');
    g(2, '*Active');
    g(70, 0);
    const vpEntries: Pair[] = [
      [10, '0.0'],
      [20, '0.0'],
      [11, '1.0'],
      [21, '1.0'],
      [12, fmt((ext.x0 + ext.x1) / 2)],
      [22, fmt((ext.y0 + ext.y1) / 2)],
      [13, '0.0'],
      [23, '0.0'],
      [14, '1.0'],
      [24, '1.0'],
      [15, '1.0'],
      [25, '1.0'],
      [16, '0.0'],
      [26, '0.0'],
      [36, '1.0'],
      [17, '0.0'],
      [27, '0.0'],
      [37, '0.0'],
      [40, fmt(Math.max((ext.y1 - ext.y0) * 1.1, (ext.x1 - ext.x0) * 0.7, 1))],
      [41, '1.6'],
      [42, '50.0'],
      [43, '0.0'],
      [44, '0.0'],
      [50, '0.0'],
      [51, '0.0'],
      [71, 0],
      [72, 1000],
      [73, 1],
      [74, 3],
      [75, 0],
      [76, 0],
      [77, 0],
      [78, 0],
    ];
    for (const [c, v] of vpEntries) g(c, v);
    g(0, 'ENDTAB');

    table('LTYPE', h.ltypeT, 5);
    const ltype = (handle: string, name: string, desc: string, pattern: number[]): void => {
      record('LTYPE', handle, h.ltypeT, 'AcDbLinetypeTableRecord');
      g(2, name);
      g(70, 0);
      g(3, desc);
      g(72, 65);
      g(73, pattern.length);
      g(40, fmt(pattern.reduce((s, x) => s + Math.abs(x), 0)));
      for (const p of pattern) {
        g(49, fmt(p));
        g(74, 0);
      }
    };
    ltype(h.ltByBlock, 'ByBlock', '', []);
    ltype(h.ltByLayer, 'ByLayer', '', []);
    ltype(h.ltCont, 'Continuous', 'Solid line', []);
    ltype(h.ltDashed, 'DASHED', 'Dashed __ __ __ __', [12 * ltScale, -6 * ltScale]);
    ltype(h.ltHidden, 'HIDDEN', 'Hidden _ _ _ _ _ _', [6 * ltScale, -3 * ltScale]);
    g(0, 'ENDTAB');

    table('LAYER', h.layerT, layerList.length);
    layerList.forEach((l, i) => {
      record('LAYER', h.layers[i], h.layerT, 'AcDbLayerTableRecord');
      g(2, l.name);
      g(70, 0);
      g(62, layerAci.get(l.name) ?? 7);
      g(6, 'Continuous');
      g(370, -3);
    });
    g(0, 'ENDTAB');

    table('STYLE', h.styleT, 1);
    record('STYLE', h.style, h.styleT, 'AcDbTextStyleTableRecord');
    g(2, 'Standard');
    g(70, 0);
    g(40, '0.0');
    g(41, '1.0');
    g(50, '0.0');
    g(71, 0);
    g(42, '2.5');
    g(3, 'arial.ttf');
    g(4, '');
    g(0, 'ENDTAB');

    table('VIEW', h.viewT, 0);
    g(0, 'ENDTAB');
    table('UCS', h.ucsT, 0);
    g(0, 'ENDTAB');

    table('APPID', h.appidT, 1);
    record('APPID', h.appid, h.appidT, 'AcDbRegAppTableRecord');
    g(2, 'ACAD');
    g(70, 0);
    g(0, 'ENDTAB');

    table('DIMSTYLE', h.dimT, 1);
    g(100, 'AcDbDimStyleTable');
    g(71, 1);
    g(340, h.dim);
    g(0, 'DIMSTYLE');
    g(105, h.dim);
    g(330, h.dimT);
    g(100, 'AcDbSymbolTableRecord');
    g(100, 'AcDbDimStyleTableRecord');
    g(2, 'Standard');
    g(70, 0);
    g(0, 'ENDTAB');

    table('BLOCK_RECORD', h.brT, 2);
    record('BLOCK_RECORD', h.brModel, h.brT, 'AcDbBlockTableRecord');
    g(2, '*Model_Space');
    record('BLOCK_RECORD', h.brPaper, h.brT, 'AcDbBlockTableRecord');
    g(2, '*Paper_Space');
    g(0, 'ENDTAB');
    g(0, 'ENDSEC');

    // BLOCKS
    g(0, 'SECTION');
    g(2, 'BLOCKS');
    const block = (name: string, hb: string, he: string, owner: string, paper: boolean): void => {
      g(0, 'BLOCK');
      g(5, hb);
      g(330, owner);
      g(100, 'AcDbEntity');
      if (paper) g(67, 1);
      g(8, '0');
      g(100, 'AcDbBlockBegin');
      g(2, name);
      g(70, 0);
      g(10, '0.0');
      g(20, '0.0');
      g(30, '0.0');
      g(3, name);
      g(1, '');
      g(0, 'ENDBLK');
      g(5, he);
      g(330, owner);
      g(100, 'AcDbEntity');
      if (paper) g(67, 1);
      g(8, '0');
      g(100, 'AcDbBlockEnd');
    };
    block('*Model_Space', h.blkModel, h.endModel, h.brModel, false);
    block('*Paper_Space', h.blkPaper, h.endPaper, h.brPaper, true);
    g(0, 'ENDSEC');

    // ENTITIES
    g(0, 'SECTION');
    g(2, 'ENTITIES');
    this.ents.forEach((e, i) => {
      g(0, e.type);
      g(5, entHandles[i]);
      g(330, h.brModel);
      g(100, 'AcDbEntity');
      g(8, e.layer);
      if (e.ltype) g(6, e.ltype);
      if (e.aci !== layerAci.get(e.layer)) g(62, e.aci);
      if (e.rgb !== undefined) g(420, e.rgb);
      if (e.lw !== undefined) g(370, e.lw);
      for (const [c, v] of e.body) g(c, v);
    });
    g(0, 'ENDSEC');

    // OBJECTS
    g(0, 'SECTION');
    g(2, 'OBJECTS');
    g(0, 'DICTIONARY');
    g(5, h.dictRoot);
    g(330, '0');
    g(100, 'AcDbDictionary');
    g(281, 1);
    g(3, 'ACAD_GROUP');
    g(350, h.dictGroup);
    g(0, 'DICTIONARY');
    g(5, h.dictGroup);
    g(330, h.dictRoot);
    g(100, 'AcDbDictionary');
    g(281, 1);
    g(0, 'ENDSEC');
    g(0, 'EOF');
    return out.join('\r\n') + '\r\n';
  }
}
