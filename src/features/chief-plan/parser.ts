// Pure binary parser for Chief Architect .plan files (X11 through X17+).
// No DOM, no Node Buffer: operates directly on Uint8Array / DataView.
//
// File layout observed across Chief Architect versions 2814 (X11) to 3810 (X17):
//   0..1   0x01 0xCA magic
//   2..5   uint32 LE file version (e.g. 2814, 2994, 3418, 3589, 3810)
//   6..9   uint32 LE embedded PNG thumbnail length
//   10..   PNG thumbnail bytes, followed by 17 metadata key/value pairs
//          (plaintext in X11..X15, encrypted in X17) and a sequential tree of
//          length-framed object records:
//            0xCD 0xAB  uint16 typeId  uint32 size  payload[size - 4]
//          Shared objects are preceded by their uint64 (u32 id + 0) serialization
//          object ID on first occurrence; later references store that uint32 ID.

export interface ChiefChunk {
  off: number;
  type: number;
  size: number;
  end: number;
  children: ChiefChunk[];
}

export interface ChiefWallType {
  objId: number;
  name: string;
  thickness: number;
  layerCount: number;
  layers?: number[];
}

export interface ChiefOpening {
  kind: 'door' | 'window';
  /** Distance from wall start (x1, y1) to opening center, inches. */
  offset: number;
  width: number;
  height: number;
  /** Height of opening top above finished floor, inches. */
  top: number;
  /** Number of mulled sub-units (1 for regular opening, 2+ for mulled unit). */
  mulledCount: number;
  hingeAtB?: boolean;
  swingRight?: boolean;
  openAngle?: number;
  openPct?: number;
  /** Descriptive strings extracted from the record for style classification. */
  labels: string[];
}

export interface ChiefWall {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  dx: number;
  dy: number;
  length: number;
  wallTypeName?: string;
  layers?: number[];
  thickness?: number;
  openings: ChiefOpening[];
}

export interface ChiefRoom {
  name: string;
  x: number;
  y: number;
  width?: number;
  depth?: number;
  ceilingHeight?: number;
}

export interface ChiefTextLabel {
  text: string;
  x: number;
  y: number;
  roomLabel?: boolean;
  width?: number;
  height?: number;
}

type Point = { x: number; y: number };
export interface ChiefDimension {
  points: Point[];
  direction: Point;
  offset: number;
}

export interface ChiefLine {
  points: Point[];
  closed: boolean;
  arrow?: boolean;
  picture?: Uint8Array;
}

export interface ChiefBoxObject {
  kind: 'cabinet' | 'fixture';
  /** Back-center position in Chief coordinates (Y-up, inches). */
  x: number;
  y: number;
  /** Outward front-facing unit vector in Chief coordinates. */
  dirX: number;
  dirY: number;
  width: number;
  depth: number;
  height: number;
  /** Height of object top above finished floor, inches. */
  top: number;
  labels: string[];
}

export interface ChiefElectrical {
  x: number;
  y: number;
  labels: string[];
}

export interface ChiefFloor {
  index: number;
  roofs: ChiefRoof[];
  stairs: ChiefStair[];
  elevation?: number;
  ceilingHeight?: number;
  baseMolding?: { height: number; width: number };
  dimensions: ChiefDimension[];
  lines: ChiefLine[];
  notes: ChiefTextLabel[];
  walls: ChiefWall[];
  rooms: ChiefRoom[];
  labels: ChiefTextLabel[];
  cabinets: ChiefBoxObject[];
  fixtures: ChiefBoxObject[];
  electrical: ChiefElectrical[];
}

export interface ParsedChiefPlan {
  version: number;
  roofPitch?: number;
  isLayout: boolean;
  product?: string;
  build?: string;
  metadata: Record<string, string>;
  wallTypes: ChiefWallType[];
  floors: ChiefFloor[];
  /** Counts of floor-level chunk types we did not convert, for the import summary. */
  unhandledCounts: Record<number, number>;
}

// Known Chief Architect chunk type IDs
const T_WALL = 6;
const T_DOOR = 9;
const T_WINDOW = 10;
const T_CABINET = 15;
const T_ELECTRICAL = 21;
const T_ROOM = 23;
const T_TEXT = 25;
const T_FLOOR = 30;
const T_WALL_LINE = 31;
const T_STAIR = 46;
const T_LANDING = 47;
const T_ROOF = 50;
const T_MULLED = 55;
const T_WALL_SURF = 93;
const T_FIXTURE = 123;
const T_WALL_TYPE = 215;

// Noise strings present in almost every Chief object header
const BOILERPLATE_STRS = new Set([
  'description',
  '%automatic_description%',
  'Default',
  'Default Base Molding',
  'Arial',
  'Chief Blueprint',
  'Tahoma',
  'Calibri',
  'Times New Roman',
  'Copyright',
  'Chief Architect, Inc.',
  'Windows-1252',
  '--N/A--',
  'PADDLE',
  'HARDWARE',
]);

function readAscii(bytes: Uint8Array, start: number, len: number): string {
  let s = '';
  for (let i = 0; i < len; i++) s += String.fromCharCode(bytes[start + i]);
  return s;
}

/** Read a Chief length-prefixed null-terminated ASCII string at `off`. */
function readLStr(bytes: Uint8Array, dv: DataView, off: number, limit = bytes.length, maxLen = 200): { str: string; next: number } | null {
  if (off < 0 || off + 5 > limit) return null;
  const len = dv.getUint32(off, true);
  if (len === 0 || len > maxLen || off + 4 + len >= limit) return null;
  if (bytes[off + 4 + len] !== 0) return null;
  for (let i = 0; i < len; i++) {
    const c = bytes[off + 4 + i];
    if (c < 9 || (c > 13 && c < 32) || c > 126) return null;
  }
  return { str: readAscii(bytes, off + 4, len), next: off + 4 + len + 1 };
}

/** Extract all printable length-prefixed strings in [start, end). */
function extractStrings(bytes: Uint8Array, dv: DataView, start: number, end: number, maxStrings = 32): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (let i = start; i < end - 5 && out.length < maxStrings; i++) {
    const r = readLStr(bytes, dv, i, end, 120);
    if (r) {
      const s = r.str.trim();
      if (s.length >= 2 && !s.startsWith('=') && !BOILERPLATE_STRS.has(s) && !seen.has(s)) {
        seen.add(s);
        out.push(s);
      }
      i = r.next - 1;
    }
  }
  return out;
}

