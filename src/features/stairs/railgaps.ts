// Automatic Railing Openings [M p.805]: where a stair starts at, or arrives
// at, a railing (the 'railing' wall kind) at the railing's floor height,
// the railing gets an opening as wide as the stair, like a doorway. On by
// default; a stair turns it off in its Style panel (Options). Pure: works on
// PlanData.

import { cross, dist, dot, norm, perp, sub, type Vec2 } from '../../core/geometry';
import type { PlanData, Wall } from '../../core/model';
import { stairInfo, stairsOf } from './heights';
import { toPlan } from './layout';

/** Where people step onto or off a stair: a plan edge at an absolute height. */
export interface StairDoor {
  a: Vec2;
  b: Vec2;
  /** Absolute height of the floor the edge meets. */
  y: number;
  stairId: string;
}

/** The edge must be this close (beyond half the railing) to the railing's centre line. */
const TOL = 3;
/** Openings narrower than this are ignored. */
const MIN_GAP = 6;

/** The bottom and top (arrival) edges of every stair and ramp with Automatic Railing Openings on. */
export function stairDoors(d: PlanData): StairDoor[] {
  const out: StairDoor[] = [];
  for (const s of stairsOf(d)) {
    if (s.type === 'landing' || s.railOpenings === false) continue;
    const info = stairInfo(d, s);
    const { L, f, h } = info;
    const edge = ([a, b]: [Vec2, Vec2], y: number): void => {
      out.push({ a: toPlan(f, a), b: toPlan(f, b), y, stairId: s.id });
    };
    edge(L.bottom, h.base);
    for (const e of L.exits ?? [L.top]) edge(e, h.base + h.rise);
  }
  return out;
}

let cache: { data: PlanData | null; rev: number; doors: StairDoor[] } = { data: null, rev: -1, doors: [] };

/** stairDoors, cached per plan revision (railings ask once per wall per redraw). */
export function stairDoorsCached(d: PlanData, rev: number): StairDoor[] {
  if (cache.data !== d || cache.rev !== rev) cache = { data: d, rev, doors: stairDoors(d) };
  return cache.doors;
}

/**
 * Openings [s0, s1] (distances from wall.a, sorted, merged) that stairs make
 * in a railing wall: stair edges at the railing's floor height that lie along
 * the railing (on its centre line or either face).
 */
export function railingGaps(d: PlanData, wall: Wall, doors: StairDoor[]): [number, number][] {
  const len = dist(wall.a, wall.b);
  if (len < MIN_GAP || !doors.length) return [];
  const level = d.levels.find((l) => l.id === wall.levelId);
  if (!level) return [];
  const u = norm(sub(wall.b, wall.a));
  const n = perp(u);
  const reach = wall.thickness / 2 + TOL;
  const raw: [number, number][] = [];
  for (const door of doors) {
    if (Math.abs(door.y - level.elevation) > 1.5) continue;
    if (dist(door.a, door.b) < MIN_GAP) continue;
    if (Math.abs(cross(u, norm(sub(door.b, door.a)))) > 0.05) continue;
    if (Math.abs(dot(sub(door.a, wall.a), n)) > reach || Math.abs(dot(sub(door.b, wall.a), n)) > reach) continue;
    const s0 = dot(sub(door.a, wall.a), u);
    const s1 = dot(sub(door.b, wall.a), u);
    const lo = Math.max(0, Math.min(s0, s1));
    const hi = Math.min(len, Math.max(s0, s1));
    if (hi - lo >= MIN_GAP) raw.push([lo, hi]);
  }
  raw.sort((p, q) => p[0] - q[0]);
  const out: [number, number][] = [];
  for (const g of raw) {
    const last = out[out.length - 1];
    if (last && g[0] <= last[1] + 0.5) last[1] = Math.max(last[1], g[1]);
    else out.push([g[0], g[1]]);
  }
  return out;
}
