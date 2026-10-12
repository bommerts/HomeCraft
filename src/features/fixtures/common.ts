// Shared parts for fixture models: appliance handles and knobs, faucets,
// spouts, valves, shower heads and drains. All in local inches (Y up, +Z
// front). `dir` arguments are unit vectors in the X/Z plane pointing from
// the mounting surface into the room.

import type { Parts, Pass, V3 } from './geom';

/** Vertical bar handle with two standoffs, on a face at z = zFace. */
export function vHandle(m: Parts, x: number, y0: number, y1: number, zFace: number, slot: string, proj = 2, r = 0.42): void {
  const z = zFace + proj;
  m.rod([x, y0, z], [x, y1, z], r, slot, 12);
  for (const y of [y0 + 1.2, y1 - 1.2]) m.rod([x, y, zFace], [x, y, z], r * 0.75, slot, 10);
}

/** Horizontal bar handle with two standoffs, on a face at z = zFace. */
export function hHandle(m: Parts, x0: number, x1: number, y: number, zFace: number, slot: string, proj = 2, r = 0.42): void {
  const z = zFace + proj;
  m.rod([x0, y, z], [x1, y, z], r, slot, 12);
  for (const x of [x0 + 1.2, x1 - 1.2]) m.rod([x, y, zFace], [x, y, z], r * 0.75, slot, 10);
}

/** A round control knob on a front face (with a pointer ridge). */
export function knob(m: Parts, x: number, y: number, zFace: number, slot: string, r = 0.95, depth = 1.1): void {
  m.rod([x, y, zFace], [x, y, zFace + depth * 0.35], r * 1.15, slot, 16);
  m.rod([x, y, zFace + depth * 0.35], [x, y, zFace + depth], r, slot, 16);
  m.cbox(x, y + r * 0.45, zFace + depth + 0.05, 0.22, r * 0.9, 0.12, slot);
}

/** Round drain/strainer on a horizontal surface at height y. */
export function drain(m: Parts, x: number, y: number, z: number, r: number, slot: string, pass: Pass = 'normal'): void {
  m.cyl(r, 0.12, x, y, z, slot, 20, r * 0.92, { pass });
}

/** Rotate a local offset (a = along dir, b = up, c = to the right of dir) into X/Z. */
function frame(dir: [number, number]): (along: number, up: number, side: number) => [number, number, number] {
  const [dx, dz] = dir;
  // `side` runs along (-dz, dx): to the right when facing along dir.
  return (along, up, side) => [dx * along + -dz * side, up, dz * along + dx * side];
}

const add3 = (a: V3, b: V3): V3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];

/** A pull-down gooseneck kitchen faucet standing at (x, y, z), spout reaching toward `dir`. */
export function kitchenFaucet(m: Parts, at: V3, slot: string, opts: { reach?: number; height?: number; dir?: [number, number]; sprayer?: boolean } = {}): void {
  const reach = opts.reach ?? 9;
  const h = opts.height ?? 15;
  const f = frame(opts.dir ?? [0, 1]);
  const P = (a: number, u: number, s = 0): V3 => add3(at, f(a, u, s));
  m.cyl(1.35, 0.35, at[0], at[1], at[2], slot, 24);
  m.rod(P(0, 0.3), P(0, h * 0.42), 0.95, slot, 18, 0.85);
  // Gooseneck: up, over, and down to the spray head.
  m.tube([P(0, h * 0.4), P(0, h * 0.82), P(reach * 0.2, h), P(reach * 0.62, h * 0.97), P(reach, h * 0.8)], 0.62, slot, { seg: 36, radial: 10 });
  m.rod(P(reach, h * 0.84), P(reach, h * 0.6), 0.78, slot, 14, 0.7);
  // Side lever.
  m.rod(P(0, h * 0.3, 0.9), P(-0.6, h * 0.36, 3.2), 0.28, slot, 8);
  if (opts.sprayer !== false) {
    // Soap dispenser beside the faucet.
    const s = P(0, 0, 7.5);
    m.cyl(0.95, 0.3, s[0], s[1], s[2], slot, 16);
    m.rod(P(0, 0.3, 7.5), P(0, 2.4, 7.5), 0.55, slot, 12);
    m.rod(P(0, 2.4, 7.5), P(1.6, 2.6, 7.5), 0.25, slot, 8);
  }
}

/** A small bar/prep faucet. */
export function barFaucet(m: Parts, at: V3, slot: string, dir: [number, number] = [0, 1]): void {
  const f = frame(dir);
  const P = (a: number, u: number, s = 0): V3 => add3(at, f(a, u, s));
  m.cyl(1.1, 0.3, at[0], at[1], at[2], slot, 20);
  m.tube([P(0, 0.3), P(0, 8), P(1.6, 10.2), P(4.2, 10), P(5.6, 8.2)], 0.45, slot, { seg: 28, radial: 8 });
  m.rod(P(0, 2, 0.6), P(-0.4, 2.6, 2.6), 0.24, slot, 8);
}

