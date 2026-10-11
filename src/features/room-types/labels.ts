// Room label content: interior dimensions measured in the frame of the
// room's longest wall, interior and standard areas, and the plan's Room
// Labels defaults. Pure functions (no DOM), unit-tested.

import { add, dot, lineIntersect, norm, perp, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlanSettings, RoomTag } from '../../core/model';
import { formatLength, unitSystem, type UnitSystem } from '../../core/units';

export interface RoomLabelDefaults {
  /** Show the room name (custom name or type label). */
  name: boolean;
  /** Show interior dimensions (layer room-dims). */
  dims: boolean;
  /** Show the room's area. */
  area: boolean;
  /** Which area the label reports. */
  areaKind: 'interior' | 'standard';
  /** Name text size (cap height) in plan inches. */
  size: number;
  /** Print names in capitals (KITCHEN). */
  uppercase: boolean;
  /** Unspecified rooms without a name: show their size, or nothing. */
  unspecified: 'size' | 'none';
}

declare module '../../core/model' {
  interface PlanSettings {
    /** Room label defaults (Default Settings > Room Labels). */
    roomLabels?: RoomLabelDefaults;
  }
}

export const LABEL_DEFAULTS: RoomLabelDefaults = {
  name: true,
  dims: true,
  area: true,
  areaKind: 'interior',
  size: 9,
  uppercase: false,
  unspecified: 'size',
};

/** The plan's label defaults with every key filled in. */
export function labelDefaults(settings: Pick<PlanSettings, 'roomLabels'>): RoomLabelDefaults {
  return { ...LABEL_DEFAULTS, ...(settings.roomLabels ?? {}) };
}

/** Which label parts a room shows (per-room toggles over the plan defaults). */
export function labelParts(tag: RoomTag | undefined, defaults: RoomLabelDefaults): { name: boolean; dims: boolean; area: boolean } {
  const o = tag?.labelOptions ?? {};
  return { name: o.name ?? defaults.name, dims: o.dims ?? defaults.dims, area: o.area ?? defaults.area };
}

// ---------------------------------------------------------------------------
// Dimensions

export interface RoomFrame {
  /** Unit axis the first dimension is measured along (the more horizontal of the longest wall's two axes). */
  u: Vec2;
  /** Unit axis of the second dimension (perpendicular to u). */
  v: Vec2;
  /** Extent along u and along v (inches). */
  width: number;
  depth: number;
  /** Center of the extents box. */
  center: Vec2;
  /** Angle of u in radians, in (-π/2, π/2]: 0 for a room square to the screen. */
  angle: number;
}

/**
 * The room's extents measured in the frame of its longest edge, so a room
 * drawn at an angle still reports its true size. The first dimension runs
 * along whichever of that edge's two axes is closer to horizontal.
 */
export function roomFrame(poly: Vec2[]): RoomFrame {
  let best = -1;
  let dir: Vec2 = { x: 1, y: 0 };
  for (let i = 0; i < poly.length; i++) {
    const e = sub(poly[(i + 1) % poly.length], poly[i]);
    const L = Math.hypot(e.x, e.y);
    // Prefer the earlier edge on (near) ties so the frame is stable.
    if (L > best + 1e-6) {
      best = L;
      dir = norm(e);
    }
  }
  let u = Math.abs(dir.x) >= Math.abs(dir.y) - 1e-9 ? dir : perp(dir);
  if (u.x < -1e-9 || (Math.abs(u.x) < 1e-9 && u.y < 0)) u = scale(u, -1);
  const v = perp(u);
  let u0 = Infinity;
  let u1 = -Infinity;
  let v0 = Infinity;
  let v1 = -Infinity;
  for (const p of poly) {
    const a = dot(p, u);
    const b = dot(p, v);
    u0 = Math.min(u0, a);
    u1 = Math.max(u1, a);
    v0 = Math.min(v0, b);
    v1 = Math.max(v1, b);
  }
  if (!poly.length) return { u, v, width: 0, depth: 0, center: { x: 0, y: 0 }, angle: 0 };
  const center = add(scale(u, (u0 + u1) / 2), scale(v, (v0 + v1) / 2));
  let angle = Math.atan2(u.y, u.x);
  if (angle <= -Math.PI / 2) angle += Math.PI;
  if (angle > Math.PI / 2) angle -= Math.PI;
  return { u, v, width: u1 - u0, depth: v1 - v0, center, angle };
}

