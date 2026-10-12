// Geometry toolkit for the procedural fixture models.
//
// `Parts` collects primitives per material slot and merges each slot into a
// single mesh, so a refrigerator is a handful of draw calls rather than
// dozens. It also builds porcelain and stainless shapes by lofting rings
// (superellipses: anything from an ellipse to a rounded rectangle), and a
// depth "mask" that lets a sink basin show through a solid countertop
// drawn by another feature (see `mask`).
//
// Everything is in the object's local inches: X across the width, Y up,
// +Z toward the front, origin at the bottom center.

import * as THREE from 'three';
import { toCreasedNormals } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { ModelKit } from '../../core/registry';

export type V3 = [number, number, number];
export type Ring = V3[];
export type P2 = [number, number];

/** Basin parts draw before everything else (see `mask`); glow parts are textured, additive cards (flames). */
export type Pass = 'normal' | 'basin' | 'glow';

export const DEG = Math.PI / 180;

export interface Place {
  /** Rotation (radians, XYZ order) about the part's own anchor. */
  r?: V3;
  pass?: Pass;
}

interface Bucket {
  slot: string;
  pass: Pass;
  geos: THREE.BufferGeometry[];
}

// ---------------------------------------------------------------------------
// The depth mask
//
// A sink's basin lies below the countertop surface. Countertops are built by
// another feature as solid slabs, so normally the slab hides the basin. The
// basin is drawn first (renderOrder -2); then an invisible polygon over the
// sink opening writes depth only (renderOrder -1), so the countertop drawn
// afterwards fails the depth test inside the opening and the basin stays
// visible, exactly as if the countertop had a cut-out.

/** The additive, unlit-looking version of a material for glow cards (its texture also drives the glow). */
const glowCache = new WeakMap<THREE.Material, THREE.Material>();
function glowMaterial(base: THREE.Material): THREE.Material {
  let m = glowCache.get(base);
  if (!m) {
    const g = base.clone() as THREE.MeshStandardMaterial;
    g.transparent = true;
    g.depthWrite = false;
    g.blending = THREE.AdditiveBlending;
    g.side = THREE.DoubleSide;
    if (g.map) g.emissiveMap = g.map;
    g.name = `${base.name || 'glow'}-glow`;
    glowCache.set(base, (m = g));
  }
  return m;
}

let maskMaterial: THREE.MeshBasicMaterial | null = null;
let noShadowDepth: THREE.MeshDepthMaterial | null = null;
let noShadowDistance: THREE.MeshDistanceMaterial | null = null;

function maskMaterials(): { mask: THREE.MeshBasicMaterial; depth: THREE.MeshDepthMaterial; distance: THREE.MeshDistanceMaterial } {
  if (!maskMaterial) {
    maskMaterial = new THREE.MeshBasicMaterial({ colorWrite: false, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -4 });
    maskMaterial.name = 'fixtures-countertop-mask';
    // The mask must never cast a shadow (it is not a real surface).
    noShadowDepth = new THREE.MeshDepthMaterial({ colorWrite: false, depthWrite: false });
    noShadowDistance = new THREE.MeshDistanceMaterial({ colorWrite: false, depthWrite: false });
  }
  return { mask: maskMaterial, depth: noShadowDepth!, distance: noShadowDistance! };
}

// ---------------------------------------------------------------------------
// Rings and outlines

/**
 * A closed superellipse ring at height y: |x/a|^p + |z/b|^p = 1. p = 2 is an
 * ellipse; larger p approaches a rectangle with rounded corners. Every ring
 * made with the same n has the same vertex count, so rings of different
 * shapes and sizes can be lofted together.
 */
export function superRing(a: number, b: number, y: number, p = 2, n = 48, cx = 0, cz = 0): Ring {
  const out: Ring = [];
  const e = 2 / p;
  for (let i = 0; i < n; i++) {
    const t = (i / n) * Math.PI * 2;
    const c = Math.cos(t);
    const s = Math.sin(t);
    out.push([cx + a * Math.sign(c) * Math.abs(c) ** e, y, cz + b * Math.sign(s) * Math.abs(s) ** e]);
  }
  return out;
}