/** Return [start, end) byte ranges inside `chunk` that belong directly to it (excluding child chunks). */
function ownRanges(chunk: ChiefChunk): [number, number][] {
  const ranges: [number, number][] = [];
  let cur = chunk.off + 8;
  for (const ch of chunk.children) {
    if (ch.off > cur) ranges.push([cur, ch.off]);
    cur = Math.max(cur, ch.end);
  }
  if (chunk.end > cur) ranges.push([cur, chunk.end]);
  return ranges;
}

function isCleanFraction(v: number, denom = 16, eps = 0.02): boolean {
  return Math.abs(v * denom - Math.round(v * denom)) < eps;
}

/** Scan all valid 0xABCD length-framed chunks and assemble their containment tree. */
export function scanChunkTree(bytes: Uint8Array, dv: DataView, startOffset = 0): { all: ChiefChunk[]; roots: ChiefChunk[] } {
  const all: ChiefChunk[] = [];
  const n = bytes.length - 8;
  let recordEnd = startOffset;
  for (let i = Math.max(0, startOffset); i <= n; i++) {
    if (bytes[i] === 0xcd && bytes[i + 1] === 0xab) {
      const type = dv.getUint16(i + 2, true);
      const size = dv.getUint32(i + 4, true);
      if (type === T_FLOOR && i >= recordEnd && (size < 4 || i + 4 + size > bytes.length)) {
        throw new Error('This Chief Architect file has a truncated floor record.');
      }
      if (size >= 4 && i + 4 + size <= bytes.length) {
        if (i >= recordEnd) recordEnd = i + 4 + size;
        if (all.length >= 250000) throw new Error('This plan contains too many records to import safely.');
        all.push({ off: i, type, size, end: i + 4 + size, children: [] });
      }
    }
  }
  const roots: ChiefChunk[] = [];
  const stack: ChiefChunk[] = [];
  for (const c of all) {
    while (stack.length && c.off >= stack[stack.length - 1].end) stack.pop();
    if (stack.length && (c.end > stack[stack.length - 1].end || c.off < stack[stack.length - 1].off + 8)) continue;
    if (stack.length) stack[stack.length - 1].children.push(c);
    else roots.push(c);
    stack.push(c);
  }
  return { all, roots };
}

/** Parse wall type definitions (type 215) and compute total thickness from cumulative layer offsets. */
function parseWallTypes(bytes: Uint8Array, dv: DataView, allChunks: ChiefChunk[]): Map<number, ChiefWallType> {
  const map = new Map<number, ChiefWallType>();
  for (const c of allChunks) {
    if (c.type !== T_WALL_TYPE || c.off < 8) continue;
    const objId = dv.getUint32(c.off - 8, true);
    const hi = dv.getUint32(c.off - 4, true);
    if (hi !== 0) continue;
    const nameRec = readLStr(bytes, dv, c.off + 8, c.end, 120);
    if (!nameRec) continue;

    const pStart = nameRec.next;
    const pLen = c.end - pStart;
    if (pLen < 8) continue;
    const layerCount = dv.getUint32(pStart, true);

    let thickness = NaN;
    let layers: number[] | undefined;
    if (layerCount >= 2 && layerCount <= 32) {
      // Observed across X11..X17: pLen = 55 + layerCount * stride,
      // cumulative layer offset from exterior face sits at pStart + 4 + (k + 1) * stride for k = 0..layerCount-2.
      const stride = (pLen - 55) / layerCount;
      if (Number.isInteger(stride) && stride >= 40 && stride <= 1024) {
        const lastCumOff = pStart + 4 + (layerCount - 1) * stride;
        if (lastCumOff + 8 <= c.end) {
          const v = dv.getFloat64(lastCumOff, true);
          if (Number.isFinite(v) && v >= 0 && v <= 48) {
            thickness = v;
            const offsets = Array.from({ length: layerCount }, (_, i) => dv.getFloat64(pStart + 4 + i * stride, true));
            const widths = offsets.slice(1).map((end, i) => Math.round((end - offsets[i]) * 1e6) / 1e6);
            if (offsets[0] === 0 && widths.every((w) => w > 0 && w <= 48)) layers = widths;
          }
        }
      }
    }
    if (!Number.isFinite(thickness)) {
      thickness = guessThicknessFromWallTypeName(nameRec.str);
    }
    map.set(objId, { objId, name: nameRec.str, thickness, layerCount, layers });
  }
  return map;
}

function guessThicknessFromWallTypeName(name: string): number {
  const lower = name.toLowerCase();
  if (/divider|invisible/.test(lower)) return 0;
  if (/glass/.test(lower)) return 0.5;
  if (/railing|fence/.test(lower)) return 3.5;
  if (/brick.*6/.test(lower)) return 10.4475;
  if (/brick.*4/.test(lower)) return 8.4475;
  if (/siding.*6|stucco.*6|interior.*6|fire.*6/.test(lower)) return 6.5;
  if (/siding.*4|stucco.*4|interior.*4|fire.*4/.test(lower)) return 4.5;
  const m = /(\d+(?:\.\d+)?)\s*"/.exec(name);
  if (m) return Number(m[1]);
  return 4.5;
}

/** Extract the referenced wall type object ID from the wall's pre-surface section. */
function findWallTypeId(bytes: Uint8Array, dv: DataView, wall: ChiefChunk, wallTypes: Map<number, ChiefWallType>): number | undefined {
  const c31 = wall.children.find((c) => c.type === T_WALL_LINE);
  const first93 = wall.children.find((c) => c.type === T_WALL_SURF);
  if (!c31 || !first93 || first93.off <= c31.end + 20) return undefined;

  // X12 stores an index immediately before eight reserved bytes. Requiring
  // that index to be zero loses most of the walls in multi-layer drawings.
  for (let n = 1; n < 32; n++) {
    const at = first93.off - 185 - 190 * n;
    if (at <= c31.end) break;
    if (bytes[at - 1] !== 1 || dv.getUint32(at + 4, true) !== 0) continue;
    const wt = wallTypes.get(dv.getUint32(at, true));
    if (wt?.layerCount === n + 1) return wt.objId;
  }
  // Other record sizes: presence flag followed by a known 64-bit reference.
  const start = c31.end;
  const end = first93.off - 17;
  for (let o = start; o <= end; o++) {
    if (bytes[o + 8] !== 1) continue;
    let zeros = true;
    for (let z = 0; z < 8; z++) {
      if (bytes[o + z] !== 0) {
        zeros = false;
        break;
      }
    }
    if (!zeros) continue;
    const id = dv.getUint32(o + 9, true);
    const hi = dv.getUint32(o + 13, true);
    if (hi === 0 && wallTypes.has(id)) return id;
  }
  return undefined;
}

