// ASCII DXF reader (AutoCAD R12 to 2018). Produces flat 2D shapes in
// drawing units with y pointing UP (DXF convention): blocks are expanded
// (INSERT scale, rotation, arrays, nesting; DIMENSION blocks), object
// coordinate systems are resolved, and curves that a transform distorts are
// approximated by polylines.
//
// Supported: LINE, LWPOLYLINE (bulges), POLYLINE/VERTEX (2D and 3D), CIRCLE,
// ARC, ELLIPSE, SPLINE (NURBS or fit points), TEXT, MTEXT (formatting codes
// stripped), ATTRIB, SOLID, TRACE, 3DFACE, HATCH (solid fills and line
// patterns, polyline and edge boundaries), POINT, LEADER, INSERT, DIMENSION.

import { ACI_TABLE, FOREGROUND, rgbToHex } from './color';

export interface P {
  x: number;
  y: number;
}

export interface DxfLayer {
  name: string;
  /** ACI index (1..255) or 0 when a true colour is used. */
  aci: number;
  /**
   * Hex colour (#rrggbb): ACI 7 (white on a dark CAD screen, black on paper)
   * is FOREGROUND; true white (ACI 255 or RGB) stays white.
   */
  color: string;
  /** Layer on (a negative colour number means off). */
  on: boolean;
  frozen: boolean;
  ltype: string;
  /** Lineweight in 1/100 mm, if set. */
  lw?: number;
}

interface ShapeStyle {
  layer: string;
  /** Explicit colour (#rrggbb) or null for ByLayer. */
  color: string | null;
  /** Explicit linetype name, or undefined for ByLayer. */
  ltype?: string;
  /** Explicit lineweight (1/100 mm), or undefined for ByLayer/default. */
  lw?: number;
}

/**
 * Elevations (drawing units) of a model-space line, polyline or point, kept
 * for converting survey layers to terrain data: one value for the whole
 * shape, or one per point. Absent when every elevation is 0.
 */
export type Elevations = number[];

export type DxfShape = ShapeStyle &
  (
    | { kind: 'line'; a: P; b: P; z?: Elevations }
    | { kind: 'polyline'; pts: P[]; bulges?: number[]; closed: boolean; fill?: boolean; hatch?: { angle: number; spacing: number }; z?: Elevations }
    | { kind: 'circle'; c: P; r: number; fill?: boolean }
    | { kind: 'arc'; c: P; r: number; /** degrees, counter-clockwise */ start: number; end: number }
    | {
        kind: 'text';
        at: P;
        /** Cap height in drawing units. */
        height: number;
        /** Degrees counter-clockwise. */
        rotation: number;
        text: string;
        halign: 'left' | 'center' | 'right';
        valign: 'baseline' | 'bottom' | 'middle' | 'top';
      }
    | { kind: 'point'; at: P; z?: Elevations }
  );

export interface DxfDocument {
  /** $ACADVER, e.g. "AC1015". */
  version: string;
  /** $INSUNITS (0 = unitless). */
  insunits: number;
  /** $MEASUREMENT (0 = imperial, 1 = metric). */
  measurement: number;
  layers: DxfLayer[];
  /** Linetype name -> dash pattern (drawing units; negative = gap). */
  ltypes: Record<string, number[]>;
  shapes: DxfShape[];
  /** Count of each entity type in the ENTITIES section (model space, before block expansion). */
  stats: Record<string, number>;
  /** Entity types that were not imported, with counts. */
  skipped: Record<string, number>;
  /** True when the shape limit was reached. */
  truncated: boolean;
  extents: { minX: number; minY: number; maxX: number; maxY: number } | null;
}

export class DxfError extends Error {}

type Pair = [number, string];

interface RawEnt {
  type: string;
  pairs: Pair[];
  /** VERTEX records of a POLYLINE, ATTRIB records of an INSERT. */
  children?: Pair[][];
}

interface Block {
  name: string;
  base: P;
  ents: RawEnt[];
}

/** 2D affine map: x' = a x + c y + e, y' = b x + d y + f. */
interface M2 {
  a: number;
  b: number;
  c: number;
  d: number;
  e: number;
  f: number;
}

const I2: M2 = { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 };

function mul(m: M2, n: M2): M2 {
  // m ∘ n (n applied first)
  return {
    a: m.a * n.a + m.c * n.b,
    b: m.b * n.a + m.d * n.b,
    c: m.a * n.c + m.c * n.d,
    d: m.b * n.c + m.d * n.d,
    e: m.a * n.e + m.c * n.f + m.e,
    f: m.b * n.e + m.d * n.f + m.f,
  };
}
const ap = (m: M2, p: P): P => ({ x: m.a * p.x + m.c * p.y + m.e, y: m.b * p.x + m.d * p.y + m.f });
const apv = (m: M2, p: P): P => ({ x: m.a * p.x + m.c * p.y, y: m.b * p.x + m.d * p.y });
const det = (m: M2): number => m.a * m.d - m.b * m.c;
const translate = (x: number, y: number): M2 => ({ a: 1, b: 0, c: 0, d: 1, e: x, f: y });
const rotate = (deg: number): M2 => {
  const r = (deg * Math.PI) / 180;
  const c = Math.cos(r);
  const s = Math.sin(r);
  return { a: c, b: s, c: -s, d: c, e: 0, f: 0 };
};
const scaling = (sx: number, sy: number): M2 => ({ a: sx, b: 0, c: 0, d: sy, e: 0, f: 0 });

/** Uniform scale of a similarity transform (rotation/mirror + uniform scale), else null. */
function similarityScale(m: M2): number | null {
  const sx = Math.hypot(m.a, m.b);
  const sy = Math.hypot(m.c, m.d);
  if (sx < 1e-12 || sy < 1e-12) return null;
  if (Math.abs(sx - sy) > 1e-6 * Math.max(sx, sy)) return null;
  if (Math.abs(m.a * m.c + m.b * m.d) > 1e-6 * sx * sy) return null;
  return sx;
}

/** OCS -> WCS (x/y only) for an extrusion direction, by the DXF arbitrary axis algorithm. */
function ocs(nx: number, ny: number, nz: number): M2 {
  const L = Math.hypot(nx, ny, nz);
  if (L < 1e-12 || (Math.abs(nx) < 1e-12 && Math.abs(ny) < 1e-12 && nz > 0)) return I2;
  nx /= L;
  ny /= L;
  nz /= L;
  let ax: number;
  let ay: number;
  let az: number;
  if (Math.abs(nx) < 1 / 64 && Math.abs(ny) < 1 / 64) {
    // (0,1,0) x N
    ax = nz;
    ay = 0;
    az = -nx;
  } else {
    // (0,0,1) x N
    ax = -ny;
    ay = nx;
    az = 0;
  }
  const la = Math.hypot(ax, ay, az);
  ax /= la;
  ay /= la;
  az /= la;
  // Ay = N x Ax
  let bx = ny * az - nz * ay;
  let by = nz * ax - nx * az;
  const bz = nx * ay - ny * ax;
  const lb = Math.hypot(bx, by, bz) || 1;
  bx /= lb;
  by /= lb;
  return { a: ax, b: ay, c: bx, d: by, e: 0, f: 0 };
}