/**
 * A ring around (cx, cz) at height y, sampled at n equal polar angles, on the
 * boundary of the region F(x, z) <= 1 (F grows outward). Shapes sampled
 * about the same center with the same n can be lofted together even when
 * they are not concentric (e.g. a basin set forward in a sink's rim).
 * `yAt` gives a per-point height instead of a flat ring.
 */
export function implicitRing(F: (x: number, z: number) => number, cx: number, cz: number, y: number | ((x: number, z: number) => number), n = 48, rmax = 400): Ring {
  // Rays are cast from (cx, cz): it must be inside the shape.
  if (F(cx, cz) > 1) throw new Error(`implicitRing: sampling center (${cx}, ${cz}) is outside the shape`);
  const out: Ring = [];
  for (let i = 0; i < n; i++) {
    const t = (i / n) * Math.PI * 2;
    const dx = Math.cos(t);
    const dz = Math.sin(t);
    let lo = 0;
    let hi = rmax;
    for (let k = 0; k < 28; k++) {
      const mid = (lo + hi) / 2;
      if (F(cx + dx * mid, cz + dz * mid) <= 1) lo = mid;
      else hi = mid;
    }
    const x = cx + dx * lo;
    const z = cz + dz * lo;
    out.push([x, typeof y === 'number' ? y : y(x, z), z]);
  }
  return out;
}

/** The implicit function of a superellipse centered at (ex, ez) with semi-axes a, b (see implicitRing). */
export function superF(a: number, b: number, p = 2, ex = 0, ez = 0, rot = 0): (x: number, z: number) => number {
  const c = Math.cos(rot);
  const s = Math.sin(rot);
  return (x, z) => {
    const dx = x - ex;
    const dz = z - ez;
    const u = dx * c + dz * s;
    const v = -dx * s + dz * c;
    return (Math.abs(u / a) ** p + Math.abs(v / b) ** p) ** (1 / p);
  };
}

/** A rectangle with rounded corners (radius r), n points per corner, centered; a closed 2D outline. */
export function roundedRect(w: number, h: number, r: number, n = 6, cx = 0, cy = 0): P2[] {
  const rr = Math.max(0, Math.min(r, w / 2 - 1e-3, h / 2 - 1e-3));
  const pts: P2[] = [];
  const corners: [number, number, number][] = [
    [w / 2 - rr, h / 2 - rr, 0],
    [-w / 2 + rr, h / 2 - rr, 90],
    [-w / 2 + rr, -h / 2 + rr, 180],
    [w / 2 - rr, -h / 2 + rr, 270],
  ];
  for (const [x, y, a0] of corners) {
    if (rr < 1e-3) {
      pts.push([cx + x, cy + y]);
      continue;
    }
    for (let i = 0; i <= n; i++) {
      const a = (a0 + (90 * i) / n) * DEG;
      pts.push([cx + x + rr * Math.cos(a), cy + y + rr * Math.sin(a)]);
    }
  }
  return pts;
}

/** A ring scaled about its centroid and moved to height y. */
export function scaleRing(ring: Ring, sx: number, sz: number, y?: number): Ring {
  const c = ringCenter(ring);
  return ring.map(([x, yy, z]) => [c[0] + (x - c[0]) * sx, y ?? yy, c[2] + (z - c[2]) * sz]);
}

export function ringCenter(ring: Ring): V3 {
  let x = 0;
  let y = 0;
  let z = 0;
  for (const p of ring) {
    x += p[0];
    y += p[1];
    z += p[2];
  }
  const n = Math.max(ring.length, 1);
  return [x / n, y / n, z / n];
}

// ---------------------------------------------------------------------------
// Geometry helpers

const tmpM = new THREE.Matrix4();
const tmpQ = new THREE.Quaternion();
const tmpE = new THREE.Euler();

function placed(geo: THREE.BufferGeometry, at: V3, r?: V3): THREE.BufferGeometry {
  if (r && (r[0] || r[1] || r[2])) {
    tmpE.set(r[0], r[1], r[2], 'XYZ');
    tmpQ.setFromEuler(tmpE);
    tmpM.makeRotationFromQuaternion(tmpQ);
    geo.applyMatrix4(tmpM);
  }
  geo.translate(at[0], at[1], at[2]);
  return geo;
}