/** Extract (offsetAlongWall, width, height, top) from a Door (9), Window (10), or Mulled Unit (55). */
function parseOpening(bytes: Uint8Array, dv: DataView, chunk: ChiefChunk, wallLength: number, version: number): ChiefOpening | null {
  const kind: 'door' | 'window' = chunk.type === T_DOOR ? 'door' : 'window';
  // Distance between width (o+8) and height: 20 bytes in X11..X14 (<=3418), 26 bytes in X15..X17+ (>=3500).
  const preferredDh = version >= 3500 ? [26, 20] : [20, 26];
  const ranges = ownRanges(chunk);

  for (const dh of preferredDh) {
    for (const [rStart, rEnd] of ranges) {
      const scanEnd = Math.min(rEnd - dh - 16, rStart + 800);
      for (let o = rStart; o <= scanEnd; o++) {
        const pos = dv.getFloat64(o, true);
        const wid = dv.getFloat64(o + 8, true);
        if (!Number.isFinite(pos) || pos < 0.25 || pos > wallLength - 0.25) continue;
        if (!Number.isFinite(wid) || wid < 6 || wid > 360 || !isCleanFraction(wid, 16, 0.02)) continue;
        const h = dv.getFloat64(o + dh, true);
        const top = dv.getFloat64(o + dh + 8, true);
        if (!Number.isFinite(h) || h < 6 || h > 200 || !isCleanFraction(h, 16, 0.02)) continue;
        if (!Number.isFinite(top) || top < h - 2 || top > 260 || !isCleanFraction(top, 16, 0.02)) continue;

        const labels = extractStrings(bytes, dv, chunk.off + 8, chunk.end, 16);
        let mulledCount = 1;
        if (chunk.type === T_MULLED) {
          const directWins = chunk.children.filter((c) => c.type === T_WINDOW || c.type === T_MULLED).length;
          mulledCount = Math.max(2, directWins);
        }
        const op: ChiefOpening = {
          kind,
          offset: pos,
          width: wid,
          height: h,
          top,
          mulledCount,
          labels,
        };
        // X12 door settings follow the common opening data. Both flags and
        // the paired default sentinels must be present in this record.
        const at = chunk.off;
        if (version === 2994 && kind === 'door' && o === at + 237 && rEnd >= at + 660 &&
            bytes[at + 632] <= 1 && bytes[at + 634] <= 1 && dv.getUint32(at + 636, true) === 0x7ffe7ffe) {
          op.hingeAtB = bytes[at + 632] === 1;
          op.swingRight = bytes[at + 634] === 0; // Y reflection
          const angle = dv.getFloat64(at + 644, true), pct = dv.getFloat64(at + 652, true);
          if (angle >= 0 && angle <= 180) op.openAngle = angle;
          if (pct >= 0 && pct <= 100) op.openPct = pct;
        }
        return op;
      }
    }
  }
  return null;
}

/** Extract (x, y, dirX, dirY, depth, width, height, top) from a Cabinet (15) or Fixture/Furniture (123). */
function parseBoxObject(bytes: Uint8Array, dv: DataView, chunk: ChiefChunk): ChiefBoxObject | null {
  const kind: 'cabinet' | 'fixture' = chunk.type === T_CABINET ? 'cabinet' : 'fixture';
  for (const [rStart, rEnd] of ownRanges(chunk)) {
    if (rEnd - rStart < 60) continue;
    for (let o = rStart; o <= rEnd - 60; o++) {
      const x = dv.getFloat64(o, true);
      const y = dv.getFloat64(o + 8, true);
      const cs = dv.getFloat64(o + 16, true);
      const sn = dv.getFloat64(o + 24, true);
      const d = dv.getFloat64(o + 32, true);
      if (!Number.isFinite(x) || !Number.isFinite(y) || Math.abs(x) > 50000 || Math.abs(y) > 50000) continue;
      const mag = Math.hypot(cs, sn);
      if (!Number.isFinite(mag) || Math.abs(mag - 1) > 1e-4) continue;
      if (!Number.isFinite(d) || d < 0.5 || d > 400) continue;

      // Newer Chief format (X15/X17+): float64 width at +40, height at +48, top at +56
      if (o + 64 <= rEnd) {
        const wNew = dv.getFloat64(o + 40, true);
        const hNew = dv.getFloat64(o + 48, true);
        const topNew = dv.getFloat64(o + 56, true);
        if (
          Number.isFinite(wNew) &&
          wNew >= 0.5 &&
          wNew <= 500 &&
          Number.isFinite(hNew) &&
          hNew >= 0.5 &&
          hNew <= 300 &&
          Number.isFinite(topNew) &&
          topNew >= hNew - 2 &&
          topNew <= 400
        ) {
          return {
            kind,
            x,
            y,
            dirX: cs,
            dirY: sn,
            width: wNew,
            depth: d,
            height: hNew,
            top: topNew,
            labels: extractStrings(bytes, dv, chunk.off + 8, chunk.end, 20),
          };
        }
      }

      // Older Chief format (X11..X14): uint32 (width * 16) at +40, float64 height at +44, top at +52
      const wOld = dv.getUint32(o + 40, true) / 16;
      const hOld = dv.getFloat64(o + 44, true);
      const topOld = dv.getFloat64(o + 52, true);
      if (
        wOld >= 0.5 &&
        wOld <= 500 &&
        Number.isFinite(hOld) &&
        hOld >= 0.5 &&
        hOld <= 300 &&
        Number.isFinite(topOld) &&
        topOld >= hOld - 2 &&
        topOld <= 400
      ) {
        return {
          kind,
          x,
          y,
          dirX: cs,
          dirY: sn,
          width: wOld,
          depth: d,
          height: hOld,
          top: topOld,
          labels: extractStrings(bytes, dv, chunk.off + 8, chunk.end, 20),
        };
      }
    }
  }
  return null;
}

