// Framing objects stored in the plan (Chief Architect's framing objects):
//
// - Framing lines (PlanData.framingLines): Bearing Lines, Joist Direction
//   lines, Framing Reference Markers, Blocking runs and drawn Roof, Girder
//   and Floor/Ceiling Trusses. They are drawn with the Build > Framing tools
//   and steer (or add to) the automatic framing.
// - Stored members (PlanData.framingMembers): manually drawn Joists,
//   Rafters, Roof Beams and General Framing, and automatic framing that has
//   been built once or retained (its assembly no longer rebuilds by itself).
//   Each is an ordinary selectable, editable object.
//
// Stored members are kept compact (a few hundred of them is a normal plan)
// and converted to the generator's Member boxes on use.

import type { EntityRef } from '../../core/drawing';
import { dot, norm, sub, type Vec2 } from '../../core/geometry';
import { registerWallMergeHook, registerWallSplitHook, type PlanData } from '../../core/model';
import { LUMBER } from './lumber';
import { UP, type Member, type MemberGroup, type MemberRole, type V3 } from './members';

export type FramingLineKind = 'bearing-line' | 'joist-direction' | 'reference-marker' | 'blocking' | 'roof-truss' | 'girder-truss' | 'floor-truss';

export interface FramingLine {
  id: string;
  kind: FramingLineKind;
  levelId: string;
  /** Ends in plan (a marker uses `a`; `b` equals it). */
  a: Vec2;
  b: Vec2;
  /** Joist Direction: joist size for its platform; Blocking: block size; trusses: chord size. Absent = the platform's / plan's. */
  size?: string;
  /** Joist Direction: joist spacing for its platform. */
  spacing?: number;
  /** Girder truss plies. */
  plies?: number;
  /** Blocking: in line or staggered (default: the plan's Blocking Style). */
  style?: 'inline' | 'stagger';
}

/**
 * A stored framing member. Geometry `g` is the generator's box: centre-line
 * ends, width, depth and the direction its depth runs:
 * [ax, ay, az, bx, by, bz, width, depth, dx, dy, dz] in world inches
 * (x = plan x, y = up, z = plan y).
 */
export interface StoredMember {
  id: string;
  /** Level for 3D visibility (the member's own level). */
  levelId: string;
  /** Level whose plan shows it, when different (a floor platform shows on the level below). */
  planLevelId?: string;
  role: MemberRole;
  group: MemberGroup;
  size: string;
  g: number[];
  plumb?: boolean;
  chord?: 'top' | 'bottom';
  label?: string;
  plies?: number;
  studFor?: number;
  /** Built from this assembly's automatic framing ("wall:w12", "floor:L2"...); absent for drawn members. */
  owner?: string;
  /** Drawn joists and rafters keep to their platform / roof plane until a height is typed. */
  follow?: 'platform' | 'roof';
  /** A truss bottom chord that counts its truss in the materials list. */
  truss?: { label: string; span: number };
}

declare module '../../core/model' {
  interface PlanData {
    framingLines?: FramingLine[];
    framingMembers?: StoredMember[];
    /** Assembly owners ("floor:L2", "ceiling:L1", "roof:p3") whose framing is retained (not rebuilt). Walls use Wall.retainFraming. */
    framingRetained?: string[];
  }
  interface Wall {
    /** Wall Specification > Structure: joists break (lap or butt) over this wall. */
    bearing?: boolean;
    /** Wall Specification > Structure: keep this wall's framing when framing is rebuilt. */
    retainFraming?: boolean;
  }
}

export const LINE_NAMES: Record<FramingLineKind, string> = {
  'bearing-line': 'Bearing Line',
  'joist-direction': 'Joist Direction',
  'reference-marker': 'Framing Reference Marker',
  blocking: 'Blocking',
  'roof-truss': 'Roof Truss',
  'girder-truss': 'Girder Truss',
  'floor-truss': 'Floor/Ceiling Truss',
};

export const linesOf = (d: PlanData): FramingLine[] => d.framingLines ?? [];
export const storedOf = (d: PlanData): StoredMember[] => d.framingMembers ?? [];
export const findLine = (d: PlanData, id: string): FramingLine | undefined => linesOf(d).find((l) => l.id === id);
export const findStored = (d: PlanData, id: string): StoredMember | undefined => storedOf(d).find((m) => m.id === id);

export const lineRef = (id: string): EntityRef => ({ type: 'framing-line', id });
export const memberRef = (id: string): EntityRef => ({ type: 'framing-member', id });

const r3 = (n: number): number => Math.round(n * 1000) / 1000;

/** Store a generated member (built once / retained). */
export function storeMember(m: Member, id: string): StoredMember {
  const dd = m.depthDir;
  const out: StoredMember = {
    id,
    levelId: m.levelId,
    role: m.role,
    group: m.group,
    size: m.size,
    g: [m.a.x, m.a.y, m.a.z, m.b.x, m.b.y, m.b.z, m.width, m.depth, dd.x, dd.y, dd.z].map(r3),
  };
  if (m.planLevelId !== m.levelId) out.planLevelId = m.planLevelId;
  if (m.plumb) out.plumb = true;
  if (m.chord) out.chord = m.chord;
  if (m.label) out.label = m.label;
  if (m.plies) out.plies = m.plies;
  if (m.studFor) out.studFor = m.studFor;
  if (m.owner) out.owner = m.owner;
  if (m.truss) out.truss = { ...m.truss };
  return out;
}