/** A lavatory faucet: single-hole lever, or widespread (spout plus two handles 4" off center). */
export function lavFaucet(m: Parts, at: V3, slot: string, kind: 'single' | 'widespread' | 'vessel' = 'single', dir: [number, number] = [0, 1]): void {
  const f = frame(dir);
  const P = (a: number, u: number, s = 0): V3 => add3(at, f(a, u, s));
  if (kind === 'vessel') {
    m.cyl(1.2, 0.3, at[0], at[1], at[2], slot, 20);
    m.rod(P(0, 0.3), P(0, 11), 0.65, slot, 16, 0.6);
    m.rod(P(0, 10.6), P(5.5, 10.6), 0.5, slot, 12);
    m.rod(P(5.5, 10.6), P(5.6, 10.0), 0.5, slot, 12);
    m.rod(P(0, 11), P(-1.8, 12.2), 0.3, slot, 8);
    return;
  }
  const spout = (s: number): void => {
    m.cyl(1.0, 0.3, ...P(0, 0, s), slot, 20);
    m.rod(P(0, 0.3, s), P(0, 4.6, s), 0.62, slot, 16, 0.55);
    m.tube([P(0, 4.4, s), P(0.6, 5.5, s), P(2.8, 5.5, s), P(4.4, 4.6, s)], 0.4, slot, { seg: 20, radial: 8 });
  };
  if (kind === 'single') {
    spout(0);
    m.rod(P(-0.2, 4.8), P(-1.5, 6.3), 0.25, slot, 8);
    return;
  }
  spout(0);
  for (const s of [-4, 4]) {
    m.cyl(0.9, 0.3, ...P(0, 0, s), slot, 18);
    m.rod(P(0, 0.3, s), P(0, 2.2, s), 0.5, slot, 12);
    m.rod(P(0, 2.2, s), P(0.2, 2.4, s + Math.sign(s) * 1.8), 0.22, slot, 8);
  }
}

/** A tub spout projecting from a wall at `at` (on the wall surface) toward dir. */
export function tubSpout(m: Parts, at: V3, slot: string, dir: [number, number]): void {
  const f = frame(dir);
  const P = (a: number, u: number, s = 0): V3 => add3(at, f(a, u, s));
  m.rod(P(-0.1, 0), P(0.35, 0), 1.35, slot, 18);
  m.rod(P(0.3, 0), P(5.2, -0.2), 0.95, slot, 16, 0.85);
  m.rod(P(5.0, -0.2), P(5.4, -1.2), 0.8, slot, 14);
}

/** A shower/tub valve trim (escutcheon plate and lever) on a wall. */
export function valveTrim(m: Parts, at: V3, slot: string, dir: [number, number]): void {
  const f = frame(dir);
  const P = (a: number, u: number, s = 0): V3 => add3(at, f(a, u, s));
  m.rod(P(-0.1, 0), P(0.35, 0), 3.4, slot, 28);
  m.rod(P(0.35, 0), P(1.5, 0), 0.65, slot, 12);
  m.rod(P(1.5, 0), P(1.9, 0.1, 3.2), 0.3, slot, 8);
}

/** A wall shower arm and head at `at` on the wall, aimed along dir and down. */
export function showerHead(m: Parts, at: V3, slot: string, dir: [number, number], rain = false): void {
  const f = frame(dir);
  const P = (a: number, u: number, s = 0): V3 => add3(at, f(a, u, s));
  m.rod(P(-0.1, 0), P(0.3, 0), 1.2, slot, 16);
  if (rain) {
    m.rod(P(0.2, 0), P(14, 0), 0.4, slot, 10);
    m.rod(P(14, 0), P(14, -1.2), 0.4, slot, 10);
    const c = P(14, -1.6);
    m.cyl(5, 0.4, c[0], c[1], c[2], slot, 32);
    return;
  }
  m.rod(P(0.2, 0), P(5, 1.2), 0.4, slot, 10);
  const head = P(6.2, 0.2);
  // A tilted disc head.
  m.cyl(2.4, 1.1, head[0], head[1] - 0.6, head[2], slot, 24, 2.8);
}

/** A two-handle deck-mounted tub filler with a long spout. */
export function romanFiller(m: Parts, at: V3, slot: string, dir: [number, number] = [0, 1]): void {
  const f = frame(dir);
  const P = (a: number, u: number, s = 0): V3 => add3(at, f(a, u, s));
  m.cyl(1.2, 0.3, ...P(0, 0), slot, 20);
  m.tube([P(0, 0.3), P(0, 5.5), P(1.5, 7.5), P(4.5, 7.2), P(6.5, 5.6)], 0.62, slot, { seg: 30, radial: 10 });
  for (const s of [-5, 5]) {
    m.cyl(1.0, 0.3, ...P(0, 0, s), slot, 18);
    m.rod(P(0, 0.3, s), P(0, 2.6, s), 0.55, slot, 12);
    m.cbox(...P(0, 3.0, s), 0.6, 0.6, 2.6, slot);
  }
}
