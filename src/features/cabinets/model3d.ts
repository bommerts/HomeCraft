// 3D cabinet models, built in the object's local inches (origin at the
// bottom centre, X across the width, Y up, front facing +Z — plan local y is
// 3D z). Boxes are hollow shells (so glass doors and open shelves show an
// interior); doors and drawers follow the door style; hardware, sinks,
// faucets, ovens, microwaves, cooktops, crown and light rail are added per
// cabinet. Countertops and backsplashes are built per run by the
// 'countertops' builder, not here.

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { cabinetFaces, fridgeBridge, fridgePanel, islandBoxDepth, ovenSlots, toeOf, type Face, type FrontItem } from './fronts';
import { faceMatrix, Parts } from './parts';
import { offsetLoop } from './runs';
import { bowlOutline, cooktopRect, localFootprint, radiusArc, sinkLayout, type Bowl } from './shapes';
import {
  doorStyleOf,
  hasCountertop,
  kindOf,
  opt,
  propsOf,
  STD,
  type DoorStyle,
  type Hardware,
  type PlanLike,
} from './spec';

const T = STD.doorT;
const SIDE = STD.side;
const BACK = STD.back;
const REVEAL = STD.reveal;

/** Which sides of a cabinet touch a neighbouring cabinet or wall (no crown, light rail or finished end there). */
export interface Exposure {
  left: boolean;
  right: boolean;
}

export interface ModelInput {
  plan: PlanLike | undefined;
  o: PlacedObject;
  /** Exposed ends (default both). */
  exposure?: Exposure;
}

// ---------------------------------------------------------------------------
// Doors, drawers, panels (in a face frame: x along the face, y up, z out; the face plane is z = 0)

function doorLeaf(p: Parts, style: DoorStyle, x0: number, x1: number, y0: number, y1: number, drawer: boolean): void {
  const w = x1 - x0;
  const h = y1 - y0;
  if (w < 0.5 || h < 0.5) return;
  const z0 = -T;
  const z1 = 0;
  const small = drawer && h < 7;
  if (style === 'slab' || small || style === 'open') {
    p.box('door', x0, x1, y0, y1, z0, z1);
    return;
  }
  const s = Math.min(drawer ? 2 : 2.5, w / 4, h / 4);
  // Frame: stiles full height, rails between them.
  p.box('door', x0, x0 + s, y0, y1, z0, z1);
  p.box('door', x1 - s, x1, y0, y1, z0, z1);
  p.box('door', x0 + s, x1 - s, y1 - s, y1, z0, z1);
  p.box('door', x0 + s, x1 - s, y0, y0 + s, z0, z1);
  const ix0 = x0 + s;
  const ix1 = x1 - s;
  const iy0 = y0 + s;
  const iy1 = y1 - s;
  if (style === 'glass') {
    p.box('glass', ix0, ix1, iy0, iy1, z0 + 0.3, z0 + 0.45);
    return;
  }
  // Recessed centre panel.
  p.box('door', ix0, ix1, iy0, iy1, z0, z0 + 0.35);
  if (style === 'raised') {
    const b = Math.min(1.75, (ix1 - ix0) / 4, (iy1 - iy0) / 4);
    p.frustum('door', [ix0, ix1, iy0, iy1], z0 + 0.35, [ix0 + b, ix1 - b, iy0 + b, iy1 - b], -0.12);
  }
}

function bar(p: Parts, slot: string, x: number, y: number, len: number, vertical: boolean): void {
  const r = 0.22;
  const g = new THREE.CylinderGeometry(r, r, len, 8, 1);
  if (!vertical) g.rotateZ(Math.PI / 2);
  g.translate(x, y, 1.05);
  p.geometry(slot, g);
  const off = len / 2 - 0.6;
  for (const s of [-1, 1]) {
    const post = new THREE.CylinderGeometry(0.16, 0.16, 1.05, 6, 1);
    post.rotateX(Math.PI / 2);
    post.translate(vertical ? x : x + s * off, vertical ? y + s * off : y, 0.52);
    p.geometry(slot, post);
  }
}

