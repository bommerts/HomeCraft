// Pure dimension geometry: the measuring axis, the layout of a dimension
// string (dimension line, extension lines with gaps, tick marks/arrows,
// labels above the line reading from the bottom or right), angular
// dimensions, and the architectural text format. No DOM.

import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { formatAngle, formatLength, unitSystem, type UnitSystem } from '../../core/units';
import type { ArrowStyle, DimKind } from './types';

export interface DimDrawStyle {
  textSize: number;
  arrow: ArrowStyle;
  extGap: number;
  extOver: number;
}

/** Normalize an angle so text reads left-to-right or bottom-to-top: [-π/2, π/2). */
export function readableAngle(a: number): number {
  let t = Math.atan2(Math.sin(a), Math.cos(a));
  if (t >= Math.PI / 2 - 1e-9) t -= Math.PI;
  if (t < -Math.PI / 2 - 1e-9) t += Math.PI;
  return t;
}

/** Unit vector pointing "up" from text drawn at angle t (radians, clockwise on screen). */
export function textUp(t: number): Vec2 {
  return { x: Math.sin(t), y: -Math.cos(t) };
}

/** The measuring axis of a linear dimension. */
export function measureAxis(kind: DimKind, a: Vec2, b: Vec2, dirAngle?: number): Vec2 {
  switch (kind) {
    case 'horizontal':
      return { x: 1, y: 0 };
    case 'vertical':
      return { x: 0, y: 1 };
    case 'linear': {
      const t = dirAngle ?? 0;
      return { x: Math.cos(t), y: Math.sin(t) };
    }
    default: {
      const u = norm(sub(b, a));
      return u.x === 0 && u.y === 0 ? { x: 1, y: 0 } : u;
    }
  }
}

/**
 * Architectural dimension text: feet-inches with a dash (12'-6 1/2"),
 * otherwise the user's units. Follows the unit preference via formatLength.
 */
