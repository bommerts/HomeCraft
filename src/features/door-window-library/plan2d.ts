// Plan symbols for every family, drawn the way architectural CAD drawings
// show them: jambs and casing on the wall faces, leaves as thin rectangles
// with a light swing arc, windows as a frame with glass lines and sills,
// pocket doors with a dashed pocket, garage doors with the dashed overhead
// position, bays and bows projecting from the wall.

import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, scale, type Vec2 } from '../../core/geometry';
import type { Opening } from '../../core/model';
import { componentFrame, mullComponents } from './mulled';
import type { OpeningFrame } from '../../core/registry';
import { BAY_END, bayComponents, bayPolyline } from './bays';
import { hingedLeaves, resolve, roomBeside, sideInfo, specFor, type Resolved, type SideInfo } from './resolve';
import { offsetPolyline } from './shapes';
import { openingSpan } from '../openings/tees';
import type { StyleSpec } from './styles';

const LINE = '#22211e';
const GLASS = '#4a7898';
const FILL = '#ffffff';
const SOFT = '#6d6a62';
const POCHE = '#3b3a36';

const S_MED: Stroke = { color: LINE, width: 1 };
const S_THIN: Stroke = { color: LINE, width: 0.6 };
const S_GLASS: Stroke = { color: GLASS, width: 0.75 };
const S_SWING: Stroke = { color: LINE, width: 0.55 };
const S_DASH: Stroke = { color: SOFT, width: 0.6, dash: [5, 3] };
const S_HIDDEN: Stroke = { color: SOFT, width: 0.6, dash: [3, 2.5] };

interface C {
  app: App;
  d: DrawingBuilder;
  o: Opening;
  f: OpeningFrame;
  spec: StyleSpec;
  r: Resolved;
  side: SideInfo;
  W: number;
  /** Half wall thickness. */
  h: number;
  /** Plan point from opening-local x (along the wall, 0 at centre) and y across the wall, +y = exterior. */
  Q: (x: number, y: number) => Vec2;
  /** Angle (plan radians) of local direction (dx, dy) in the exterior-positive frame. */
  ang: (dx: number, dy: number) => number;
  /** Swing side in the exterior-positive frame (+1 = toward the exterior). */
  sw: 1 | -1;
  hingeLeft: boolean;
}

export function drawOpening2d(app: App, d: DrawingBuilder, o: Opening, f: OpeningFrame): void {
  const spec = specFor(o);
  const r = resolve(o, spec);
  const side = sideInfo(app, o, f.wall, f.u, f.n);
  const center = add(f.wall.a, scale(f.u, o.offset));
  const E = side.E;
  const Q = (x: number, y: number): Vec2 => add(add(center, scale(f.u, x)), scale(f.n, E * y));
  const ang = (dx: number, dy: number): number => {
    const v = add(scale(f.u, dx), scale(f.n, E * dy));
    return Math.atan2(v.y, v.x);
  };
  const c: C = { app, d, o, f, spec, r, side, W: o.width, h: f.wall.thickness / 2, Q, ang, sw: (side.S * E) as 1 | -1, hingeLeft: !o.hingeAtB };
  PLAN[spec.family](c);
  // Chief's Plan Display: dashed wall-surface lines above doors set to Show Top Edge (doorways draw their own).
  if (r.topEdge && o.kind === 'door') topEdge(c);
}

function topEdge(c: C): void {
  line(c, -c.W / 2, -c.h, c.W / 2, -c.h, S_HIDDEN);
  line(c, -c.W / 2, c.h, c.W / 2, c.h, S_HIDDEN);
}

/** Percent open shown in plan (Show Open in 2D). */
function pct2d(c: C): number {
  return c.r.showOpen2d ? c.r.openPct : 0;
}

// ---------------------------------------------------------------------------
// Helpers

/** A rectangle in the local frame. */
function rect(c: C, x0: number, y0: number, x1: number, y1: number, style: { fill?: string; stroke?: Stroke }): void {
  c.d.polygon([c.Q(x0, y0), c.Q(x1, y0), c.Q(x1, y1), c.Q(x0, y1)], style);
}