function knob(p: Parts, slot: string, x: number, y: number): void {
  const post = new THREE.CylinderGeometry(0.2, 0.25, 0.7, 8, 1);
  post.rotateX(Math.PI / 2);
  post.translate(x, y, 0.35);
  p.geometry(slot, post);
  const head = new THREE.CylinderGeometry(0.62, 0.55, 0.45, 12, 1);
  head.rotateX(Math.PI / 2);
  head.translate(x, y, 0.92);
  p.geometry(slot, head);
}

function cup(p: Parts, slot: string, x: number, y: number): void {
  p.box(slot, x - 1.7, x + 1.7, y - 0.15, y + 0.75, 0, 0.18);
  const g = new THREE.CylinderGeometry(0.75, 0.75, 3.2, 10, 1, false, -Math.PI / 2, Math.PI);
  g.rotateZ(Math.PI / 2);
  g.scale(1, 1, 0.8);
  g.translate(x, y, 0.15);
  p.geometry(slot, g);
}

function pull(p: Parts, hw: Hardware, item: FrontItem, x0: number, x1: number, y0: number, y1: number): void {
  if (hw === 'none') return;
  const w = x1 - x0;
  const h = y1 - y0;
  if (item.kind === 'drawer') {
    const x = (x0 + x1) / 2;
    const y = (y0 + y1) / 2 + (h > 10 ? h / 2 - 3.5 : 0);
    if (hw === 'knob') {
      if (w > 24) {
        knob(p, 'hardware', x0 + w / 4, y);
        knob(p, 'hardware', x1 - w / 4, y);
      } else knob(p, 'hardware', x, y);
    } else if (hw === 'cup') cup(p, 'hardware', x, y);
    else bar(p, 'hardware', x, y, Math.max(4, Math.min(12, w / 3)), false);
    return;
  }
  if (item.kind !== 'door') return;
  const latchX = item.hinge === 'left' ? x1 - 1.6 : x0 + 1.6;
  const len = Math.max(4, Math.min(8, h / 4));
  const yTop = y1 - 2.2 - len / 2;
  const yBottom = y0 + 2.2 + len / 2;
  const y = item.pull === 'bottom' ? yBottom : yTop;
  if (hw === 'knob' || hw === 'cup') knob(p, 'hardware', latchX, item.pull === 'bottom' ? y0 + 2.6 : y1 - 2.6);
  else bar(p, 'hardware', latchX, y, len, true);
}

/** Build the front items of one face (already in its face frame). */
function buildFace(p: Parts, face: Face, style: DoorStyle, hw: Hardware, extra: (item: FrontItem) => void): void {
  for (const it of face.items) {
    const x0 = it.x0 + REVEAL / 2;
    const x1 = it.x1 - REVEAL / 2;
    const y0 = it.y0 + REVEAL / 2;
    const y1 = it.y1 - REVEAL / 2;
    switch (it.kind) {
      case 'door':
        doorLeaf(p, style, x0, x1, y0, y1, false);
        pull(p, hw, it, x0, x1, y0, y1);
        break;
      case 'drawer':
        doorLeaf(p, style === 'glass' ? 'shaker' : style, x0, x1, y0, y1, true);
        pull(p, hw, it, x0, x1, y0, y1);
        break;
      case 'false':
        doorLeaf(p, style === 'glass' ? 'shaker' : style, x0, x1, y0, y1, true);
        break;
      case 'panel':
        p.box('door', x0, x1, y0, y1, -T, 0);
        break;
      case 'oven':
      case 'apron':
        extra(it);
        break;
    }
  }
}

// ---------------------------------------------------------------------------
// Appliances

