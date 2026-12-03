// The railings a stair actually gets, per section (Chief: railings are per
// edge). A side's switch (Railing On Left / Right) turns its sections on;
// each section ("left:f1", "left:land-back"...) can be forced on or off in
// `railEdges`; automatic sections lose their railing where the edge runs
// along a wall face (or a railing wall) on the stair's floor, so a U stair
// whose landing backs onto a wall keeps the guards on its open flights.
// Pure: works on PlanData.

import { cross, dist, dot, norm, sub, type Vec2 } from '../../core/geometry';
import type { PlanData, Wall } from '../../core/model';
import { wallKindOf } from '../../core/registry';
import type { StairInfo } from './heights';
import { SECTION_LABELS, dirToPlan, sidePosts, toPlan, type SidePath, type SideSeg, type StairLayout } from './layout';
import type { RailEdgeMode, Stair } from './model';

export type Side = 'left' | 'right';

/** Shortest railing piece left between walls. */
const MIN_PIECE = 6;
/** A wall face counts when it is within this of the stair's edge. */
const FACE_TOL = 2;

export interface RailSection {
  /** "<side>:<key>". */
  id: string;
  side: Side;
  key: string;
  label: string;
  mode: RailEdgeMode | 'auto';
  /** Automatic and (partly) against a wall. */
  atWall: boolean;
}

export interface StairRails {
  left: SidePath;
  right: SidePath;
  /** Every railing section of the stair, in order, with its state. */
  sections: RailSection[];
  /**
   * Railing at Wall: handrail stretches (local frame, on the stair's edge)
   * along the walls beside sloped sections, on sides where it is turned on.
   */
  wall: SideSeg[];
}

/** Is Railing at Wall on for a side (not for ramps, landings or spirals)? */
export function wallRailOn(s: Stair, side: Side): boolean {
  if (s.type === 'ramp' || s.type === 'landing' || s.type === 'spiral') return false;
  return side === 'left' ? !!s.wallRailLeft : !!s.wallRailRight;
}

/** Is the side's switch on (spirals have one railing, the outer one)? */
export function sideOn(s: Stair, side: Side): boolean {
  if (s.type === 'spiral') return s.railLeft !== false || s.railRight !== false;
  return side === 'left' ? s.railLeft !== false : s.railRight !== false;
}

/** True when a wall is tall/solid enough (walls and railings, not dividers or slab footings) to guard a stair edge. */
export function isGuardingWall(w: Wall): boolean {
  return w.thickness >= 2.5 && wallKindOf(w).boundsRooms !== false && w.kind !== 'divider' && w.kind !== 'slab-footing';
}

/** Thick walls (and railings) on a level: the ones a stair edge can stand against. */
export function guardingWalls(d: PlanData, levelId: string): Wall[] {
  return d.walls.filter((w) => w.levelId === levelId && isGuardingWall(w));
}

/**
 * Parts [s0, s1] (distances from a) of the plan edge a-b covered by a wall
 * face on the outside of the edge (`out` points away from the stair).
 */
export function wallCover(a: Vec2, b: Vec2, out: Vec2, walls: Wall[]): [number, number][] {
  const len = dist(a, b);
  if (len < 1e-6) return [];
  const u = norm(sub(b, a));
  const cuts: [number, number][] = [];
  for (const w of walls) {
    const wl = dist(w.a, w.b);
    if (wl < 1e-6) continue;
    const wu = norm(sub(w.b, w.a));
    if (Math.abs(cross(wu, u)) > 0.02) continue;
    // Distance from the edge to the wall's centre line, outward: the face must sit on the edge.
    const off = dot(sub(w.a, a), out);
    if (Math.abs(off - w.thickness / 2) > FACE_TOL) continue;
    const s0 = dot(sub(w.a, a), u);
    const s1 = dot(sub(w.b, a), u);
    const lo = Math.max(0, Math.min(s0, s1));
    const hi = Math.min(len, Math.max(s0, s1));
    if (hi - lo > 0.5) cuts.push([lo, hi]);
  }
  return cuts;
}

/** What is left of [0, len] after removing the cuts. */
function remaining(len: number, cuts: [number, number][]): [number, number][] {
  let parts: [number, number][] = [[0, len]];
  for (const [lo, hi] of cuts) {
    parts = parts.flatMap(([s, e]): [number, number][] => {
      if (hi <= s || lo >= e) return [[s, e]];
      const out: [number, number][] = [];
      if (lo > s) out.push([s, lo]);
      if (hi < e) out.push([hi, e]);
      return out;
    });
  }
  return parts;
}