function line(c: C, x0: number, y0: number, x1: number, y1: number, stroke: Stroke): void {
  c.d.line(c.Q(x0, y0), c.Q(x1, y1), stroke);
}

/** Jamb boards across the wall at both sides of the opening. */
function jambs(c: C, depth0 = -c.h, depth1 = c.h, t = 0.75): void {
  const W = c.W;
  rect(c, -W / 2, depth0, -W / 2 + t, depth1, { fill: FILL, stroke: S_THIN });
  rect(c, W / 2 - t, depth0, W / 2, depth1, { fill: FILL, stroke: S_THIN });
}

/** Casing seen from above: a small block on each face beside the opening. */
function casingTicks(c: C): void {
  const cs = c.r.casing;
  const W = c.W;
  const faces: [number, boolean, number, string][] = [];
  if (c.side.exterior) {
    faces.push([-1, cs.interior, cs.width, cs.style]);
    faces.push([1, cs.exterior, cs.extWidth, cs.extStyle]);
  } else {
    faces.push([-1, cs.interior, cs.width, cs.style]);
    faces.push([1, cs.interior, cs.width, cs.style]);
  }
  for (const [s, on, cw, style] of faces) {
    if (!on || style === 'none') continue;
    const t = style === 'brickmould' ? 1.25 : 0.75;
    const y0 = s * c.h;
    const y1 = s * (c.h + t);
    for (const k of [-1, 1]) {
      // Mulled units: one shared mullion casing instead of two legs.
      if ((k < 0 && c.o.mullL) || (k > 0 && c.o.mullR)) continue;
      const xa = k * (W / 2 - 0.5);
      const xb = k * (W / 2 - 0.5 + cw);
      rect(c, Math.min(xa, xb), Math.min(y0, y1), Math.max(xa, xb), Math.max(y0, y1), { fill: FILL, stroke: S_THIN });
    }
  }
}

/** Swing arc for a leaf hinged at (hx, hy), length L, opened `deg` toward side sy (exterior-positive), free edge toward dir. */
function swing(c: C, hx: number, hy: number, L: number, dir: 1 | -1, sy: 1 | -1, deg: number, opts: { t?: number; arc?: Stroke; leafFill?: string } = {}): void {
  const t = opts.t ?? 1.75;
  const th = (Math.max(0, Math.min(180, deg)) * Math.PI) / 180;
  const ux = dir * Math.cos(th);
  const uy = sy * Math.sin(th);
  // Leaf body: from the hinge along (ux, uy), thickness toward the closed side.
  const tx = dir * Math.sin(th);
  const ty = -sy * Math.cos(th);
  const p0 = { x: hx, y: hy };
  const p1 = { x: hx + ux * L, y: hy + uy * L };
  const pts = [p0, p1, { x: p1.x + tx * t, y: p1.y + ty * t }, { x: p0.x + tx * t, y: p0.y + ty * t }];
  c.d.polygon(
    pts.map((p) => c.Q(p.x, p.y)),
    { fill: opts.leafFill ?? FILL, stroke: S_MED },
  );
  if (th < 1e-3) return;
  arcBack(c, hx, hy, L, dir, sy, th, opts.arc ?? S_SWING);
}

/**
 * The arc swept by a leaf of length L hinged at (hx, hy) from its open
 * position (angle th toward side sy) back to closed (pointing along dir).
 */
function arcBack(c: C, hx: number, hy: number, L: number, dir: 1 | -1, sy: 1 | -1, th: number, stroke: Stroke): void {
  const a0 = c.ang(dir * Math.cos(th), sy * Math.sin(th));
  const am = c.ang(dir * Math.cos(th / 2), sy * Math.sin(th / 2));
  let half = am - a0;
  while (half > Math.PI) half -= Math.PI * 2;
  while (half < -Math.PI) half += Math.PI * 2;
  const delta = Math.sign(half) * th;
  c.d.arc(c.Q(hx, hy), L, a0, a0 + delta, { stroke, ccw: delta > 0 });
}