/** Extract room name, bounding center, and ceiling height from a Room chunk (type 23). */
function parseRoom(bytes: Uint8Array, dv: DataView, chunk: ChiefChunk, version: number): ChiefRoom | null {
  const start = chunk.off + 8;
  const end = chunk.end;

  // Room name string sits at +42 (X17) or +77 (X11..X15), else first non-boilerplate string near start
  let nameRec = readLStr(bytes, dv, start + 42, end, 80) ?? readLStr(bytes, dv, start + 77, end, 80);
  if (!nameRec) {
    for (let o = start + 20; o < Math.min(end - 5, start + 140); o++) {
      const r = readLStr(bytes, dv, o, end, 80);
      if (r && r.str !== 'description' && r.str !== '%automatic_description%') {
        nameRec = r;
        break;
      }
    }
  }

  // X12: a flag and an optional 16-byte identifier precede the gross
  // and net areas. These are NOT the room width and depth.
  if (version === 2994 && nameRec && nameRec.next + 19 <= end) {
    const flag = bytes[nameRec.next + 18];
    const startArea = nameRec.next + 19 + flag * 16;
    if (flag <= 1 && startArea + 192 <= end) {
      const n = (offset: number) => dv.getFloat64(startArea + offset, true);
      if (n(0) < 0 && n(8) < 0) return null; // outside face
      const width = n(16), depth = n(24), x = n(32), y = n(40), ceiling = n(184);
      if (width > 0 && width <= 5000 && depth > 0 && depth <= 5000 && Math.abs(x) <= 50000 && Math.abs(y) <= 50000) {
        return { name: nameRec.str === 'Default' ? '' : nameRec.str.trim(), width, depth, x, y,
          ceilingHeight: ceiling >= 36 && ceiling <= 600 ? ceiling : undefined };
      }
    }
  }

  // Room bounding size + center: 4 consecutive doubles (w, d, cx, cy) shortly after the name string
  let cx: number | undefined;
  let cy: number | undefined;
  let rw: number | undefined;
  let rd: number | undefined;
  const searchFrom = nameRec ? nameRec.next : start + 40;
  const searchTo = Math.min(end - 32, searchFrom + 120);
  for (let o = searchFrom; o <= searchTo; o++) {
    const w = dv.getFloat64(o, true);
    const d = dv.getFloat64(o + 8, true);
    const x = dv.getFloat64(o + 16, true);
    const y = dv.getFloat64(o + 24, true);
    if (
      Number.isFinite(w) &&
      w >= 12 &&
      w <= 5000 &&
      Number.isFinite(d) &&
      d >= 12 &&
      d <= 5000 &&
      Number.isFinite(x) &&
      Math.abs(x) <= 50000 &&
      Number.isFinite(y) &&
      Math.abs(y) <= 50000 &&
      isCleanFraction(w, 16, 0.05) &&
      isCleanFraction(d, 16, 0.05)
    ) {
      rw = w;
      rd = d;
      cx = x;
      cy = y;
      break;
    }
  }

  // Ceiling height: look for clean standard ceiling heights (72..240") inside the room's own bytes
  let ceilingHeight: number | undefined;
  for (const [rStart, rEnd] of ownRanges(chunk)) {
    for (let o = rStart + 120; o <= rEnd - 8; o++) {
      const v = dv.getFloat64(o, true);
      if (Number.isFinite(v) && v >= 84 && v <= 180 && isCleanFraction(v, 8, 1e-4)) {
        // Prefer standard rough/finished ceiling heights (e.g. 96, 97.125, 108, 109.125, 120, 121.125)
        if (Math.abs((v % 12) - 1.125) < 0.01 || Math.abs(v % 12) < 0.01) {
          ceilingHeight = v;
          break;
        }
      }
    }
    if (ceilingHeight !== undefined) break;
  }

  const rawName = nameRec?.str.trim() ?? '';
  const name = rawName && rawName !== 'Default' ? rawName : '';
  if (cx === undefined || cy === undefined) {
    return ceilingHeight !== undefined ? { name, x: NaN, y: NaN, ceilingHeight } : null;
  }
  return { name, x: cx, y: cy, width: rw, depth: rd, ceilingHeight };
}

