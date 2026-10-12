// Cabinet snapping (Chief Architect: cabinets within 3" of one another's
// sides snap together; backs snap to walls; fronts/backs of side-by-side
// cabinets align). Works in the cabinet's own axes so rotated runs and corner
// runs snap the same way. Pure geometry.

import { add, dot, scale, type Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { planFootprint } from './shapes';
import { hasCountertop, isCabinet, opt, type CabinetDefaults } from './spec';

export interface SnapEnv {
  /** Other objects on the level (the moving cabinet may be included; it is skipped by id). */
  objects: PlacedObject[];
  /** Wall outline polygons on the level. */
  walls: Vec2[][];
  settings?: { cabinets?: CabinetDefaults };
  /** Ids to ignore (e.g. everything moving together). */
  ignore?: Set<string>;
}

export interface SnapOptions {
  /** Snap distance in inches. */
  tol: number;
  /** Placement: push the cabinet out of an overlap with a neighbour (up to its width). */
  push?: boolean;
  /** Also snap the back to a parallel wall face and align fronts/backs with neighbours. */
  alignY?: boolean;
}

function footprintOf(o: PlacedObject): Vec2[] {
  if (isCabinet(o)) return planFootprint(o).pts;
  const w = o.width / 2;
  const d = o.depth / 2;
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  return [
    [-w, -d],
    [w, -d],
    [w, d],
    [-w, d],
  ].map(([x, y]) => ({ x: o.x + x * c - y * s, y: o.y + x * s + y * c }));
}

function verticalRange(o: PlacedObject, settings: SnapEnv['settings']): [number, number] {
  let top = o.elevation + o.height;
  const plan = { settings };
  if (isCabinet(o) && hasCountertop(plan, o)) top += opt(plan, o, 'counterThickness');
  return [o.elevation, top];
}

interface Proj {
  x0: number;
  x1: number;
  y0: number;
  y1: number;
  parallel: boolean;
}

/** New centre for a cabinet after snapping (the input is not modified). */
export function snapCabinet(o: PlacedObject, env: SnapEnv, opts: SnapOptions): Vec2 {
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
  const range = (pts: Vec2[], u: Vec2): [number, number] => {
    let lo = Infinity;
    let hi = -Infinity;
    for (const p of pts) {
      const t = dot(p, u);
      lo = Math.min(lo, t);
      hi = Math.max(hi, t);
    }
    return [lo, hi];
  };
  const mine = footprintOf(o);
  const [x0, x1] = range(mine, ux);
  const [y0, y1] = range(mine, uy);
  const [z0, z1] = verticalRange(o, env.settings);

  const others: Proj[] = [];
  for (const n of env.objects) {
    if (n.id === o.id || n.levelId !== o.levelId || env.ignore?.has(n.id)) continue;
    const [lo, hi] = verticalRange(n, env.settings);
    if (Math.min(hi, z1) - Math.max(lo, z0) <= 1) continue;
    const pts = footprintOf(n);
    const [a0, a1] = range(pts, ux);
    const [b0, b1] = range(pts, uy);
    const dr = Math.abs(Math.sin(n.rotation - o.rotation));
    others.push({ x0: a0, x1: a1, y0: b0, y1: b1, parallel: dr < 0.01 && isCabinet(n) });
  }
  const walls: Proj[] = env.walls.map((poly) => {
    const [a0, a1] = range(poly, ux);
    const [b0, b1] = range(poly, uy);
    return { x0: a0, x1: a1, y0: b0, y1: b1, parallel: false };
  });
  const all = [...others, ...walls];

  // ---- Along the width: butt sides against neighbours and walls.
  const banded = all.filter((p) => Math.min(y1, p.y1) - Math.max(y0, p.y0) > 1);
  const overlaps = (dx: number): number =>
    banded.filter((p) => Math.min(x1 + dx, p.x1) - Math.max(x0 + dx, p.x0) > 0.25).length;
  const candidates: number[] = [];
  for (const p of banded) {
    candidates.push(p.x0 - x1, p.x1 - x0);
  }
  let dx = 0;
  const base = overlaps(0);
  const near = candidates.filter((c) => Math.abs(c) <= opts.tol && overlaps(c) === 0).sort((a, b) => Math.abs(a) - Math.abs(b));
  if (near.length) dx = near[0];
  else if (base > 0 && opts.push) {
    const maxShift = x1 - x0 + opts.tol;
    const far = candidates.filter((c) => Math.abs(c) <= maxShift && overlaps(c) === 0).sort((a, b) => Math.abs(a) - Math.abs(b));
    if (far.length) dx = far[0];
  }

  // ---- Across the depth: back to a parallel wall face, or align with a touching neighbour.
  let dy = 0;
  if (opts.alignY) {
    const nx0 = x0 + dx;
    const nx1 = x1 + dx;
    const ys: number[] = [];
    for (const p of walls) {
      if (Math.min(nx1, p.x1) - Math.max(nx0, p.x0) <= 1) continue;
      if (p.y1 <= y0 + opts.tol && p.y1 >= y0 - opts.tol) ys.push(p.y1 - y0);
    }
    for (const p of others) {
      if (!p.parallel) continue;
      const touching = Math.abs(p.x0 - nx1) < 0.05 || Math.abs(p.x1 - nx0) < 0.05;
      if (!touching) continue;
      ys.push(p.y0 - y0, p.y1 - y1);
    }
    const ok = ys.filter((c) => Math.abs(c) <= opts.tol).sort((a, b) => Math.abs(a) - Math.abs(b));
    if (ok.length) dy = ok[0];
  }
  const round = (n: number): number => Math.round(n * 1000) / 1000;
  const c = add(add({ x: o.x, y: o.y }, scale(ux, dx)), scale(uy, dy));
  return { x: round(c.x), y: round(c.y) };
}

/** Does the cabinet overlap a neighbour or wall (at its height)? */
export function overlapsAnything(o: PlacedObject, env: SnapEnv): boolean {
  const s = freeSpan(o, env, null);
  return s === null;
}

/**
 * The free stretch along a cabinet's width axis (in plan projections on its
 * own x axis) around `at` — the projection of the clicked point — between the
 * neighbours and walls in its band and height. With `at` null: the span the
 * cabinet itself sits in, or null when it overlaps something.
 */
export function freeSpan(o: PlacedObject, env: SnapEnv, at: number | null): [number, number] | null {
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
  const range = (pts: Vec2[], u: Vec2): [number, number] => {
    let lo = Infinity;
    let hi = -Infinity;
    for (const p of pts) {
      const t = dot(p, u);
      lo = Math.min(lo, t);
      hi = Math.max(hi, t);
    }
    return [lo, hi];
  };
  const mine = footprintOf(o);
  const [x0, x1] = range(mine, ux);
  const [y0, y1] = range(mine, uy);
  const [z0, z1] = verticalRange(o, env.settings);
  const blocks: [number, number][] = [];
  const consider = (pts: Vec2[]): void => {
    const [a0, a1] = range(pts, ux);
    const [b0, b1] = range(pts, uy);
    if (Math.min(y1, b1) - Math.max(y0, b0) <= 1) return;
    blocks.push([a0, a1]);
  };
  for (const n of env.objects) {
    if (n.id === o.id || n.levelId !== o.levelId || env.ignore?.has(n.id)) continue;
    const [lo, hi] = verticalRange(n, env.settings);
    if (Math.min(hi, z1) - Math.max(lo, z0) <= 1) continue;
    consider(footprintOf(n));
  }
  for (const w of env.walls) consider(w);
  const c = at ?? (x0 + x1) / 2;
  let lo = -Infinity;
  let hi = Infinity;
  for (const [a0, a1] of blocks) {
    if (a1 <= c + 1e-6 && a1 > lo) lo = Math.max(lo, a1);
    else if (a0 >= c - 1e-6 && a0 < hi) hi = Math.min(hi, a0);
    else if (a0 < c && a1 > c) return null;
  }
  if (at === null && (x0 < lo - 0.25 || x1 > hi + 0.25)) return null;
  return [lo, hi];
}

export type Contact = 'wall' | 'object' | null;

/**
 * What touches a cabinet's left (local -x) and right (local +x) sides within
 * `tol`: a wall, another object at overlapping height (cabinet, appliance), or nothing.
 */
export function sideContacts(o: PlacedObject, env: SnapEnv, tol: number): { left: Contact; right: Contact } {
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
  const range = (pts: Vec2[], u: Vec2): [number, number] => {
    let lo = Infinity;
    let hi = -Infinity;
    for (const p of pts) {
      const t = dot(p, u);
      lo = Math.min(lo, t);
      hi = Math.max(hi, t);
    }
    return [lo, hi];
  };
  const mine = footprintOf(o);
  const [x0, x1] = range(mine, ux);
  const [y0, y1] = range(mine, uy);
  const [z0, z1] = verticalRange(o, env.settings);
  let left: Contact = null;
  let right: Contact = null;
  let dl = Infinity;
  let dr = Infinity;
  const consider = (pts: Vec2[], kind: Exclude<Contact, null>): void => {
    const [a0, a1] = range(pts, ux);
    const [b0, b1] = range(pts, uy);
    if (Math.min(y1, b1) - Math.max(y0, b0) <= 1) return;
    const gl = x0 - a1;
    if (gl >= -tol && gl <= tol && a0 < x0 && Math.abs(gl) < dl) {
      dl = Math.abs(gl);
      left = kind;
    }
    const gr = a0 - x1;
    if (gr >= -tol && gr <= tol && a1 > x1 && Math.abs(gr) < dr) {
      dr = Math.abs(gr);
      right = kind;
    }
  };
  for (const n of env.objects) {
    if (n.id === o.id || n.levelId !== o.levelId || env.ignore?.has(n.id)) continue;
    const [lo, hi] = verticalRange(n, env.settings);
    if (Math.min(hi, z1) - Math.max(lo, z0) <= 1) continue;
    consider(footprintOf(n), 'object');
  }
  for (const w of env.walls) consider(w, 'wall');
  return { left, right };
}

/** Corner points of cabinets on a level, for the editor's point snapping. */
export function cabinetCorners(objects: PlacedObject[], levelId: string): Vec2[] {
  const out: Vec2[] = [];
  for (const o of objects) {
    if (o.levelId !== levelId || !isCabinet(o)) continue;
    out.push(...planFootprint(o).pts);
  }
  return out;
}
