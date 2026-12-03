// Imported CAD drawings as stored in the plan.
//
// The linework of each imported file is kept once in `plan.cadData` (a heavy
// key: saved with the plan but kept out of undo snapshots), in local plan
// inches with y down and the drawing's top-left corner at 0,0. Each placed
// drawing is a small, undoable `plan.cadImports` entry referencing it, with
// its position, rotation, scale and hidden layers — so moving, rotating,
// scaling, hiding layers, copying and deleting are ordinary undoable edits.

import type { Vec2 } from '../../core/geometry';
import { FOREGROUND } from './color';
import { arcExtremes, bulgeToArc, type DxfDocument, type DxfShape } from './dxf-parser';
import { inchesPer, type CadUnit } from './units';

/** The plan layer imported drawings are on unless their layers are mapped (Layer Display Options: "Imported CAD"). */
export const CAD_LAYER = 'cad-import';

/** Plan layers created for a drawing's layers ("Layers with the same names" mapping) are 'cad:<DXF layer name>'. */
export const CAD_LAYER_PREFIX = 'cad:';

export function cadLayerId(dxfLayer: string): string {
  return `${CAD_LAYER_PREFIX}${dxfLayer}`;
}

/** Dash styles of imported linetypes. */
export type DashStyle = 'dashed' | 'hidden' | 'center' | 'dot';

export interface CadLayer {
  name: string;
  /** Hex colour as defined in the drawing. */
  color: string;
  dash?: DashStyle;
  /** Lineweight in 1/100 mm. */
  lw?: number;
}

interface ShapeBase {
  /** Index into CadData.layers. */
  l: number;
  /** Colour when not ByLayer. */
  c?: string;
  dash?: DashStyle;
  lw?: number;
}

export type CadShape = ShapeBase &
  (
    | { t: 'pl'; /** flat x,y list */ p: number[]; closed?: 1; fill?: 1; /** pattern hatch: [angle° CCW on screen, spacing] */ h?: [number, number] }
    | { t: 'ci'; x: number; y: number; r: number; fill?: 1 }
    | { t: 'ar'; x: number; y: number; r: number; /** plan radians, a0 < a1, drawn with increasing angle */ a0: number; a1: number }
    | { t: 'tx'; x: number; y: number; /** cap height */ h: number; s: string; /** plan radians */ r?: number; ha?: 'l' | 'c' | 'r'; va?: 't' | 'm' | 'b' }
    | { t: 'pt'; x: number; y: number }
  );

/**
 * Version of the stored colours: 2 = ACI 7 stored as FOREGROUND and white as
 * true white. Older data stored ACI 7 as #ffffff (see migrateCadColors).
 */
export const CAD_DATA_VERSION = 2;

export interface CadData {
  /** Colour convention (CAD_DATA_VERSION); absent in plans saved before it. */
  v?: number;
  id: string;
  /** File name it came from. */
  name: string;
  units: CadUnit;
  layers: CadLayer[];
  shapes: CadShape[];
  /** Size of the drawing in inches. */
  w: number;
  h: number;
  /** Entities read from the file (before joining lines into polylines). */
  count?: number;
}

export interface CadImport {
  id: string;
  levelId: string;
  /** CadData id. */
  src: string;
  name: string;
  /** Plan position of the drawing's local origin (its top-left corner). */
  x: number;
  y: number;
  /** Radians, clockwise on screen. */
  rotation: number;
  scale: number;
  /** DXF layer names that are hidden. */
  hidden?: string[];
  /** Draw everything in one dark colour instead of the drawing's colours. */
  mono?: boolean;
  /**
   * Layer Mapping (Chief's Import Drawing Assistant): DXF layer name -> plan
   * layer id. Layers not listed are on the Imported CAD layer.
   */
  layerMap?: Record<string, string>;
}

/** The plan layer a drawing's DXF layer is drawn on. */
export function planLayerOf(imp: Pick<CadImport, 'layerMap'>, dxfLayer: string): string {
  return imp.layerMap?.[dxfLayer] ?? CAD_LAYER;
}

declare module '../../core/model' {
  interface PlanData {
    /** Placed CAD drawings (undoable). */
    cadImports?: CadImport[];
    /** Linework of imported CAD files by id (saved, kept out of undo). */
    cadData?: Record<string, CadData>;
  }
}