/** A room dimension the way plans write it: 12'-4" (to the inch), 3759 mm, 3.76 m. */
export function formatRoomLength(inches: number, units: UnitSystem = unitSystem()): string {
  if (!Number.isFinite(inches)) return '—';
  if (units === 'ft-in') {
    const total = Math.round(inches);
    return `${Math.floor(total / 12)}'-${total % 12}"`;
  }
  if (units === 'in') return `${Math.round(inches)}"`;
  return formatLength(inches, units);
}

/** "12'-4" x 10'-0"" (feet-inches), "148" x 120"", "3759 x 3048 mm", "376 x 305 cm", "3.76 x 3.05 m". */
export function formatRoomDims(width: number, depth: number, units: UnitSystem = unitSystem()): string {
  switch (units) {
    case 'mm':
      return `${Math.round(width * 25.4)} x ${Math.round(depth * 25.4)} mm`;
    case 'cm':
      return `${Math.round(width * 2.54)} x ${Math.round(depth * 2.54)} cm`;
    case 'm':
      return `${(width * 0.0254).toFixed(2)} x ${(depth * 0.0254).toFixed(2)} m`;
    default:
      return `${formatRoomLength(width, units)} x ${formatRoomLength(depth, units)}`;
  }
}

/** Interior dimensions text of a room polygon (its inner faces). */
export function roomDimsText(inner: Vec2[], units: UnitSystem = unitSystem()): string {
  const f = roomFrame(inner);
  return formatRoomDims(f.width, f.depth, units);
}

// ---------------------------------------------------------------------------
// Areas

/**
 * Move each edge i (poly[i] -> poly[i+1]) of a positive-area polygon
 * outward (to its right) by offsets[i] and rejoin the corners.
 */
export function offsetEdgesOutward(poly: Vec2[], offsets: number[]): Vec2[] {
  const n = poly.length;
  if (n < 3) return poly.slice();
  const lines = poly.map((p, i) => {
    const d = norm(sub(poly[(i + 1) % n], p));
    return { p: sub(p, scale(perp(d), offsets[i] ?? 0)), d };
  });
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const prev = lines[(i - 1 + n) % n];
    const cur = lines[i];
    out.push(lineIntersect(prev.p, prev.d, cur.p, cur.d) ?? cur.p);
  }
  return out;
}

/**
 * Chief Architect's Standard Area polygon: from the room's wall centerline
 * polygon, pushed out to the outside face of exterior walls (interior walls
 * stay at their centerline). `exterior[i]` / `thickness[i]` describe the
 * wall along centerline edge i.
 */
export function standardPolygon(center: Vec2[], exterior: boolean[], thickness: number[]): Vec2[] {
  return offsetEdgesOutward(
    center,
    center.map((_, i) => (exterior[i] ? (thickness[i] ?? 0) / 2 : 0)),
  );
}

export function standardArea(center: Vec2[], exterior: boolean[], thickness: number[]): number {
  return Math.abs(polygonArea(standardPolygon(center, exterior, thickness)));
}

// ---------------------------------------------------------------------------
// Layout

export interface LabelLine {
  text: string;
  size: number;
  bold: boolean;
  layer: 'room-labels' | 'room-dims';
}

/** Rough text width in plan inches (matches the hit-test estimate in render2d). */
export function textWidth(text: string, size: number): number {
  return text.length * size * 0.6;
}

/**
 * Fit label lines into a room of the given extents: shrink them (down to
 * 55%) when they are wider than the room, then drop the area and then the
 * dimensions when they still don't fit. Returns the lines to draw.
 */
export function fitLabel(lines: LabelLine[], width: number, depth: number): LabelLine[] {
  let out = lines.slice();
  const room = { w: width * 0.92, h: depth * 0.9 };
  const measure = (ls: LabelLine[], k: number): { w: number; h: number } => ({
    w: Math.max(0, ...ls.map((l) => textWidth(l.text, l.size * k))),
    h: ls.reduce((s, l) => s + l.size * k * 1.35, 0),
  });
  for (;;) {
    const m = measure(out, 1);
    const k = Math.min(1, m.w > 0 ? room.w / m.w : 1, m.h > 0 ? room.h / m.h : 1);
    if (k >= 0.55 || out.length <= 1) {
      const s = Math.max(k, 0.55);
      return out.map((l) => ({ ...l, size: l.size * s }));
    }
    // Drop the least important line: area first, then dimensions.
    const areaIdx = out.length - 1;
    out = out.filter((_, i) => i !== areaIdx);
  }
}