function doorSill(c: C): void {
  const trim = c.r.sillTrim;
  const on = trim === 'auto' ? c.side.exterior : trim === 'exterior' || trim === 'both';
  if (!on) return;
  rect(c, -c.W / 2 + 0.75, c.h - 0.01, c.W / 2 - 0.75, c.h + 1.1, { fill: FILL, stroke: S_THIN });
}

/** Chief's Swing Angle in plan (0 = closed), or closed when not shown open in 2D. */
function planAngle(c: C): number {
  return c.r.showOpen2d ? c.r.openAngle : 0;
}

// ---------------------------------------------------------------------------
// Doors

function hinged(c: C): void {
  jambs(c);
  casingTicks(c);
  doorSill(c);
  const W = c.W;
  const sy = c.sw;
  const hy = sy * c.h;
  const deg = planAngle(c);
  const glass = c.spec.design === 'full-lite' || c.spec.design === 'glass-slab';
  const fill = glass ? '#eef5fa' : FILL;
  const t = c.r.thickness;
  for (const { hx, len: L, dir, swings } of hingedLeaves(c.o, c.r, -W / 2 + 0.75, W / 2 - 0.75)) {
    const a = swings ? deg : 0;
    swing(c, hx, hy, L, dir, sy, a, { leafFill: fill, t });
    // Swings both directions: the arc on the other side too.
    if (c.r.swingBoth && a > 0) arcBack(c, hx, -hy, L, dir, (-sy) as 1 | -1, (Math.min(a, 180) * Math.PI) / 180, S_HIDDEN);
  }
}

function shower(c: C): void {
  const W = c.W;
  rect(c, -W / 2, -0.75, -W / 2 + 1, 0.75, { fill: FILL, stroke: S_THIN });
  rect(c, W / 2 - 1, -0.75, W / 2, 0.75, { fill: FILL, stroke: S_THIN });
  const L = W - 2.25;
  swing(c, c.hingeLeft ? -W / 2 + 1 : W / 2 - 1, c.sw * 0.19, L, c.hingeLeft ? 1 : -1, c.sw, planAngle(c), { t: 0.375, leafFill: '#eef5fa', arc: S_HIDDEN });
}

function entry(c: C): void {
  jambs(c);
  casingTicks(c);
  doorSill(c);
  const W = c.W;
  const clear = W - 1.5;
  const post = 2.5;
  const dw = clear >= 52 ? Math.min(36, clear - 2 * post - 20) : clear;
  const sl = clear >= 52 ? (clear - dw - 2 * post) / 2 : 0;
  const x0 = -W / 2 + 0.75;
  const ya = -c.h + 0.5;
  const yb = Math.min(c.h, ya + 5.5);
  if (sl > 0) {
    for (const px of [x0 + sl, x0 + sl + post + dw]) rect(c, px, ya, px + post, yb, { fill: FILL, stroke: S_MED });
    for (const sx of [x0, x0 + sl + 2 * post + dw]) {
      rect(c, sx, (ya + yb) / 2 - 0.9, sx + sl, (ya + yb) / 2 + 0.9, { fill: FILL, stroke: S_THIN });
      line(c, sx + 0.5, (ya + yb) / 2, sx + sl - 0.5, (ya + yb) / 2, S_GLASS);
    }
  }
  const dx0 = x0 + (sl > 0 ? sl + post : 0);
  const hx = c.hingeLeft ? dx0 : dx0 + dw;
  swing(c, hx, c.sw * (c.h - 0.5), dw - 0.25, c.hingeLeft ? 1 : -1, c.sw, planAngle(c));
}

function fixedDoor(c: C): void {
  jambs(c);
  casingTicks(c);
  const W = c.W;
  rect(c, -W / 2 + 0.75, -0.875, W / 2 - 0.75, 0.875, { fill: '#eef5fa', stroke: S_MED });
  line(c, -W / 2 + 2, 0, W / 2 - 2, 0, S_GLASS);
}

