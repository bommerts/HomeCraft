// The framing model: every generated member is an oriented box described by
// its centre line, cross-section and the direction its depth runs. World
// coordinates in inches: x = plan x, y = up, z = plan y.

import type { EntityRef } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';

export interface V3 {
  x: number;
  y: number;
  z: number;
}

export const v3 = (x: number, y: number, z: number): V3 => ({ x, y, z });
export const add3 = (a: V3, b: V3): V3 => ({ x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
export const sub3 = (a: V3, b: V3): V3 => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z });
export const scale3 = (a: V3, s: number): V3 => ({ x: a.x * s, y: a.y * s, z: a.z * s });
export const dot3 = (a: V3, b: V3): number => a.x * b.x + a.y * b.y + a.z * b.z;
export const cross3 = (a: V3, b: V3): V3 => ({ x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x });
export const len3 = (a: V3): number => Math.hypot(a.x, a.y, a.z);
export const norm3 = (a: V3): V3 => {
  const l = len3(a);
  return l > 1e-9 ? scale3(a, 1 / l) : { x: 0, y: 0, z: 0 };
};
/** A plan point at height y. */
export const at3 = (p: Vec2, y: number): V3 => ({ x: p.x, y, z: p.y });
/** A plan direction as a horizontal world vector. */
export const dir3 = (d: Vec2): V3 => ({ x: d.x, y: 0, z: d.y });
export const UP: V3 = { x: 0, y: 1, z: 0 };

/** What a member does (drives plan symbols, colours and the materials list). */
export type MemberRole =
  | 'stud'
  | 'end-stud'
  | 'corner-stud'
  | 'king'
  | 'jack'
  | 'cripple'
  | 'bottom-plate'
  | 'top-plate'
  | 'header'
  | 'rough-sill'
  | 'floor-joist'
  | 'rim-joist'
  | 'blocking'
  | 'trimmer-joist'
  | 'hole-header'
  | 'ceiling-joist'
  | 'rafter'
  | 'ridge'
  | 'hip'
  | 'valley'
  | 'subfascia'
  | 'collar-tie'
  | 'truss-chord'
  | 'truss-web'
  | 'roof-beam'
  | 'general-framing'
  | 'lookout';

/** Which assembly a member belongs to (material slot `framing:<group>`). */
export type MemberGroup = 'wall' | 'floor' | 'ceiling' | 'roof' | 'general';

export interface Member {
  role: MemberRole;
  group: MemberGroup;
  /** Size id from LUMBER ('2x6', 'I-11.875'). */
  size: string;
  /** Centre-line end points (world inches). */
  a: V3;
  b: V3;
  /** Thickness across the member (perpendicular to the axis and the depth), usually 1.5. */
  width: number;
  /** Depth along `depthDir`. */
  depth: number;
  /** Unit vector the depth runs along (perpendicular to the axis). */
  depthDir: V3;
  /** Cut the ends plumb (vertical planes) instead of square: rafters, hips, top chords. */
  plumb?: boolean;
  /** Level for 3D visibility (levels above current can be hidden). */
  levelId: string;
  /** Level whose framing plan shows this member. */
  planLevelId: string;
  /** Entity the member frames (clicking it in 3D selects that). */
  ref?: EntityRef;
  /** Plies in a built-up header (each ply is one member; the label is on the first). */
  plies?: number;
  /** Plan annotation, e.g. "2-2x10 HDR". */
  label?: string;
  /** Wall height class for studs (inches), used to pick precut lengths. */
  studFor?: number;
  /** Truss chords: top (drawn in plan) or bottom. */
  chord?: 'top' | 'bottom';
  /**
   * The structural assembly that generated the member: "wall:<wallId>",
   * "floor:<levelId>" (the platform under that floor), "ceiling:<levelId>",
   * "roof:<planeId>", or "line:<id>" for a drawn truss or blocking run.
   * Absent on manually drawn members.
   */
  owner?: string;
  /** Stored (built once, retained or manually drawn) member id: selectable on its own. */
  storedId?: string;
  /** On the bottom chord that counts a truss in the materials list: its description and span. */
  truss?: { label: string; span: number };
}