/** Extract clean room/plan text labels from type 25 chunks. */
function parseTextLabel(bytes: Uint8Array, dv: DataView, chunk: ChiefChunk): ChiefTextLabel | null {
  const start = chunk.off + 8;
  const end = chunk.end;
  if (end - start < 64) return null;
  const x = dv.getFloat64(start + 42, true);
  const y = dv.getFloat64(start + 50, true);
  if (!Number.isFinite(x) || !Number.isFinite(y) || Math.abs(x) > 50000 || Math.abs(y) > 50000) return null;

  const strs = extractStrings(bytes, dv, start + 64, end, 10);
  const clean = strs.filter((s) => !/^(Living Area|Standard Area|Default|Arial|Chief|Tahoma|Calibri)/i.test(s) && !/^[\d\s'".,xX/-]+$/.test(s));
  if (!clean.length) return null;
  const text = clean[clean.length - 1].trim();
  if (text.length < 2) return null;
  const layer = dv.getInt32(start + 34, true);
  return { text, x, y, roomLabel: layer === 0 ? undefined : layer === -3 };
}

/** Extract electrical device (type 21) position and catalog keywords. */
function parseElectrical(bytes: Uint8Array, dv: DataView, chunk: ChiefChunk, version: number): ChiefElectrical | null {
  const labels = extractStrings(bytes, dv, chunk.off + 8, chunk.end, 16);
  if (!labels.length) return null;
  // Ignore schedule/note-only electrical chunks
  if (labels.some((s) => /Construction Notes|Electrical Notes|Floor Plan Notes/i.test(s))) return null;

  const valid = (n: number) => n === 0 || (Math.abs(n) >= 1e-6 && Math.abs(n) <= 50000);
  for (const [rStart, rEnd] of ownRanges(chunk)) {
    // The actual coordinates need not sit on a 1/16" grid. Looking for
    // that grid first can mistake the preceding padding and X for X and Y.
    const at = chunk.off + 223;
    if (version === 2994 && rStart <= at && at + 16 <= rEnd) {
      const x = dv.getFloat64(at, true), y = dv.getFloat64(at + 8, true);
      if (valid(x) && valid(y) && (x || y)) return { x, y, labels };
    }
    // In X11..X17, (x, y) sits around +193..+225 inside the electrical chunk's own segment
    const scanStart = Math.min(rEnd, rStart + 140);
    const scanEnd = Math.min(rEnd - 16, rStart + 320);
    let onAxis: ChiefElectrical | null = null;
    for (let o = scanStart; o <= scanEnd; o++) {
      const x = dv.getFloat64(o, true);
      const y = dv.getFloat64(o + 8, true);
      if (
        valid(x) && valid(y) &&
        (Math.abs(x) >= 1 || Math.abs(y) >= 1) &&
        isCleanFraction(x, 16, 0.02) &&
        isCleanFraction(y, 16, 0.02)
      ) {
        if (x && y) return { x, y, labels };
        onAxis ??= { x, y, labels };
      }
    }
    if (onAxis) return onAxis;
  }
  return null;
}

// X12 records. Offsets below refer to the beginning of the chunk or its
// payload as indicated. Check the recorded counts and geometry before use.
function dimensionX12(dv: DataView, c: ChiefChunk): ChiefDimension | null {
  const base = c.off + 8;
  if (base + 574 > c.end) return null;
  const count = dv.getUint32(base + 434, true);
  if (count < 2 || count > 1024 || base + 438 + count * 120 > c.end) return null;
  const read = (n: number) => dv.getFloat64(base + n, true);
  const dx = read(351), dy = read(359), x = read(375), y = read(383);
  const length = Math.hypot(dx, dy);
  if (!(length > 0.001 && length <= 100000)) return null;
  const direction = { x: dx / length, y: dy / length };
  const points: Point[] = [];
  let prev = -1;
  for (let i = 0; i < count; i++) {
    // Different end-mark styles shorten the record by two or six bytes.
    const at = 438 + i * 126;
    const pos = i === count - 1 ? [at, at - 2, at - 6].find((j) =>
      base + j + 16 <= c.end && Math.abs(read(j) - length) < 0.001) : at;
    if (pos === undefined || base + pos + 16 > c.end) return null;
    const s = read(pos), d = read(pos + 8);
    if (!(s >= -0.001 && s > prev && s <= length + 0.001 && Math.abs(d) <= 100000)) return null;
    const pt = { x: x + direction.x * s + direction.y * d, y: y + direction.y * s - direction.x * d };
    if (!(Math.abs(pt.x) <= 100000 && Math.abs(pt.y) <= 100000)) return null;
    points.push(pt);
    prev = s;
  }
  return { points, direction, offset: -read(446) };
}

// Check compressed size and decoded pixel count before saving an embedded
// picture. Only baseline/progressive JPEG data with a valid frame is used.
function jpegX12(dv: DataView, c: ChiefChunk, budget: number): Uint8Array | null {
  const at = c.off + 230;
  if (at + 4 > c.end) return null;
  const len = dv.getUint32(at - 4, true);
  const end = at + len;
  if (len < 12 || len > budget || end > c.end || dv.getUint16(at) !== 0xffd8 || dv.getUint16(end - 2) !== 0xffd9) return null;
  for (let i = at + 2; i + 9 < end && dv.getUint8(i) === 0xff;) {
    const marker = dv.getUint8(i + 1), size = dv.getUint16(i + 2);
    if (size < 2 || i + 2 + size > end) break;
    if ((marker === 0xc0 || marker === 0xc2) && size >= 8) {
      const pixels = dv.getUint16(i + 5) * dv.getUint16(i + 7);
      if (!pixels || pixels > 16000000) return null;
      return new Uint8Array(dv.buffer, dv.byteOffset + at, len);
    }
    i += 2 + size;
  }
  return null;
}

function lineX12(dv: DataView, c: ChiefChunk, budget: number): ChiefLine | null {
  if (c.type === 67 && c.off + 111 <= c.end) {
    const x = dv.getFloat64(c.off + 95, true), y = dv.getFloat64(c.off + 103, true);
    return Math.abs(x) <= 100000 && Math.abs(y) <= 100000 ? { points: [{ x, y }], closed: false } : null;
  }
  if ((c.type === 33 || c.type === 75) && c.off + 98 <= c.end) {
    const read = (at: number) => dv.getFloat64(c.off + at, true);
    const x = read(50), y = read(58), dx = read(66), dy = read(74), h = read(82), w = read(90);
    if (!(Math.abs(x) <= 100000 && Math.abs(y) <= 100000 && Math.abs(Math.hypot(dx, dy) - 1) < 1e-6 &&
          h > 0 && h <= 100000 && w > 0 && w <= 100000)) return null;
    const picture = c.type === 75 ? jpegX12(dv, c, budget) : null;
    if (c.type === 75 && !picture) return null;
    const points = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([u, v]) => ({
      x: x + (v * h * dx - u * w * dy) / 2, y: y + (v * h * dy + u * w * dx) / 2,
    }));
    return { points, closed: true, picture: picture ?? undefined };
  }
  const closed = c.type === 52;
  const single = c.type === T_WALL_LINE;
  if (c.end - c.off < 276) return null;
  const count = single ? 1 : dv.getUint32(c.off + 272, true);
  if (!count || count > 8192 || (!single && count * 84 > c.end - c.off - 276)) return null;
  const points: Point[] = [];
  let start = c.off + 276;
  let last: Point | undefined;
  for (let i = 0; i < count; i++) {
    if (start + 84 > c.end || (!single && dv.getUint16(start, true) !== T_WALL_LINE)) return null;
    const style = c.children[i];
    const pos = style?.type === 131 ? style.end + 25 : start + 44;
    if (pos + 40 > c.end) return null;
    const read = (n: number) => dv.getFloat64(pos + n, true);
    const x = read(0), y = read(8), dx = read(16), dy = read(24), len = read(32);
    if (!(Math.abs(x) <= 100000 && Math.abs(y) <= 100000 && Math.abs(Math.hypot(dx, dy) - 1) < 1e-5 && len > 0 && len <= 100000)) return null;
    if (last && Math.hypot(last.x - x, last.y - y) > 0.01) return null;
    points.push({ x, y });
    last = { x: x + dx * len, y: y + dy * len };
    if (i + 1 < count) {
      const stride = style ? pos + 47 - start : [135, 151, 167, 183].find((n) =>
        start + n + 24 <= c.end && dv.getUint16(start + n, true) === T_WALL_LINE && dv.getUint8(start + n + 23) === 254);
      if (!stride) return null;
      start += stride;
    }
  }
  if (!last) return null;
  if (closed) {
    if (points.length < 3 || Math.hypot(last.x - points[0].x, last.y - points[0].y) > 0.01) return null;
  } else points.push(last);
  return { points, closed, arrow: c.type === 48 && c.children.length > 0 };
}

function richTextX12(dv: DataView, c: ChiefChunk): ChiefTextLabel | null {
  if (c.off + 98 > c.end) return null;
  const x = dv.getFloat64(c.off + 50, true), y = dv.getFloat64(c.off + 58, true);
  const height = dv.getFloat64(c.off + 82, true), width = dv.getFloat64(c.off + 90, true);
  if (!(Math.abs(x) <= 100000 && Math.abs(y) <= 100000 && height > 0 && height <= 5000 && width > 0 && width <= 5000)) return null;
  const lines: string[] = [];
  for (const part of c.children) {
    if (part.type !== 329 && part.type !== 330) continue;
    // Rich text stores runs as a character count followed by UTF-32LE.
    for (let at = part.off + 12; at <= part.end - 8; at++) {
      if (dv.getUint32(at - 4, true) !== 1) continue;
      const n = dv.getUint32(at, true);
      if (!n || n > 4096 || at + 4 + 4 * n > part.end) continue;
      let run = '';
      for (let k = 1; k <= n; k++) {
        const cp = dv.getUint32(at + 4 * k, true);
        if (cp < 32 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) { run = ''; break; }
        run += String.fromCodePoint(cp);
      }
      if (run) {
        lines.push(run);
        at += 4 * n + 3;
      }
    }
  }
  return lines.length ? { x, y, text: lines.join('\n'), width, height } : null;
}

interface Segment {
  start: Point;
  dir: Point;
  length: number;
}

export interface ChiefRoof {
  outline: Point[];
  holes: Point[][];
  baseline: Segment;
  pitch: number;
  height: number;
}

export type ChiefStair =
  | { kind: 'flight'; axis: Segment; width: number; treads: number; bottom: number; rise: number }
  | { kind: 'landing'; center: Point; dir: Point; width: number; length: number; height: number };

const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);
const endpoint = (s: Segment) => ({ x: s.start.x + s.length * s.dir.x, y: s.start.y + s.length * s.dir.y });