/** Keep only position + normal (and uv for textured cards), non-indexed, so geometries can be concatenated. */
function normalize(geo: THREE.BufferGeometry, keepUv = false): THREE.BufferGeometry {
  let g = geo;
  if (g.index) {
    const flat = g.toNonIndexed();
    g.dispose();
    g = flat;
  }
  if (!g.getAttribute('normal')) g.computeVertexNormals();
  for (const name of Object.keys(g.attributes)) if (name !== 'position' && name !== 'normal' && !(keepUv && name === 'uv')) g.deleteAttribute(name);
  g.clearGroups();
  return g;
}

function concat(geos: THREE.BufferGeometry[]): THREE.BufferGeometry {
  let count = 0;
  for (const g of geos) count += g.getAttribute('position').count;
  const pos = new Float32Array(count * 3);
  const nrm = new Float32Array(count * 3);
  const withUv = geos.length > 0 && geos.every((g) => !!g.getAttribute('uv'));
  const uv = withUv ? new Float32Array(count * 2) : null;
  let off = 0;
  for (const g of geos) {
    const p = g.getAttribute('position') as THREE.BufferAttribute;
    const n = g.getAttribute('normal') as THREE.BufferAttribute;
    pos.set(p.array as Float32Array, off * 3);
    nrm.set(n.array as Float32Array, off * 3);
    if (uv) uv.set((g.getAttribute('uv') as THREE.BufferAttribute).array as Float32Array, off * 2);
    off += p.count;
    g.dispose();
  }
  const out = new THREE.BufferGeometry();
  out.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  out.setAttribute('normal', new THREE.BufferAttribute(nrm, 3));
  if (uv) out.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
  out.computeBoundingBox();
  out.computeBoundingSphere();
  return out;
}

export type Want = 'out' | 'in' | 'up' | 'down' | 'front' | 'back';

function wantDir(want: Want, p: THREE.Vector3, c: THREE.Vector3): THREE.Vector3 {
  switch (want) {
    case 'up':
      return new THREE.Vector3(0, 1, 0);
    case 'down':
      return new THREE.Vector3(0, -1, 0);
    case 'front':
      return new THREE.Vector3(0, 0, 1);
    case 'back':
      return new THREE.Vector3(0, 0, -1);
    default: {
      const d = new THREE.Vector3(p.x - c.x, 0, p.z - c.z);
      if (d.lengthSq() < 1e-12) d.set(0, 1, 0);
      d.normalize();
      return want === 'out' ? d : d.negate();
    }
  }
}

/**
 * Surface through rings of equal length (each closed), smooth-shaded, facing
 * `want` ('out'/'in' radially, or 'up'/'down' for flat annuli).
 */
export function loftGeometry(rings: Ring[], want: Want, closed = true): THREE.BufferGeometry {
  const n = rings[0].length;
  const pos: number[] = [];
  for (const r of rings) for (const p of r) pos.push(p[0], p[1], p[2]);
  const idx: number[] = [];
  const m = closed ? n : n - 1;
  for (let i = 0; i + 1 < rings.length; i++) {
    for (let j = 0; j < m; j++) {
      const a = i * n + j;
      const b = i * n + ((j + 1) % n);
      const c = (i + 1) * n + ((j + 1) % n);
      const d = (i + 1) * n + j;
      idx.push(a, b, c, a, c, d);
    }
  }
  // Orient: compare triangle normals with the wanted direction.
  const P = (k: number): THREE.Vector3 => new THREE.Vector3(pos[k * 3], pos[k * 3 + 1], pos[k * 3 + 2]);
  let score = 0;
  const e1 = new THREE.Vector3();
  const e2 = new THREE.Vector3();
  for (let t = 0; t < idx.length; t += 3) {
    const a = P(idx[t]);
    const b = P(idx[t + 1]);
    const c = P(idx[t + 2]);
    const nrm = e1.subVectors(b, a).cross(e2.subVectors(c, a));
    const ringIndex = Math.floor(idx[t] / n);
    const center = new THREE.Vector3(...ringCenter(rings[ringIndex]));
    score += nrm.dot(wantDir(want, a, center));
  }
  if (score < 0) for (let t = 0; t < idx.length; t += 3) [idx[t + 1], idx[t + 2]] = [idx[t + 2], idx[t + 1]];
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setIndex(idx);
  geo.computeVertexNormals();
  return geo;
}