/** Dash style of a linetype by name and pattern. */
export function dashStyleOf(name: string | undefined, pattern?: number[]): DashStyle | undefined {
  const n = (name ?? '').toUpperCase();
  if (!n || n === 'CONTINUOUS' || n === 'BYLAYER' || n === 'BYBLOCK') return undefined;
  if (n.includes('HIDDEN')) return 'hidden';
  if (n.includes('CENTER') || n.includes('CENTRE') || n.includes('PHANTOM') || n.includes('DASHDOT') || n.includes('DIVIDE')) return 'center';
  if (n.includes('DOT')) return 'dot';
  if (n.includes('DASH')) return 'dashed';
  if (pattern && pattern.some((p) => p < 0)) return 'dashed';
  return undefined;
}

export interface ConvertOptions {
  units: CadUnit;
  /** Layer names to include (all when absent). */
  layers?: Set<string>;
  text?: boolean;
  fills?: boolean;
  points?: boolean;
  /** Join lines that share end points into polylines (Chief's Polylines option). Default true. */
  join?: boolean;
  /** Shapes to leave out (e.g. converted to terrain data). */
  skip?: Set<DxfShape>;
  /** Extents that place the drawing (drawing units), when they should cover more than the shapes kept. */
  extents?: { minX: number; minY: number; maxX: number; maxY: number } | null;
}

const r3 = (n: number): number => Math.round(n * 1000) / 1000;
const r5 = (n: number): number => Math.round(n * 100000) / 100000;

/** Shapes of a document that the options include. */
export function includedShapes(doc: DxfDocument, opts: ConvertOptions): DxfShape[] {
  return doc.shapes.filter((s) => {
    if (opts.layers && !opts.layers.has(s.layer)) return false;
    if (s.kind === 'text' && opts.text === false) return false;
    if (s.kind === 'point' && opts.points === false) return false;
    if (opts.fills === false && ((s.kind === 'polyline' && (s.fill || s.hatch)) || (s.kind === 'circle' && s.fill))) return false;
    return true;
  });
}

/** Extents of shapes in drawing units. */
export function shapeExtents(shapes: DxfShape[]): { minX: number; minY: number; maxX: number; maxY: number } | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const add = (x: number, y: number): void => {
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  };
  for (const s of shapes) {
    if (s.kind === 'line') {
      add(s.a.x, s.a.y);
      add(s.b.x, s.b.y);
    } else if (s.kind === 'polyline') for (const p of s.pts) add(p.x, p.y);
    else if (s.kind === 'circle') {
      add(s.c.x - s.r, s.c.y - s.r);
      add(s.c.x + s.r, s.c.y + s.r);
    } else if (s.kind === 'arc') for (const p of arcExtremes(s.c, s.r, s.start, s.end)) add(p.x, p.y);
    else add(s.at.x, s.at.y);
  }
  return minX === Infinity ? null : { minX, minY, maxX, maxY };
}

/**
 * Convert a parsed DXF into stored linework (local plan inches, y down, the
 * drawing's top-left at 0,0). `origin` is where that corner sits in the
 * drawing's own coordinates, as plan inches (for "keep coordinates").
 */