function sliding(c: C): void {
  const W = c.W;
  const h = c.h;
  const n = c.spec.panels ?? 2;
  const ud = Math.max(2, Math.min(6, 2 * h - 0.5));
  const zu1 = h - 0.25;
  const zu0 = zu1 - ud;
  const zc = (zu0 + zu1) / 2;
  casingTicks(c);
  doorSill(c);
  // Frame jambs and the interior jamb extension.
  rect(c, -W / 2, zu0, -W / 2 + 1.5, zu1, { fill: FILL, stroke: S_MED });
  rect(c, W / 2 - 1.5, zu0, W / 2, zu1, { fill: FILL, stroke: S_MED });
  if (zu0 > -h + 0.05) jambs(c, -h, zu0);
  const ov = 1.75;
  const clear = W - 3;
  const pw = (clear + ov * (n - 1)) / n;
  const op = n === 3 ? 1 : c.o.hingeAtB ? 1 : 0;
  const dir = n === 3 || op === 1 ? -1 : 1;
  for (let i = 0; i < n; i++) {
    const operable = i === op;
    const z = operable ? zc - 1 : zc + 1;
    let x0 = -W / 2 + 1.5 + i * (pw - ov);
    if (operable) x0 += dir * (pct2d(c) / 100) * (pw - ov);
    rect(c, x0, z - 0.9, x0 + pw, z + 0.9, { fill: FILL, stroke: S_MED });
    line(c, x0 + 2, z, x0 + pw - 2, z, S_GLASS);
    if (operable) arrow(c, x0 + pw / 2, z - 3.2, dir as 1 | -1);
  }
}

/** A small direction arrow (operating panel). */
function arrow(c: C, x: number, y: number, dir: 1 | -1): void {
  const L = 7;
  line(c, x - (dir * L) / 2, y, x + (dir * L) / 2, y, S_THIN);
  const tip = x + (dir * L) / 2;
  c.d.poly([c.Q(tip - dir * 2, y - 1.1), c.Q(tip, y), c.Q(tip - dir * 2, y + 1.1)], { stroke: S_THIN });
}

function bypass(c: C): void {
  jambs(c);
  casingTicks(c);
  const W = c.W;
  const n = c.spec.panels ?? 2;
  const clear = W - 1.5;
  const ov = 1.5;
  const lw = (clear + ov * (n - 1)) / n;
  for (let i = 0; i < n; i++) {
    const front = i % 2 === 1;
    let x0 = -W / 2 + 0.75 + i * (lw - ov);
    if (i === 0) x0 += (pct2d(c) / 100) * (lw - ov);
    const zc = front ? 0.71 : -0.79;
    rect(c, x0, zc - 0.69, x0 + lw, zc + 0.69, { fill: FILL, stroke: S_MED });
  }
}