export function formatDim(value: number, units: UnitSystem = unitSystem()): string {
  const s = formatLength(value, units);
  return units === 'ft-in' ? s.replace(/' /, "'-") : s;
}

/** The label of one dimension segment: the override (with "<>" = the value) or the formatted value. */
export function dimLabel(value: number, override?: string, fmt: (v: number) => string = formatDim): string {
  const o = override?.trim();
  if (!o) return fmt(value);
  return o.includes('<>') ? o.replace(/<>/g, fmt(value)) : o;
}

/**
 * Grid rounding (Chief Architect's default): positions along a string are
 * rounded to the display precision first, so the segments always add up
 * to the rounded overall length. `positions` must be sorted.
 */
export function roundedSegments(positions: number[], step: number): number[] {
  if (positions.length < 2) return [];
  const base = positions[0];
  const r = (x: number): number => (step > 0 ? Math.round((x - base) / step) * step : x - base);
  const out: number[] = [];
  for (let i = 1; i < positions.length; i++) out.push(Math.max(0, r(positions[i]) - r(positions[i - 1])));
  return out;
}

/** Approximate text width in plan inches (matches the renderer's hit box). */
export function textWidth(text: string, size: number): number {
  return Math.max(...text.split('\n').map((l) => l.length)) * size * 0.6;
}

export interface DimText {
  at: Vec2;
  text: string;
  angle: number;
  value: number;
  /** Plan-space centre of the label box (for clicking). */
  center: Vec2;
  /** Leader from the segment to an offset label. */
  leader?: [Vec2, Vec2];
  /** The two ends of the segment it describes (on the dimension line). */
  seg: [Vec2, Vec2];
  /** Indexes (into the sorted points) of the segment's ends. */
  ends: [number, number];
}

export interface DimMark {
  at: Vec2;
  /** Unit vector the arrow points along (outward from its segment). */
  dir: Vec2;
}

export interface DimLayout {
  lines: [Vec2, Vec2][];
  exts: [Vec2, Vec2][];
  arcs: { c: Vec2; r: number; a0: number; a1: number; ccw: boolean }[];
  marks: DimMark[];
  /** Points where marks sit (one per located point), for ticks/dots. */
  feet: Vec2[];
  texts: DimText[];
  /** Measuring axis, its left normal, the text angle and its up vector. */
  u: Vec2;
  n: Vec2;
  angle: number;
  up: Vec2;
  /** The input points sorted along the axis, with their original indexes. */
  order: number[];
  /** Total measured value. */
  total: number;
}

/**
 * Layout of a linear dimension string. `points[0]` is the reference for
 * `offset` (signed distance of the dimension line along the left normal of
 * `axis`). `step` is the rounding step (0 = exact).
 */
export function linearLayout(points: Vec2[], axis: Vec2, offset: number, style: DimDrawStyle, label: (v: number) => string, step = 0): DimLayout {
  const u = norm(axis);
  const n = perp(u);
  const angle = readableAngle(Math.atan2(u.y, u.x));
  const up = textUp(angle);
  // Direction of reading along the line.
  const tdir = { x: Math.cos(angle), y: Math.sin(angle) };
  const lineC = dot(points[0], n) + offset;
  const idx = points.map((_, i) => i).sort((i, j) => dot(points[i], u) - dot(points[j], u));
  // Drop points at the same position along the axis (keep the one nearest the line).
  const order: number[] = [];
  for (const i of idx) {
    const prev = order[order.length - 1];
    if (prev !== undefined && Math.abs(dot(points[i], u) - dot(points[prev], u)) < 1e-3) {
      if (Math.abs(lineC - dot(points[i], n)) < Math.abs(lineC - dot(points[prev], n))) order[order.length - 1] = i;
      continue;
    }
    order.push(i);
  }
  const foot = (p: Vec2): Vec2 => add(p, scale(n, lineC - dot(p, n)));
  const feet = order.map((i) => foot(points[i]));
  const exts: [Vec2, Vec2][] = [];
  for (const i of order) {
    const p = points[i];
    const dd = lineC - dot(p, n);
    if (Math.abs(dd) <= style.extGap + 0.25) continue;
    const sgn = Math.sign(dd);
    exts.push([add(p, scale(n, sgn * style.extGap)), add(foot(p), scale(n, sgn * style.extOver))]);
  }
  const ss = order.map((i) => dot(points[i], u));
  const values = roundedSegments(ss, step);
  const total = values.reduce((s, v) => s + v, 0);
  const size = style.textSize;
  const lines: [Vec2, Vec2][] = [];
  const marks: DimMark[] = [];
  const texts: DimText[] = [];
  if (feet.length >= 2) {
    const ext = style.arrow === 'tick' ? size * 0.45 : 0;
    lines.push([add(feet[0], scale(u, -ext)), add(feet[feet.length - 1], scale(u, ext))]);
    const gap = size * 0.3;
    for (let k = 0; k + 1 < feet.length; k++) {
      const a = feet[k];
      const b = feet[k + 1];
      const segLen = dist(a, b);
      marks.push({ at: a, dir: scale(u, -1) }, { at: b, dir: u });
      const text = label(values[k]);
      const w = textWidth(text, size);
      const mid = scale(add(a, b), 0.5);
      let at = add(mid, scale(up, gap));
      let leader: [Vec2, Vec2] | undefined;
      if (w + size * 0.6 > segLen) {
        // Too tight for the label: past the end of the string, else on a second tier.
        const first = k === 0;
        const last = k === feet.length - 2;
        // Reading direction: "start" is where the text begins.
        const startIsA = dot(tdir, u) > 0;
        if (first || last) {
          const goStart = first && (!last || startIsA);
          const endPt = goStart ? (startIsA ? a : b) : startIsA ? b : a;
          const away = goStart ? scale(tdir, -1) : tdir;
          at = add(add(endPt, scale(away, w / 2 + size * 0.9)), scale(up, gap));
        } else {
          at = add(mid, scale(up, gap + size * 1.35));
          leader = [add(mid, scale(up, size * 0.15)), add(mid, scale(up, gap + size * 0.3))];
        }
      }
      texts.push({ at, text, angle, value: values[k], center: add(at, scale(up, size * 0.6)), leader, seg: [a, b], ends: [k, k + 1] });
    }
  }
  return { lines, exts, arcs: [], marks, feet, texts, u, n, angle, up, order, total };
}

/** Wrap into (-π, π]. */
function wrapPi(a: number): number {
  let t = Math.atan2(Math.sin(a), Math.cos(a));
  if (t <= -Math.PI) t += 2 * Math.PI;
  return t;
}

/**
 * Angular dimension at vertex c between rays toward a and b (the smaller
 * angle), drawn as an arc of radius r.
 */
export function angularLayout(c: Vec2, a: Vec2, b: Vec2, r: number, style: DimDrawStyle, label: (deg: number) => string = (v) => formatAngle(Math.round(v * 10) / 10)): DimLayout {
  const radius = Math.max(1, Math.abs(r) || Math.min(dist(c, a), dist(c, b)) * 0.6 || 24);
  const al = Math.atan2(a.y - c.y, a.x - c.x);
  const be = Math.atan2(b.y - c.y, b.x - c.x);
  const delta = wrapPi(be - al);
  const ccw = delta > 0;
  const a1 = al + delta;
  const deg = (Math.abs(delta) * 180) / Math.PI;
  const at = (ang: number, rr = radius): Vec2 => add(c, { x: Math.cos(ang) * rr, y: Math.sin(ang) * rr });
  const p0 = at(al);
  const p1 = at(a1);
  const exts: [Vec2, Vec2][] = [];
  for (const [p, ang] of [
    [a, al],
    [b, be],
  ] as const) {
    const d = dist(c, p);
    if (d < radius - style.extGap) exts.push([at(ang, d + style.extGap), at(ang, radius + style.extOver)]);
  }
  const tangent = (ang: number): Vec2 => ({ x: -Math.sin(ang), y: Math.cos(ang) });
  const s = ccw ? 1 : -1;
  const marks: DimMark[] = [
    { at: p0, dir: scale(tangent(al), -s) },
    { at: p1, dir: scale(tangent(a1), s) },
  ];
  const mid = al + delta / 2;
  const angle = readableAngle(mid + Math.PI / 2);
  const up = textUp(angle);
  const text = label(deg);
  const size = style.textSize;
  // Outside the arc, centred on the bisector.
  const outward = { x: Math.cos(mid), y: Math.sin(mid) };
  const center = add(at(mid), scale(outward, size * 0.9));
  const tAt = add(center, scale(up, -size * 0.6));
  const u = { x: Math.cos(angle), y: Math.sin(angle) };
  return {
    lines: [],
    exts,
    arcs: [{ c, r: radius, a0: al, a1, ccw }],
    marks,
    feet: [p0, p1],
    texts: [{ at: tAt, text, angle, value: deg, center, seg: [p0, p1], ends: [0, 1] }],
    u,
    n: perp(u),
    angle,
    up,
    order: [0, 1],
    total: deg,
  };
}

/** Direction of an architectural tick at a foot: a 45° slash in the text frame. */
export function tickDir(layoutAngle: number): Vec2 {
  const t = { x: Math.cos(layoutAngle), y: Math.sin(layoutAngle) };
  return norm(add(t, textUp(layoutAngle)));
}
