// Pure dimension geometry: the measuring axis, the layout of a dimension
// string (dimension line, extension lines with gaps, tick marks/arrows,
// labels above, on or below the line reading from the bottom or right,
// moved and rotated labels, leading/trailing text, running dimensions),
// angular dimensions, and the number formats of dimension labels. No DOM.

import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { formatAngle, formatLength, fractionPrecision, unitSystem, type UnitSystem } from '../../core/units';
import type { ArrowStyle, DimFormat, DimKind, DimSegment } from './types';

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

// ---------------------------------------------------------------------------
// Number formats

function gcd(a: number, b: number): number {
  return b === 0 ? a : gcd(b, a % b);
}

/** Whole inches and a reduced fraction: "6 1/2", "3/8", "6". */
function inchText(units: number, steps: number): string {
  const whole = Math.floor(units / steps);
  const frac = units - whole * steps;
  if (frac <= 0) return String(whole);
  const g = gcd(frac, steps);
  return whole > 0 ? `${whole} ${frac / g}/${steps / g}` : `${frac / g}/${steps / g}`;
}

function trimZeros(s: string): string {
  return s.includes('.') ? s.replace(/\.?0+$/, '') : s;
}

/**
 * A dimension number in a format (Chief's PRIMARY FORMAT): feet-inches with
 * a dash (12'-6 1/2"), inches, decimal feet, mm, cm or m. Units 'default'
 * follow Preferences; fraction 0 uses the Preferences precision.
 */
export function formatDimNumber(value: number, f: Partial<DimFormat> = {}): string {
  if (!Number.isFinite(value)) return '—';
  const units: Exclude<DimFormat['units'], 'default'> = !f.units || f.units === 'default' ? unitSystem() : f.units;
  const sign = value < -1e-9 ? '-' : '';
  const abs = Math.abs(value);
  const ind = f.indicators ?? true;
  const steps = f.fraction && f.fraction > 0 ? Math.round(f.fraction) : fractionPrecision();
  const dec = Math.max(0, Math.min(8, Math.round(f.decimals ?? 0)));
  const decText = (x: number): string => {
    const s = x.toFixed(dec);
    return f.trailingZeros === false || !f.units || f.units === 'default' ? trimZeros(s) : s;
  };
  switch (units) {
    case 'ft-in': {
      const n = Math.round(abs * steps);
      if (f.asInches && abs <= (f.asInchesBelow ?? 12) + 1e-9) return `${sign}${inchText(n, steps)}${ind ? '"' : ''}`;
      const feet = Math.floor(n / (12 * steps));
      const rest = n - feet * 12 * steps;
      if (feet === 0 && !f.leadingZeros) return `${sign}${inchText(rest, steps)}${ind ? '"' : ''}`;
      if (rest === 0 && f.trailingZeros === false) return `${sign}${feet}${ind ? "'" : ''}`;
      return `${sign}${feet}${ind ? "'" : ''}-${inchText(rest, steps)}${ind ? '"' : ''}`;
    }
    case 'in':
      return `${sign}${inchText(Math.round(abs * steps), steps)}${ind ? '"' : ''}`;
    case 'ft':
      return `${sign}${decText(abs / 12)}${ind ? "'" : ''}`;
    case 'mm':
    case 'cm':
    case 'm': {
      if (!f.units || f.units === 'default') return formatLength(value, units);
      const k = units === 'mm' ? 25.4 : units === 'cm' ? 2.54 : 0.0254;
      return `${sign}${decText(abs * k)}${ind ? ` ${units}` : ''}`;
    }
  }
}

/**
 * Architectural dimension text: feet-inches with a dash (12'-6 1/2"),
 * otherwise the user's units. Follows the unit preference.
 */
export function formatDim(value: number, units: UnitSystem = unitSystem()): string {
  return formatDimNumber(value, { units });
}

/** The label of one dimension segment: the override (with "<>" = the value) or the formatted value. */
export function dimLabel(value: number, override?: string, fmt: (v: number) => string = formatDim): string {
  const o = override?.trim();
  if (!o) return fmt(value);
  return o.includes('<>') ? o.replace(/<>/g, fmt(value)) : o;
}