function pocket(c: C): void {
  const W = c.W;
  const h = c.h;
  casingTicks(c);
  const t = 1.375;
  const clear = W - 1.5;
  const openings = c.app.store.data.openings;
  const span = openingSpan(c.app.store.data.walls, c.f.wall, c.o.offset);
  const cavity = (sideSign: -1 | 1, len: number): void => {
    // The pocket stops at the wall's end, a T-junction or the next door or window.
    const avail = roomBeside(c.o, c.f.wall, openings, sideSign, span);
    const L = Math.max(0, Math.min(len, avail - 1));
    if (L < 1) return;
    const xa = sideSign * (W / 2);
    const xb = sideSign * (W / 2 + L);
    rect(c, Math.min(xa, xb), -t / 2 - 0.3, Math.max(xa, xb), t / 2 + 0.3, { fill: FILL, stroke: S_HIDDEN });
  };
  const leaf = (x0: number, x1: number): void => {
    // Inside the wall the leaf is hidden (dashed); in the opening it is solid.
    const lo = Math.max(x0, -W / 2 + 0.75);
    const hi = Math.min(x1, W / 2 - 0.75);
    if (hi > lo) rect(c, lo, -t / 2, hi, t / 2, { fill: FILL, stroke: S_MED });
    if (x0 < -W / 2 + 0.75) rect(c, x0, -t / 2, Math.min(x1, -W / 2 + 0.75), t / 2, { stroke: S_HIDDEN });
    if (x1 > W / 2 - 0.75) rect(c, Math.max(x0, W / 2 - 0.75), -t / 2, x1, t / 2, { stroke: S_HIDDEN });
  };
  const splitJamb = (x0: number, x1: number): void => {
    rect(c, x0, -h, x1, -t / 2 - 0.2, { fill: FILL, stroke: S_THIN });
    rect(c, x0, t / 2 + 0.2, x1, h, { fill: FILL, stroke: S_THIN });
  };
  if (c.r.pair) {
    const lw = clear / 2 + 0.5;
    cavity(-1, lw);
    cavity(1, lw);
    splitJamb(-W / 2, -W / 2 + 0.75);
    splitJamb(W / 2 - 0.75, W / 2);
    const want = (pct2d(c) / 100) * lw;
    const sa = Math.min(want, Math.max(0, roomBeside(c.o, c.f.wall, openings, -1, span) - 1));
    const sb = Math.min(want, Math.max(0, roomBeside(c.o, c.f.wall, openings, 1, span) - 1));
    leaf(-W / 2 + 0.75 - sa, -W / 2 + 0.75 - sa + lw);
    leaf(W / 2 - 0.75 - lw + sb, W / 2 - 0.75 + sb);
  } else {
    const lw = clear + 0.75;
    const left = c.hingeLeft;
    cavity(left ? -1 : 1, lw);
    if (left) {
      splitJamb(-W / 2, -W / 2 + 0.75);
      rect(c, W / 2 - 0.75, -h, W / 2, h, { fill: FILL, stroke: S_THIN });
    } else {
      splitJamb(W / 2 - 0.75, W / 2);
      rect(c, -W / 2, -h, -W / 2 + 0.75, h, { fill: FILL, stroke: S_THIN });
    }
    const shift = Math.min((pct2d(c) / 100) * clear, Math.max(0, roomBeside(c.o, c.f.wall, openings, left ? -1 : 1, span) - 1));
    const x0 = left ? -W / 2 + 0.75 - 0.75 - shift : -W / 2 + 0.75 + shift;
    leaf(x0, x0 + lw);
  }
}

function bifold(c: C): void {
  jambs(c);
  casingTicks(c);
  const W = c.W;
  const clear = W - 1.5;
  const n = c.r.bifoldPanels || 2;
  const pw = clear / n - 0.1;
  const a = c.r.showOpen2d ? ((c.r.openAngle >= 10 ? Math.min(85, c.r.openAngle) : 30) * Math.PI) / 180 : 0;
  const sw = c.sw;
  const zt = sw * (c.h - 1.25);
  const fold = (x0: number, dir: 1 | -1): void => {
    let px = x0;
    let pz = zt;
    const pts: Vec2[] = [c.Q(px, pz)];
    for (let k = 0; k < 2; k++) {
      const out = k === 0 ? 1 : -1;
      const nx = px + dir * pw * Math.cos(a);
      const nz = pz + out * sw * pw * Math.sin(a);
      pts.push(c.Q(nx, nz));
      px = nx;
      pz = nz;
    }
    c.d.poly(pts, { stroke: { color: LINE, width: 1.6 } });
    c.d.circle(pts[0], 0.6, { stroke: S_THIN, fill: FILL });
  };
  if (n === 4) {
    fold(-W / 2 + 0.75, 1);
    fold(W / 2 - 0.75, -1);
  } else if (c.hingeLeft) fold(-W / 2 + 0.75, 1);
  else fold(W / 2 - 0.75, -1);
  line(c, -W / 2 + 0.75, zt, W / 2 - 0.75, zt, S_HIDDEN);
}

function barn(c: C): void {
  jambs(c);
  casingTicks(c);
  const W = c.W;
  const dw = W + 4;
  const dir = c.hingeLeft ? -1 : 1;
  const shift = (pct2d(c) / 100) * dw * dir;
  const s = c.sw;
  const h = c.h;
  const y0 = s * (h + 2.1);
  const y1 = s * (h + 3.6);
  const x0 = -dw / 2 + shift;
  rect(c, x0, Math.min(y0, y1), x0 + dw, Math.max(y0, y1), { fill: FILL, stroke: S_MED });
  const trackLen = dw * 2 + 4;
  const tx0 = dir < 0 ? W / 2 + 2 - trackLen : -W / 2 - 2;
  line(c, tx0, s * (h + 1.7), tx0 + trackLen, s * (h + 1.7), S_DASH);
  arrow(c, x0 + dw / 2, s * (h + 7), dir);
}