export function toCadData(doc: DxfDocument, id: string, name: string, opts: ConvertOptions): { data: CadData; origin: Vec2 } {
  const all = includedShapes(doc, opts);
  const shapes = opts.skip?.size ? all.filter((s) => !opts.skip!.has(s)) : all;
  const ext = opts.extents ?? shapeExtents(shapes) ?? { minX: 0, minY: 0, maxX: 0, maxY: 0 };
  const u = inchesPer(opts.units);
  const X = (x: number): number => r3((x - ext.minX) * u);
  const Y = (y: number): number => r3((ext.maxY - y) * u);

  const docLayerByName = new Map(doc.layers.map((l) => [l.name, l]));
  const shapeLayers = new Set(shapes.map((s) => s.layer));
  const usedLayers = new Map<string, number>();
  const layers: CadLayer[] = [];
  const layerIndex = (nm: string): number => {
    let i = usedLayers.get(nm);
    if (i === undefined) {
      const src = docLayerByName.get(nm);
      const layer: CadLayer = { name: nm, color: src?.color ?? FOREGROUND };
      const dash = dashStyleOf(src?.ltype, doc.ltypes[(src?.ltype ?? '').toUpperCase()]);
      if (dash) layer.dash = dash;
      if (src?.lw !== undefined) layer.lw = src.lw;
      i = layers.length;
      layers.push(layer);
      usedLayers.set(nm, i);
    }
    return i;
  };
  // Keep the drawing's layer order.
  for (const l of doc.layers) if (shapeLayers.has(l.name)) layerIndex(l.name);

  const out: CadShape[] = [];
  for (const s of shapes) {
    const l = layerIndex(s.layer);
    const base: ShapeBase = { l };
    if (s.color && s.color !== layers[l].color) base.c = s.color;
    if (s.ltype) {
      const d = dashStyleOf(s.ltype, doc.ltypes[s.ltype.toUpperCase()]);
      if (d && d !== layers[l].dash) base.dash = d;
    }
    if (s.lw !== undefined && s.lw !== layers[l].lw) base.lw = s.lw;
    switch (s.kind) {
      case 'line':
        out.push({ ...base, t: 'pl', p: [X(s.a.x), Y(s.a.y), X(s.b.x), Y(s.b.y)] });
        break;
      case 'polyline': {
        const hasBulge = !!s.bulges?.some((b) => Math.abs(b) > 1e-9);
        const filled = !!s.fill || !!s.hatch;
        if (!hasBulge || filled) {
          const flat: number[] = [];
          const pts = hasBulge ? tessellate(s.pts, s.bulges!, s.closed) : s.pts;
          for (const p of pts) flat.push(X(p.x), Y(p.y));
          if (flat.length < 4) break;
          const shape: CadShape = { ...base, t: 'pl', p: flat };
          if (s.closed) shape.closed = 1;
          if (s.fill) shape.fill = 1;
          if (s.hatch) shape.h = [r3(s.hatch.angle), r3(s.hatch.spacing * u)];
          out.push(shape);
          break;
        }
        // Straight runs stay polylines; bulged segments become exact arcs.
        const n = s.closed ? s.pts.length : s.pts.length - 1;
        let run: number[] = [X(s.pts[0].x), Y(s.pts[0].y)];
        const flush = (): void => {
          if (run.length >= 4) out.push({ ...base, t: 'pl', p: run });
        };
        for (let k = 0; k < n; k++) {
          const p = s.pts[k];
          const q = s.pts[(k + 1) % s.pts.length];
          const b = s.bulges![k] ?? 0;
          if (Math.abs(b) < 1e-9 || Math.hypot(q.x - p.x, q.y - p.y) < 1e-9) {
            run.push(X(q.x), Y(q.y));
            continue;
          }
          flush();
          run = [X(q.x), Y(q.y)];
          const arc = bulgeToArc(p, q, b);
          out.push({ ...base, ...arcShape(arc.c, arc.r, (arc.start * 180) / Math.PI, (arc.end * 180) / Math.PI, X, Y, u) });
        }
        flush();
        break;
      }
      case 'circle': {
        const shape: CadShape = { ...base, t: 'ci', x: X(s.c.x), y: Y(s.c.y), r: r3(s.r * u) };
        if (s.fill) shape.fill = 1;
        out.push(shape);
        break;
      }
      case 'arc':
        out.push({ ...base, ...arcShape(s.c, s.r, s.start, s.end, X, Y, u) });
        break;
      case 'text': {
        const shape: CadShape = { ...base, t: 'tx', x: X(s.at.x), y: Y(s.at.y), h: r3(s.height * u), s: s.text };
        if (s.rotation) shape.r = r5((-s.rotation * Math.PI) / 180);
        if (s.halign !== 'left') shape.ha = s.halign === 'center' ? 'c' : 'r';
        if (s.valign !== 'baseline' && s.valign !== 'bottom') shape.va = s.valign === 'middle' ? 'm' : 't';
        out.push(shape);
        break;
      }
      case 'point':
        out.push({ ...base, t: 'pt', x: X(s.at.x), y: Y(s.at.y) });
        break;
    }
  }
  return {
    data: {
      v: CAD_DATA_VERSION,
      id,
      name,
      units: opts.units,
      layers,
      shapes: opts.join === false ? out : chainLines(out),
      count: shapes.length,
      w: r3((ext.maxX - ext.minX) * u),
      h: r3((ext.maxY - ext.minY) * u),
    },
    origin: { x: ext.minX * u, y: -ext.maxY * u },
  };
}

/**
 * Bring linework saved before CAD_DATA_VERSION 2 up to date: it stored ACI 7
 * (black on paper) as white, which now means a white masking fill.
 */