function segmentAt(dv: DataView, pos: number, end: number): Segment | undefined {
  if (pos + 40 > end) return;
  const n = (k: number) => dv.getFloat64(pos + k, true);
  const x = n(0), y = n(8), dx = n(16), dy = n(24), length = n(32);
  if (Math.abs(x) <= 1e7 && Math.abs(y) <= 1e7 && Math.abs(Math.hypot(dx, dy) - 1) < 1e-6 &&
      length >= 0 && length <= 100000) return { start: { x, y }, dir: { x: dx, y: dy }, length };
}

// A roof's outer boundary and cutouts are separate counted chains of
// inline line records. A landing uses the same encoding. Never bridge a
// missing edge or consume a nested roof accessory as part of the outline.
function outlines(dv: DataView, c: ChiefChunk, end: number): Point[][] {
  const loops: Point[][] = [];
  let points: Point[] = [], left = 0, last: Point | undefined;
  let child = 0;
  for (let at = c.off + 12; at + 84 <= end; at++) {
    if (dv.getUint16(at, true) !== T_WALL_LINE) continue;
    while (child < c.children.length && c.children[child].end <= at) child++;
    const style = c.children[child];
    if (style && style.off <= at) continue;
    // An inline style, a reference to a shared style, or no style.
    const pos = style?.type === 131 && style.off === at + 19 ? style.end + 25 :
      at + (dv.getUint8(at + 18) === 1 && dv.getUint32(at + 19, true) === 1 ? 56 : 44);
    if (pos + 40 > end || dv.getUint8(pos - 21) !== 254) continue;
    const segment = segmentAt(dv, pos, end);
    if (!segment) continue;
    if (!left) {
      const count = dv.getUint32(at - 4, true);
      if (count < 3 || count > 8192) continue;
      left = count;
    } else if (last && distance(last, segment.start) > 0.01) return [];
    last = endpoint(segment);
    if (segment.length > 0.001) points.push(segment.start);
    if (--left === 0) {
      if (points.length < 3 || distance(last, points[0]) > 0.01) return [];
      loops.push(points);
      points = [];
    }
    at = pos + 39;
  }
  return left ? [] : loops;
}

// The pitch is an angle in radians. A root-level record describes the
// default only. Placed roof planes belong to floors and have a baseline.
function roofRecord(dv: DataView, c: ChiefChunk, version: number, defaults: true): number | undefined;
function roofRecord(dv: DataView, c: ChiefChunk, version: number, defaults: false): ChiefRoof | undefined;
function roofRecord(dv: DataView, c: ChiefChunk, version: number, defaults: boolean): ChiefRoof | number | undefined {
  const stop = c.children.find(child => child.type === T_ROOF || child.type === T_WALL_SURF)?.off ?? c.end;
  const angleOffset = version >= 3500 ? 76 : 68;
  // The baseline's unindexed style distinguishes it from the boundary lines.
  for (let pos = stop - angleOffset - 8; pos >= Math.max(c.off + 33, stop - 1024); pos--) {
    if (dv.getUint8(pos - 21) !== 254 || dv.getUint32(pos - 20, true) !== 0xffffffff ||
        ![1, 2].includes(dv.getUint32(pos + 64, true))) continue;
    const baseline = segmentAt(dv, pos, stop);
    if (!baseline || baseline.length < 0.01) continue;
    const angle = dv.getFloat64(pos + angleOffset, true);
    if (!(angle >= 0 && angle <= Math.atan(4))) continue;
    const pitch = Math.round(Math.tan(angle) * 12 * 1e6) / 1e6;
    if (defaults) return pitch;
    const height = dv.getFloat64(pos + 56, true) + (version >= 3500 ? dv.getFloat64(pos + 68, true) : 0);
    if (!(Math.abs(height) <= 100000)) return;
    const [outline, ...holes] = outlines(dv, c, pos - 25);
    if (outline && Math.abs(outline.reduce((area, p, i) => {
      const q = outline[(i + 1) % outline.length];
      return area + p.x * q.y - q.x * p.y;
    }, 0)) > 0.02) return { outline, holes, baseline, pitch, height };
  }
}