function garage(c: C): void {
  jambs(c);
  casingTicks(c);
  const W = c.W;
  const h = c.h;
  rect(c, -W / 2 + 0.75, -h + 0.5, W / 2 - 0.75, -h + 2.25, { fill: FILL, stroke: S_MED });
  // Dashed overhead position of the open door.
  const H = c.o.height;
  rect(c, -W / 2 + 0.75, -h - H, W / 2 - 0.75, -h, { stroke: S_DASH });
  line(c, -W / 2 + 0.75, -h - H, W / 2 - 0.75, -h, { ...S_DASH, width: 0.45 });
  line(c, W / 2 - 0.75, -h - H, -W / 2 + 0.75, -h, { ...S_DASH, width: 0.45 });
}

// ---------------------------------------------------------------------------
// Windows

function unitDepth(h: number): { zu0: number; zu1: number } {
  const T = 2 * h;
  const ud = Math.max(Math.min(4.5, T - 1), Math.min(T * 0.8, 2.5));
  const zu1 = h - Math.min(0.5, T * 0.1);
  return { zu0: zu1 - ud, zu1 };
}

/** Sills: interior stool and exterior sill as seen in plan. */
function windowSills(c: C, zu0: number): void {
  const t = c.r.sillTrim;
  const trim = t === 'auto' ? (c.side.exterior ? 'both' : 'stool-apron') : t;
  const cs = c.r.casing;
  const W = c.W;
  // Mulled units: sills meet at the mullion centre.
  const xl = (xs: number): number => (c.o.mullL ? -(W / 2 + 1) : -xs);
  const xr = (xs: number): number => (c.o.mullR ? W / 2 + 1 : xs);
  if (trim === 'stool-apron' || trim === 'both') {
    const cw = cs.interior && cs.style !== 'none' ? cs.width : 0;
    const xs = W / 2 - 0.5 + cw + 0.75;
    rect(c, xl(xs), -c.h - 1.25, xr(xs), zu0, { fill: FILL, stroke: S_THIN });
  }
  if ((trim === 'exterior' || trim === 'both') && c.side.exterior) {
    const ecw = cs.exterior && cs.extStyle !== 'none' ? cs.extWidth : 0;
    const xs = W / 2 - 0.5 + ecw + 1;
    rect(c, xl(xs), c.h - 1.5, xr(xs), c.h + 1.75, { fill: FILL, stroke: S_THIN });
  }
}