/** A flat fan over a convex ring, facing `want`. */
export function capGeometry(ring: Ring, want: Want): THREE.BufferGeometry {
  const c = ringCenter(ring);
  const pos: number[] = [c[0], c[1], c[2]];
  for (const p of ring) pos.push(p[0], p[1], p[2]);
  const n = ring.length;
  const idx: number[] = [];
  for (let j = 0; j < n; j++) idx.push(0, 1 + j, 1 + ((j + 1) % n));
  const a = new THREE.Vector3(...c);
  const b = new THREE.Vector3(...ring[0]);
  const d = new THREE.Vector3(...ring[1 % n]);
  const nrm = b.clone().sub(a).cross(d.clone().sub(a));
  const want3 = wantDir(want, b, a);
  if (nrm.dot(want3) < 0) for (let t = 0; t < idx.length; t += 3) [idx[t + 1], idx[t + 2]] = [idx[t + 2], idx[t + 1]];
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setIndex(idx);
  geo.computeVertexNormals();
  return geo;
}

function signedArea(pts: P2[]): number {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const [x0, y0] = pts[i];
    const [x1, y1] = pts[(i + 1) % pts.length];
    a += x0 * y1 - x1 * y0;
  }
  return a / 2;
}

function shapeOf(outline: P2[], holes: P2[][] = []): THREE.Shape {
  const shape = new THREE.Shape(outline.map(([x, y]) => new THREE.Vector2(x, y)));
  // ExtrudeGeometry only fixes the holes' winding when it reverses the outer
  // contour, so make every hole wind opposite to the outline here (else the
  // hole's walls face away from the hole and disappear).
  const outer = Math.sign(signedArea(outline));
  for (const h of holes) {
    const pts = Math.sign(signedArea(h)) === outer ? [...h].reverse() : h;
    shape.holes.push(new THREE.Path(pts.map(([x, y]) => new THREE.Vector2(x, y))));
  }
  return shape;
}

function extrudeGeo(outline: P2[], depth: number, holes: P2[][] = [], bevel = 0): THREE.BufferGeometry {
  const geo = new THREE.ExtrudeGeometry(shapeOf(outline, holes), {
    depth: Math.max(depth - 2 * bevel, 0.01),
    bevelEnabled: bevel > 0,
    bevelThickness: bevel,
    bevelSize: bevel,
    bevelOffset: -bevel,
    bevelSegments: 2,
    curveSegments: 6,
  });
  if (bevel > 0) geo.translate(0, 0, bevel);
  // Smooth the rounded sides but keep the cap edges crisp.
  const smooth = toCreasedNormals(geo, 40 * DEG);
  geo.dispose();
  return smooth;
}

// ---------------------------------------------------------------------------
// Parts

export class Parts {
  readonly THREE = THREE;
  private buckets = new Map<string, Bucket>();
  private masks: { slot: string; geo: THREE.BufferGeometry }[] = [];
  private scale: V3 = [1, 1, 1];
  private frame: THREE.Matrix4 | null = null;

  /**
   * @param kit the object's ModelKit (materials per slot)
   * @param surfaceOf the material-painter key of a slot (`<objectId>:<slot>`)
   */
  constructor(
    readonly kit: Pick<ModelKit, 'mat'>,
    readonly surfaceOf: (slot: string) => string,
  ) {}

  /**
   * Add the parts made inside `fn` in a frame turned by rotY about the
   * vertical axis and moved to `origin` (its +Z maps to (sin rotY, 0, cos rotY)).
   */
  within(origin: V3, rotY: number, fn: () => void): void {
    const saved = this.frame;
    const m = new THREE.Matrix4().makeRotationY(rotY).setPosition(origin[0], origin[1], origin[2]);
    this.frame = saved ? saved.clone().multiply(m) : m;
    try {
      fn();
    } finally {
      this.frame = saved;
    }
  }

  /**
   * Build at a nominal size and stretch to the object's size: every part is
   * scaled by (sx, sy, sz) about the origin when the model is finished.
   */
  setScale(sx: number, sy: number, sz: number): void {
    this.scale = [sx, sy, sz];
  }

  /** Add any geometry (already in local inches) to a slot. */
  add(geo: THREE.BufferGeometry, slot: string, pass: Pass = 'normal'): void {
    if (this.frame) geo.applyMatrix4(this.frame);
    const key = `${slot}|${pass}`;
    let b = this.buckets.get(key);
    if (!b) this.buckets.set(key, (b = { slot, pass, geos: [] }));
    b.geos.push(normalize(geo, pass === 'glow'));
  }