// ---------------------------------------------------------------------------
// Bulges

/** The arc a bulge makes between two points: centre, radius and CCW start/end angles (radians). */
export function bulgeToArc(p1: P, p2: P, bulge: number): { c: P; r: number; start: number; end: number } {
  const theta = 4 * Math.atan(bulge); // included angle, positive = counter-clockwise
  const dx = p2.x - p1.x;
  const dy = p2.y - p1.y;
  const chord = Math.hypot(dx, dy);
  const r = chord / (2 * Math.abs(Math.sin(theta / 2)));
  // The centre lies on the chord's perpendicular bisector, left of p1->p2 for
  // a counter-clockwise arc of less than 180° (signed offset (c/2)/tan(θ/2)).
  const off = chord / 2 / Math.tan(theta / 2);
  const c = { x: (p1.x + p2.x) / 2 + (-dy / chord) * off, y: (p1.y + p2.y) / 2 + (dx / chord) * off };
  const a1 = Math.atan2(p1.y - c.y, p1.x - c.x);
  const a2 = Math.atan2(p2.y - c.y, p2.x - c.x);
  // Counter-clockwise representation: start -> end.
  return theta > 0 ? { c, r, start: a1, end: a2 } : { c, r, start: a2, end: a1 };
}

/** Points along a bulged segment from p1 to p2 (excluding p1, including p2). */
export function bulgePoints(p1: P, p2: P, bulge: number, maxStepDeg = 7.5): P[] {
  if (Math.abs(bulge) < 1e-9 || Math.hypot(p2.x - p1.x, p2.y - p1.y) < 1e-12) return [p2];
  const { c, r } = bulgeToArc(p1, p2, bulge);
  const theta = 4 * Math.atan(bulge);
  const a0 = Math.atan2(p1.y - c.y, p1.x - c.x);
  const n = Math.max(2, Math.ceil(Math.abs((theta * 180) / Math.PI) / maxStepDeg));
  const out: P[] = [];
  for (let i = 1; i < n; i++) {
    const a = a0 + (theta * i) / n;
    out.push({ x: c.x + Math.cos(a) * r, y: c.y + Math.sin(a) * r });
  }
  out.push(p2);
  return out;
}

// ---------------------------------------------------------------------------
// Text

const DXF_SPECIAL: Record<string, string> = { d: '°', p: '±', c: '⌀', D: '°', P: '±', C: '⌀' };

/** Decode %%-codes and \U+XXXX escapes in TEXT values. */
export function decodeTextValue(s: string): string {
  return s
    .replace(/\\U\+([0-9a-fA-F]{4})/g, (_m, h: string) => String.fromCharCode(parseInt(h, 16)))
    .replace(/%%(\d{3})/g, (_m, n: string) => String.fromCharCode(Number(n)))
    .replace(/%%([dpcDPC])/g, (_m, k: string) => DXF_SPECIAL[k])
    .replace(/%%[uoUOkK]/g, '')
    .replace(/%%%/g, '%');
}