function windowPlan(c: C): void {
  const W = c.W;
  const h = c.h;
  const fam = c.spec.family;
  const { zu0, zu1 } = unitDepth(h);
  const zc = (zu0 + zu1) / 2;
  // Jamb extensions, sills and casing.
  if (zu0 > -h + 0.05) {
    rect(c, -W / 2, -h, -W / 2 + 0.75, zu0, { fill: FILL, stroke: S_THIN });
    rect(c, W / 2 - 0.75, -h, W / 2, zu0, { fill: FILL, stroke: S_THIN });
  }
  if (fam !== 'shaped') windowSills(c, zu0);
  casingTicks(c);
  // The unit frame.
  rect(c, -W / 2 + 0.25, zu0, W / 2 - 0.25, zu1, { fill: FILL, stroke: S_MED });
  const x0 = -W / 2 + 1.75;
  const x1 = W / 2 - 1.75;
  switch (fam) {
    case 'single-hung':
    case 'double-hung':
      line(c, x0, zc + 0.85, x1, zc + 0.85, S_GLASS);
      line(c, x0, zc - 0.85, x1, zc - 0.85, S_GLASS);
      break;
    case 'win-sliding': {
      const n = c.spec.panels ?? 2;
      const ov = 1.5;
      const clear = x1 - x0;
      const widths = n === 3 ? [clear / 4 + ov / 2, clear / 2 + ov, clear / 4 + ov / 2] : [(clear + ov) / 2, (clear + ov) / 2];
      let x = x0;
      widths.forEach((w, i) => {
        const outer = i === 1;
        const z = outer ? zc + 0.85 : zc - 0.85;
        rect(c, x, z - 0.6, x + w, z + 0.6, { stroke: S_THIN });
        line(c, x + 1, z, x + w - 1, z, S_GLASS);
        x += w - ov;
      });
      break;
    }
    case 'casement':
    case 'awning':
    case 'hopper': {
      const n = fam === 'casement' ? c.spec.panels ?? 1 : 1;
      const mull = 1.75;
      const cw = (x1 - x0 - mull * (n - 1)) / n;
      for (let i = 0; i < n; i++) {
        const a = x0 + i * (cw + mull);
        rect(c, a, zc - 0.9, a + cw, zc + 0.9, { stroke: S_THIN });
        line(c, a + 1, zc, a + cw - 1, zc, S_GLASS);
        if (fam !== 'casement' || (n === 3 && i === 1) || !c.r.showOpen2d) continue;
        // Hinge marks: the sash swing on the exterior side.
        const hingeAtLeft = n === 1 ? c.hingeLeft : n === 2 ? i === 0 : i === 0;
        const hx = hingeAtLeft ? a : a + cw;
        const dir = hingeAtLeft ? 1 : -1;
        const hy = zu1;
        const L = cw;
        const th = (Math.max(5, Math.min(90, c.r.openAngle)) * Math.PI) / 180;
        c.d.line(c.Q(hx, hy), c.Q(hx + dir * L * Math.cos(th), hy + L * Math.sin(th)), S_HIDDEN);
        arcBack(c, hx, hy, L, dir, 1, th, S_HIDDEN);
      }
      break;
    }
    default:
      line(c, x0, zc, x1, zc, S_GLASS);
  }
}

function projecting(c: C): void {
  const W = c.W;
  const h = c.h;
  const fam = c.spec.family;
  const garden = fam === 'garden';
  const pts = garden ? bayPolyline('box', W, h, c.r.bayDepth, 0, 90) : bayPolyline(fam, W, h, c.r.bayDepth, c.r.bowSections, c.r.bayAngle);
  const ud = garden ? 2 : 3.5;
  const outer = offsetPolyline(pts, ud / 2);
  const inner = offsetPolyline(pts, -ud / 2);
  // Seat / shelf board and wall jambs.
  rect(c, -W / 2, -h, -W / 2 + 0.75, h, { fill: FILL, stroke: S_THIN });
  rect(c, W / 2 - 0.75, -h, W / 2, h, { fill: FILL, stroke: S_THIN });
  rect(c, -W / 2 - 1.5, -h - 1.25, W / 2 + 1.5, -h, { fill: FILL, stroke: S_THIN });
  casingTicks(c);
  // Unit outline: outer and inner faces with glass lines (two for hung components).
  const ring = [...outer.map((p) => c.Q(p.x, p.y)), ...[...inner].reverse().map((p) => c.Q(p.x, p.y))];
  c.d.polygon(ring, { fill: FILL, stroke: S_MED });
  const units = new Map(garden ? [] : bayComponents(fam, W, h, c.r).map((k) => [k.i, k]));
  const nSeg = pts.length - 1;
  for (let i = 0; i < nSeg; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    const L = Math.hypot(b.x - a.x, b.y - a.y);
    if (L < 1) continue;
    const ux = (b.x - a.x) / L;
    const uy = (b.y - a.y) / L;
    // Outward normal of the section (the polyline runs with the exterior on its left).
    const nx = -uy;
    const ny = ux;
    const m0 = 2;
    const unit = units.get(i)?.unit ?? 'fixed';
    const offs = unit === 'double-hung' || unit === 'single-hung' ? [-0.7, 0.7] : [0];
    for (const k of offs) c.d.line(c.Q(a.x + ux * m0 + nx * k, a.y + uy * m0 + ny * k), c.Q(b.x - ux * m0 + nx * k, b.y - uy * m0 + ny * k), S_GLASS);
    // Show Open in 2D: a casement component's sash swings out from its wall-side jamb.
    if (unit === 'casement' && c.r.showOpen2d) {
      const right = i === nSeg - 1;
      const hx = right ? b.x - ux * BAY_END : a.x + ux * BAY_END;
      const hy = right ? b.y - uy * BAY_END : a.y + uy * BAY_END;
      const len = units.get(i)!.width;
      const th = (Math.max(5, Math.min(90, c.r.openAngle)) * Math.PI) / 180;
      const d = right ? -1 : 1;
      const at = (t: number): Vec2 => c.Q(hx + (d * ux * Math.cos(t) + nx * Math.sin(t)) * len, hy + (d * uy * Math.cos(t) + ny * Math.sin(t)) * len);
      c.d.line(c.Q(hx, hy), at(th), S_HIDDEN);
      const arc: Vec2[] = [];
      for (let s = 0; s <= 12; s++) arc.push(at((th * s) / 12));
      c.d.poly(arc, { stroke: S_HIDDEN });
    }
  }
  for (let i = 1; i + 1 < pts.length; i++) {
    const p = pts[i];
    const s = fam === 'garden' ? 0.9 : 1.6;
    rect(c, p.x - s, p.y - s, p.x + s, p.y + s, { fill: FILL, stroke: S_THIN });
  }
  // The roof cap / garden window top outline above the cut plane.
  if (fam !== 'garden') {
    const eave = offsetPolyline(outer, 1.5);
    eave[0] = { x: -W / 2 - 3, y: h };
    eave[eave.length - 1] = { x: W / 2 + 3, y: h };
    c.d.poly(
      eave.map((p) => c.Q(p.x, p.y)),
      { stroke: S_DASH },
    );
  }
}