function ovenUnit(p: Parts, x0: number, x1: number, y0: number, y1: number): void {
  const w = x1 - x0;
  p.box('appliance', x0 + 0.1, x1 - 0.1, y0 + 0.1, y1 - 0.1, -T, 0.15);
  p.box('cooktop', x0 + 0.6, x1 - 0.6, y1 - 3.2, y1 - 0.6, 0.15, 0.3);
  p.box('cooktop', x0 + 3, x1 - 3, y0 + 3, y1 - 7.5, 0.15, 0.22);
  const len = Math.max(6, w - 7);
  const g = new THREE.CylinderGeometry(0.42, 0.42, len, 10, 1);
  g.rotateZ(Math.PI / 2);
  g.translate((x0 + x1) / 2, y1 - 5.6, 1.5);
  p.geometry('appliance', g);
  for (const s of [-1, 1]) {
    const post = new THREE.CylinderGeometry(0.25, 0.25, 1.4, 6, 1);
    post.rotateX(Math.PI / 2);
    post.translate((x0 + x1) / 2 + s * (len / 2 - 1), y1 - 5.6, 0.85);
    p.geometry('appliance', post);
  }
}

function microwaveUnit(p: Parts, w: number, d: number): void {
  const mw = Math.min(29.9, w - 0.2);
  const mh = 16.4;
  const md = Math.min(15.5, d + 4);
  const back = -d / 2;
  const front = back + md;
  p.box('appliance', -mw / 2, mw / 2, -mh, -0.05, back, front);
  // Door window and control panel.
  p.box('cooktop', -mw / 2 + 1.5, mw / 2 - 8, -mh + 2.5, -2.5, front, front + 0.08);
  p.box('cooktop', mw / 2 - 6.5, mw / 2 - 1, -mh + 1.5, -1.5, front, front + 0.08);
  const g = new THREE.CylinderGeometry(0.35, 0.35, mh - 5, 8, 1);
  g.translate(mw / 2 - 7.3, -mh / 2, front + 0.9);
  p.geometry('appliance', g);
}

// ---------------------------------------------------------------------------
// Sinks and faucets

/** Inward-facing bowl walls and bottom lofted through rings (fraction of depth, scale of outline). */
function bowl(p: Parts, slot: string, b: Bowl, top: number, rings: [number, number][]): void {
  const base = bowlOutline(b, 0, 28);
  const ringPts = rings.map(([fd, s]) => ({
    y: top - fd * b.depth,
    pts: base.map((q) => ({ x: b.cx + (q.x - b.cx) * s, y: b.cy + (q.y - b.cy) * s })),
  }));
  const V = (q: Vec2, y: number): THREE.Vector3 => new THREE.Vector3(q.x, y, q.y);
  for (let r = 0; r + 1 < ringPts.length; r++) {
    const A = ringPts[r];
    const B = ringPts[r + 1];
    const n = A.pts.length;
    for (let i = 0; i < n; i++) {
      const j = (i + 1) % n;
      const a0 = V(A.pts[i], A.y);
      const a1 = V(A.pts[j], A.y);
      const b0 = V(B.pts[i], B.y);
      const b1 = V(B.pts[j], B.y);
      // Inward: toward the bowl's axis.
      const mid = new THREE.Vector3((A.pts[i].x + A.pts[j].x) / 2, 0, (A.pts[i].y + A.pts[j].y) / 2);
      const want = new THREE.Vector3(b.cx - mid.x, 0.2, b.cy - mid.z);
      p.quad(slot, a0, a1, b1, b0, want);
    }
  }
  const last = ringPts[ringPts.length - 1];
  const tris = THREE.ShapeUtils.triangulateShape(
    last.pts.map((q) => new THREE.Vector2(q.x, q.y)),
    [],
  );
  for (const [i, j, k] of tris) p.tri(slot, V(last.pts[i], last.y), V(last.pts[j], last.y), V(last.pts[k], last.y), new THREE.Vector3(0, 1, 0));
  // Drain.
  const drain = new THREE.CylinderGeometry(1.4, 1.4, 0.08, 14, 1);
  drain.translate(b.cx, last.y + 0.02, b.cy + (b.oval ? 0 : b.l * 0.15));
  p.geometry('faucet', drain);
}

