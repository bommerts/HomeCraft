// Wall data the walls feature adds (module augmentation) and pure helpers
// for the Wall Specification's General and Structure panels: Lock Start /
// Center / End when a length or angle is typed, the wall's angle as Chief
// reports it, and raked (sloped) wall tops. No DOM.

import { add, dist, norm, scale, sub, type Vec2 } from '../../core/geometry';
import type { Wall } from '../../core/model';

/** The segments of one curved wall share this (Chief's curved walls are built of 7.5° facets). */
export interface WallCurve {
  /** Same for every segment of the curved wall. */
  id: string;
  /** Arc center. */
  cx: number;
  cy: number;
  /** Radius to the wall's center line. */
  r: number;
  /** Facet angle in degrees (Chief: Automatic = 7.5°). */
  facet?: number;
}

export type WallLock = 'start' | 'center' | 'end';

declare module '../../core/model' {
  interface Wall {
    /** One facet of a curved wall (see features/walls/curved.ts). */
    curve?: WallCurve;
    /** Top height at end b (a raked wall); `height` is the top at end a. Absent = level top. */
    heightB?: number;
    /** Which point stays put when the Length or Angle is typed (Chief: Lock Start / Center / End). Default start. */
    lock?: WallLock;
    /** Wall Hatching: a fill pattern over the wall in plan views. */
    hatch?: WallHatch;
    /** No Room Definition: shown and built as usual, but it does not divide or enclose rooms. */
    noRoomDef?: boolean;
  }
}

export type WallHatch = 'diagonal' | 'cross' | 'dense';

export const HATCH_LABELS: Record<WallHatch, string> = {
  diagonal: 'Diagonal lines',
  cross: 'Crosshatch',
  dense: 'Dense diagonal',
};

const r3 = (x: number): number => Math.round(x * 1000) / 1000;
const rp = (p: Vec2): Vec2 => ({ x: r3(p.x), y: r3(p.y) });

/** Chief's Wall Angle: degrees counter-clockwise from screen right (east), 0..360. */
export function wallAngle(w: Pick<Wall, 'a' | 'b'>): number {
  const deg = (Math.atan2(-(w.b.y - w.a.y), w.b.x - w.a.x) * 180) / Math.PI;
  const a = ((deg % 360) + 360) % 360;
  return Math.round(a * 1000) / 1000 % 360;
}

function lockAt(w: Pick<Wall, 'a' | 'b'>, lock: WallLock): Vec2 {
  return lock === 'end' ? w.b : lock === 'center' ? scale(add(w.a, w.b), 0.5) : w.a;
}

/** New ends of a wall resized to `length` about its lock point. */
export function resizedEnds(w: Pick<Wall, 'a' | 'b'>, length: number, lock: WallLock = 'start'): { a: Vec2; b: Vec2 } {
  const L = dist(w.a, w.b);
  const u = L > 1e-9 ? norm(sub(w.b, w.a)) : { x: 1, y: 0 };
  if (lock === 'end') return { a: rp(sub(w.b, scale(u, length))), b: { ...w.b } };
  if (lock === 'center') {
    const c = lockAt(w, 'center');
    return { a: rp(sub(c, scale(u, length / 2))), b: rp(add(c, scale(u, length / 2))) };
  }
  return { a: { ...w.a }, b: rp(add(w.a, scale(u, length))) };
}

/** New ends of a wall turned to `angle` (degrees CCW from east) about its lock point. */
export function rotatedEnds(w: Pick<Wall, 'a' | 'b'>, angle: number, lock: WallLock = 'start'): { a: Vec2; b: Vec2 } {
  const L = dist(w.a, w.b);
  const r = (angle * Math.PI) / 180;
  const u = { x: Math.cos(r), y: -Math.sin(r) };
  const c = lockAt(w, lock);
  if (lock === 'end') return { a: rp(sub(w.b, scale(u, L))), b: { ...w.b } };
  if (lock === 'center') return { a: rp(sub(c, scale(u, L / 2))), b: rp(add(c, scale(u, L / 2))) };
  return { a: { ...w.a }, b: rp(add(w.a, scale(u, L))) };
}

/** Move a curved wall facet's arc center with the wall. */
export function translateCurve(w: Wall, delta: Vec2): void {
  if (!w.curve) return;
  w.curve.cx = r3(w.curve.cx + delta.x);
  w.curve.cy = r3(w.curve.cy + delta.y);
}

/** Turn a curved wall facet's arc center with the wall (radians, clockwise on screen, about `about`). */
export function rotateCurve(w: Wall, angle: number, about: Vec2): void {
  if (!w.curve) return;
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = w.curve.cx - about.x;
  const y = w.curve.cy - about.y;
  w.curve.cx = r3(about.x + x * c - y * s);
  w.curve.cy = r3(about.y + x * s + y * c);
}

/**
 * The curve id a pasted facet gets: every facet of one curved wall pasted
 * by the same paste (same offset, same floor) shares it, and it differs
 * from the original's.
 */
export function pastedCurveId(id: string, levelId: string, delta: Vec2): string {
  const key = `${id}|${levelId}|${Math.round(delta.x * 100)}|${Math.round(delta.y * 100)}`;
  let h = 2166136261;
  for (let i = 0; i < key.length; i++) {
    h ^= key.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return `c${(h >>> 0).toString(36)}`;
}

/** Is the wall's top sloped (different heights at its two ends)? */
export function isRaked(w: Pick<Wall, 'height' | 'heightB'>): boolean {
  return typeof w.heightB === 'number' && Number.isFinite(w.heightB) && Math.abs(w.heightB - w.height) > 0.01;
}