export function migrateCadColors(data: CadData): void {
  if ((data.v ?? 1) >= CAD_DATA_VERSION) return;
  const fix = (c: string | undefined): string | undefined => (c && c.toLowerCase() === '#ffffff' ? FOREGROUND : c);
  for (const l of data.layers ?? []) l.color = fix(l.color) ?? FOREGROUND;
  for (const s of data.shapes ?? []) if (s.c) s.c = fix(s.c);
  data.v = CAD_DATA_VERSION;
}

/**
 * Join single line segments of the same layer and style that meet end to end
 * into polylines (CAD files often draw outlines as separate LINEs): far fewer
 * shapes to draw, the same picture. Other shapes keep their order; the joined
 * lines follow them.
 */
export function chainLines(shapes: CadShape[]): CadShape[] {
  const keep: CadShape[] = [];
  const groups = new Map<string, { base: ShapeBase; segs: number[][] }>();
  for (const s of shapes) {
    if (s.t === 'pl' && s.p.length === 4 && !s.closed && !s.fill && !s.h && (s.p[0] !== s.p[2] || s.p[1] !== s.p[3])) {
      const key = `${s.l}|${s.c ?? ''}|${s.dash ?? ''}|${s.lw ?? ''}`;
      let g = groups.get(key);
      if (!g) {
        const base: ShapeBase = { l: s.l };
        if (s.c) base.c = s.c;
        if (s.dash) base.dash = s.dash;
        if (s.lw !== undefined) base.lw = s.lw;
        groups.set(key, (g = { base, segs: [] }));
      }
      g.segs.push(s.p);
    } else keep.push(s);
  }
  const chained: CadShape[] = [];
  for (const { base, segs } of groups.values()) {
    const pk = (x: number, y: number): string => `${x},${y}`;
    const ends = new Map<string, number[]>();
    segs.forEach((p, i) => {
      for (const k of [pk(p[0], p[1]), pk(p[2], p[3])]) {
        const list = ends.get(k);
        if (list) list.push(i);
        else ends.set(k, [i]);
      }
    });
    const used = new Uint8Array(segs.length);
    /** The far end of an unused segment touching (x, y), marking it used. */
    const next = (x: number, y: number): [number, number] | null => {
      for (const j of ends.get(pk(x, y)) ?? []) {
        if (used[j]) continue;
        used[j] = 1;
        const p = segs[j];
        return p[0] === x && p[1] === y ? [p[2], p[3]] : [p[0], p[1]];
      }
      return null;
    };
    for (let i = 0; i < segs.length; i++) {
      if (used[i]) continue;
      used[i] = 1;
      const head: number[][] = [];
      const tail: number[][] = [[segs[i][2], segs[i][3]]];
      for (let q = next(segs[i][2], segs[i][3]); q; q = next(q[0], q[1])) tail.push(q);
      for (let q = next(segs[i][0], segs[i][1]); q; q = next(q[0], q[1])) head.push(q);
      const pts = [...head.reverse(), [segs[i][0], segs[i][1]], ...tail];
      const shape: CadShape = { ...base, t: 'pl', p: pts.flat() };
      const a = pts[0];
      const b = pts[pts.length - 1];
      if (pts.length > 3 && a[0] === b[0] && a[1] === b[1]) {
        shape.p = pts.slice(0, -1).flat();
        shape.closed = 1;
      }
      chained.push(shape);
    }
  }
  return [...keep, ...chained];
}

/** A DXF arc (degrees CCW, y up) as a stored plan arc (y down). */
type ArcPart = { t: 'ar'; x: number; y: number; r: number; a0: number; a1: number };

function arcShape(c: Vec2, r: number, start: number, end: number, X: (x: number) => number, Y: (y: number) => number, u: number): ArcPart {
  const diff = Number.isFinite(end - start) ? end - start : 360;
  const mod = ((diff % 360) + 360) % 360;
  const sweep = mod <= 1e-12 ? 360 : mod;
  // Plan angle = -DXF angle; the CCW sweep start->end becomes a plan sweep from -end up to -start.
  const a0 = (-end * Math.PI) / 180;
  return { t: 'ar', x: X(c.x), y: Y(c.y), r: r3(r * u), a0: r5(a0), a1: r5(a0 + (sweep * Math.PI) / 180) };
}