  /** Box with its bottom center at (x, y, z). */
  box(w: number, h: number, d: number, x: number, y: number, z: number, slot: string, o: Place = {}): void {
    if (w <= 0 || h <= 0 || d <= 0) return;
    const g = new THREE.BoxGeometry(w, h, d);
    if (o.r) {
      placed(g, [0, 0, 0], o.r);
      g.translate(x, y + h / 2, z);
    } else g.translate(x, y + h / 2, z);
    this.add(g, slot, o.pass);
  }

  /** Box spanning x0..x1, y0..y1, z0..z1. */
  span(x0: number, x1: number, y0: number, y1: number, z0: number, z1: number, slot: string, o: Place = {}): void {
    this.box(Math.abs(x1 - x0), Math.abs(y1 - y0), Math.abs(z1 - z0), (x0 + x1) / 2, Math.min(y0, y1), (z0 + z1) / 2, slot, o);
  }

  /** Box centered at (cx, cy, cz), rotated about its center. */
  cbox(cx: number, cy: number, cz: number, w: number, h: number, d: number, slot: string, o: Place = {}): void {
    if (w <= 0 || h <= 0 || d <= 0) return;
    this.add(placed(new THREE.BoxGeometry(w, h, d), [cx, cy, cz], o.r), slot, o.pass);
  }

  /** Vertical cylinder with its bottom center at (x, y, z). */
  cyl(r: number, h: number, x: number, y: number, z: number, slot: string, seg = 24, rTop = r, o: Place = {}): void {
    if (h <= 0) return;
    const g = new THREE.CylinderGeometry(rTop, r, h, seg);
    g.translate(0, h / 2, 0);
    this.add(placed(g, [x, y, z], o.r), slot, o.pass);
  }