/** A stored member as the generator's box (heights as stored). */
export function memberOf(sm: StoredMember): Member {
  const g = sm.g;
  const v = (i: number): V3 => ({ x: g[i], y: g[i + 1], z: g[i + 2] });
  const dd = { x: g[8] ?? 0, y: g[9] ?? 1, z: g[10] ?? 0 };
  const m: Member = {
    role: sm.role,
    group: sm.group,
    size: sm.size,
    a: v(0),
    b: v(3),
    width: g[6] ?? 1.5,
    depth: g[7] ?? (LUMBER[sm.size]?.depth ?? 3.5),
    depthDir: Math.hypot(dd.x, dd.y, dd.z) > 0.5 ? dd : UP,
    levelId: sm.levelId,
    planLevelId: sm.planLevelId ?? sm.levelId,
    ref: memberRef(sm.id),
    storedId: sm.id,
  };
  if (sm.plumb) m.plumb = true;
  if (sm.chord) m.chord = sm.chord;
  if (sm.label) m.label = sm.label;
  if (sm.plies) m.plies = sm.plies;
  if (sm.studFor) m.studFor = sm.studFor;
  if (sm.owner) m.owner = sm.owner;
  if (sm.truss) m.truss = { ...sm.truss };
  return m;
}

/** Plan ends of a stored member. */
export const planEnds = (sm: StoredMember): [Vec2, Vec2] => [
  { x: sm.g[0], y: sm.g[2] },
  { x: sm.g[3], y: sm.g[5] },
];

/** Move a stored member's plan ends (heights unchanged). */
export function setPlanEnds(sm: StoredMember, a: Vec2, b: Vec2): void {
  sm.g[0] = r3(a.x);
  sm.g[2] = r3(a.y);
  sm.g[3] = r3(b.x);
  sm.g[5] = r3(b.y);
}

/** Wall ids, level ids and plane ids still in the plan, to drop framing whose owner is gone. */
function ownerExists(d: PlanData, owner: string): boolean {
  const i = owner.indexOf(':');
  const kind = owner.slice(0, i);
  const id = owner.slice(i + 1);
  if (kind === 'wall') return d.walls.some((w) => w.id === id);
  if (kind === 'floor' || kind === 'ceiling') return d.levels.some((l) => l.id === id);
  if (kind === 'roof') return (d.roofPlanes ?? []).some((p) => p.id === id);
  return true;
}

/** Normalizer: keep framing objects on existing levels, drop stored framing of deleted assemblies. */
export function normalizeFramingObjects(d: PlanData): void {
  const levels = new Set(d.levels.map((l) => l.id));
  if (d.framingLines) {
    const keep = d.framingLines.filter((l) => levels.has(l.levelId) && l.a && l.b);
    if (keep.length !== d.framingLines.length) d.framingLines = keep;
  }
  if (d.framingMembers) {
    const keep = d.framingMembers.filter((m) => levels.has(m.levelId) && Array.isArray(m.g) && m.g.length >= 8 && (!m.owner || ownerExists(d, m.owner)));
    if (keep.length !== d.framingMembers.length) d.framingMembers = keep;
  }
  if (d.framingRetained) {
    const keep = d.framingRetained.filter((o) => ownerExists(d, o));
    if (keep.length !== d.framingRetained.length) d.framingRetained = keep;
  }
}

// Collinear walls merged (Auto Merge Collinear Walls): the dropped wall's stored and retained framing belongs to the
// merged wall (members are stored in plan coordinates, so nothing moves). retainFraming is part of the walls'
// specification, so only walls that agree on it merge.
registerWallMergeHook((d, m) => {
  const from = `wall:${m.droppedId}`;
  for (const sm of d.framingMembers ?? []) if (sm.owner === from) sm.owner = `wall:${m.kept.id}`;
});

// A wall divided (Add Break, Break Wall, a wall drawn across it): each stored member goes with the piece its middle is
// on, so a retained wall's framing is neither lost nor built twice over a new piece.
registerWallSplitHook((d, oldId, pieces) => {
  const owner = `wall:${oldId}`;
  const members = (d.framingMembers ?? []).filter((sm) => sm.owner === owner);
  // The first piece keeps the old wall's end a and direction.
  const w = d.walls.find((x) => x.id === oldId);
  if (!members.length || !w) return;
  const u = norm(sub(w.b, w.a));
  for (const sm of members) {
    const [a, b] = planEnds(sm);
    const s = dot(sub({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }, w.a), u);
    const p = pieces.find((x) => s <= x.s1) ?? pieces[pieces.length - 1];
    sm.owner = `wall:${p.id}`;
  }
});

/** Migration: drop malformed framing objects from older or hand-edited files. */
export function migrateFramingObjects(d: PlanData): void {
  if (d.framingLines && !Array.isArray(d.framingLines)) d.framingLines = [];
  if (d.framingMembers && !Array.isArray(d.framingMembers)) d.framingMembers = [];
  if (d.framingRetained && !Array.isArray(d.framingRetained)) d.framingRetained = [];
  normalizeFramingObjects(d);
}

/** Is an assembly owner's framing retained (kept as stored members, never rebuilt)? */
export function isRetained(d: PlanData, owner: string): boolean {
  if (owner.startsWith('wall:')) return !!d.walls.find((w) => w.id === owner.slice(5))?.retainFraming;
  return !!d.framingRetained?.includes(owner);
}
