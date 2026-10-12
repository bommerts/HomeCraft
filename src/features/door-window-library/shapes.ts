// Pure 2D geometry for door and window elevations: arch curves, opening
// outlines, polygon insets/offsets, muntin (lite) patterns and size codes.
// Coordinates here are elevation coordinates: x across the opening (0 at
// its center), y up from the bottom of the opening (or from an arch's
// spring line).

import type { Vec2 } from '../../core/geometry';
import { isMetric } from '../../core/units';
import { WINDOW_ABBR } from './styles';
import type { ArchType, LiteStyle } from './types';

// ---------------------------------------------------------------------------
// Size codes

/** One dimension as feet then inches digits: 36 -> "30", 80 -> "68", 34 -> "210", 192 -> "160". */
function ftInDigits(inches: number): string {
  const total = Math.max(0, Math.round(inches));
  const ft = Math.floor(total / 12);
  return `${ft}${total - ft * 12}`;
}

/**
 * Chief Architect style size label: width then height in feet-inches digits
 * ("3068" = 3'0" x 6'8"), or "900x2100" (millimetres) in metric plans.
 */
export function sizeCode(width: number, height: number, metric = isMetric()): string {
  if (metric) return `${Math.round(width * 25.4)}x${Math.round(height * 25.4)}`;
  return `${ftInDigits(width)}${ftInDigits(height)}`;
}

/** Chief's automatic window label: width and height, then the type ("3040 DH") [M p.614]. */
export function windowLabel(width: number, height: number, family: string, metric = isMetric()): string {
  const abbr = WINDOW_ABBR[family as keyof typeof WINDOW_ABBR];
  const code = sizeCode(width, height, metric);
  return abbr ? `${code} ${abbr}` : code;
}

// ---------------------------------------------------------------------------
// Arches

/**
 * The rise actually used for an arch on an opening `w` wide and `h` high:
 * round tops are always half the width, segments at most half the width,
 * and every arch leaves at least 1" of straight jamb.
 */
export function effectiveRise(type: ArchType, w: number, h: number, rise: number): number {
  if (type === 'none') return 0;
  let r = type === 'round' ? w / 2 : rise;
  if (type === 'segment') r = Math.min(r, w / 2);
  r = Math.min(r, h - 1);
  return r > 0.25 ? r : 0;
}

/** A pleasing default rise for an arch type on an opening `w` wide. */
export function defaultRise(type: ArchType, w: number): number {
  switch (type) {
    case 'round':
      return w / 2;
    case 'segment':
      return Math.min(8, w / 4);
    case 'gothic':
      return w * 0.75;
    case 'tudor':
      return w / 4;
    default:
      return w / 3;
  }
}

/**
 * Points of an arch from the left spring point (-w/2, 0) over the top to the
 * right spring point (w/2, 0); y is measured up from the spring line and the
 * apex is at (0, rise). `segments` is the number of edges (kept even so the
 * apex is a vertex).
 */