function stairRecord(dv: DataView, c: ChiefChunk): ChiefStair | undefined {
  if (c.type === T_LANDING) {
    const [poly] = outlines(dv, c, c.children.find(x => x.type === T_WALL_SURF)?.off ?? c.end);
    if (poly?.length !== 4 || c.end - c.off < 27) return;
    const [a, b, d, e] = poly;
    const width = distance(a, b), length = distance(a, e);
    const height = dv.getFloat64(c.end - 26, true);
    if (!(width >= 12 && width <= 240 && length >= 12 && length <= 1200 && height >= 1 && height <= 600 &&
          Math.abs(width - distance(d, e)) < 0.01 && Math.abs(length - distance(b, d)) < 0.01 &&
          Math.abs(distance(a, d) - distance(b, e)) < 0.01)) return;
    return { kind: 'landing', center: { x: (a.x + d.x) / 2, y: (a.y + d.y) / 2 },
      dir: { x: (e.x - a.x) / length, y: (e.y - a.y) / length }, width, length, height };
  }

  // Type 46 can contain several collinear sections. Each lists its own
  // tread count. Reject bends instead of turning them into a straight run.
  const ranges = ownRanges(c);
  let axis: Segment | undefined, treads = 0;
  for (const [start, end] of ranges) {
    if (start > c.off + 65536) break;
    for (let pos = start + 25; pos + 47 <= Math.min(end, c.off + 65536); pos++) {
      if (dv.getUint8(pos - 21) !== 254 || dv.getUint8(pos + 40) !== 1 || dv.getUint32(pos + 41, true) !== 4) continue;
      const s = segmentAt(dv, pos, end);
      const n = dv.getUint16(pos + 45, true);
      if (!s || n < 1 || n > 79 || s.length < 4 * n || s.length > 30 * n) continue;
      if (!axis) axis = s;
      else {
        if (distance(endpoint(axis), s.start) > 0.01 || distance(axis.dir, s.dir) > 1e-5) return;
        axis.length += s.length;
      }
      treads += n;
      pos += 46;
    }
  }
  if (!axis || treads > 79) return;
  // The final dimensions repeat the count and run per tread. Cross-check
  // those with the axis and both elevations before accepting a flight.
  for (const [start, end] of ranges) {
    if (start < c.off + 100 || end - start < 168) continue;
    for (const widthAt of [start + 4, start + 17]) {
      for (const delta of [149, 150]) {
        const at = widthAt + delta;
        if (at + 26 > end || dv.getUint16(at, true) !== treads) continue;
        const n = (pos: number) => dv.getFloat64(pos, true);
        const width = n(widthAt), topStep = n(widthAt + 8), bottom = n(widthAt + 16), riser = n(at + 2);
        if (width >= 12 && width <= 240 && riser >= 1 && riser <= 20 && (treads + 1) * riser <= 600 && Math.abs(bottom) <= 100000 &&
            Math.abs(axis.length - n(at - 8) * treads) < 0.01 && Math.abs(topStep - bottom - treads * riser) < 0.01) {
          return { kind: 'flight', axis, treads, width, bottom, rise: riser * (treads + 1) };
        }
      }
    }
  }
}