function faucet(p: Parts, x: number, z: number, y: number, reach: number, vanity: boolean): void {
  const slot = 'faucet';
  const riserH = vanity ? 5.5 : 9;
  const R = Math.max(1.6, Math.min(vanity ? 2.2 : 3.4, reach / 2));
  const base = new THREE.CylinderGeometry(1.1, 1.25, 1, 16, 1);
  base.translate(x, y + 0.5, z);
  p.geometry(slot, base);
  const riser = new THREE.CylinderGeometry(0.55, 0.62, riserH, 12, 1);
  riser.translate(x, y + 1 + riserH / 2, z);
  p.geometry(slot, riser);
  const arc = new THREE.TorusGeometry(R, 0.5, 8, 14, Math.PI);
  arc.rotateY(-Math.PI / 2);
  arc.translate(x, y + 1 + riserH, z + R);
  p.geometry(slot, arc);
  const spout = new THREE.CylinderGeometry(0.5, 0.42, 1.6, 10, 1);
  spout.translate(x, y + 1 + riserH - 0.8, z + 2 * R);
  p.geometry(slot, spout);
  // Lever handle on the right.
  const lever = new THREE.CylinderGeometry(0.28, 0.28, vanity ? 2.6 : 3.6, 8, 1);
  lever.rotateZ(Math.PI / 2 - 0.35);
  lever.translate(x + 1.9, y + 1 + riserH * 0.45, z);
  p.geometry(slot, lever);
}

function sinkModel(p: Parts, o: PlacedObject, counterBottom: number, counterTop: number, counterSlot: string): void {
  const s = sinkLayout(o);
  if (!s) return;
  if (s.kind === 'kitchen') {
    for (const b of s.bowls) {
      if (s.type === 'farmhouse') {
        // A fireclay apron sink: thick walls, front face flush with the doors.
        const outer = bowlOutline({ ...b, r: 0.5 }, 0, 8);
        const inner = bowlOutline({ ...b, w: b.w - 2, l: b.l - 2, r: 1.5 }, 0, 20);
        const yb = counterTop - b.depth;
        p.prism('sink', outer, yb, counterTop, [inner]);
        p.prism('sink', inner, yb, yb + 1);
        const drain = new THREE.CylinderGeometry(1.4, 1.4, 0.08, 14, 1);
        drain.translate(b.cx, yb + 1.02, b.cy);
        p.geometry('faucet', drain);
        continue;
      }
      const under = s.type === 'undermount';
      const top = under ? counterBottom : counterTop;
      bowl(p, 'sink', b, top + (under ? 0 : 0.18), [
        [0, 1],
        [0.85, 0.96],
        [1, 0.9],
      ]);
      if (!under) {
        // Drop-in rim on the counter.
        const rimOuter = bowlOutline(b, 1.1, 28);
        const rimInner = bowlOutline(b, 0, 28);
        p.prism('sink', rimOuter, counterTop, counterTop + 0.18, [rimInner]);
      }
    }
    for (const f of s.faucets) {
      const target = s.bowls.reduce((best, b) => (Math.abs(b.cx - f.x) < Math.abs(best.cx - f.x) ? b : best), s.bowls[0]);
      faucet(p, f.x, f.y, counterTop, (target.cy - f.y) * 1.1, false);
    }
    return;
  }
  // Vanity sinks.
  for (const b of s.bowls) {
    if (s.type === 'vessel') {
      const r = b.w / 2;
      const prof = [
        new THREE.Vector2(0.01, 0),
        new THREE.Vector2(r * 0.42, 0),
        new THREE.Vector2(r * 0.85, b.depth * 0.35),
        new THREE.Vector2(r, b.depth),
        new THREE.Vector2(r - 0.35, b.depth),
        new THREE.Vector2(r * 0.8, b.depth * 0.38),
        new THREE.Vector2(r * 0.38, 0.45),
        new THREE.Vector2(0.01, 0.45),
      ];
      const g = new THREE.LatheGeometry(prof, 28);
      g.translate(b.cx, counterTop, b.cy);
      p.geometry('sink', g);
      continue;
    }
    const slot = s.type === 'integrated' ? counterSlot : 'sink';
    bowl(p, slot, b, counterBottom, [
      [0, 1],
      [0.45, 0.93],
      [0.8, 0.74],
      [1, 0.42],
    ]);
  }
  for (const f of s.faucets) {
    const vessel = s.type === 'vessel';
    faucet(p, f.x, f.y, counterTop, vessel ? 5 : 4, true);
    if (vessel) {
      // Tall vessel filler: extend the riser.
      const ext = new THREE.CylinderGeometry(0.5, 0.5, 5, 10, 1);
      ext.translate(f.x, counterTop + 9, f.y);
      p.geometry('faucet', ext);
    }
  }
}