function tessellate(pts: Vec2[], bulges: number[], closed: boolean): Vec2[] {
  const out: Vec2[] = [pts[0]];
  const n = closed ? pts.length : pts.length - 1;
  for (let k = 0; k < n; k++) {
    const p = pts[k];
    const q = pts[(k + 1) % pts.length];
    const b = bulges[k] ?? 0;
    if (Math.abs(b) < 1e-9 || Math.hypot(q.x - p.x, q.y - p.y) < 1e-9) {
      out.push(q);
      continue;
    }
    const arc = bulgeToArc(p, q, b);
    const theta = 4 * Math.atan(b);
    const a0 = Math.atan2(p.y - arc.c.y, p.x - arc.c.x);
    const steps = Math.max(2, Math.ceil(Math.abs(theta) / (Math.PI / 24)));
    for (let i = 1; i <= steps; i++) {
      const a = a0 + (theta * i) / steps;
      out.push({ x: arc.c.x + Math.cos(a) * arc.r, y: arc.c.y + Math.sin(a) * arc.r });
    }
  }
  if (closed && out.length > 1) out.pop();
  return out;
}

// ---------------------------------------------------------------------------
// Placement

/** Maps local drawing points to plan points for a placed drawing. */
export function placement(imp: Pick<CadImport, 'x' | 'y' | 'rotation' | 'scale'>): (x: number, y: number) => Vec2 {
  const c = Math.cos(imp.rotation) * imp.scale;
  const s = Math.sin(imp.rotation) * imp.scale;
  return (x, y) => ({ x: imp.x + x * c - y * s, y: imp.y + x * s + y * c });
}

/** The plan corners of a placed drawing's extents (top-left, top-right, bottom-right, bottom-left). */
export function corners(imp: CadImport, data: Pick<CadData, 'w' | 'h'>): Vec2[] {
  const T = placement(imp);
  return [T(0, 0), T(data.w, 0), T(data.w, data.h), T(0, data.h)];
}

/** Line segments (plan inches) of a placed drawing's visible linework, optionally limited to some layers. */
export function segmentsOf(imp: CadImport, data: CadData, layers?: Set<string>): { a: Vec2; b: Vec2 }[] {
  const T = placement(imp);
  const hidden = new Set(imp.hidden ?? []);
  const out: { a: Vec2; b: Vec2 }[] = [];
  for (const s of data.shapes) {
    if (s.t !== 'pl') continue;
    const name = data.layers[s.l]?.name ?? '';
    if (layers ? !layers.has(name) : hidden.has(name)) continue;
    if (s.h) continue; // hatch patterns are not linework
    const n = s.p.length / 2;
    const seg = (i: number, j: number): void => {
      out.push({ a: T(s.p[i * 2], s.p[i * 2 + 1]), b: T(s.p[j * 2], s.p[j * 2 + 1]) });
    };
    for (let i = 0; i + 1 < n; i++) seg(i, i + 1);
    if (s.closed && n > 2) seg(n - 1, 0);
  }
  return out;
}

/**
 * Snap points of a placed drawing: polyline vertices, circle and arc
 * centres, arc ends, points (`visible` filters by DXF layer, e.g. for plan
 * layers that are off).
 */
export function snapPointsOf(imp: CadImport, data: CadData, limit = 20000, visible?: (dxfLayer: string) => boolean): Vec2[] {
  const T = placement(imp);
  const hidden = new Set(imp.hidden ?? []);
  const shown = data.layers.map((l) => !hidden.has(l.name) && (!visible || visible(l.name)));
  const out: Vec2[] = [];
  for (const s of data.shapes) {
    if (out.length >= limit) break;
    if (!shown[s.l]) continue;
    if (s.t === 'pl') {
      if (s.h || s.fill) continue;
      for (let i = 0; i + 1 < s.p.length; i += 2) out.push(T(s.p[i], s.p[i + 1]));
    } else if (s.t === 'ci') out.push(T(s.x, s.y));
    else if (s.t === 'ar') {
      out.push(T(s.x, s.y));
      out.push(T(s.x + Math.cos(s.a0) * s.r, s.y + Math.sin(s.a0) * s.r));
      out.push(T(s.x + Math.cos(s.a1) * s.r, s.y + Math.sin(s.a1) * s.r));
    } else if (s.t === 'pt') out.push(T(s.x, s.y));
  }
  return out;
}
