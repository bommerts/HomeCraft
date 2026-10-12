// 3D cabinet models, built in the object's local inches (origin at the
// bottom centre, X across the width, Y up, front facing +Z — plan local y is
// 3D z). Boxes are hollow shells (so glass doors, openings and open doors
// show an interior); framed cabinets get a face frame; doors and drawers
// follow the door and drawer styles and the overlay (full, traditional,
// inset), and can be shown open; hardware, sinks, faucets, ovens,
// microwaves, cooktops, crown and light rail are added per cabinet.
// Countertops and backsplashes are built per run by the 'countertops'
// builder, not here.

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { cabinetFaces, fridgeBridge, fridgePanel, islandBoxDepth, ovenSlots, sideTypeOf, toeOf, type Face, type FrontContext, type FrontItem } from './fronts';
import { faceMatrix, Parts } from './parts';
import { offsetLoop } from './runs';
import { bowlOutline, cooktopRect, localFootprint, radiusArc, sinkLayout, type Bowl } from './shapes';
import {
  doorStyleOf,
  drawerStyleOf,
  hasCountertop,
  hasEditableFront,
  kindOf,
  opt,
  propsOf,
  STD,
  toeDepthOf,
  type DoorStyle,
  type Hardware,
  type Overlay,
  type PlanLike,
} from './spec';

const T = STD.doorT;
/**
 * Slot suffix for the same material a shade darker: the bevels of door
 * panels and what shows through the reveals between fronts, so doors and
 * drawers read in any light (no ambient occlusion in the live view).
 */
export const SHADE = '-shade';
const SIDE = STD.side;
const BACK = STD.back;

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
  /** Blind portions of the front (cabinets butting into it at a corner). */
  blind?: { left: number; right: number };
}

// ---------------------------------------------------------------------------
// Doors, drawers, panels (in a face frame: x along the face, y up, z out; the face plane is z = 0)

/**
 * A door or drawer front. Five-piece styles have a frame (stiles and rails)
 * standing proud of a recessed centre panel, with a bevelled inner edge so
 * the frame reads in any light.
 */