function cooktopModel(p: Parts, o: PlacedObject, counterTop: number): void {
  const c = cooktopRect(o);
  if (!c) return;
  p.box('cooktop', c.cx - c.w / 2, c.cx + c.w / 2, counterTop, counterTop + 0.22, c.cy - c.l / 2, c.cy + c.l / 2);
  const burners: [number, number, number][] = [
    [-c.w / 4, -c.l / 4, 3.6],
    [c.w / 4, -c.l / 4, 3],
    [-c.w / 4, c.l / 4, 3],
    [c.w / 4, c.l / 4, 4],
  ];
  for (const [bx, bz, r] of burners) {
    const ring = new THREE.RingGeometry(r - 0.18, r, 28, 1);
    ring.rotateX(-Math.PI / 2);
    ring.translate(c.cx + bx, counterTop + 0.235, c.cy + bz);
    p.geometry('appliance', ring);
    const ring2 = new THREE.RingGeometry(r * 0.55 - 0.15, r * 0.55, 20, 1);
    ring2.rotateX(-Math.PI / 2);
    ring2.translate(c.cx + bx, counterTop + 0.235, c.cy + bz);
    p.geometry('appliance', ring2);
  }
}

// ---------------------------------------------------------------------------
// Carcass

/** A rectangular shell: sides, bottom, back, top and shelves (local box x0..x1, z0..z1 front, y0..y1). */
function shell(p: Parts, x0: number, x1: number, y0: number, y1: number, z0: number, z1: number, shelves: number, top: boolean, bottom = true): void {
  p.box('box', x0, x0 + SIDE, y0, y1, z0, z1);
  p.box('box', x1 - SIDE, x1, y0, y1, z0, z1);
  if (bottom) p.box('box', x0 + SIDE, x1 - SIDE, y0, y0 + SIDE, z0 + BACK, z1);
  p.box('box', x0 + SIDE, x1 - SIDE, y0, y1, z0, z0 + BACK);
  if (top) p.box('box', x0 + SIDE, x1 - SIDE, y1 - SIDE, y1, z0 + BACK, z1);
  const inner0 = y0 + SIDE;
  const inner1 = top ? y1 - SIDE : y1;
  for (let i = 1; i <= shelves; i++) {
    const y = inner0 + ((inner1 - inner0) * i) / (shelves + 1);
    p.box('box', x0 + SIDE, x1 - SIDE, y - 0.375, y + 0.375, z0 + BACK, z1 - 0.75);
  }
}

/** Toe-kick plinth under a rectangular box. */
function plinth(p: Parts, x0: number, x1: number, toe: number, z0: number, zFront: number): void {
  if (toe <= 0) return;
  p.box('box', x0, x1, 0, toe, z0, zFront - STD.toeDepth);
}

/** Crown molding along the front and exposed ends at the top of a wall / tall cabinet (local box). */
function crown(p: Parts, x0: number, x1: number, y: number, z0: number, z1: number, ex: Exposure): void {
  const steps: [number, number, number][] = [
    [0, 1.25, 0.6],
    [1.25, 2.5, 1.5],
    [2.5, 3.25, 2.4],
  ];
  for (const [ya, yb, out] of steps) {
    const lx = ex.left ? x0 - out : x0;
    const rx = ex.right ? x1 + out : x1;
    p.box('door', lx, rx, y + ya, y + yb, z1 - 0.01, z1 + out);
    if (ex.left) p.box('door', x0 - out, x0, y + ya, y + yb, z0, z1);
    if (ex.right) p.box('door', x1, x1 + out, y + ya, y + yb, z0, z1);
  }
}