/** Parse a Chief Architect .plan binary into structured floors, walls, openings, rooms, and objects. */
export function parseChiefPlan(input: ArrayBuffer | Uint8Array): ParsedChiefPlan {
  const bytes = input instanceof Uint8Array ? input : new Uint8Array(input);
  if (bytes.length < 16) throw new Error('This file is too small to be a Chief Architect plan.');

  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (bytes[0] !== 0x01 || bytes[1] !== 0xca) {
    throw new Error('This does not look like a Chief Architect .plan file (missing 0x01CA header).');
  }

  const version = dv.getUint32(2, true);
  const pngLen = dv.getUint32(6, true);
  const afterPng = 10 + pngLen;
  if (afterPng > bytes.length) {
    throw new Error('This Chief Architect file appears truncated or corrupted.');
  }

  // Read plaintext metadata pairs if present (X11..X15). In X17+, these 17 strings are encrypted, so skip cleanly.
  const metadata: Record<string, string> = {};
  let scanStart = afterPng;
  if (afterPng + 4 <= bytes.length) {
    const kvCount = dv.getUint32(afterPng, true);
    if (kvCount > 0 && kvCount <= 64) {
      let pos = afterPng + 4;
      let ok = true;
      for (let i = 0; i < kvCount; i++) {
        const k = readLStr(bytes, dv, pos, bytes.length, 128);
        if (!k) {
          ok = false;
          break;
        }
        const v = readLStr(bytes, dv, k.next, bytes.length, 512);
        if (!v) {
          ok = false;
          break;
        }
        metadata[k.str.replace(/:$/, '').trim()] = v.str.trim();
        pos = v.next;
      }
      if (ok) scanStart = pos;
    }
  }

  const { all, roots } = scanChunkTree(bytes, dv, scanStart);
  const wallTypeMap = parseWallTypes(bytes, dv, all);
  const floorChunks = roots.filter((r) => r.type === T_FLOOR);
  const roofDefault = roots.find(r => r.type === T_ROOF);
  const roofPitch = roofDefault && roofRecord(dv, roofDefault, version, true);

  const unhandledCounts: Record<number, number> = {};
  const skip = (type: number) => { unhandledCounts[type] = (unhandledCounts[type] ?? 0) + 1; };
  const floors: ChiefFloor[] = [];
  let imageBudget = 8 * 1024 * 1024;

  floorChunks.forEach((fl, idx) => {
    const walls: ChiefWall[] = [];
    const roofs: ChiefRoof[] = [];
    const stairs: ChiefStair[] = [];
    const rooms: ChiefRoom[] = [];
    const labels: ChiefTextLabel[] = [];
    const cabinets: ChiefBoxObject[] = [];
    const fixtures: ChiefBoxObject[] = [];
    const electrical: ChiefElectrical[] = [];
    const dimensions: ChiefDimension[] = [];
    const lines: ChiefLine[] = [];
    const notes: ChiefTextLabel[] = [];
    let baseMolding: ChiefFloor['baseMolding'];
    const x12 = version === 2994;

    for (const ch of fl.children) {
      if (ch.type === T_WALL) {
        const line = ch.children.find((c) => c.type === T_WALL_LINE);
        if (!line || line.end - (line.off + 8) < 82) { skip(ch.type); continue; }
        const p = line.off + 8;
        const x1 = dv.getFloat64(p + 42, true);
        const y1 = dv.getFloat64(p + 50, true);
        const dx = dv.getFloat64(p + 58, true);
        const dy = dv.getFloat64(p + 66, true);
        const length = dv.getFloat64(p + 74, true);
        if (
          !(Math.abs(x1) <= 1e7 && Math.abs(y1) <= 1e7) ||
          !Number.isFinite(dx) || !Number.isFinite(dy) ||
          !Number.isFinite(length) ||
          length < 0.5 ||
          length > 100000 ||
          Math.abs(Math.hypot(dx, dy) - 1) > 1e-3
        ) {
          skip(ch.type);
          continue;
        }

        const wtId = findWallTypeId(bytes, dv, ch, wallTypeMap);
        const wt = wtId !== undefined ? wallTypeMap.get(wtId) : undefined;

        const openings: ChiefOpening[] = [];
        for (const sub of ch.children) {
          if (sub.type === T_DOOR || sub.type === T_WINDOW || sub.type === T_MULLED) {
            const op = parseOpening(bytes, dv, sub, length, version);
            if (op) openings.push(op);
            else skip(sub.type);
          }
        }

        walls.push({
          x1,
          y1,
          x2: x1 + dx * length,
          y2: y1 + dy * length,
          dx,
          dy,
          length,
          wallTypeName: wt?.name,
          thickness: wt?.thickness,
          layers: wt?.layers,
          openings,
        });
      } else if (ch.type === T_ROOF) {
        const roof = roofRecord(dv, ch, version, false);
        if (roof) roofs.push(roof); else skip(ch.type);
      } else if (ch.type === T_STAIR || ch.type === T_LANDING) {
        const stair = stairRecord(dv, ch);
        if (stair) stairs.push(stair); else skip(ch.type);
      } else if (ch.type === T_ROOM) {
        const r = parseRoom(bytes, dv, ch, version);
        if (r) rooms.push(r);
      } else if (ch.type === T_TEXT) {
        const lbl = parseTextLabel(bytes, dv, ch);
        if (lbl) (lbl.roomLabel === false ? notes : labels).push(lbl);
      } else if (x12 && ch.type === T_WALL_SURF && ch.off + 56 <= ch.end) {
        const width = dv.getFloat64(ch.off + 40, true), height = dv.getFloat64(ch.off + 48, true);
        const profile = ch.children.find(s => s.type === 122);
        if (profile && readLStr(bytes, dv, profile.off + 12, profile.end)?.str === 'Default Base Molding' &&
            width > 0 && width < 12 && height > 0 && height < 48) baseMolding = { width, height };
        else skip(ch.type);
      } else if (x12 && ch.type === 24) {
        const dim = dimensionX12(dv, ch);
        if (dim) dimensions.push(dim); else skip(ch.type);
      } else if (x12 && [T_WALL_LINE, 33, 48, 52, 67, 75].includes(ch.type)) {
        const line = lineX12(dv, ch, imageBudget);
        if (line) {
          lines.push(line);
          imageBudget -= line.picture?.byteLength ?? 0;
        } else skip(ch.type);
      } else if (x12 && ch.type === 320) {
        const note = richTextX12(dv, ch);
        if (note) notes.push(note); else skip(ch.type);
      } else if (ch.type === T_CABINET) {
        const cab = parseBoxObject(bytes, dv, ch);
        if (cab) cabinets.push(cab); else skip(ch.type);
      } else if (ch.type === T_FIXTURE) {
        const fix = parseBoxObject(bytes, dv, ch);
        if (fix) fixtures.push(fix); else skip(ch.type);
      } else if (ch.type === T_ELECTRICAL) {
        const el = parseElectrical(bytes, dv, ch, version);
        if (el) electrical.push(el); else skip(ch.type);
      } else {
        skip(ch.type);
      }
    }

    // Determine dominant ceiling height on this floor from room records
    const heightCounts = new Map<number, number>();
    for (const r of rooms) {
      if (r.ceilingHeight !== undefined) {
        const k = Math.round(r.ceilingHeight * 8) / 8;
        heightCounts.set(k, (heightCounts.get(k) ?? 0) + 1);
      }
    }
    const z = x12 ? 295 : version === 3589 ? 477 : 0;
    const header = z && (fl.children[0]?.off ?? fl.end) >= fl.off + z + 17;
    const ceiling = header ? dv.getFloat64(fl.off + z + 9, true) : NaN;
    const elevation = header ? dv.getFloat64(fl.off + z, true) : NaN;
    const ceilingHeight = ceiling >= 36 && ceiling <= 600 ? ceiling : [...heightCounts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0];

    floors.push({
      index: idx,
      roofs,
      stairs,
      baseMolding,
      elevation: Math.abs(elevation) <= 100000 ? elevation : undefined,
      ceilingHeight,
      dimensions,
      lines,
      notes,
      walls,
      rooms,
      labels,
      cabinets,
      fixtures,
      electrical,
    });
  });

  const isLayout =
    floors.length <= 1 &&
    floors.every((f) => f.walls.length === 0) &&
    /\.layout$/i.test(metadata['Last Save File Path'] ?? metadata['First Save File Path'] ?? '');

  return {
    version,
    roofPitch,
    isLayout,
    product: metadata['Last Save Product'] ?? metadata['First Save Product'],
    build: metadata['Last Save Build'] ?? metadata['First Save Build'],
    metadata,
    wallTypes: [...wallTypeMap.values()],
    floors,
    unhandledCounts,
  };
}