/** A piece [s0, s1] of a side segment (heights interpolated). */
function piece(seg: SideSeg, s0: number, s1: number, len: number): SideSeg {
  if (s0 <= 1e-6 && s1 >= len - 1e-6) return seg;
  const at = (s: number): Vec2 => ({ x: seg.a.x + ((seg.b.x - seg.a.x) * s) / len, y: seg.a.y + ((seg.b.y - seg.a.y) * s) / len });
  const h = (s: number): number => seg.ha + ((seg.hb - seg.ha) * s) / len;
  const out: SideSeg = { ...seg, a: at(s0), b: at(s1), ha: h(s0), hb: h(s1) };
  if (s0 > 1e-6) {
    out.cutA = true;
    if (seg.kind !== 'flat') out.floor = Math.min(seg.floor + (h(s0) - seg.ha), h(s0));
  }
  return out;
}

export function sectionLabel(s: Stair, side: Side, key: string): string {
  const sideName = s.type === 'spiral' ? 'Outer' : side === 'left' ? 'Left' : 'Right';
  const single = s.type === 'straight' || s.type === 'ramp';
  const name = single && key === 'f1' ? 'side' : key === 'f1' ? 'lower flight' : SECTION_LABELS[key] ?? key;
  return `${sideName} ${name}`;
}

/** The railings of a stair after its side switches, section settings and the walls beside it. */
export function stairRails(d: PlanData | null, info: StairInfo): StairRails {
  const { s, L, f } = info;
  const walls = d ? guardingWalls(d, s.levelId) : [];
  const sections: RailSection[] = [];
  const wall: SideSeg[] = [];
  const build = (side: Side, path: SidePath): SidePath => {
    if (s.type === 'landing' || !path.segs.length) return path;
    const on = sideOn(s, side);
    const atWall = wallRailOn(s, side);
    const keep: SideSeg[] = [];
    let changed = false;
    for (const seg of path.segs) {
      const id = `${side}:${seg.key}`;
      const mode = s.railEdges?.[id];
      // Railing at Wall: a handrail on the wall wherever a sloped edge runs along one (and no railing is forced there).
      if (atWall && mode !== 'on' && seg.kind !== 'flat') {
        const outward = dirToPlan(f, { x: -seg.inward.x, y: -seg.inward.y });
        const len = dist(seg.a, seg.b);
        for (const [s0, s1] of wallCover(toPlan(f, seg.a), toPlan(f, seg.b), outward, walls)) if (s1 - s0 >= MIN_PIECE) wall.push(piece(seg, s0, s1, len));
      }
      let sec = sections.find((x) => x.id === id);
      if (!sec) {
        sec = { id, side, key: seg.key, label: sectionLabel(s, side, seg.key), mode: mode ?? 'auto', atWall: false };
        sections.push(sec);
      }
      if (mode === 'off' || (!on && mode !== 'on')) {
        changed = true;
        continue;
      }
      if (mode === 'on') {
        keep.push(seg);
        continue;
      }
      const a = toPlan(f, seg.a);
      const b = toPlan(f, seg.b);
      const outward = dirToPlan(f, { x: -seg.inward.x, y: -seg.inward.y });
      const cuts = wallCover(a, b, outward, walls);
      if (!cuts.length) {
        keep.push(seg);
        continue;
      }
      sec.atWall = true;
      changed = true;
      const len = dist(seg.a, seg.b);
      for (const [s0, s1] of remaining(len, cuts)) if (s1 - s0 >= MIN_PIECE) keep.push(piece(seg, s0, s1, len));
    }
    if (!changed) return path;
    return { segs: keep, posts: sidePosts(keep, L.rH, { toFloorAtJumps: L.type === 'winder' }) };
  };
  const left = build('left', L.left);
  const right = build('right', L.right);
  return { left, right, sections, wall };
}

/** Railing sections of a layout without a plan (tool previews, tests). */
export function railSectionsOf(s: Stair, L: StairLayout): { id: string; label: string }[] {
  const out: { id: string; label: string }[] = [];
  for (const side of ['left', 'right'] as const) {
    for (const seg of L[side].segs) {
      const id = `${side}:${seg.key}`;
      if (!out.some((x) => x.id === id)) out.push({ id, label: sectionLabel(s, side, seg.key) });
    }
  }
  return out;
}