  /** Cylinder (rod) from point a to point b. */
  rod(a: V3, b: V3, r: number, slot: string, seg = 12, rb = r, o: Place = {}): void {
    const va = new THREE.Vector3(...a);
    const vb = new THREE.Vector3(...b);
    const len = va.distanceTo(vb);
    if (len < 1e-4) return;
    const g = new THREE.CylinderGeometry(rb, r, len, seg);
    const dir = vb.clone().sub(va).normalize();
    tmpQ.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir);
    g.applyQuaternion(tmpQ);
    const mid = va.add(vb).multiplyScalar(0.5);
    g.translate(mid.x, mid.y, mid.z);
    this.add(g, slot, o.pass);
  }

  sphere(r: number, x: number, y: number, z: number, slot: string, seg = 16, scale: V3 = [1, 1, 1], o: Place = {}): void {
    const g = new THREE.SphereGeometry(r, seg, Math.max(6, Math.round(seg * 0.6)));
    g.scale(scale[0], scale[1], scale[2]);
    this.add(placed(g, [x, y, z], o.r), slot, o.pass);
  }

  /** Lathe a profile ([radius, height]) about a vertical axis at `at`, optionally squashed into an oval. */
  lathe(profile: P2[], slot: string, opt: { seg?: number; at?: V3; sx?: number; sz?: number; phi?: [number, number]; r?: V3; pass?: Pass } = {}): void {
    const g = new THREE.LatheGeometry(
      profile.map(([r, y]) => new THREE.Vector2(Math.max(r, 0), y)),
      opt.seg ?? 32,
      opt.phi?.[0] ?? 0,
      opt.phi?.[1] ?? Math.PI * 2,
    );
    if (opt.sx !== undefined || opt.sz !== undefined) g.scale(opt.sx ?? 1, 1, opt.sz ?? 1);
    this.add(placed(g, opt.at ?? [0, 0, 0], opt.r), slot, opt.pass);
  }

  /** Torus of radius R and tube radius r; its axis is `axis` (default Z: a ring facing the front). */
  torus(R: number, r: number, at: V3, slot: string, opt: { axis?: 'x' | 'y' | 'z'; arc?: number; seg?: number; tube?: number; rot?: number; pass?: Pass } = {}): void {
    const g = new THREE.TorusGeometry(R, r, opt.tube ?? 8, opt.seg ?? 32, opt.arc ?? Math.PI * 2);
    if (opt.rot) g.rotateZ(opt.rot);
    if (opt.axis === 'y') g.rotateX(Math.PI / 2);
    else if (opt.axis === 'x') g.rotateY(Math.PI / 2);
    this.add(placed(g, at, undefined), slot, opt.pass);
  }

  /** A tube along a smooth curve through points (faucet spouts, pipes, claw-foot legs). */
  tube(pts: V3[], r: number, slot: string, opt: { seg?: number; radial?: number; sharp?: boolean; caps?: boolean; closed?: boolean; pass?: Pass } = {}): void {
    if (pts.length < 2) return;
    const vs = pts.map((p) => new THREE.Vector3(...p));
    const closed = !!opt.closed && !opt.sharp;
    const curve = opt.sharp
      ? (() => {
          const path = new THREE.CurvePath<THREE.Vector3>();
          for (let i = 0; i + 1 < vs.length; i++) path.add(new THREE.LineCurve3(vs[i], vs[i + 1]));
          return path;
        })()
      : new THREE.CatmullRomCurve3(vs, closed, 'centripetal');
    const g = new THREE.TubeGeometry(curve, opt.seg ?? Math.max(8, pts.length * 6), r, opt.radial ?? 8, closed);
    this.add(g, slot, opt.pass);
    if (opt.caps !== false && !closed) {
      this.sphere(r, ...pts[0], slot, 8);
      this.sphere(r, ...pts[pts.length - 1], slot, 8);
    }
  }

  /**
   * Loft through rings (see loftGeometry). `crease` (radians) keeps edges
   * sharper than that angle crisp (e.g. a pyramid hood canopy) instead of
   * smoothing every vertex.
   */
  loft(rings: Ring[], slot: string, want: Want, pass: Pass = 'normal', crease = 0): void {
    let g = loftGeometry(rings, want);
    if (crease > 0) {
      const c = toCreasedNormals(g, crease);
      g.dispose();
      g = c;
    }
    this.add(g, slot, pass);
  }

  /** Flat cap over a convex ring. */
  cap(ring: Ring, slot: string, want: Want, pass: Pass = 'normal'): void {
    this.add(capGeometry(ring, want), slot, pass);
  }

  /** A 2D outline (x, y) extruded along +Z from z0 to z1 (doors, panels, side profiles seen from the front). */
  prismZ(outline: P2[], z0: number, z1: number, slot: string, opt: { holes?: P2[][]; bevel?: number; pass?: Pass } = {}): void {
    const g = extrudeGeo(outline, Math.abs(z1 - z0), opt.holes, opt.bevel ?? 0);
    g.translate(0, 0, Math.min(z0, z1));
    this.add(g, slot, opt.pass);
  }

  /** A footprint outline (x, z) extruded up from y0 to y1 (tank lids, decks, plinths). */
  prismY(outline: P2[], y0: number, y1: number, slot: string, opt: { holes?: P2[][]; bevel?: number; pass?: Pass } = {}): void {
    // Shape (x, -z) extruded along +Z, then turned so +Z becomes +Y.
    const flip = (pts: P2[]): P2[] => pts.map(([x, z]) => [x, -z]);
    const g = extrudeGeo(flip(outline), Math.abs(y1 - y0), (opt.holes ?? []).map(flip), opt.bevel ?? 0);
    g.rotateX(-Math.PI / 2);
    g.translate(0, Math.min(y0, y1), 0);
    this.add(g, slot, opt.pass);
  }

  /** A side profile (z, y) extruded across the width from x0 to x1 (hood canopies, tub aprons). */
  prismX(outline: P2[], x0: number, x1: number, slot: string, opt: { holes?: P2[][]; bevel?: number; pass?: Pass } = {}): void {
    const flip = (pts: P2[]): P2[] => pts.map(([z, y]) => [-z, y]);
    const g = extrudeGeo(flip(outline), Math.abs(x1 - x0), (opt.holes ?? []).map(flip), opt.bevel ?? 0);
    g.rotateY(Math.PI / 2);
    g.translate(Math.min(x0, x1), 0, 0);
    this.add(g, slot, opt.pass);
  }

  /**
   * Mark a countertop opening (a convex ring at the countertop surface): the
   * basin parts (pass 'basin') stay visible through a solid countertop there.
   */
  /**
   * A glowing card w x h standing on (x, y, z), turned by ry about the
   * vertical: its texture (UV 0..1 across the card) is drawn additively and
   * it casts no shadow (flames).
   */
  card(x: number, y: number, z: number, w: number, h: number, ry: number, slot: string): void {
    if (w <= 0 || h <= 0) return;
    const g = new THREE.PlaneGeometry(w, h);
    g.translate(0, h / 2, 0);
    g.rotateY(ry);
    g.translate(x, y, z);
    this.add(g, slot, 'glow');
  }

  mask(ring: Ring, slot: string): void {
    const g = capGeometry(ring, 'up');
    if (this.frame) g.applyMatrix4(this.frame);
    this.masks.push({ slot, geo: normalize(g) });
  }

  /** Merge everything into one geometry per slot (and pass): reusable, see instantiate(). */
  data(): ModelData {
    const [sx, sy, sz] = this.scale;
    const scaled = sx !== 1 || sy !== 1 || sz !== 1;
    const finish = (g: THREE.BufferGeometry): THREE.BufferGeometry => {
      if (scaled) g.scale(sx, sy, sz);
      g.computeBoundingBox();
      g.computeBoundingSphere();
      return g;
    };
    const parts: ModelPart[] = [];
    for (const b of this.buckets.values()) {
      if (b.geos.length) parts.push({ slot: b.slot, pass: b.pass, geometry: finish(concat(b.geos)) });
    }
    if (this.masks.length) parts.push({ slot: this.masks[0].slot, pass: 'mask', geometry: finish(concat(this.masks.map((m) => m.geo))) });
    this.buckets.clear();
    this.masks = [];
    return { parts };
  }

  /** Merge everything into one mesh per slot (and pass). */
  build(): THREE.Group {
    return instantiate(this.data(), this.kit, this.surfaceOf);
  }
}

