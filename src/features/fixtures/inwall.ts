// Masonry fireplaces built into a wall (Chief's Fireplace tool clicked on a
// wall: "the outside of the fireplace flush with the outside of the wall")
// and chimneys passing through walls: the wall is cut where the masonry
// body or the chimney stack occupies it (walls/index.ts wallHooks.cuts),
// and the brick fills the hole.

import type { Vec2 } from '../../core/geometry';
import type { Opening, PlacedObject, PlanData, Wall } from '../../core/model';
import { masonryDims } from './fireplaces';
import type { Stack } from './stacks';

export const MASONRY_ID = 'fx-fireplace-masonry';

interface WallFrame {
  wall: Wall;
  L: number;
  u: Vec2;
  n: Vec2;
}

function frameOf(w: Wall): WallFrame | null {
  const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
  if (L < 1e-6) return null;
  const u = { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L };
  return { wall: w, L, u, n: { x: -u.y, y: u.x } };
}

const along = (f: WallFrame, p: Vec2): number => (p.x - f.wall.a.x) * f.u.x + (p.y - f.wall.a.y) * f.u.y;
const across = (f: WallFrame, p: Vec2): number => (p.x - f.wall.a.x) * f.n.x + (p.y - f.wall.a.y) * f.n.y;

/** The fireplace's local axes in plan (x across its width, y from its back toward its front). */
function axes(o: PlacedObject): { ux: Vec2; uy: Vec2 } {
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  return { ux: { x: c, y: s }, uy: { x: -s, y: c } };
}

function parallel(f: WallFrame, o: PlacedObject): boolean {
  const { ux } = axes(o);
  return Math.abs(ux.x * f.u.x + ux.y * f.u.y) > 0.995;
}

/** Walls on the fireplace's level that it could be built into (parallel, its centre within their length). */
function candidates(plan: PlanData, o: PlacedObject): WallFrame[] {
  const out: WallFrame[] = [];
  for (const w of plan.walls) {
    if (w.levelId !== o.levelId) continue;
    const f = frameOf(w);
    if (!f || !parallel(f, o)) continue;
    const s = along(f, { x: o.x, y: o.y });
    if (s < 0 || s > f.L) continue;
    out.push(f);
  }
  return out;
}

/** Depth range of the masonry body (back to firebox face) across a wall, as [lo, hi]. */
function bodyAcross(f: WallFrame, o: PlacedObject): [number, number] {
  const { uy } = axes(o);
  const k = masonryDims(o);
  const back = { x: o.x - (uy.x * o.depth) / 2, y: o.y - (uy.y * o.depth) / 2 };
  const face = { x: back.x + uy.x * k.bodyD, y: back.y + uy.y * k.bodyD };
  const a = across(f, back);
  const b = across(f, face);
  return [Math.min(a, b), Math.max(a, b)];
}

/** The wall a masonry fireplace is built into (its body overlaps the wall's thickness), or null. */
export function wallThrough(plan: PlanData, o: PlacedObject): Wall | null {
  for (const f of candidates(plan, o)) {
    const [lo, hi] = bodyAcross(f, o);
    const t = f.wall.thickness / 2;
    if (Math.min(hi, t) - Math.max(lo, -t) > 0.5) return f.wall;
  }
  return null;
}

/** The wall whose face the fireplace's back stands against (within 1 1/2"), or null. */
export function wallBehind(plan: PlanData, o: PlacedObject): Wall | null {
  const { uy } = axes(o);
  const back = { x: o.x - (uy.x * o.depth) / 2, y: o.y - (uy.y * o.depth) / 2 };
  for (const f of candidates(plan, o)) {
    if (Math.abs(Math.abs(across(f, back)) - f.wall.thickness / 2) <= 1.5) return f.wall;
  }
  return null;
}

/** Move a fireplace standing against a wall back into it, its back flush with the wall's far face. */
export function buildIntoWall(plan: PlanData, o: PlacedObject): boolean {
  if (wallThrough(plan, o)) return false;
  const w = wallBehind(plan, o);
  if (!w) return false;
  const { uy } = axes(o);
  o.x = Math.round((o.x - uy.x * w.thickness) * 1000) / 1000;
  o.y = Math.round((o.y - uy.y * w.thickness) * 1000) / 1000;
  return true;
}

/** Bring a fireplace built into a wall forward so its back stands against the wall's room face. */
export function pullOutOfWall(plan: PlanData, o: PlacedObject): boolean {
  const w = wallThrough(plan, o);
  const f = w ? frameOf(w) : null;
  if (!f) return false;
  const { uy } = axes(o);
  const back = { x: o.x - (uy.x * o.depth) / 2, y: o.y - (uy.y * o.depth) / 2 };
  // The room face is the one on the fireplace's front side.
  const toward = uy.x * f.n.x + uy.y * f.n.y >= 0 ? 1 : -1;
  const shift = (toward * f.wall.thickness) / 2 - across(f, back);
  o.x = Math.round((o.x + uy.x * shift * toward) * 1000) / 1000;
  o.y = Math.round((o.y + uy.y * shift * toward) * 1000) / 1000;
  return true;
}

type Cut = Pick<Opening, 'id' | 'offset' | 'width' | 'sill' | 'height'>;

/**
 * Where a wall must be cut for masonry: the bodies of fireplaces built into
 * it, and chimney stacks (inside or on the exterior face) passing through it
 * on any level. `stacks` are the plan's chimney stacks; `levelElevation` the
 * wall's level's floor height.
 */
export function masonryCuts(plan: PlanData, wall: Wall, stacks: Stack[], levelElevation: number): Cut[] {
  const f = frameOf(wall);
  if (!f) return [];
  const t = wall.thickness / 2;
  const out: Cut[] = [];
  const span = (s0: number, s1: number): [number, number] | null => {
    const a = Math.max(0, s0);
    const b = Math.min(f.L, s1);
    return b - a > 0.5 ? [a, b] : null;
  };
  for (const o of plan.objects) {
    if (o.catalogId !== MASONRY_ID || o.levelId !== wall.levelId || !parallel(f, o)) continue;
    const [lo, hi] = bodyAcross(f, o);
    if (Math.min(hi, t) - Math.max(lo, -t) <= 0.5) continue;
    const c = along(f, { x: o.x, y: o.y });
    const s = span(c - o.width / 2, c + o.width / 2);
    if (s) out.push({ id: `fx-cut-${o.id}`, offset: (s[0] + s[1]) / 2, width: s[1] - s[0], sill: o.elevation, height: o.height });
  }
  for (const st of stacks) {
    if (st.kind !== 'masonry') continue;
    const y0 = Math.max(0, st.base - levelElevation);
    const y1 = Math.min(wall.height, st.top - levelElevation);
    if (y1 - y0 < 1) continue;
    const ns = st.poly.map((p) => across(f, p));
    if (Math.min(Math.max(...ns), t) - Math.max(Math.min(...ns), -t) <= 0.5) continue;
    const ss = st.poly.map((p) => along(f, p));
    const s = span(Math.min(...ss), Math.max(...ss));
    if (s) out.push({ id: `fx-stack-${st.objectId}`, offset: (s[0] + s[1]) / 2, width: s[1] - s[0], sill: y0, height: y1 - y0 });
  }
  return out;
}