/** Plain text of an MTEXT value: formatting codes removed, \P as line breaks. */
export function stripMText(s: string): string {
  let t = decodeTextValue(s);
  // Protect escaped backslashes and braces before matching formatting codes.
  t = t.replace(/\\([\\{}])/g, (_m, c: string) => `\u0000${c.charCodeAt(0)}\u0000`);
  // Stacked fractions \S1/2; or \S1^2; or \S1#2;
  t = t.replace(/\\S([^;]*?)[\^/#]([^;]*?);/g, (_m, a: string, b: string) => `${a.trim()}/${b.trim()}`);
  // Codes with an argument ending at ';'
  t = t.replace(/\\[ACcFfHQTWp][^;]*;/g, '');
  // Paragraph and column breaks
  t = t.replace(/\\P/g, '\n').replace(/\\N/g, '\n').replace(/\\X/g, '\n');
  // Non-breaking space
  t = t.replace(/\\~/g, ' ');
  // On/off toggles
  t = t.replace(/\\[LlOoKk]/g, '');
  t = t.replace(/[{}]/g, '');
  t = t.replace(/\u0000(\d+)\u0000/g, (_m, n: string) => String.fromCharCode(Number(n)));
  return t
    .split('\n')
    .map((l) => l.replace(/\s+$/, ''))
    .join('\n')
    .replace(/^\n+|\n+$/g, '');
}

/** Wrap text lines to a width given in characters (MTEXT reference width). */
function wrap(text: string, maxChars: number): string {
  if (!(maxChars >= 4)) return text;
  const out: string[] = [];
  for (const line of text.split('\n')) {
    if (line.length <= maxChars) {
      out.push(line);
      continue;
    }
    let cur = '';
    for (const word of line.split(' ')) {
      if (cur && cur.length + 1 + word.length > maxChars) {
        out.push(cur);
        cur = word;
      } else cur = cur ? `${cur} ${word}` : word;
    }
    if (cur) out.push(cur);
  }
  return out.join('\n');
}

// ---------------------------------------------------------------------------
// Decoding

/** True for a binary DXF file (which this reader does not support). */
export function isBinaryDxf(bytes: Uint8Array): boolean {
  const sig = 'AutoCAD Binary DXF';
  if (bytes.length < sig.length) return false;
  for (let i = 0; i < sig.length; i++) if (bytes[i] !== sig.charCodeAt(i)) return false;
  return true;
}

/** Bytes of a DXF file as text: UTF-8 (R2007+), else Windows-1252 (older files). */
export function decodeDxf(bytes: Uint8Array): string {
  if (isBinaryDxf(bytes)) throw new DxfError('This is a binary DXF file. Save it as an ASCII DXF from your CAD program and import that instead.');
  let text: string;
  try {
    text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    text = new TextDecoder('windows-1252').decode(bytes);
  }
  return text.charCodeAt(0) === 0xfeff ? text.slice(1) : text;
}

// ---------------------------------------------------------------------------
// Parsing

const TEXT_CODES = new Set([1, 3]);

function tokenize(text: string): Pair[] {
  if (text.startsWith('AutoCAD Binary DXF')) {
    throw new DxfError('This is a binary DXF file. Save it as an ASCII DXF from your CAD program and import that instead.');
  }
  const lines = text.split(/\r\n|\r|\n/);
  const pairs: Pair[] = [];
  let i = 0;
  // Skip leading blank lines (some writers add them).
  while (i < lines.length && lines[i].trim() === '') i++;
  for (; i + 1 < lines.length; i += 2) {
    const codeText = lines[i].trim();
    if (codeText === '' && i + 2 >= lines.length) break;
    const code = Number(codeText);
    if (!Number.isInteger(code)) {
      if (pairs.length === 0) throw new DxfError('This file is not an ASCII DXF drawing.');
      throw new DxfError(`The DXF file is damaged near line ${i + 1}.`);
    }
    const raw = lines[i + 1];
    pairs.push([code, TEXT_CODES.has(code) ? raw.replace(/\s+$/, '') : raw.trim()]);
    if (code === 0 && pairs[pairs.length - 1][1] === 'EOF') break;
  }
  if (!pairs.length) throw new DxfError('This file is not an ASCII DXF drawing.');
  return pairs;
}

function finiteNum(v: string, def = 0): number {
  const n = Number(v);
  return Number.isFinite(n) ? n : def;
}

function posSweep(diff: number, period: number): number {
  if (!Number.isFinite(diff)) return period;
  const m = ((diff % period) + period) % period;
  return m <= 1e-12 ? period : m;
}

/** Accessors over one record's pairs. */
class Rec {
  constructor(readonly pairs: Pair[]) {}
  str(code: number, def = ''): string {
    for (const [c, v] of this.pairs) if (c === code) return v;
    return def;
  }
  num(code: number, def = 0): number {
    for (const [c, v] of this.pairs) {
      if (c === code) return finiteNum(v, def);
    }
    return def;
  }
  has(code: number): boolean {
    return this.pairs.some(([c]) => c === code);
  }
  nums(code: number): number[] {
    const out: number[] = [];
    for (const [c, v] of this.pairs) if (c === code) out.push(finiteNum(v, 0));
    return out;
  }
  pt(code: number): P {
    return { x: this.num(code), y: this.num(code + 10) };
  }
  ext(): M2 {
    return ocs(this.num(210, 0), this.num(220, 0), this.num(230, 1));
  }
}

/** Read entity records from pairs[i] until an end marker (ENDSEC/ENDBLK); groups POLYLINE vertices and INSERT attributes. */
function readEntities(pairs: Pair[], start: number, stop: (p: Pair) => boolean): { ents: RawEnt[]; next: number } {
  const ents: RawEnt[] = [];
  let i = start;
  const record = (): Pair[] => {
    const out: Pair[] = [];
    i++;
    while (i < pairs.length && pairs[i][0] !== 0) out.push(pairs[i++]);
    return out;
  };
  while (i < pairs.length && !stop(pairs[i])) {
    const [code, value] = pairs[i];
    if (code !== 0) {
      i++;
      continue;
    }
    const type = value.toUpperCase();
    const ent: RawEnt = { type, pairs: record() };
    if (type === 'POLYLINE' || (type === 'INSERT' && new Rec(ent.pairs).num(66) === 1)) {
      ent.children = [];
      while (i < pairs.length && pairs[i][0] === 0 && pairs[i][1] !== 'SEQEND' && !stop(pairs[i])) {
        const t = pairs[i][1].toUpperCase();
        const child = record();
        if (t === 'VERTEX' || t === 'ATTRIB') ent.children.push(child);
      }
      if (i < pairs.length && pairs[i][0] === 0 && pairs[i][1] === 'SEQEND') record();
    }
    ents.push(ent);
  }
  return { ents, next: i };
}

interface Ctx {
  m: M2;
  /** Layer for entities on layer "0" inside a block (the insert's layer). */
  layer0?: string;
  /** Colour for ByBlock entities (resolved hex). */
  blockColor?: string;
  blockLtype?: string;
  blockLw?: number;
  depth: number;
  stack: string[];
}

export interface ParseOptions {
  /** Stop after this many shapes (default 400 000). */
  maxShapes?: number;
}

export function parseDxf(text: string, opts: ParseOptions = {}): DxfDocument {
  const pairs = tokenize(text);
  const maxShapes = opts.maxShapes ?? 400000;
  const doc: DxfDocument = {
    version: '',
    insunits: 0,
    measurement: 0,
    layers: [],
    ltypes: {},
    shapes: [],
    stats: {},
    skipped: {},
    truncated: false,
    extents: null,
  };
  const layers = new Map<string, DxfLayer>();
  const blocks = new Map<string, Block>();
  let entities: RawEnt[] = [];
  let sawSection = false;

  let i = 0;
  while (i < pairs.length) {
    const [c, v] = pairs[i];
    if (c === 0 && v === 'SECTION') {
      sawSection = true;
      const name = pairs[i + 1]?.[0] === 2 ? pairs[i + 1][1].toUpperCase() : '';
      i += 2;
      if (name === 'HEADER') {
        let varName = '';
        while (i < pairs.length && !(pairs[i][0] === 0 && pairs[i][1] === 'ENDSEC')) {
          const [hc, hv] = pairs[i];
          if (hc === 9) varName = hv.toUpperCase();
          else if (varName === '$ACADVER' && hc === 1) doc.version = hv;
          else if (varName === '$INSUNITS' && hc === 70) doc.insunits = Number(hv) || 0;
          else if (varName === '$MEASUREMENT' && hc === 70) doc.measurement = Number(hv) || 0;
          i++;
        }
      } else if (name === 'TABLES') {
        while (i < pairs.length && !(pairs[i][0] === 0 && pairs[i][1] === 'ENDSEC')) {
          if (pairs[i][0] === 0 && (pairs[i][1] === 'LAYER' || pairs[i][1] === 'LTYPE')) {
            const kind = pairs[i][1];
            const rec: Pair[] = [];
            i++;
            while (i < pairs.length && pairs[i][0] !== 0) rec.push(pairs[i++]);
            const r = new Rec(rec);
            const nm = r.str(2);
            if (!nm) continue;
            if (kind === 'LAYER') {
              const aciRaw = r.num(62, 7);
              const tc = r.has(420) ? r.num(420) : null;
              const aci = Math.abs(aciRaw) || 7;
              const lwRaw = r.num(370, -3);
              layers.set(nm, {
                name: nm,
                aci: tc !== null ? 0 : aci,
                color: tc !== null ? hexOf(tc) : aciHex(aci),
                on: aciRaw >= 0,
                frozen: (r.num(70) & 1) === 1,
                ltype: r.str(6, 'Continuous'),
                lw: lwRaw >= 0 ? lwRaw : undefined,
              });
            } else {
              doc.ltypes[nm.toUpperCase()] = r.nums(49);
            }
            continue;
          }
          i++;
        }
      } else if (name === 'BLOCKS') {
        while (i < pairs.length && !(pairs[i][0] === 0 && pairs[i][1] === 'ENDSEC')) {
          if (pairs[i][0] === 0 && pairs[i][1] === 'BLOCK') {
            const head: Pair[] = [];
            i++;
            while (i < pairs.length && pairs[i][0] !== 0) head.push(pairs[i++]);
            const r = new Rec(head);
            const res = readEntities(pairs, i, (p) => p[0] === 0 && (p[1] === 'ENDBLK' || p[1] === 'ENDSEC'));
            i = res.next;
            if (pairs[i]?.[1] === 'ENDBLK') {
              i++;
              while (i < pairs.length && pairs[i][0] !== 0) i++;
            }
            const bname = r.str(2) || r.str(3);
            // External references (flag 4) have no geometry here.
            if (bname && (r.num(70) & 4) === 0) blocks.set(bname.toUpperCase(), { name: bname, base: r.pt(10), ents: res.ents });
            continue;
          }
          i++;
        }
      } else if (name === 'ENTITIES') {
        const res = readEntities(pairs, i, (p) => p[0] === 0 && p[1] === 'ENDSEC');
        entities = res.ents;
        i = res.next;
      } else {
        while (i < pairs.length && !(pairs[i][0] === 0 && pairs[i][1] === 'ENDSEC')) i++;
      }
      i++;
      continue;
    }
    if (c === 0 && v === 'EOF') break;
    i++;
  }
  if (!sawSection) {
    // R12 "entities only" files without SECTION markers are not valid DXF.
    throw new DxfError('This file is not an ASCII DXF drawing.');
  }

  for (const e of entities) doc.stats[e.type] = (doc.stats[e.type] ?? 0) + 1;

  const layerOf = (name: string): DxfLayer => {
    let l = layers.get(name);
    if (!l) {
      l = { name, aci: 7, color: aciHex(7), on: true, frozen: false, ltype: 'Continuous' };
      layers.set(name, l);
    }
    return l;
  };
  layerOf('0');

  const skip = (type: string): void => {
    doc.skipped[type] = (doc.skipped[type] ?? 0) + 1;
  };

  const out = doc.shapes;
  const emit = (s: DxfShape): void => {
    if (out.length >= maxShapes) {
      doc.truncated = true;
      return;
    }
    out.push(s);
  };

  /** Common style of an entity in a context. */
  const styleOf = (r: Rec, ctx: Ctx): ShapeStyle => {
    let layer = r.str(8, '0') || '0';
    if (layer === '0' && ctx.layer0) layer = ctx.layer0;
    const L = layerOf(layer);
    let color: string | null = null;
    if (r.has(420)) color = hexOf(r.num(420));
    else if (r.has(62)) {
      const n = r.num(62);
      if (n === 0) color = ctx.blockColor ?? L.color;
      else if (n !== 256) color = aciHex(Math.abs(n));
    }
    const s: ShapeStyle = { layer, color };
    const lt = r.str(6, '').toUpperCase();
    if (lt === 'BYBLOCK') {
      if (ctx.blockLtype) s.ltype = ctx.blockLtype;
    } else if (lt && lt !== 'BYLAYER') s.ltype = lt;
    const lw = r.num(370, -1);
    if (lw === -2) {
      if (ctx.blockLw !== undefined) s.lw = ctx.blockLw;
    } else if (lw >= 0) s.lw = lw;
    return s;
  };

  const circleOut = (st: ShapeStyle, c: P, r: number, m: M2, fill?: boolean): void => {
    const s = similarityScale(m);
    if (s !== null) {
      emit({ ...st, kind: 'circle', c: ap(m, c), r: r * s, ...(fill ? { fill } : {}) });
      return;
    }
    const pts: P[] = [];
    for (let k = 0; k < 72; k++) pts.push(ap(m, { x: c.x + Math.cos((k / 72) * Math.PI * 2) * r, y: c.y + Math.sin((k / 72) * Math.PI * 2) * r }));
    emit({ ...st, kind: 'polyline', pts, closed: true, ...(fill ? { fill } : {}) });
  };

  /** Arc from start to end (degrees, CCW) in local coordinates. */
  const arcOut = (st: ShapeStyle, c: P, r: number, start: number, end: number, m: M2): void => {
    const s = similarityScale(m);
    const toRad = Math.PI / 180;
    if (s !== null) {
      const cc = ap(m, c);
      const ps = ap(m, { x: c.x + Math.cos(start * toRad) * r, y: c.y + Math.sin(start * toRad) * r });
      const pe = ap(m, { x: c.x + Math.cos(end * toRad) * r, y: c.y + Math.sin(end * toRad) * r });
      let a0 = (Math.atan2(ps.y - cc.y, ps.x - cc.x) * 180) / Math.PI;
      let a1 = (Math.atan2(pe.y - cc.y, pe.x - cc.x) * 180) / Math.PI;
      if (det(m) < 0) [a0, a1] = [a1, a0];
      emit({ ...st, kind: 'arc', c: cc, r: r * s, start: norm360(a0), end: norm360(a1) });
      return;
    }
    const sweep = posSweep(end - start, 360);
    const n = Math.max(4, Math.min(360, Math.ceil(sweep / 5)));
    const pts: P[] = [];
    for (let k = 0; k <= n; k++) {
      const a = (start + (sweep * k) / n) * toRad;
      pts.push(ap(m, { x: c.x + Math.cos(a) * r, y: c.y + Math.sin(a) * r }));
    }
    emit({ ...st, kind: 'polyline', pts, closed: false });
  };

  const polyOut = (st: ShapeStyle, pts: P[], bulges: number[] | null, closed: boolean, m: M2, extra: { fill?: boolean } = {}): void => {
    if (pts.length < 2 && !(pts.length === 1 && closed)) return;
    const hasBulge = !!bulges && bulges.some((b) => Math.abs(b) > 1e-9);
    if (hasBulge && similarityScale(m) === null) {
      // A distorting transform: approximate the arcs, then transform.
      const flat: P[] = [pts[0]];
      const n = closed ? pts.length : pts.length - 1;
      for (let k = 0; k < n; k++) flat.push(...bulgePoints(pts[k], pts[(k + 1) % pts.length], bulges![k] ?? 0));
      if (closed) flat.pop();
      emit({ ...st, kind: 'polyline', pts: flat.map((p) => ap(m, p)), closed, ...extra });
      return;
    }
    const shape: DxfShape = { ...st, kind: 'polyline', pts: pts.map((p) => ap(m, p)), closed, ...extra };
    if (hasBulge) shape.bulges = bulges!.map((b) => (det(m) < 0 ? -b : b));
    emit(shape);
  };

  const textOut = (st: ShapeStyle, at: P, height: number, rotation: number, text: string, halign: 'left' | 'center' | 'right', valign: 'baseline' | 'bottom' | 'middle' | 'top', m: M2): void => {
    if (!text.trim()) return;
    const r = (rotation * Math.PI) / 180;
    const dir = apv(m, { x: Math.cos(r), y: Math.sin(r) });
    const up = apv(m, { x: -Math.sin(r), y: Math.cos(r) });
    const h = height * (Math.hypot(up.x, up.y) || 1);
    emit({ ...st, kind: 'text', at: ap(m, at), height: h > 0 ? h : 1, rotation: norm360((Math.atan2(dir.y, dir.x) * 180) / Math.PI), text, halign, valign });
  };

  const textEnt = (r: Rec, st: ShapeStyle, m: M2): void => {
    const h72 = r.num(72);
    const v73 = r.num(73);
    const useAlign = (h72 !== 0 || v73 !== 0) && h72 !== 3 && h72 !== 5 && r.has(11);
    const at = useAlign ? r.pt(11) : r.pt(10);
    const halign = h72 === 1 || h72 === 4 ? 'center' : h72 === 2 ? 'right' : 'left';
    const valign = h72 === 4 ? 'middle' : v73 === 1 ? 'bottom' : v73 === 2 ? 'middle' : v73 === 3 ? 'top' : 'baseline';
    textOut(st, at, r.num(40, 1), r.num(50), decodeTextValue(r.str(1)), halign, valign, mul(m, r.ext()));
  };

  let visits = 0;
  const maxVisits = Math.max(maxShapes * 8, 200_000);
  const expand = (ents: RawEnt[], ctx: Ctx): void => {
    for (const ent of ents) {
      if (out.length >= maxShapes || ++visits > maxVisits) {
        doc.truncated = true;
        return;
      }
      try {
        expandOne(ent, ctx);
      } catch {
        skip(ent.type);
      }
    }
  };

  /** Attach elevations to the shape just emitted (model space only, as Chief ignores them in blocks). */
  const elevate = (from: number, ctx: Ctx, z: number[] | null): void => {
    if (ctx.depth !== 0 || !z || !z.some((v) => v !== 0 && Number.isFinite(v)) || out.length !== from + 1) return;
    const s = out[from];
    if (s.kind === 'line' || s.kind === 'polyline' || s.kind === 'point') s.z = z;
  };
  /** True when an entity's extrusion is +Z (its elevation is a height). */
  const upright = (r: Rec): boolean => r.num(230, 1) > 0 && Math.abs(r.num(210, 0)) < 1e-9 && Math.abs(r.num(220, 0)) < 1e-9;

  const expandOne = (ent: RawEnt, ctx: Ctx): void => {
    const r = new Rec(ent.pairs);
    if (ctx.depth === 0 && r.num(67) === 1) {
      skip(`${ent.type} (paper space)`);
      return;
    }
    if (r.num(60) === 1) return; // invisible
    const st = styleOf(r, ctx);
    const m = ctx.m;
    const first = out.length;
    switch (ent.type) {
      case 'LINE':
        emit({ ...st, kind: 'line', a: ap(m, { x: r.num(10), y: r.num(20) }), b: ap(m, { x: r.num(11), y: r.num(21) }) });
        elevate(first, ctx, [r.num(30), r.num(31)]);
        return;
      case 'POINT':
        emit({ ...st, kind: 'point', at: ap(m, r.pt(10)) });
        elevate(first, ctx, [r.num(30)]);
        return;
      case 'CIRCLE':
        circleOut(st, r.pt(10), r.num(40), mul(m, r.ext()));
        return;
      case 'ARC':
        arcOut(st, r.pt(10), r.num(40), r.num(50), r.num(51), mul(m, r.ext()));
        return;
      case 'LWPOLYLINE': {
        const pts: P[] = [];
        const bulges: number[] = [];
        for (const [c, v] of ent.pairs) {
          if (c === 10) {
            pts.push({ x: Number(v) || 0, y: 0 });
            bulges.push(0);
          } else if (c === 20 && pts.length) pts[pts.length - 1].y = Number(v) || 0;
          else if (c === 42 && pts.length) bulges[bulges.length - 1] = Number(v) || 0;
        }
        polyOut(st, dedupe(pts, bulges), bulges, (r.num(70) & 1) === 1, mul(m, r.ext()));
        if (upright(r)) elevate(first, ctx, [r.num(38)]);
        return;
      }
      case 'POLYLINE': {
        const flags = r.num(70);
        if (flags & 16 || flags & 64) {
          polyMesh(ent, st, m, flags);
          return;
        }
        const is3d = (flags & 8) !== 0;
        const pts: P[] = [];
        const bulges: number[] = [];
        const zs: number[] = [];
        for (const vp of ent.children ?? []) {
          const vr = new Rec(vp);
          if (vr.num(70) & 16) continue; // spline frame control point
          pts.push(vr.pt(10));
          bulges.push(is3d ? 0 : vr.num(42));
          zs.push(vr.num(30));
        }
        if (is3d) {
          // Keep the elevations of the points dedupe() keeps.
          for (let k = pts.length - 1; k > 0; k--) if (samePt(pts[k], pts[k - 1])) zs.splice(k, 1);
        }
        polyOut(st, dedupe(pts, bulges), bulges, (flags & 1) === 1, is3d ? m : mul(m, r.ext()));
        if (is3d) elevate(first, ctx, zs);
        else if (upright(r)) elevate(first, ctx, [r.num(30)]);
        return;
      }
      case 'ELLIPSE': {
        const c = r.pt(10);
        const maj = r.pt(11);
        const ratio = r.num(40, 1);
        let p0 = r.num(41, 0);
        let p1 = r.num(42, Math.PI * 2);
        const nz = r.num(230, 1);
        const min = nz >= 0 ? { x: -maj.y * ratio, y: maj.x * ratio } : { x: maj.y * ratio, y: -maj.x * ratio };
        const sweep = posSweep(p1 - p0, Math.PI * 2);
        const full = sweep >= Math.PI * 2 - 1e-6;
        if (full) {
          p0 = 0;
          p1 = Math.PI * 2;
        } else {
          p1 = p0 + sweep;
        }
        const n = Math.max(8, Math.min(360, Math.ceil(((p1 - p0) / (Math.PI * 2)) * 72)));
        const pts: P[] = [];
        for (let k = 0; k <= n; k++) {
          if (full && k === n) break;
          const t = p0 + ((p1 - p0) * k) / n;
          pts.push(ap(m, { x: c.x + Math.cos(t) * maj.x + Math.sin(t) * min.x, y: c.y + Math.cos(t) * maj.y + Math.sin(t) * min.y }));
        }
        emit({ ...st, kind: 'polyline', pts, closed: full });
        return;
      }
      case 'SPLINE': {
        const pts = splinePoints(ent.pairs, r);
        if (pts.length >= 2) emit({ ...st, kind: 'polyline', pts: pts.map((p) => ap(m, p)), closed: (r.num(70) & 1) === 1 });
        return;
      }
      case 'TEXT':
      case 'ATTRIB':
        if (ent.type === 'ATTRIB' && r.num(70) & 1) return;
        textEnt(r, st, m);
        return;
      case 'MTEXT': {
        let raw = '';
        for (const [c, v] of ent.pairs) if (c === 3) raw += v;
        raw += r.str(1);
        let text = stripMText(raw);
        const h = r.num(40, 1);
        const width = r.num(41, 0);
        if (width > 0 && h > 0) text = wrap(text, Math.floor(width / (h * 0.62)));
        const attach = Math.min(9, Math.max(1, r.num(71, 1)));
        const col = (attach - 1) % 3;
        const row = Math.floor((attach - 1) / 3);
        let rot = r.num(50, 0);
        if (r.has(11)) rot = (Math.atan2(r.num(21), r.num(11)) * 180) / Math.PI;
        textOut(st, r.pt(10), h, rot, text, col === 0 ? 'left' : col === 1 ? 'center' : 'right', row === 0 ? 'top' : row === 1 ? 'middle' : 'bottom', m);
        return;
      }
      case 'SOLID':
      case 'TRACE': {
        const q = [r.pt(10), r.pt(11), r.pt(13), r.pt(12)];
        if (!r.has(13) || samePt(q[2], q[3])) q.splice(2, 1);
        polyOut(st, q, null, true, mul(m, r.ext()), { fill: true });
        return;
      }
      case '3DFACE': {
        const q = [r.pt(10), r.pt(11), r.pt(12), r.pt(13)];
        if (samePt(q[2], q[3])) q.pop();
        polyOut(st, q, null, true, m);
        return;
      }
      case 'LEADER': {
        const pts: P[] = [];
        for (const [c, v] of ent.pairs) {
          if (c === 10) pts.push({ x: finiteNum(v), y: 0 });
          else if (c === 20 && pts.length) pts[pts.length - 1].y = finiteNum(v);
        }
        polyOut(st, pts, null, false, m);
        return;
      }
      case 'HATCH':
        hatch(ent, r, st, m);
        return;
      case 'INSERT':
      case 'DIMENSION': {
        const name = r.str(2).toUpperCase();
        const block = blocks.get(name);
        if (!block || ctx.depth >= 16 || ctx.stack.includes(name)) {
          if (!block) skip(ent.type === 'DIMENSION' ? 'DIMENSION (no block)' : `INSERT (missing block)`);
          if (ent.type === 'INSERT') for (const a of ent.children ?? []) textEntChild(a, ctx);
          return;
        }
        const childCtx = (mm: M2): Ctx => ({
          m: mm,
          layer0: st.layer,
          blockColor: st.color ?? layerOf(st.layer).color,
          blockLtype: st.ltype,
          blockLw: st.lw,
          depth: ctx.depth + 1,
          stack: [...ctx.stack, name],
        });
        if (ent.type === 'DIMENSION') {
          expand(block.ents, childCtx(m));
          return;
        }
        const ins = r.pt(10);
        const sx = r.num(41, 1) || 1;
        const sy = r.num(42, 1) || 1;
        const rot = r.num(50, 0);
        const cols = Math.max(1, Math.min(100, r.num(70, 1) || 1));
        const rows = Math.max(1, Math.min(100, r.num(71, 1) || 1));
        const cs = r.num(44, 0);
        const rs = r.num(45, 0);
        const base = mul(r.ext(), mul(translate(ins.x, ins.y), rotate(rot)));
        for (let row = 0; row < rows; row++) {
          for (let col = 0; col < cols; col++) {
            const local = mul(translate(col * cs, row * rs), mul(scaling(sx, sy), translate(-block.base.x, -block.base.y)));
            expand(block.ents, childCtx(mul(m, mul(base, local))));
          }
        }
        for (const a of ent.children ?? []) textEntChild(a, ctx);
        return;
      }
      default:
        skip(ent.type);
    }
  };

  const textEntChild = (pairsOf: Pair[], ctx: Ctx): void => {
    const r = new Rec(pairsOf);
    if (r.num(70) & 1) return;
    textEnt(r, styleOf(r, ctx), ctx.m);
  };

  /** Polygon and polyface meshes: their edges as lines (no faces). */
  const polyMesh = (ent: RawEnt, st: ShapeStyle, m: M2, flags: number): void => {
    const verts: P[] = [];
    const faces: number[][] = [];
    for (const vp of ent.children ?? []) {
      const vr = new Rec(vp);
      const vf = vr.num(70);
      if (flags & 64 && vf & 128 && !(vf & 64)) {
        faces.push([71, 72, 73, 74].map((c) => vr.num(c)).filter((n) => n !== 0));
      } else verts.push(vr.pt(10));
    }
    if (flags & 64) {
      for (const f of faces) {
        const pts = f.map((k) => verts[Math.abs(k) - 1]).filter(Boolean);
        if (pts.length >= 2) polyOut(st, pts, null, true, m);
      }
      return;
    }
    // Polygon mesh: M x N grid of vertices.
    if (!verts.length) return;
    const rec = new Rec(ent.pairs);
    const M = Math.min(verts.length, Math.max(1, Math.floor(rec.num(71, 1))));
    const N = Math.min(verts.length, Math.max(1, Math.floor(rec.num(72, 1))));
    const maxRows = Math.min(M, Math.ceil(verts.length / N));
    for (let a = 0; a < maxRows; a++) {
      const row = verts.slice(a * N, a * N + N);
      if (row.length >= 2) polyOut(st, row, null, (flags & 32) !== 0, m);
    }
    for (let b = 0; b < N; b++) {
      const col: P[] = [];
      for (let a = 0; a < maxRows; a++) {
        const v = verts[a * N + b];
        if (v) col.push(v);
      }
      if (col.length >= 2) polyOut(st, col, null, (flags & 1) !== 0, m);
    }
  };

  const hatch = (ent: RawEnt, r: Rec, st: ShapeStyle, m0: M2): void => {
    const m = mul(m0, r.ext());
    const p = ent.pairs;
    let k = 0;
    const at = (code: number): boolean => k < p.length && p[k][0] === code;
    const take = (code: number, def = 0): number => {
      if (at(code)) return finiteNum(p[k++][1], def);
      return def;
    };
    const skipTo = (code: number): boolean => {
      while (k < p.length && p[k][0] !== code) k++;
      return k < p.length;
    };
    const name = r.str(2).toUpperCase();
    const solid = r.num(70) === 1 || name === 'SOLID';
    if (!skipTo(91)) return;
    const nPaths = Math.max(0, Math.min(p.length - k, Math.floor(take(91))));
    const loops: P[][] = [];
    for (let path = 0; path < nPaths && k < p.length; path++) {
      if (!skipTo(92)) break;
      const flags = take(92);
      const loop: P[] = [];
      if (flags & 2) {
        const hasBulge = take(72) !== 0;
        take(73);
        const n = Math.max(0, Math.min(p.length - k, Math.floor(take(93))));
        const verts: P[] = [];
        const bulges: number[] = [];
        for (let v = 0; v < n && at(10); v++) {
          const x = take(10);
          const y = take(20);
          verts.push({ x, y });
          bulges.push(hasBulge && at(42) ? take(42) : 0);
        }
        for (let v = 0; v < verts.length; v++) {
          if (v === 0) loop.push(verts[0]);
          const nxt = verts[(v + 1) % verts.length];
          if (v === verts.length - 1 && samePt(nxt, verts[0]) && Math.abs(bulges[v]) < 1e-9) break;
          loop.push(...bulgePoints(verts[v], nxt, bulges[v]));
        }
        if (loop.length > 1 && samePt(loop[0], loop[loop.length - 1])) loop.pop();
      } else {
        const nEdges = Math.max(0, Math.min(p.length - k, Math.floor(take(93))));
        for (let e = 0; e < nEdges && k < p.length; e++) {
          if (!at(72)) break;
          const type = take(72);
          const seg: P[] = [];
          if (type === 1) {
            const a = { x: take(10), y: take(20) };
            const b = { x: take(11), y: take(21) };
            seg.push(a, b);
          } else if (type === 2) {
            const c = { x: take(10), y: take(20) };
            const rad = take(40);
            let s = take(50);
            let en = take(51);
            const ccw = take(73, 1) !== 0;
            if (!ccw) {
              s = 360 - s;
              en = 360 - en;
            }
            const sweep = Math.min(360, posSweep(ccw ? en - s : s - en, 360));
            const n = Math.max(4, Math.min(360, Math.ceil(sweep / 6)));
            for (let q = 0; q <= n; q++) {
              const a = ((s + (ccw ? 1 : -1) * (sweep * q) / n) * Math.PI) / 180;
              seg.push({ x: c.x + Math.cos(a) * rad, y: c.y + Math.sin(a) * rad });
            }
          } else if (type === 3) {
            const c = { x: take(10), y: take(20) };
            const maj = { x: take(11), y: take(21) };
            const ratio = take(40, 1);
            let s = take(50);
            let en = take(51);
            const ccw = take(73, 1) !== 0;
            if (!ccw) {
              s = 360 - s;
              en = 360 - en;
            }
            const sweep = Math.min(360, posSweep(ccw ? en - s : s - en, 360));
            const min = { x: -maj.y * ratio, y: maj.x * ratio };
            const n = Math.max(6, Math.min(360, Math.ceil(sweep / 6)));
            for (let q = 0; q <= n; q++) {
              const t = ((s + (ccw ? 1 : -1) * (sweep * q) / n) * Math.PI) / 180;
              seg.push({ x: c.x + Math.cos(t) * maj.x + Math.sin(t) * min.x, y: c.y + Math.cos(t) * maj.y + Math.sin(t) * min.y });
            }
          } else if (type === 4) {
            const degree = take(94, 3);
            const rational = take(73) !== 0;
            take(74);
            const nk = Math.max(0, Math.min(p.length - k, Math.floor(take(95))));
            const nc = Math.max(0, Math.min(p.length - k, Math.floor(take(96))));
            const knots: number[] = [];
            for (let q = 0; q < nk && at(40); q++) knots.push(take(40));
            const ctrl: P[] = [];
            const weights: number[] = [];
            for (let q = 0; q < nc && at(10); q++) {
              ctrl.push({ x: take(10), y: take(20) });
              weights.push(rational && at(42) ? take(42) : 1);
            }
            if (at(97) && p[k + 1]?.[0] === 11) {
              const nf = Math.max(0, Math.min(p.length - k, Math.floor(take(97))));
              for (let q = 0; q < nf && at(11); q++) {
                take(11);
                take(21);
              }
              if (at(12)) {
                take(12);
                take(22);
              }
              if (at(13)) {
                take(13);
                take(23);
              }
            }
            seg.push(...nurbs(degree, ctrl, knots, weights, Math.min(256, Math.max(16, ctrl.length * 8))));
          } else break;
          for (const q of seg) if (!loop.length || !samePt(loop[loop.length - 1], q)) loop.push(q);
        }
        if (loop.length > 1 && samePt(loop[0], loop[loop.length - 1])) loop.pop();
      }
      // Source boundary objects.
      if (at(97)) {
        const ns = Math.max(0, Math.min(p.length - k, Math.floor(take(97))));
        for (let q = 0; q < ns && at(330); q++) k++;
      }
      if (loop.length >= 3) loops.push(loop.map((q) => ap(m, q)));
    }
    if (!loops.length) return;
    let pattern: { angle: number; spacing: number } | undefined;
    if (!solid) {
      const lines = new Rec(p.slice(k));
      const a = lines.num(53, lines.num(52, 45));
      const dx = lines.num(45, 0);
      const dy = lines.num(46, 0);
      const rad = (a * Math.PI) / 180;
      let spacing = Math.abs(-Math.sin(rad) * dx + Math.cos(rad) * dy);
      if (!(spacing > 0)) spacing = Math.max(lines.num(41, 1), 1e-6);
      // Into world terms.
      const dir = apv(m, { x: Math.cos(rad), y: Math.sin(rad) });
      const sc = Math.sqrt(Math.abs(det(m))) || 1;
      pattern = { angle: norm360((Math.atan2(dir.y, dir.x) * 180) / Math.PI), spacing: spacing * sc };
      if (lines.num(450) === 1) pattern = undefined; // gradient fill: show as solid
    }
    // Outer loops (even nesting depth, including islands inside holes) get their direct holes bridged in.
    const info = loops.map((pts) => {
      let minX = Infinity;
      let minY = Infinity;
      let maxX = -Infinity;
      let maxY = -Infinity;
      for (const q of pts) {
        if (q.x < minX) minX = q.x;
        if (q.y < minY) minY = q.y;
        if (q.x > maxX) maxX = q.x;
        if (q.y > maxY) maxY = q.y;
      }
      return { pts, absArea: Math.abs(area(pts)), minX, minY, maxX, maxY };
    });
    const depth = new Int32Array(info.length);
    const parent = new Int32Array(info.length).fill(-1);
    for (let i = 0; i < info.length; i++) {
      const a = info[i];
      const probe = a.pts[0];
      let bestParent = -1;
      let bestArea = Infinity;
      let d = 0;
      for (let j = 0; j < info.length; j++) {
        if (i === j) continue;
        const b = info[j];
        if (b.absArea <= a.absArea) continue;
        if (probe.x < b.minX || probe.x > b.maxX || probe.y < b.minY || probe.y > b.maxY) continue;
        if (!pointIn(probe, b.pts)) continue;
        d++;
        if (b.absArea < bestArea) {
          bestArea = b.absArea;
          bestParent = j;
        }
      }
      depth[i] = d;
      parent[i] = bestParent;
    }
    const holesByOuter = new Map<number, P[][]>();
    for (let i = 0; i < info.length; i++) {
      if (depth[i] % 2 === 1 && parent[i] >= 0) {
        let list = holesByOuter.get(parent[i]);
        if (!list) holesByOuter.set(parent[i], (list = []));
        list.push(info[i].pts);
      }
    }
    for (let i = 0; i < info.length; i++) {
      if (depth[i] % 2 !== 0) continue;
      const holes = holesByOuter.get(i);
      const pts = holes?.length ? keyhole(info[i].pts, holes) : info[i].pts;
      emit({ ...st, kind: 'polyline', pts, closed: true, ...(pattern ? { hatch: pattern } : { fill: true }) });
    }
  };

  expand(entities, { m: I2, depth: 0, stack: [] });

  doc.layers = [...layers.values()];
  doc.extents = extentsOf(doc.shapes);
  return doc;
}

// ---------------------------------------------------------------------------
// Helpers

const ACI_HEX: string[] = ACI_TABLE.map((c) => rgbToHex(c[0], c[1], c[2]));

function aciHex(aci: number): string {
  if (aci === 7) return FOREGROUND;
  return ACI_HEX[aci] ?? FOREGROUND;
}

function hexOf(n: number): string {
  return `#${((n >>> 0) & 0xffffff).toString(16).padStart(6, '0')}`;
}

function norm360(a: number): number {
  const r = ((a % 360) + 360) % 360;
  return Math.abs(r - 360) < 1e-9 ? 0 : r;
}

function samePt(a: P, b: P): boolean {
  return Math.abs(a.x - b.x) < 1e-9 && Math.abs(a.y - b.y) < 1e-9;
}

/** Drop consecutive duplicate vertices (keeping bulges aligned). */
function dedupe(pts: P[], bulges: number[]): P[] {
  for (let k = pts.length - 1; k > 0; k--) {
    if (samePt(pts[k], pts[k - 1])) {
      pts.splice(k, 1);
      bulges.splice(k - 1, 1);
    }
  }
  return pts;
}

function area(poly: P[]): number {
  let s = 0;
  for (let k = 0; k < poly.length; k++) {
    const a = poly[k];
    const b = poly[(k + 1) % poly.length];
    s += a.x * b.y - b.x * a.y;
  }
  return s / 2;
}

function pointIn(p: P, poly: P[]): boolean {
  let inside = false;
  for (let k = 0, j = poly.length - 1; k < poly.length; j = k++) {
    const a = poly[k];
    const b = poly[j];
    if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}

/** One polygon from an outer loop and holes, joined by zero-width bridges (fills correctly). */
export function keyhole(outer: P[], holes: P[][]): P[] {
  const ccw = (l: P[]): P[] => (area(l) >= 0 ? l : [...l].reverse());
  let poly = ccw(outer);
  for (const h of holes) {
    const hole = [...ccw(h)].reverse(); // opposite winding
    // Bridge from the closest outer vertex to the hole's first vertex.
    let best = 0;
    let bestD = Infinity;
    for (let k = 0; k < poly.length; k++) {
      const d = Math.hypot(poly[k].x - hole[0].x, poly[k].y - hole[0].y);
      if (d < bestD) {
        bestD = d;
        best = k;
      }
    }
    poly = [...poly.slice(0, best + 1), ...hole, hole[0], ...poly.slice(best)];
  }
  return poly;
}

/** Evaluate a (rational) B-spline with de Boor's algorithm at n+1 samples. */
export function nurbs(degree: number, ctrl: P[], knots: number[], weights: number[], n: number): P[] {
  const p = Math.max(1, Math.round(degree));
  if (ctrl.length < p + 1 || knots.length !== ctrl.length + p + 1) return ctrl.slice();
  const t0 = knots[p];
  const t1 = knots[ctrl.length];
  if (!(t1 > t0)) return ctrl.slice();
  const out: P[] = [];
  for (let s = 0; s <= n; s++) {
    const t = s === n ? t1 - 1e-10 * (t1 - t0) : t0 + ((t1 - t0) * s) / n;
    let k = p;
    while (k < ctrl.length - 1 && knots[k + 1] <= t) k++;
    const d: { x: number; y: number; w: number }[] = [];
    for (let j = 0; j <= p; j++) {
      const c = ctrl[k - p + j];
      const w = weights[k - p + j] ?? 1;
      d.push({ x: c.x * w, y: c.y * w, w });
    }
    for (let r = 1; r <= p; r++) {
      for (let j = p; j >= r; j--) {
        const i = k - p + j;
        const den = knots[i + p - r + 1] - knots[i];
        const a = den === 0 ? 0 : (t - knots[i]) / den;
        d[j] = { x: (1 - a) * d[j - 1].x + a * d[j].x, y: (1 - a) * d[j - 1].y + a * d[j].y, w: (1 - a) * d[j - 1].w + a * d[j].w };
      }
    }
    const q = d[p];
    out.push({ x: q.x / (q.w || 1), y: q.y / (q.w || 1) });
  }
  return out;
}

function splinePoints(pairs: Pair[], r: Rec): P[] {
  const degree = r.num(71, 3);
  const knots = r.nums(40);
  const weights = r.nums(41);
  const ctrl: P[] = [];
  const fit: P[] = [];
  for (const [c, v] of pairs) {
    if (c === 10) ctrl.push({ x: Number(v) || 0, y: 0 });
    else if (c === 20 && ctrl.length) ctrl[ctrl.length - 1].y = Number(v) || 0;
    else if (c === 11) fit.push({ x: Number(v) || 0, y: 0 });
    else if (c === 21 && fit.length) fit[fit.length - 1].y = Number(v) || 0;
  }
  if (ctrl.length >= degree + 1 && knots.length === ctrl.length + degree + 1) {
    return nurbs(degree, ctrl, knots, weights.length === ctrl.length ? weights : [], Math.min(512, Math.max(16, ctrl.length * 8)));
  }
  if (fit.length >= 2) return catmullRom(fit, 8);
  return ctrl;
}

/** A smooth curve through points (Catmull-Rom), for fit-point splines. */
function catmullRom(pts: P[], perSeg: number): P[] {
  if (pts.length < 3) return pts.slice();
  const out: P[] = [pts[0]];
  for (let k = 0; k + 1 < pts.length; k++) {
    const p0 = pts[Math.max(0, k - 1)];
    const p1 = pts[k];
    const p2 = pts[k + 1];
    const p3 = pts[Math.min(pts.length - 1, k + 2)];
    for (let s = 1; s <= perSeg; s++) {
      const t = s / perSeg;
      const t2 = t * t;
      const t3 = t2 * t;
      out.push({
        x: 0.5 * (2 * p1.x + (-p0.x + p2.x) * t + (2 * p0.x - 5 * p1.x + 4 * p2.x - p3.x) * t2 + (-p0.x + 3 * p1.x - 3 * p2.x + p3.x) * t3),
        y: 0.5 * (2 * p1.y + (-p0.y + p2.y) * t + (2 * p0.y - 5 * p1.y + 4 * p2.y - p3.y) * t2 + (-p0.y + 3 * p1.y - 3 * p2.y + p3.y) * t3),
      });
    }
  }
  return out;
}

function extentsOf(shapes: DxfShape[]): DxfDocument['extents'] {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const add = (x: number, y: number): void => {
    if (!Number.isFinite(x) || !Number.isFinite(y)) return;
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

/** End points of a CCW arc (degrees) plus the quadrant points it passes, for extents. */
export function arcExtremes(c: P, r: number, start: number, end: number): P[] {
  if (!Number.isFinite(c.x) || !Number.isFinite(c.y) || !Number.isFinite(r) || !Number.isFinite(start) || !Number.isFinite(end)) return [c];
  const at = (deg: number): P => ({ x: c.x + Math.cos((deg * Math.PI) / 180) * r, y: c.y + Math.sin((deg * Math.PI) / 180) * r });
  const sweep = posSweep(end - start, 360);
  const out = [at(start), at(start + sweep)];
  for (let q = Math.ceil(start / 90) * 90; q < start + sweep; q += 90) out.push(at(q));
  return out;
}