export interface ModelPart {
  slot: string;
  pass: Pass | 'mask';
  geometry: THREE.BufferGeometry;
}

/** A finished model's geometry per slot, independent of any object (so it can be cached). */
export interface ModelData {
  parts: ModelPart[];
}

/**
 * Meshes for one object from model data: each gets its own copy of the
 * geometry (the 3D view writes world-space UVs into it and disposes it on
 * rebuild), the object's materials and its paintable surface keys.
 */
export function instantiate(data: ModelData, kit: Pick<ModelKit, 'mat'>, surfaceOf: (slot: string) => string): THREE.Group {
  const group = new THREE.Group();
  for (const p of data.parts) {
    const src = p.geometry;
    const geo = new THREE.BufferGeometry();
    for (const name of ['position', 'normal', 'uv']) {
      const a = src.getAttribute(name) as THREE.BufferAttribute | undefined;
      if (a) geo.setAttribute(name, new THREE.BufferAttribute((a.array as Float32Array).slice(), a.itemSize));
    }
    if (src.boundingBox) geo.boundingBox = src.boundingBox.clone();
    if (src.boundingSphere) geo.boundingSphere = src.boundingSphere.clone();
    let mesh: THREE.Mesh;
    if (p.pass === 'mask') {
      const mats = maskMaterials();
      mesh = new THREE.Mesh(geo, mats.mask);
      mesh.renderOrder = -1;
      mesh.customDepthMaterial = mats.depth;
      mesh.customDistanceMaterial = mats.distance;
      mesh.userData.countertopMask = true;
    } else {
      mesh = new THREE.Mesh(geo, kit.mat(p.slot));
      if (p.pass === 'basin') mesh.renderOrder = -2;
      if (p.pass === 'glow') {
        mesh.material = glowMaterial(mesh.material as THREE.Material);
        mesh.renderOrder = 2;
        mesh.userData.keepUVs = true;
        const mats = maskMaterials();
        mesh.customDepthMaterial = mats.depth;
        mesh.customDistanceMaterial = mats.distance;
      }
    }
    mesh.userData.surface = surfaceOf(p.slot);
    mesh.userData.slot = p.slot;
    group.add(mesh);
  }
  return group;
}

/** Parts for a placed object's model (surface keys `<objectId>:<slot>`). */
export function partsFor(objectId: string, kit: Pick<ModelKit, 'mat'>): Parts {
  return new Parts(kit, (slot) => `${objectId}:${slot}`);
}