/** Light rail under a wall cabinet. */
function lightRail(p: Parts, x0: number, x1: number, z0: number, z1: number, ex: Exposure): void {
  p.box('door', ex.left ? x0 - 0.25 : x0, ex.right ? x1 + 0.25 : x1, -1.25, 0, z1 - 0.75, z1 + 0.25);
  if (ex.left) p.box('door', x0 - 0.25, x0 + 0.5, -1.25, 0, z0 + 0.5, z1 - 0.75);
  if (ex.right) p.box('door', x1 - 0.5, x1 + 0.25, -1.25, 0, z0 + 0.5, z1 - 0.75);
}

/** Shelves for a cabinet's height. */
function shelfCount(h: number, base: boolean): number {
  if (base) return 1;
  if (h <= 18) return 0;
  if (h <= 30) return 1;
  if (h <= 42) return 2;
  return Math.max(3, Math.round(h / 16));
}

// ---------------------------------------------------------------------------
// Build

/** Build a cabinet's parts (without materials). Exposed for tests (bounds, triangle counts). */
export function buildParts(input: ModelInput): Parts {
  const { plan, o } = input;
  const ex = input.exposure ?? { left: true, right: true };
  const k = kindOf(o);
  const p = new Parts();
  if (!k) return p;
  const w = o.width;
  const d = o.depth;
  const h = o.height;
  const x0 = -w / 2;
  const x1 = w / 2;
  const zBack = -d / 2;
  const zFront = d / 2;
  const toe = toeOf(plan, o);
  const style = doorStyleOf(plan, o);
  const hw = opt(plan, o, 'hardware');
  const counter = hasCountertop(plan, o);
  const ct = counter ? opt(plan, o, 'counterThickness') : 0;
  const props = propsOf(o);
  const crownOn = (k.family === 'wall' || k.family === 'tall') && opt(plan, o, 'crown');
  const extra = (it: FrontItem): void => {
    if (it.kind === 'oven') ovenUnit(p, it.x0 + REVEAL, it.x1 - REVEAL, it.y0 + REVEAL / 2, it.y1 - REVEAL / 2);
  };

  // ---- Carcass
  switch (k.type) {
    case 'corner':
    case 'wall-corner':
    case 'end': {
      const fp = localFootprint(o);
      if (k.type === 'corner' && fp.pts.length === 4) {
        // Blind corner: a plain rectangular box.
        shell(p, x0, x1, toe, h, zBack, zFront - T, 1, true);
        plinth(p, x0, x1, toe, zBack, zFront - T);
        break;
      }
      const inset = (off: number): Vec2[] =>
        offsetLoop(fp.pts.map((a, i) => ({ a, b: fp.pts[(i + 1) % fp.pts.length], off: fp.roles[i] === 'front' ? -off : 0 }))).pts;
      const y0 = k.family === 'wall' ? 0 : toe;
      p.prism('box', inset(T), y0, h);
      if (toe > 0 && k.family !== 'wall') p.prism('box', inset(T + STD.toeDepth), 0, toe);
      break;
    }
    case 'shelf-end': {
      const arc = (inset: number): Vec2[] => [{ x: x0, y: zBack }, ...radiusArc(o, inset, 12)];
      if (toe > 0) p.prism('box', arc(STD.toeDepth), 0, toe);
      p.prism('box', [
        { x: x0, y: zBack },
        { x: x1, y: zBack },
        { x: x1, y: zBack + BACK },
        { x: x0, y: zBack + BACK },
      ], toe, h);
      p.box('box', x0, x0 + SIDE, toe, h, zBack, zFront);
      const levels = [toe, toe + (h - toe) / 2, h - SIDE];
      for (const y of levels) p.prism('box', arc(0.25), y, y + SIDE);
      break;
    }
    case 'fridge': {
      const pt = fridgePanel(o);
      const bh = fridgeBridge(o);
      p.box('door', x0, x0 + pt, 0, h, zBack, zFront);
      p.box('door', x1 - pt, x1, 0, h, zBack, zFront);
      shell(p, x0 + pt, x1 - pt, h - bh, h, zBack, zFront - T, 0, true);
      break;
    }
    case 'island': {
      const boxBack = zFront - islandBoxDepth(o);
      shell(p, x0, x1, toe, h, boxBack, zFront - T, 1, true);
      plinth(p, x0 + 0.01, x1 - 0.01, toe, boxBack + STD.toeDepth, zFront - T);
      // Finished back with a toe recess, and corbels under the seating overhang.
      p.box('door', x0, x1, toe, h, boxBack - 0.25, boxBack);
      const seat = zFront - islandBoxDepth(o) - zBack;
      if (seat > 4 && counter) {
        const n = Math.max(2, Math.round(w / 36) + 1);
        for (let i = 0; i < n; i++) {
          const cx = x0 + 3 + ((w - 6) * i) / (n - 1);
          const reach = Math.min(seat - 1.5, 10);
          const P = (x: number, y: number, z: number): THREE.Vector3 => new THREE.Vector3(x, y, z);
          const yTop = h;
          const yLow = h - Math.min(10, reach * 1.1);
          const zb = boxBack - 0.25;
          const tri: [THREE.Vector3, THREE.Vector3, THREE.Vector3][] = [];
          for (const sx of [cx - 1.25, cx + 1.25]) tri.push([P(sx, yTop, zb), P(sx, yTop, zb - reach), P(sx, yLow, zb)]);
          const want = (x: number, y: number, z: number): THREE.Vector3 => new THREE.Vector3(x, y, z);
          p.tri('box', tri[0][0], tri[0][1], tri[0][2], want(-1, 0, 0));
          p.tri('box', tri[1][0], tri[1][1], tri[1][2], want(1, 0, 0));
          p.quad('box', tri[0][0], tri[1][0], tri[1][1], tri[0][1], want(0, 1, 0));
          p.quad('box', tri[0][1], tri[1][1], tri[1][2], tri[0][2], want(0, -0.7, -0.7));
        }
      }
      break;
    }
    default: {
      const isWall = k.family === 'wall';
      const y0 = isWall ? 0 : toe;
      const base = k.family === 'base' || k.family === 'vanity';
      const shelves = k.type === 'drawer' || k.type === 'oven' ? 0 : shelfCount(h - y0, base);
      shell(p, x0, x1, y0, h, zBack, zFront - T, shelves, true);
      if (!isWall) plinth(p, x0, x1, toe, zBack, zFront - T);
      if (k.type === 'oven') {
        // Ovens sit in the opening; give the cut-out a back so it reads as an appliance bay.
        const s = ovenSlots(toe, h);
        for (const [ya, yb] of s.ovens) p.box('appliance', x0 + SIDE, x1 - SIDE, ya, yb, zBack + BACK, zBack + BACK + 0.5);
      }
    }
  }

  // ---- Fronts
  for (const face of cabinetFaces(plan, o)) {
    p.withFrame(faceMatrix(face.a, face.b), () => buildFace(p, face, style, hw, extra));
  }

  // ---- Sinks, faucets, cooktops, microwave
  if (counter) {
    const counterTop = h + ct;
    sinkModel(p, o, h, counterTop, 'countertop');
    cooktopModel(p, o, counterTop);
  }
  if (k.type === 'wall-microwave' && props.microwave !== false) microwaveUnit(p, w, d);

  // ---- Moldings
  if (crownOn && k.type !== 'wall-corner') crown(p, x0, x1, h, zBack, zFront, ex);
  if (k.family === 'wall' && props.lightRail && k.type !== 'wall-corner') lightRail(p, x0, x1, zBack, zFront, ex);
  return p;
}

/** The finished model: one mesh per material slot. */
export function cabinetModel(input: ModelInput, mat: (slot: string) => THREE.Material): THREE.Group {
  const p = buildParts(input);
  const id = input.o.id;
  return p.build(mat, (slot) => `${id}:${slot}`);
}