export function archCurve(type: ArchType, w: number, rise: number, segments = 24): Vec2[] {
  const n = Math.max(2, Math.round(segments / 2) * 2);
  const half = w / 2;
  if (type === 'none' || rise <= 0 || w <= 0) return [{ x: -half, y: 0 }, { x: half, y: 0 }];
  const out: Vec2[] = [];
  switch (type) {
    case 'round':
    case 'segment': {
      // Circle through both spring points and the apex.
      const R = (half * half + rise * rise) / (2 * rise);
      const cy = rise - R;
      // (+ 0 turns -0 into 0 so a half circle starts at +180°, not -180°.)
      const a0 = Math.atan2(-cy + 0, -half);
      const a1 = Math.atan2(-cy + 0, half);
      for (let i = 0; i <= n; i++) {
        const a = a0 + ((a1 - a0) * i) / n;
        out.push({ x: R * Math.cos(a), y: cy + R * Math.sin(a) });
      }
      break;
    }
    case 'elliptical':
      for (let i = 0; i <= n; i++) {
        const t = Math.PI - (Math.PI * i) / n;
        out.push({ x: half * Math.cos(t), y: rise * Math.sin(t) });
      }
      break;
    case 'gothic': {
      // Two arcs, each centred on the spring line on the opposite side of the
      // middle. A gothic arch needs a rise over half the width to be pointed;
      // lower ones are drawn as a flattened (Tudor) point.
      if (rise <= half) return archCurve('tudor', w, rise, segments);
      const cx = (rise * rise - half * half) / w;
      const R = cx + half;
      const apexA = Math.atan2(rise, -cx);
      const m = n / 2;
      for (let i = 0; i <= m; i++) {
        const a = Math.PI + ((apexA - Math.PI) * i) / m;
        out.push({ x: cx + R * Math.cos(a), y: R * Math.sin(a) });
      }
      for (let i = m - 1; i >= 0; i--) out.push({ x: -out[i].x, y: out[i].y });
      break;
    }
    case 'tudor': {
      // A flattened pointed arch: steep shoulders that ease into a shallow point.
      const m = n / 2;
      for (let i = 0; i <= m; i++) {
        const s = i / m;
        out.push({ x: -half * (1 - s * s), y: rise * s });
      }
      for (let i = m - 1; i >= 0; i--) out.push({ x: -out[i].x, y: out[i].y });
      break;
    }
  }
  // Exact spring points and apex.
  out[0] = { x: -half, y: 0 };
  out[out.length - 1] = { x: half, y: 0 };
  return out;
}

/**
 * Closed outline (counter-clockwise, y up) of an opening `w` x `h` whose top
 * is an arch of `rise` (0 = square top), from the bottom-left corner.
 */
export function openingOutline(w: number, h: number, type: ArchType = 'none', rise = 0, segments = 24): Vec2[] {
  const half = w / 2;
  if (type === 'none' || rise <= 0) {
    return [
      { x: -half, y: 0 },
      { x: half, y: 0 },
      { x: half, y: h },
      { x: -half, y: h },
    ];
  }
  const spring = h - rise;
  const curve = archCurve(type, w, rise, segments).map((p) => ({ x: p.x, y: p.y + spring }));
  const pts: Vec2[] = [{ x: -half, y: 0 }, { x: half, y: 0 }];
  for (let i = curve.length - 1; i >= 0; i--) pts.push(curve[i]);
  return dedupe(pts);
}

/** Round (elliptical) or octagonal window outline inscribed in w x h, from y = 0 to h. */
export function shapeOutline(shape: 'round' | 'octagon', w: number, h: number, segments = 48): Vec2[] {
  const cy = h / 2;
  if (shape === 'round') {
    const pts: Vec2[] = [];
    for (let i = 0; i < segments; i++) {
      const a = -Math.PI / 2 + (i / segments) * Math.PI * 2;
      pts.push({ x: (w / 2) * Math.cos(a), y: cy + (h / 2) * Math.sin(a) });
    }
    return pts;
  }
  const c = Math.min(w, h) / (2 + Math.SQRT2);
  const x = w / 2;
  return [
    { x: -x + c, y: 0 },
    { x: x - c, y: 0 },
    { x, y: c },
    { x, y: h - c },
    { x: x - c, y: h },
    { x: -x + c, y: h },
    { x: -x, y: h - c },
    { x: -x, y: c },
  ];
}

function dedupe(pts: Vec2[]): Vec2[] {
  const out: Vec2[] = [];
  for (const p of pts) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(last.x - p.x, last.y - p.y) > 1e-6) out.push(p);
  }
  if (out.length > 2 && Math.hypot(out[0].x - out[out.length - 1].x, out[0].y - out[out.length - 1].y) < 1e-6) out.pop();
  return out;
}

export function signedArea(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

export function isConvex(poly: Vec2[]): boolean {
  const n = poly.length;
  if (n < 3) return false;
  let sign = 0;
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % n];
    const c = poly[(i + 2) % n];
    const cr = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
    if (Math.abs(cr) < 1e-9) continue;
    const s = Math.sign(cr);
    if (sign === 0) sign = s;
    else if (s !== sign) return false;
  }
  return true;
}

/**
 * Offset a closed polygon: positive `d` moves edges outward, negative inward
 * (mitred corners, mitre length limited). Works for any winding.
 */