/** The Build Framing assembly an owner key belongs to (null for drawn objects). */
export function assemblyOf(owner: string | undefined): 'wall' | 'floor' | 'ceiling' | 'roof' | null {
  if (!owner) return null;
  const k = owner.slice(0, owner.indexOf(':'));
  return k === 'wall' || k === 'floor' || k === 'ceiling' || k === 'roof' ? k : null;
}

export function memberLength(m: Member): number {
  return len3(sub3(m.b, m.a));
}

/** Plan length of a member's axis (horizontal run). */
export function memberRun(m: Member): number {
  return Math.hypot(m.b.x - m.a.x, m.b.z - m.a.z);
}

/** Is the member's axis (nearly) vertical? */
export function isVertical(m: Member): boolean {
  const d = norm3(sub3(m.b, m.a));
  return Math.abs(d.y) > 0.98;
}

/**
 * The eight corners of a member's box: index bits are (end b, +width, +depth).
 * With `plumb`, the end faces are vertical planes through the end points.
 */
export function memberCorners(m: Member): V3[] {
  const axis = norm3(sub3(m.b, m.a));
  const D = norm3(m.depthDir);
  let W = norm3(cross3(axis, D));
  if (len3(W) < 0.5) W = norm3(cross3(axis, Math.abs(axis.y) < 0.9 ? UP : { x: 1, y: 0, z: 0 }));
  const hw = m.width / 2;
  const hd = m.depth / 2;
  // Plumb cuts: shift each corner along the axis so the end face is vertical.
  const ah = norm3({ x: axis.x, y: 0, z: axis.z });
  const aDotH = dot3(axis, ah);
  const plumb = !!m.plumb && aDotH > 0.05;
  const shift = (s: number, w: number): number => (plumb ? -(s * dot3(D, ah) + w * dot3(W, ah)) / aDotH : 0);
  const out: V3[] = [];
  for (const end of [m.a, m.b]) {
    for (const ws of [-1, 1]) {
      for (const ds of [-1, 1]) {
        const s = ds * hd;
        const w = ws * hw;
        out.push(add3(add3(add3(end, scale3(D, s)), scale3(W, w)), scale3(axis, shift(s, w))));
      }
    }
  }
  return out;
}

/** The member's footprint in plan (convex hull of its corners projected), for 2D symbols. */
export function memberFootprint(m: Member): Vec2[] {
  const pts = memberCorners(m).map((p) => ({ x: p.x, y: p.z }));
  return convexHull(pts);
}

export function convexHull(points: Vec2[]): Vec2[] {
  const pts = [...points].sort((a, b) => a.x - b.x || a.y - b.y);
  if (pts.length < 3) return pts;
  const cross = (o: Vec2, a: Vec2, b: Vec2): number => (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
  const lower: Vec2[] = [];
  for (const p of pts) {
    while (lower.length >= 2 && cross(lower[lower.length - 2], lower[lower.length - 1], p) <= 1e-9) lower.pop();
    lower.push(p);
  }
  const upper: Vec2[] = [];
  for (let i = pts.length - 1; i >= 0; i--) {
    const p = pts[i];
    while (upper.length >= 2 && cross(upper[upper.length - 2], upper[upper.length - 1], p) <= 1e-9) upper.pop();
    upper.push(p);
  }
  upper.pop();
  lower.pop();
  return lower.concat(upper);
}

/** A labelled joist/rafter direction symbol for the framing plan. */
export interface DirectionNote {
  planLevelId: string;
  /** Centre of the symbol and the direction members run (unit plan vector). */
  at: Vec2;
  dir: Vec2;
  /** Length of the arrow line in plan inches. */
  length: number;
  label: string;
  kind: 'floor' | 'ceiling' | 'roof';
  /** Assembly owner (see Member.owner). */
  owner?: string;
  /** Area the note should stay inside when it moves clear of other labels (its bay or roof plane). */
  region?: Vec2[];
}

/** A framed floor platform: its subfloor outline (for the plan, 3D outline and sheet count). */
export interface Platform {
  levelId: string;
  planLevelId: string;
  /** Height of the top of the subfloor. */
  y: number;
  outline: Vec2[];
  area: number;
}

export interface FramingModel {
  members: Member[];
  notes: DirectionNote[];
  platforms: Platform[];
  /** Roof planes and their sloped areas (for sheathing). */
  roofAreas: { planeId: string; area: number }[];
  /** Truss counts by description (estimating). */
  trusses: { label: string; span: number; count: number }[];
}