function niche(c: C): void {
  const W = c.W;
  const h = c.h;
  const depth = Math.min(c.r.nicheDepth, 2 * h - 1);
  // The niche opens on the interior side; the rest of the wall stays solid.
  rect(c, -W / 2, -h + depth, W / 2, h, { fill: POCHE });
  line(c, -W / 2, -h + depth, W / 2, -h + depth, S_THIN);
  casingTicks(c);
}

// ---------------------------------------------------------------------------
// Openings

function cased(c: C): void {
  if (c.spec.family !== 'wrapped') jambs(c);
  casingTicks(c);
  // Dashed head lines: the wall above the doorway (Chief's Plan Display: Automatic shows them on doorways).
  if (c.r.topEdge) topEdge(c);
}

function passThrough(c: C): void {
  jambs(c);
  const W = c.W;
  const cs = c.r.casing;
  const cw = cs.interior && cs.style !== 'none' ? cs.width : 0;
  const xs = W / 2 - 0.5 + cw + 1.5;
  rect(c, -xs, -c.h - 3, xs, c.h + 3, { fill: FILL, stroke: S_THIN });
  casingTicks(c);
  line(c, -W / 2 + 0.75, 0, W / 2 - 0.75, 0, S_HIDDEN);
}

// ---------------------------------------------------------------------------
// Mulled units

function mulled(c: C): void {
  const subs = mullComponents(c.o);
  for (const sub of subs) drawOpening2d(c.app, c.d, sub, componentFrame(c.f, sub));
  // The mullions between the components.
  for (let k = 0; k + 1 < subs.length; k++) {
    const xa = subs[k].offset + subs[k].width / 2 - c.o.offset;
    const xb = subs[k + 1].offset - subs[k + 1].width / 2 - c.o.offset;
    rect(c, xa, -c.h, xb, c.h, { fill: FILL, stroke: S_MED });
  }
}

const PLAN: Record<StyleSpec['family'], (c: C) => void> = {
  mulled,
  hinged,
  double: hinged,
  entry,
  sliding,
  bypass,
  pocket,
  bifold,
  barn,
  garage,
  'fixed-door': fixedDoor,
  shower,
  'win-fixed': windowPlan,
  'single-hung': windowPlan,
  'double-hung': windowPlan,
  casement: windowPlan,
  awning: windowPlan,
  hopper: windowPlan,
  'win-sliding': windowPlan,
  shaped: windowPlan,
  bay: projecting,
  box: projecting,
  bow: projecting,
  garden: projecting,
  niche,
  cased,
  wrapped: cased,
  'pass-through': passThrough,
};