export function offsetPolygon(poly: Vec2[], d: number): Vec2[] {
  const n = poly.length;
  if (n < 3 || d === 0) return poly.map((p) => ({ ...p }));
  // Shrinking a convex shape: clip by each inset edge, so edges shorter than
  // the inset (e.g. the 1" jambs under a half-round top) vanish cleanly.
  if (d < 0 && isConvex(poly)) return insetConvex(poly, -d);
  const ccw = signedArea(poly) > 0 ? 1 : -1;
  // Outward normal of edge i (poly[i] -> poly[i+1]).
  const normals = poly.map((p, i) => {
    const q = poly[(i + 1) % n];
    const dx = q.x - p.x;
    const dy = q.y - p.y;
    const L = Math.hypot(dx, dy) || 1;
    return { x: (ccw * dy) / L, y: (-ccw * dx) / L };
  });
  return poly.map((p, i) => miter(p, normals[(i - 1 + n) % n], normals[i], d));
}

/** Shrink a convex polygon by d (> 0): the intersection of its edges' inward half-planes. */
export function insetConvex(poly: Vec2[], d: number): Vec2[] {
  const ccw = signedArea(poly) > 0 ? 1 : -1;
  let out = poly.map((p) => ({ ...p }));
  const n = poly.length;
  for (let i = 0; i < n && out.length >= 3; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % n];
    const L = Math.hypot(q.x - p.x, q.y - p.y);
    if (L < 1e-9) continue;
    // Inward unit normal and the offset line through p + nrm * d.
    const nx = (-ccw * (q.y - p.y)) / L;
    const ny = (ccw * (q.x - p.x)) / L;
    const side = (a: Vec2): number => (a.x - p.x) * nx + (a.y - p.y) * ny - d;
    const next: Vec2[] = [];
    for (let k = 0; k < out.length; k++) {
      const a = out[k];
      const b = out[(k + 1) % out.length];
      const sa = side(a);
      const sb = side(b);
      if (sa >= 0) next.push(a);
      if ((sa >= 0) !== (sb >= 0)) {
        const t = sa / (sa - sb);
        next.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
      }
    }
    out = next;
  }
  return dedupe(out);
}

/** Offset an open polyline sideways by d along its left (+) normal (y up, x right: left of travel). */
export function offsetPolyline(pts: Vec2[], d: number): Vec2[] {
  const n = pts.length;
  if (n < 2) return pts.map((p) => ({ ...p }));
  const normals: Vec2[] = [];
  for (let i = 0; i + 1 < n; i++) {
    const dx = pts[i + 1].x - pts[i].x;
    const dy = pts[i + 1].y - pts[i].y;
    const L = Math.hypot(dx, dy) || 1;
    normals.push({ x: -dy / L, y: dx / L });
  }
  return pts.map((p, i) => {
    const a = normals[Math.max(0, i - 1)];
    const b = normals[Math.min(normals.length - 1, i)];
    return miter(p, a, b, d);
  });
}

function miter(p: Vec2, a: Vec2, b: Vec2, d: number): Vec2 {
  let mx = a.x + b.x;
  let my = a.y + b.y;
  const L = Math.hypot(mx, my);
  if (L < 1e-9) return { x: p.x + a.x * d, y: p.y + a.y * d };
  mx /= L;
  my /= L;
  const cos = mx * a.x + my * a.y;
  const k = d / Math.max(cos, 0.35);
  return { x: p.x + mx * k, y: p.y + my * k };
}

// ---------------------------------------------------------------------------
// Clipping

/** Clip segment a-b to a convex polygon (Cyrus-Beck). Null if it misses. */
export function clipSegmentConvex(a: Vec2, b: Vec2, poly: Vec2[]): [Vec2, Vec2] | null {
  const n = poly.length;
  const ccw = signedArea(poly) > 0 ? 1 : -1;
  let t0 = 0;
  let t1 = 1;
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  for (let i = 0; i < n; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % n];
    // Inward normal.
    const nx = -ccw * (q.y - p.y);
    const ny = ccw * (q.x - p.x);
    const num = nx * (a.x - p.x) + ny * (a.y - p.y);
    const den = nx * dx + ny * dy;
    if (Math.abs(den) < 1e-12) {
      if (num < 0) return null;
      continue;
    }
    const t = -num / den;
    if (den > 0) t0 = Math.max(t0, t);
    else t1 = Math.min(t1, t);
    if (t0 > t1) return null;
  }
  if (t1 - t0 < 1e-6) return null;
  return [
    { x: a.x + dx * t0, y: a.y + dy * t0 },
    { x: a.x + dx * t1, y: a.y + dy * t1 },
  ];
}