function doorLeaf(p: Parts, style: DoorStyle, x0: number, x1: number, y0: number, y1: number, drawer: boolean, slot = 'door'): void {
  const w = x1 - x0;
  const h = y1 - y0;
  if (w < 0.5 || h < 0.5) return;
  const z0 = -T;
  const z1 = 0;
  const small = drawer && h < 7;
  if (style === 'slab' || small || style === 'open' || w < 5 || h < 5) {
    p.box(slot, x0, x1, y0, y1, z0, z1);
    return;
  }
  const s = Math.min(drawer ? 2.25 : 2.75, w / 3.5, h / 3.5);
  // Frame: stiles full height, rails between them.
  p.box(slot, x0, x0 + s, y0, y1, z0, z1);
  p.box(slot, x1 - s, x1, y0, y1, z0, z1);
  p.box(slot, x0 + s, x1 - s, y1 - s, y1, z0, z1);
  p.box(slot, x0 + s, x1 - s, y0, y0 + s, z0, z1);
  const ix0 = x0 + s;
  const ix1 = x1 - s;
  const iy0 = y0 + s;
  const iy1 = y1 - s;
  if (style === 'glass') {
    // A small bevel round the glass, then the pane set back in the frame.
    p.recess(`${slot}${SHADE}`, [ix0, ix1, iy0, iy1], z1, 0.2, -0.25);
    p.box('glass', ix0, ix1, iy0, iy1, z0 + 0.3, z0 + 0.42);
    return;
  }
  // Recessed centre panel 1/2" behind the frame face, with a 45° bevel down to it.
  const bev = Math.min(0.3, (ix1 - ix0) / 6, (iy1 - iy0) / 6);
  p.recess(`${slot}${SHADE}`, [ix0, ix1, iy0, iy1], z1, bev, -0.5);
  p.box(slot, ix0 + bev, ix1 - bev, iy0 + bev, iy1 - bev, z0, -0.5);
  if (style === 'raised') {
    const b = Math.min(1.75, (ix1 - ix0) / 4, (iy1 - iy0) / 4);
    p.frustum(slot, [ix0 + bev, ix1 - bev, iy0 + bev, iy1 - bev], -0.5, [ix0 + bev + b, ix1 - bev - b, iy0 + bev + b, iy1 - bev - b], -0.12);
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

/** A drawer box behind an open drawer front. */
function drawerBox(p: Parts, x0: number, x1: number, y0: number, y1: number, depth: number): void {
  const zb = -T - depth;
  const top = y1 - Math.min(1.5, (y1 - y0) / 4);
  const b0 = y0 + 0.75;
  p.box('box', x0 + 0.75, x0 + 1.25, b0, top, zb, -T);
  p.box('box', x1 - 1.25, x1 - 0.75, b0, top, zb, -T);
  p.box('box', x0 + 1.25, x1 - 1.25, b0, top, zb, zb + 0.5);
  p.box('box', x0 + 1.25, x1 - 1.25, b0, b0 + 0.5, zb + 0.5, -T);
}

interface FaceOptions {
  style: DoorStyle;
  drawerStyle: DoorStyle;
  hw: Hardware;
  overlay: Overlay;
  framed: boolean;
  stile: number;
  reveal: number;
  /** Traditional overlay: how far fronts overlap the frame. */
  overlap: number;
  openDoors: boolean;
  openDrawers: boolean;
  swing: number;
  /** How far drawers pull out when open. */
  drawerTravel: number;
  /** The face's span (for outer stiles and rails). */
  span: { x0: number; x1: number; y0: number; y1: number };
  /** Build a face frame on this face. */
  frame: boolean;
  /** A shaded plate behind frameless fronts (rectangular fronts only). */
  backing: boolean;
  extra: (item: FrontItem, rect: [number, number, number, number]) => void;
}

const HAS_OPENING: Record<FrontItem['kind'], boolean> = {
  door: true,
  drawer: true,
  false: true,
  panel: false,
  oven: true,
  apron: false,
  opening: true,
  appliance: true,
};

/** The opening of an item in a face frame (cell less half a separation inside, a full stile at the face edges). */
function openingOf(it: FrontItem, o: FaceOptions): [number, number, number, number] {
  const S = o.stile;
  const at = (v: number, edge: number): boolean => Math.abs(v - edge) < 0.02;
  const x0 = it.x0 + (at(it.x0, o.span.x0) ? S : S / 2);
  const x1 = it.x1 - (at(it.x1, o.span.x1) ? S : S / 2);
  const y0 = it.y0 + (at(it.y0, o.span.y0) ? S : S / 2);
  const y1 = it.y1 - (at(it.y1, o.span.y1) ? S : S / 2);
  return [x0, Math.max(x0 + 0.5, x1), y0, Math.max(y0 + 0.5, y1)];
}

/** The face frame: a plate over the face span with the items' openings cut out. */
function faceFrame(p: Parts, items: FrontItem[], o: FaceOptions): void {
  const { x0, x1, y0, y1 } = o.span;
  if (x1 - x0 < 1 || y1 - y0 < 1) return;
  const shape = new THREE.Shape([new THREE.Vector2(x0, y0), new THREE.Vector2(x1, y0), new THREE.Vector2(x1, y1), new THREE.Vector2(x0, y1)]);
  for (const it of items) {
    if (!HAS_OPENING[it.kind]) continue;
    const [a, b, c, d] = openingOf(it, o);
    shape.holes.push(new THREE.Path([new THREE.Vector2(a, c), new THREE.Vector2(a, d), new THREE.Vector2(b, d), new THREE.Vector2(b, c)]));
  }
  const geo = new THREE.ExtrudeGeometry(shape, { depth: SIDE, bevelEnabled: false, curveSegments: 1 });
  // Inset fronts sit flush with the frame; overlay fronts sit in front of it. A
  // full-overlay frame only shows in the reveals (shaded); an exposed frame is finished like the doors.
  geo.translate(0, 0, o.overlay === 'inset' ? -SIDE : -T - SIDE);
  p.geometry(o.overlay === 'full' ? `box${SHADE}` : 'door', geo);
}

/** Build the front items of one face (already in its face frame). */
function buildFace(p: Parts, face: Face, o: FaceOptions): void {
  if (o.frame) faceFrame(p, face.items, o);
  else if (o.backing && face.items.some((i) => i.kind !== 'opening') && o.reveal > 0.01) {
    // Frameless: a shaded backing behind the fronts, seen through the reveals.
    const ys = face.items.filter((i) => i.kind !== 'opening').flatMap((i) => [i.y0, i.y1]);
    p.box(`box${SHADE}`, o.span.x0 + SIDE, o.span.x1 - SIDE, Math.min(...ys), Math.max(...ys), -T - 0.1, -T);
  }
  const r = o.reveal / 2;
  for (const it of face.items) {
    // The visible rectangle of the front by overlay.
    let rect: [number, number, number, number] = [it.x0 + r, it.x1 - r, it.y0 + r, it.y1 - r];
    if (o.frame && HAS_OPENING[it.kind] && it.kind !== 'opening') {
      const op = openingOf(it, o);
      if (o.overlay === 'inset') rect = [op[0] + 0.0625, op[1] - 0.0625, op[2] + 0.0625, op[3] - 0.0625];
      else if (o.overlay === 'traditional') {
        const ov = Math.min(o.overlap, o.stile / 2 - 0.0625);
        rect = [op[0] - ov, op[1] + ov, op[2] - ov, op[3] + ov];
      }
    }
    const [x0, x1, y0, y1] = rect;
    switch (it.kind) {
      case 'door': {
        const build = (): void => {
          doorLeaf(p, it.style ?? o.style, x0, x1, y0, y1, false);
          pull(p, o.hw, it, x0, x1, y0, y1);
        };
        if (o.openDoors && o.swing > 0.5) {
          // Swing outward about the hinge edge.
          const hx = it.hinge === 'left' ? x0 : x1;
          const ang = ((it.hinge === 'left' ? -1 : 1) * o.swing * Math.PI) / 180;
          const m = new THREE.Matrix4().makeTranslation(hx, 0, 0).multiply(new THREE.Matrix4().makeRotationY(ang)).multiply(new THREE.Matrix4().makeTranslation(-hx, 0, 0));
          p.withFrame(m, build);
        } else build();
        break;
      }
      case 'drawer': {
        const build = (): void => {
          doorLeaf(p, it.style ?? o.drawerStyle, x0, x1, y0, y1, true);
          pull(p, o.hw, it, x0, x1, y0, y1);
          if (o.openDrawers) drawerBox(p, x0, x1, y0, y1, o.drawerTravel);
        };
        if (o.openDrawers) p.withFrame(new THREE.Matrix4().makeTranslation(0, 0, o.drawerTravel * 0.75), build);
        else build();
        break;
      }
      case 'false':
        doorLeaf(p, it.style ?? o.drawerStyle, x0, x1, y0, y1, true);
        break;
      case 'panel':
        if (it.styled) doorLeaf(p, o.style === 'glass' || o.style === 'open' ? 'shaker' : o.style, it.x0, it.x1, it.y0, it.y1, false);
        else p.box('door', x0, x1, y0, y1, -T, 0);
        break;
      case 'opening':
        break;
      case 'oven':
      case 'appliance':
      case 'apron':
        o.extra(it, rect);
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
  if (y1 - y0 > 12) p.box('cooktop', x0 + 3, x1 - 3, y0 + 3, y1 - 7.5, 0.15, 0.22);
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

/** Toe kicks are a shade darker, so the recess reads under the cabinets in any light (as in Chief's renders). */
const TOE = `box${SHADE}`;

/** Toe-kick plinth under a rectangular box. */
function plinth(p: Parts, x0: number, x1: number, toe: number, z0: number, zFront: number, toeDepth: number): void {
  if (toe <= 0) return;
  p.box(TOE, x0, x1, 0, toe, z0, zFront - toeDepth);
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

/** Height and projection of a cabinet base molding. */
export const BASE_MOLDING = { height: 3.25, out: 0.5 };

/**
 * Base molding along the front and exposed ends at the bottom of a base or
 * full height cabinet: on the toe kick face when there is one (no taller than
 * the toe kick), else on the front of the box, standing proud of the doors.
 */
function baseMolding(p: Parts, x0: number, x1: number, zBack: number, zFace: number, toe: number, toeDepth: number, ex: Exposure, plinthX?: [number, number]): void {
  const h = toe > 0 ? Math.min(BASE_MOLDING.height, toe) : BASE_MOLDING.height;
  const o = BASE_MOLDING.out;
  // The toe kick plate's faces (set back at the front and, without Flat Sides, at exposed ends), else the box.
  const zf = toe > 0 ? zFace - T - toeDepth : zFace;
  const [sx0, sx1] = toe > 0 && plinthX ? plinthX : [x0, x1];
  const lx = ex.left ? sx0 - o : x0;
  const rx = ex.right ? sx1 + o : x1;
  p.box('door', lx, rx, 0, h, zf, zf + o);
  if (ex.left) p.box('door', sx0 - o, sx0, 0, h, zBack, zf);
  if (ex.right) p.box('door', sx1, sx1 + o, 0, h, zBack, zf);
}

/** Shelves for a cabinet's height. */
function shelfCount(h: number, base: boolean): number {
  if (base) return 1;
  if (h <= 18) return 0;
  if (h <= 30) return 1;
  if (h <= 42) return 2;
  return Math.max(3, Math.round(h / 16));
}

/** Front construction options of a cabinet. */
function faceOptions(plan: PlanLike | undefined, o: PlacedObject, extra: FaceOptions['extra']): Omit<FaceOptions, 'span' | 'frame' | 'backing'> {
  const props = propsOf(o);
  const framed = opt(plan, o, 'construction') === 'framed';
  return {
    style: doorStyleOf(plan, o),
    drawerStyle: drawerStyleOf(plan, o),
    hw: opt(plan, o, 'hardware'),
    overlay: framed ? opt(plan, o, 'overlay') : 'full',
    framed,
    stile: Math.max(0.5, Math.min(4, opt(plan, o, 'stile'))),
    reveal: Math.max(0, Math.min(1, opt(plan, o, 'reveal'))),
    overlap: Math.max(0, opt(plan, o, 'overlap')),
    openDoors: !!props.openDoors,
    openDrawers: !!props.openDrawers,
    swing: Math.max(0, Math.min(180, props.swingAngle ?? 90)),
    drawerTravel: Math.max(4, o.depth - 4),
    extra,
  };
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
  const toeDepth = toeDepthOf(plan, o);
  const counter = hasCountertop(plan, o);
  const ct = counter ? opt(plan, o, 'counterThickness') : 0;
  const props = propsOf(o);
  const crownOn = (k.family === 'wall' || k.family === 'tall') && opt(plan, o, 'crown');
  const lightRailOn = k.family === 'wall' && opt(plan, o, 'lightRail');
  const baseOn = k.family !== 'wall' && k.family !== 'shelf' && k.family !== 'partition' && k.type !== 'fridge' && opt(plan, o, 'baseMolding');
  const extra = (it: FrontItem, r: [number, number, number, number]): void => {
    if (it.kind === 'oven' || it.kind === 'appliance') ovenUnit(p, r[0], r[1], r[2], r[3]);
  };
  // The toe kick is recessed at exposed ends too, unless the cabinet has Flat Sides [M p.671].
  const endRecess = (exposed: boolean): number => (exposed && toe > 0 && !props.flatSides ? Math.min(toeDepth, w / 4) : 0);
  const px0 = x0 + endRecess(ex.left);
  const px1 = x1 - endRecess(ex.right);

  // ---- Carcass
  switch (k.type) {
    case 'corner':
    case 'wall-corner':
    case 'end': {
      const fp = localFootprint(o);
      if (k.type === 'corner' && fp.pts.length === 4) {
        // Blind corner: a plain rectangular box.
        shell(p, x0, x1, toe, h, zBack, zFront - T, 1, true);
        plinth(p, px0, px1, toe, zBack, zFront - T, toeDepth);
        break;
      }
      const inset = (off: number): Vec2[] =>
        offsetLoop(fp.pts.map((a, i) => ({ a, b: fp.pts[(i + 1) % fp.pts.length], off: fp.roles[i] === 'front' ? -off : 0 }))).pts;
      const y0 = k.family === 'wall' ? 0 : toe;
      p.prism('box', inset(T), y0, h);
      if (toe > 0 && k.family !== 'wall') p.prism(TOE, inset(T + toeDepth), 0, toe);
      break;
    }
    case 'shelf-end': {
      const arc = (inset: number): Vec2[] => [{ x: x0, y: zBack }, ...radiusArc(o, inset, 12)];
      if (toe > 0) p.prism(TOE, arc(toeDepth), 0, toe);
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
      plinth(p, Math.max(px0, x0 + 0.01), Math.min(px1, x1 - 0.01), toe, boxBack + toeDepth, zFront - T, toeDepth);
      // Finished back with a toe recess (unless the back has its own fronts or panels), and corbels under the seating overhang.
      const backType = sideTypeOf(o, 'back');
      if (backType === 'default' || backType === 'finished') p.box('door', x0, x1, toe, h, boxBack - 0.25, boxBack);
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
    case 'filler': {
      // A front surface (and toe kick); base fillers carry the run's countertop [M p.649].
      const y0 = k.family === 'wall' ? 0 : toe;
      p.box('door', x0, x1, y0, h, zFront - T, zFront);
      p.box('box', x0, x1, y0, h, zBack, zBack + BACK);
      if (k.family !== 'wall') plinth(p, x0, x1, toe, zBack, zFront - T, toeDepth);
      else p.box('box', x0, x1, 0, SIDE, zBack + BACK, zFront - T);
      break;
    }
    case 'shelf': {
      p.box('box', x0, x1, 0, h, zBack, zFront);
      break;
    }
    case 'partition': {
      if (toe > 0) {
        p.box('box', x0, x1, toe, h, zBack, zFront);
        p.box(TOE, x0, x1, 0, toe, zBack, zFront - toeDepth);
      } else p.box('box', x0, x1, 0, h, zBack, zFront);
      break;
    }
    default: {
      const isWall = k.family === 'wall';
      const y0 = isWall ? 0 : toe;
      const base = k.family === 'base' || k.family === 'vanity';
      const shelves = k.type === 'drawer' || k.type === 'oven' ? 0 : shelfCount(h - y0, base);
      shell(p, x0, x1, y0, h, zBack, zFront - T, shelves, true);
      if (!isWall) plinth(p, px0, px1, toe, zBack, zFront - T, toeDepth);
      if (k.type === 'oven') {
        // Ovens sit in the opening; give the cut-out a back so it reads as an appliance bay.
        const s = ovenSlots(toe, h);
        for (const [ya, yb] of s.ovens) p.box('appliance', x0 + SIDE, x1 - SIDE, ya, yb, zBack + BACK, zBack + BACK + 0.5);
      }
    }
  }

  // ---- Fronts
  const fo = faceOptions(plan, o, extra);
  const ctx: FrontContext = { blind: input.blind, exposure: ex };
  for (const face of cabinetFaces(plan, o, ctx)) {
    const front = (face.side ?? 'front') === 'front';
    const ys = face.items.map((i) => [i.y0, i.y1]).flat();
    const span = { x0: 0, x1: face.length, y0: ys.length ? Math.min(...ys) : 0, y1: ys.length ? Math.max(...ys) : h };
    // Face frames on rectangular fronts of framed cabinets (not on fillers, sinks' aprons...).
    const rect = front && hasEditableFront(k) && face.items.length > 0 && k.type !== 'oven';
    const frame = fo.framed && rect;
    // Fronts on the back and sides (Match Front, Paneled) are applied to the outside of the box.
    const m = faceMatrix(face.a, face.b);
    if (!front) m.multiply(new THREE.Matrix4().makeTranslation(0, 0, T));
    p.withFrame(m, () => buildFace(p, face, { ...fo, span, frame, backing: rect && !frame }));
  }

  // ---- Sinks, faucets, cooktops, microwave
  if (counter) {
    const counterTop = h + ct;
    sinkModel(p, o, h, counterTop, 'countertop');
    cooktopModel(p, o, counterTop);
  }
  if (k.type === 'wall-microwave' && props.microwave !== false) microwaveUnit(p, w, d);

  // ---- Moldings
  if (crownOn && k.type !== 'wall-corner' && k.type !== 'filler') crown(p, x0, x1, h, zBack, zFront, ex);
  if (crownOn && k.type === 'filler') crown(p, x0, x1, h, zBack, zFront, { left: false, right: false });
  if (lightRailOn && k.type !== 'wall-corner') lightRail(p, x0, x1, zBack, zFront, k.type === 'filler' ? { left: false, right: false } : ex);
  // Base molding on rectangular boxes (special shapes keep their own outline).
  const rectBox = k.type !== 'corner' && k.type !== 'end' && k.type !== 'shelf-end' && k.type !== 'island';
  if (baseOn && rectBox) baseMolding(p, x0, x1, zBack, zFront, toe, toeDepth, k.type === 'filler' ? { left: false, right: false } : ex, k.type === 'filler' ? undefined : [px0, px1]);
  if (baseOn && k.type === 'island') baseMolding(p, x0, x1, zFront - islandBoxDepth(o), zFront, toe, toeDepth, ex, [px0, px1]);
  return p;
}

/** The finished model: one mesh per material slot. */
const shadeCache = new WeakMap<THREE.Material, THREE.Material>();

/** A material a shade darker (cached per material). */
export function shaded(m: THREE.Material, k = 0.74): THREE.Material {
  let s = shadeCache.get(m);
  if (!s) {
    s = m.clone();
    const c = (s as THREE.MeshStandardMaterial).color;
    if (c?.isColor) c.multiplyScalar(k);
    shadeCache.set(m, s);
  }
  return s;
}

/** The finished model: one mesh per material slot (shaded slots paint as their base slot). */
export function cabinetModel(input: ModelInput, mat: (slot: string) => THREE.Material): THREE.Group {
  const p = buildParts(input);
  const id = input.o.id;
  const base = (slot: string): string => (slot.endsWith(SHADE) ? slot.slice(0, -SHADE.length) : slot);
  return p.build(
    (slot) => (slot.endsWith(SHADE) ? shaded(mat(base(slot))) : mat(slot)),
    (slot) => `${id}:${base(slot)}`,
  );
}