/** Rounded Value Indicators: "~" before and "+"/"-" after a value shown rounded. */
export function roundMarks(text: string, shown: number, actual: number, plus: boolean, tilde: boolean): string {
  if (Math.abs(shown - actual) < 1e-4) return text;
  let t = text;
  if (plus) t += actual > shown ? '+' : '-';
  if (tilde) t = `~${t}`;
  return t;
}

/** A segment label with Additional Text: leading text, the value (unless suppressed), trailing text. */
export function segmentText(valueText: string, seg?: DimSegment): string {
  if (!seg) return valueText;
  return [seg.lead?.trim(), seg.suppress ? '' : valueText, seg.trail?.trim()].filter(Boolean).join(' ');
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

/** Distance rounding: each segment rounded on its own. */
export function distanceRoundedSegments(positions: number[], step: number): number[] {
  const out: number[] = [];
  for (let i = 1; i < positions.length; i++) {
    const d = positions[i] - positions[i - 1];
    out.push(step > 0 ? Math.round(d / step) * step : d);
  }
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
  /** Plan-space centre of the label box (for clicking and its handles). */
  center: Vec2;
  /** Where `at` is on the text. */
  baseline: 'bottom' | 'middle' | 'top';
  /** Leader from the segment to an offset label. */
  leader?: [Vec2, Vec2];
  /** The two ends of the segment it describes (on the dimension line). */
  seg: [Vec2, Vec2];
  /** Indexes (into the sorted points) of the segment's ends. */
  ends: [number, number];
  /** The secondary-format label (under the primary one). */
  secondary?: boolean;
  /** The label's automatic centre (before a moved label's offset). */
  home: Vec2;
}

export interface DimMark {
  at: Vec2;
  /** Unit vector the arrow points along (outward from its segment). */
  dir: Vec2;
}

export interface DimLayout {
  lines: [Vec2, Vec2][];
  exts: [Vec2, Vec2][];
  /** For each extension line: the index of the point it locates, and whether it is a centerline. */
  extIdx: number[];
  extCenter: boolean[];
  arcs: { c: Vec2; r: number; a0: number; a1: number; ccw: boolean }[];
  marks: DimMark[];
  /** Points where marks sit (one per located point), for ticks/dots. */
  feet: Vec2[];
  texts: DimText[];
  /** Running dimensions: the origin (drawn as a circle). */
  origin?: Vec2;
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

export interface LinearOptions {
  textPos?: 'above' | 'centered' | 'below';
  /** Secondary-format label of a value. */
  label2?: (v: number, raw: number) => string;
  /** Segment options by the original index of the segment's first point. */
  seg?: (startIdx: number) => DimSegment | undefined;
  /** True to leave a segment without a label (Display Wall Widths off). */
  blank?: (i: number, j: number) => boolean;
  /** Per extension line (by original point index): its gap, length past the line, centerline mark. */
  ext?: (i: number) => { gap?: number; over?: number; center?: boolean } | undefined;
  /** Extension lengths: a gap at the object (default) or a fixed length towards it. */
  extToward?: number;
  rounding?: 'grid' | 'distance';
  running?: boolean;
  /** Leader lines for offset labels (default on). */
  leaders?: boolean;
}

/**
 * Layout of a linear dimension string. `points[0]` is the reference for
 * `offset` (signed distance of the dimension line along the left normal of
 * `axis`). `step` is the rounding step (0 = exact).
 */
export function linearLayout(points: Vec2[], axis: Vec2, offset: number, style: DimDrawStyle, label: (v: number, raw: number) => string, step = 0, opts: LinearOptions = {}): DimLayout {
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
  const extIdx: number[] = [];
  const extCenter: boolean[] = [];
  for (const i of order) {
    const p = points[i];
    const eo = opts.ext?.(i);
    const gap = eo?.gap ?? style.extGap;
    const over = eo?.over ?? style.extOver;
    const dd = lineC - dot(p, n);
    if (Math.abs(dd) <= gap + 0.25 && !eo?.center) continue;
    const sgn = Math.sign(dd) || 1;
    let start = add(p, scale(n, sgn * gap));
    if (opts.extToward !== undefined && opts.extToward > 0 && Math.abs(dd) - gap > opts.extToward) start = add(foot(p), scale(n, -sgn * opts.extToward));
    exts.push([start, add(foot(p), scale(n, sgn * over))]);
    extIdx.push(i);
    extCenter.push(!!eo?.center);
  }
  const ss = order.map((i) => dot(points[i], u));
  const values = opts.rounding === 'distance' ? distanceRoundedSegments(ss, step) : roundedSegments(ss, step);
  const raws = ss.slice(1).map((s, k) => s - ss[k]);
  const total = values.reduce((s, v) => s + v, 0);
  const size = style.textSize;
  const lines: [Vec2, Vec2][] = [];
  const marks: DimMark[] = [];
  const texts: DimText[] = [];
  const pos = opts.textPos ?? 'above';
  const leaders = opts.leaders !== false;
  let origin: Vec2 | undefined;
  if (feet.length >= 2) {
    const ext = style.arrow === 'tick' ? size * 0.45 : 0;
    lines.push([add(feet[0], scale(u, -ext)), add(feet[feet.length - 1], scale(u, ext))]);
    const gap = size * 0.3;
    // Where the primary label sits relative to the line, and the secondary one.
    const place = (mid: Vec2, secondary: boolean): { at: Vec2; baseline: DimText['baseline']; center: Vec2 } => {
      const two = !!opts.label2;
      let where: 'above' | 'on' | 'below' | 'below2' = pos === 'centered' ? (two ? 'above' : 'on') : pos === 'below' ? 'below' : 'above';
      if (secondary) where = pos === 'below' ? 'below2' : 'below';
      switch (where) {
        case 'on':
          return { at: mid, baseline: 'middle', center: mid };
        case 'below': {
          const at = add(mid, scale(up, -gap));
          return { at, baseline: 'top', center: add(at, scale(up, -size * 0.6)) };
        }
        case 'below2': {
          const at = add(mid, scale(up, -gap - size * 1.3));
          return { at, baseline: 'top', center: add(at, scale(up, -size * 0.6)) };
        }
        default: {
          const at = add(mid, scale(up, gap));
          return { at, baseline: 'bottom', center: add(at, scale(up, size * 0.6)) };
        }
      }
    };
    // Tight labels lifted onto further tiers do not overlap each other.
    let lastTier: { s0: number; s1: number; tier: number } | null = null;
    for (let k = 0; k + 1 < feet.length; k++) {
      const a = feet[k];
      const b = feet[k + 1];
      marks.push({ at: a, dir: scale(u, -1) }, { at: b, dir: u });
      if (opts.running) continue;
      const i0 = order[k];
      const i1 = order[k + 1];
      if (opts.blank?.(i0, i1)) continue;
      const seg = opts.seg?.(dot(points[i0], u) <= dot(points[i1], u) ? i0 : i1);
      if (seg?.blank) continue;
      const segLen = dist(a, b);
      const mid = scale(add(a, b), 0.5);
      const primary = segmentText(label(values[k], raws[k]), seg);
      const second = opts.label2 ? segmentText(opts.label2(values[k], raws[k]), seg?.suppress ? seg : undefined) : '';
      const w = Math.max(textWidth(primary, size), second ? textWidth(second, size) : 0);
      const entries: { text: string; secondary: boolean }[] = [{ text: primary, secondary: false }];
      if (second && !seg?.suppress) entries.push({ text: second, secondary: true });
      let shift = { x: 0, y: 0 };
      let leader: [Vec2, Vec2] | undefined;
      if (w + size * 0.6 > segLen && seg?.dx === undefined && seg?.dy === undefined) {
        // Too tight for the label: past the end of the string, else on a further tier.
        const first = k === 0;
        const last = k === feet.length - 2;
        // Reading direction: "start" is where the text begins.
        const startIsA = dot(tdir, u) > 0;
        if (first || last) {
          const goStart = first && (!last || startIsA);
          const endPt = goStart ? (startIsA ? a : b) : startIsA ? b : a;
          const away = goStart ? scale(tdir, -1) : tdir;
          shift = sub(add(endPt, scale(away, w / 2 + size * 0.9)), mid);
        } else {
          const s = dot(mid, tdir);
          const s0 = s - w / 2 - size * 0.3;
          const s1 = s + w / 2 + size * 0.3;
          const tier: number = lastTier && s0 < lastTier.s1 && s1 > lastTier.s0 ? lastTier.tier + 1 : 1;
          lastTier = { s0, s1, tier };
          const dir = pos === 'below' ? -1 : 1;
          shift = scale(up, dir * (size * 1.35 * tier + (opts.label2 ? size * 1.3 : 0)));
          if (leaders) leader = [add(mid, scale(up, dir * size * 0.15)), add(mid, scale(up, dir * (gap + size * 0.3 + size * 1.35 * (tier - 1))))];
        }
      }
      if (seg?.dx !== undefined || seg?.dy !== undefined) {
        shift = { x: seg?.dx ?? 0, y: seg?.dy ?? 0 };
        if (leaders && Math.hypot(shift.x, shift.y) > size * 1.6) leader = [mid, add(mid, scale(norm(shift), Math.max(0, Math.hypot(shift.x, shift.y) - size * 0.9)))];
      }
      for (const e of entries) {
        const pl = place(mid, e.secondary);
        let at = add(pl.at, shift);
        let center = add(pl.center, shift);
        let baseline = pl.baseline;
        let ang = angle;
        if (seg?.angle !== undefined) {
          ang = seg.angle;
          at = center;
          baseline = 'middle';
        }
        center = baseline === 'middle' ? at : center;
        texts.push({ at, text: e.text, angle: ang, value: values[k], center, baseline, leader: e.secondary ? undefined : leader, seg: [a, b], ends: [k, k + 1], secondary: e.secondary || undefined, home: pl.center });
      }
    }
    if (opts.running) {
      // Running: the distance from the origin at every extension, the origin marked with a circle.
      origin = feet[0];
      let acc = 0;
      let accRaw = 0;
      for (let k = 1; k < feet.length; k++) {
        acc += values[k - 1];
        accRaw += raws[k - 1];
        const i = order[k];
        const seg = opts.seg?.(i);
        if (seg?.blank) continue;
        const text = segmentText(label(acc, accRaw), seg);
        const eo = opts.ext?.(i);
        const over = eo?.over ?? style.extOver;
        const lift = scale(up, (pos === 'below' ? -1 : 1) * (over + gap));
        let at = add(add(feet[k], lift), { x: seg?.dx ?? 0, y: seg?.dy ?? 0 });
        const baseline: DimText['baseline'] = seg?.angle !== undefined ? 'middle' : pos === 'below' ? 'top' : 'bottom';
        const home = add(add(feet[k], lift), scale(up, (pos === 'below' ? -1 : 1) * size * 0.6));
        const center = baseline === 'middle' ? at : add(at, scale(up, (pos === 'below' ? -1 : 1) * size * 0.6));
        if (seg?.angle !== undefined) at = center;
        texts.push({ at, text, angle: seg?.angle ?? angle, value: acc, center, baseline, seg: [feet[0], feet[k]], ends: [0, k], home });
      }
    }
  }
  return { lines, exts, extIdx, extCenter, arcs: [], marks, feet, texts, origin, u, n, angle, up, order, total };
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
  const extIdx: number[] = [];
  for (const [p, ang, i] of [
    [a, al, 0],
    [b, be, 1],
  ] as const) {
    const d = dist(c, p);
    if (d < radius - style.extGap) {
      exts.push([at(ang, d + style.extGap), at(ang, radius + style.extOver)]);
      extIdx.push(i);
    }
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
    extIdx,
    extCenter: extIdx.map(() => false),
    arcs: [{ c, r: radius, a0: al, a1, ccw }],
    marks,
    feet: [p0, p1],
    texts: [{ at: tAt, text, angle, value: deg, center, baseline: 'bottom', seg: [p0, p1], ends: [0, 1], home: center }],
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