export function bounds(poly: Vec2[]): { x0: number; y0: number; x1: number; y1: number } {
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

// ---------------------------------------------------------------------------
// Lites (muntin grids)

/** Where a pane sits: a whole sash, or the upper/lower sash of a hung window. */
export type PanePos = 'single' | 'upper' | 'lower';

/**
 * Muntin centre lines for a glass pane outline, clipped to the pane.
 * Colonial: roughly 10"-14" lites; prairie: a border of narrow lites;
 * craftsman: vertical bars across the top; diamond: a 45° lattice.
 */
export function liteLines(style: LiteStyle, pane: Vec2[], pos: PanePos = 'single', grid: { cols: number; rows: number } = { cols: 0, rows: 0 }): [Vec2, Vec2][] {
  if (style === 'none' || pane.length < 3) return [];
  const b = bounds(pane);
  const pw = b.x1 - b.x0;
  const ph = b.y1 - b.y0;
  if (pw < 4 || ph < 4) return [];
  const raw: [Vec2, Vec2][] = [];
  const V = (x: number, ya = b.y0 - 1, yb = b.y1 + 1): void => void raw.push([{ x, y: ya }, { x, y: yb }]);
  const H = (y: number, xa = b.x0 - 1, xb = b.x1 + 1): void => void raw.push([{ x: xa, y }, { x: xb, y }]);
  switch (style) {
    case 'colonial': {
      // Chief's Lites Across / Down, else about 12" x 13" lites.
      const cols = grid.cols > 0 ? grid.cols : Math.max(1, Math.round(pw / 12));
      const rows = grid.rows > 0 ? grid.rows : Math.max(1, Math.round(ph / 13));
      for (let i = 1; i < cols; i++) V(b.x0 + (pw * i) / cols);
      for (let j = 1; j < rows; j++) H(b.y0 + (ph * j) / rows);
      break;
    }
    case 'prairie': {
      const m = Math.min(3.5, pw / 5, ph / 5);
      V(b.x0 + m);
      V(b.x1 - m);
      if (pos !== 'lower') H(b.y1 - m);
      if (pos !== 'upper') H(b.y0 + m);
      break;
    }
    case 'craftsman': {
      if (pos === 'lower') break;
      const bars = pw > 40 ? 3 : 2;
      const top = pos === 'upper' ? b.y0 - 1 : b.y1 - Math.min(ph * 0.3, 16);
      for (let i = 1; i <= bars; i++) V(b.x0 + (pw * i) / (bars + 1), top, b.y1 + 1);
      if (pos === 'single') H(top);
      break;
    }
    case 'diamond': {
      const s = Math.max(5, Math.min(8, pw / 3));
      const cx = (b.x0 + b.x1) / 2;
      const span = pw + ph + 2 * s;
      for (let k = -Math.ceil(span / s); k <= Math.ceil(span / s); k++) {
        const c = cx + k * s;
        // y - y0 = (x - c) and y - y0 = -(x - c) through the pane's bottom at x = c.
        raw.push([{ x: c - span, y: b.y0 - span }, { x: c + span, y: b.y0 + span }]);
        raw.push([{ x: c - span, y: b.y0 + span }, { x: c + span, y: b.y0 - span }]);
      }
      break;
    }
  }
  const convex = isConvex(pane);
  const rect = [
    { x: b.x0, y: b.y0 },
    { x: b.x1, y: b.y0 },
    { x: b.x1, y: b.y1 },
    { x: b.x0, y: b.y1 },
  ];
  const out: [Vec2, Vec2][] = [];
  for (const [a, c] of raw) {
    const seg = clipSegmentConvex(a, c, convex ? pane : rect);
    if (seg && Math.hypot(seg[1].x - seg[0].x, seg[1].y - seg[0].y) > 1) out.push(seg);
  }
  return out;
}
