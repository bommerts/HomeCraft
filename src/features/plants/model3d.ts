// Procedural 3D plants: a trunk and branches, lumpy foliage clusters, fronds,
// blades and flowers, generated per species form and seeded by the object
// id (so no two trees are alike). Everything is merged into at most three
// buffers (trunk, foliage, flowers) and fitted to the object's width, depth
// and height. Local coordinates: origin at the base, X width, Y up, Z depth.

import * as THREE from 'three';
import type { PlantForm, Species } from './species';

export interface PartArrays {
  position: Float32Array;
  normal: Float32Array;
}

export interface PlantGeometry {
  trunk: PartArrays | null;
  foliage: PartArrays | null;
  flowers: PartArrays | null;
  triangles: number;
}

// ---------------------------------------------------------------------------
// Randomness

export function hashString(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

export function mulberry32(seed: number): () => number {
  let a = seed >>> 0 || 0x9e3779b9;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

type Rand = () => number;
const range = (r: Rand, a: number, b: number): number => a + (b - a) * r();

// ---------------------------------------------------------------------------
// Accumulator

const tmpA = new THREE.Vector3();
const tmpB = new THREE.Vector3();
const tmpC = new THREE.Vector3();
const tmpN = new THREE.Vector3();

class Acc {
  pos: number[] = [];
  nrm: number[] = [];

  addGeometry(g: THREE.BufferGeometry, m?: THREE.Matrix4): void {
    const geo = g.index ? g.toNonIndexed() : g;
    if (m) geo.applyMatrix4(m);
    const p = geo.getAttribute('position');
    let n = geo.getAttribute('normal');
    if (!n) {
      geo.computeVertexNormals();
      n = geo.getAttribute('normal');
    }
    for (let i = 0; i < p.count; i++) {
      this.pos.push(p.getX(i), p.getY(i), p.getZ(i));
      this.nrm.push(n.getX(i), n.getY(i), n.getZ(i));
    }
    if (geo !== g) geo.dispose();
    g.dispose();
  }

  /** A triangle with its face normal; `both` adds the back face too. */
  tri(a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, both = true): void {
    tmpN.subVectors(b, a).cross(tmpC.subVectors(c, a));
    if (tmpN.lengthSq() < 1e-12) return;
    tmpN.normalize();
    this.pos.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
    for (let k = 0; k < 3; k++) this.nrm.push(tmpN.x, tmpN.y, tmpN.z);
    if (both) {
      this.pos.push(a.x, a.y, a.z, c.x, c.y, c.z, b.x, b.y, b.z);
      for (let k = 0; k < 3; k++) this.nrm.push(-tmpN.x, -tmpN.y, -tmpN.z);
    }
  }

  quad(a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, d: THREE.Vector3, both = true): void {
    this.tri(a, b, c, both);
    this.tri(a, c, d, both);
  }

  get triangles(): number {
    return this.pos.length / 9;
  }
}

/** A lumpy ellipsoid foliage cluster. */
function blob(acc: Acc, c: THREE.Vector3, rx: number, ry: number, rz: number, rnd: Rand, opts: { detail?: number; rough?: number; floor?: number } = {}): void {
  const g = new THREE.IcosahedronGeometry(1, opts.detail ?? 1);
  const pos = g.getAttribute('position') as THREE.BufferAttribute;
  const nrm = g.getAttribute('normal') as THREE.BufferAttribute;
  const rough = opts.rough ?? 0.22;
  const p = [range(rnd, 0, 6.28), range(rnd, 0, 6.28), range(rnd, 0, 6.28), range(rnd, 0, 6.28)];
  const f = [range(rnd, 2.2, 3.4), range(rnd, 2.2, 3.4), range(rnd, 2.2, 3.4)];
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i);
    const y = pos.getY(i);
    const z = pos.getZ(i);
    const n = Math.sin(f[0] * x + p[0]) * Math.sin(f[1] * y + p[1]) * Math.sin(f[2] * z + p[2]) + 0.45 * Math.sin(5.1 * x + 4.3 * z + p[3]) * Math.cos(4.7 * y - p[0]);
    const s = 1 + rough * n;
    let py = c.y + y * ry * s;
    if (opts.floor !== undefined) py = Math.max(opts.floor, py);
    pos.setXYZ(i, c.x + x * rx * s, py, c.z + z * rz * s);
    tmpN.set(x / rx, y / ry, z / rz).normalize();
    nrm.setXYZ(i, tmpN.x, tmpN.y, tmpN.z);
  }
  acc.addGeometry(g);
}

const UP = new THREE.Vector3(0, 1, 0);

/** A tapered cylinder from a to b. */
function limb(acc: Acc, a: THREE.Vector3, b: THREE.Vector3, r0: number, r1: number, seg = 6): void {
  const dir = tmpA.subVectors(b, a);
  const len = dir.length();
  if (len < 1e-3) return;
  const g = new THREE.CylinderGeometry(Math.max(0.05, r1), Math.max(0.05, r0), len, seg, 1, true);
  const q = new THREE.Quaternion().setFromUnitVectors(UP, dir.clone().normalize());
  const m = new THREE.Matrix4().compose(tmpB.addVectors(a, b).multiplyScalar(0.5).clone(), q, new THREE.Vector3(1, 1, 1));
  acc.addGeometry(g, m);
}

/** An ellipsoid stretched along `dir` (grass plumes, flower spikes). */
function spindle(acc: Acc, c: THREE.Vector3, dir: THREE.Vector3, len: number, r: number): void {
  const g = new THREE.IcosahedronGeometry(1, 0);
  g.scale(r, len / 2, r);
  const q = new THREE.Quaternion().setFromUnitVectors(UP, dir.clone().normalize());
  acc.addGeometry(g, new THREE.Matrix4().compose(c.clone(), q, new THREE.Vector3(1, 1, 1)));
}

/** A unit direction on the upper sphere (y >= ymin). */
function dirAbove(rnd: Rand, ymin: number): THREE.Vector3 {
  const y = range(rnd, ymin, 1);
  const a = range(rnd, 0, Math.PI * 2);
  const r = Math.sqrt(Math.max(0, 1 - y * y));
  return new THREE.Vector3(Math.cos(a) * r, y, Math.sin(a) * r);
}

// ---------------------------------------------------------------------------
// Forms. Each builds roughly to (spread S, height H); the result is fitted after.

interface Ctx {
  trunk: Acc;
  foliage: Acc;
  flowers: Acc;
  rnd: Rand;
  S: number;
  H: number;
  sp: Species;
  /** Winter: a deciduous tree or shrub without leaves. */
  bare: boolean;
}

/** Bare branches: limbs from the trunk top out to the crown's ellipsoid, each with a few side twigs. */
function twigs(c: Ctx, center: THREE.Vector3, rx: number, ry: number, trunkR: number): void {
  const { rnd } = c;
  const n = 24;
  const from = new THREE.Vector3(center.x, center.y - ry * 0.55, center.z);
  for (let i = 0; i < n; i++) {
    const a = i * 2.39996 + range(rnd, -0.3, 0.3);
    const y = range(rnd, -0.45, 0.95);
    const r = Math.sqrt(Math.max(0, 1 - y * y));
    const tip = new THREE.Vector3(center.x + Math.cos(a) * r * rx * 0.95, center.y + y * ry * 0.95, center.z + Math.sin(a) * r * rx * 0.95);
    const mid = new THREE.Vector3(center.x + Math.cos(a) * r * rx * 0.45, center.y + y * ry * 0.35 - ry * 0.12, center.z + Math.sin(a) * r * rx * 0.45);
    limb(c.trunk, from, mid, trunkR * 0.3, trunkR * 0.15, 4);
    limb(c.trunk, mid, tip, trunkR * 0.15, Math.max(0.15, trunkR * 0.04), 3);
    for (let k = 0; k < 2; k++) {
      const t = mid.clone().lerp(tip, range(rnd, 0.3, 0.75));
      const off = new THREE.Vector3(range(rnd, -1, 1) * rx * 0.2, range(rnd, 0.1, 1) * ry * 0.22, range(rnd, -1, 1) * rx * 0.2);
      limb(c.trunk, t, t.clone().add(off), Math.max(0.12, trunkR * 0.06), 0.1, 3);
    }
  }
}

/** A leafless shrub: stems from the base out to the dome of the canopy. */
function shrubTwigs(c: Ctx): void {
  const { rnd, S, H } = c;
  const n = 16;
  for (let i = 0; i < n; i++) {
    const a = i * 2.39996 + range(rnd, -0.3, 0.3);
    const out = range(rnd, 0.45, 0.95) * (S / 2);
    const tip = new THREE.Vector3(Math.cos(a) * out, H * range(rnd, 0.55, 1), Math.sin(a) * out);
    const base = new THREE.Vector3(Math.cos(a) * S * 0.04, 0, Math.sin(a) * S * 0.04);
    limb(c.trunk, base, tip, Math.max(0.3, S * 0.012), Math.max(0.12, S * 0.004), 4);
    const t = base.clone().lerp(tip, range(rnd, 0.5, 0.8));
    limb(c.trunk, t, t.clone().add(new THREE.Vector3(range(rnd, -1, 1) * S * 0.12, H * range(rnd, 0.05, 0.2), range(rnd, -1, 1) * S * 0.12)), Math.max(0.15, S * 0.006), 0.1, 3);
  }
}

function flowerDots(c: Ctx, center: THREE.Vector3, rx: number, ry: number, rz: number, n: number, size: number, ymin = -0.2): void {
  for (let i = 0; i < n; i++) {
    const u = dirAbove(c.rnd, ymin);
    const p = new THREE.Vector3(center.x + u.x * rx * 0.97, center.y + u.y * ry * 0.97, center.z + u.z * rz * 0.97);
    const s = size * range(c.rnd, 0.75, 1.25);
    blob(c.flowers, p, s, s * 0.85, s, c.rnd, { detail: 0, rough: 0.15 });
  }
}

function broadleafTree(c: Ctx, form: PlantForm): void {
  const { rnd, S, H } = c;
  const trunkFrac = form === 'spreading' ? 0.26 : form === 'weeping' ? 0.38 : form === 'oval' ? 0.3 : 0.33;
  const trunkH = H * trunkFrac;
  const trunkR = Math.max(1, Math.min(16, H * 0.011 + S * 0.012));
  const crownH = H - trunkH;
  const rx = S / 2;
  const ry = crownH * (form === 'spreading' ? 0.42 : 0.5);
  const cy = trunkH + crownH * (form === 'spreading' ? 0.45 : 0.5);
  const center = new THREE.Vector3(0, cy, 0);
  // Trunk, leaning slightly, running up into the crown.
  const lean = new THREE.Vector3(range(rnd, -1, 1), 0, range(rnd, -1, 1)).multiplyScalar(trunkR * 0.6);
  const top = new THREE.Vector3(lean.x, cy, lean.z);
  limb(c.trunk, new THREE.Vector3(0, -2, 0), top, trunkR * 1.15, trunkR * 0.55, 8);
  // Main branches toward the crown.
  const nb = 4 + Math.floor(rnd() * 3);
  for (let i = 0; i < nb; i++) {
    const a = (i / nb) * Math.PI * 2 + range(rnd, -0.3, 0.3);
    const startY = trunkH * range(rnd, 0.85, 1.15);
    const from = new THREE.Vector3(lean.x * (startY / cy), startY, lean.z * (startY / cy));
    const to = new THREE.Vector3(Math.cos(a) * rx * 0.62, cy + ry * range(rnd, -0.1, 0.45), Math.sin(a) * rx * 0.62);
    limb(c.trunk, from, to, trunkR * 0.5, trunkR * 0.18, 5);
  }
  if (c.bare) {
    // Winter: bare branches with twigs out to the crown's outline.
    twigs(c, center, rx, ry, trunkR);
    return;
  }
  // Foliage clusters over the crown, spread evenly round it (golden-angle azimuths) so it stays balanced over the trunk.
  const n = Math.round(Math.min(30, Math.max(14, 14 + S / 60)));
  const ymin = form === 'spreading' ? -0.35 : -0.6;
  for (let i = 0; i < n; i++) {
    let u: THREE.Vector3;
    if (i < 3) u = new THREE.Vector3(range(rnd, -0.3, 0.3), 1, range(rnd, -0.3, 0.3)).normalize();
    else {
      const y = range(rnd, ymin, 1);
      const a = i * 2.39996 + range(rnd, -0.35, 0.35);
      const r = Math.sqrt(Math.max(0, 1 - y * y));
      u = new THREE.Vector3(Math.cos(a) * r, y, Math.sin(a) * r);
    }
    const q = range(rnd, 0.5, 0.78);
    const p = new THREE.Vector3(center.x + u.x * rx * q, center.y + u.y * ry * q, center.z + u.z * rx * q);
    const k = range(rnd, 0.3, 0.42);
    const r = Math.min(rx, ry * 1.4) * k;
    blob(c.foliage, p, r, r * (form === 'spreading' ? 0.72 : 0.9), r, rnd);
  }
  if (form === 'weeping') {
    // Long, thin hanging strands of leafy branchlets around the crown.
    const m = 120;
    const w = Math.max(1.5, rx * 0.035);
    for (let i = 0; i < m; i++) {
      const a = range(rnd, 0, Math.PI * 2);
      const out = new THREE.Vector3(Math.cos(a), 0, Math.sin(a));
      const side = new THREE.Vector3(-out.z, 0, out.x);
      const start = new THREE.Vector3(out.x * rx * range(rnd, 0.55, 0.9), cy + ry * range(rnd, -0.1, 0.6), out.z * rx * range(rnd, 0.55, 0.9));
      const hang = (start.y - H * range(rnd, 0.04, 0.3)) * 1;
      const reach = rx * range(rnd, 0.1, 0.3);
      const P = (t: number): THREE.Vector3 =>
        start
          .clone()
          .addScaledVector(out, reach * Math.sin(t * Math.PI * 0.5))
          .addScaledVector(UP, -hang * t * t * 0.4 - hang * t * 0.6);
      const segs = 4;
      for (let k = 0; k < segs; k++) {
        const p0 = P(k / segs);
        const p1 = P((k + 1) / segs);
        const w0 = w * (1 - (0.6 * k) / segs);
        const w1 = w * (1 - (0.6 * (k + 1)) / segs);
        c.foliage.quad(p0.clone().addScaledVector(side, -w0), p0.clone().addScaledVector(side, w0), p1.clone().addScaledVector(side, w1), p1.clone().addScaledVector(side, -w1));
      }
    }
  }
  if (c.sp.flower) flowerDots(c, center, rx * 0.95, ry * 1.02, rx * 0.95, Math.round(Math.min(70, 30 + S / 10)), Math.max(1.5, S * 0.022), -0.3);
}

function conifer(c: Ctx): void {
  const { rnd, S, H } = c;
  const clear = H * (H > 120 ? 0.06 : 0.02);
  const trunkR = Math.max(0.8, Math.min(10, H * 0.012));
  limb(c.trunk, new THREE.Vector3(0, -2, 0), new THREE.Vector3(0, H * 0.92, 0), trunkR, trunkR * 0.25, 7);
  const tiers = Math.max(7, Math.min(16, Math.round(H / 24)));
  const usable = H - clear;
  if (c.bare) {
    // A deciduous conifer in winter: tiers of bare branches.
    for (let i = 0; i < tiers; i++) {
      const t = i / tiers;
      const y = clear + usable * t;
      const r = (S / 2) * Math.pow(1 - t, 0.95);
      for (let k = 0; k < 5; k++) {
        const a = k * 1.2566 + i * 0.7;
        limb(c.trunk, new THREE.Vector3(0, y, 0), new THREE.Vector3(Math.cos(a) * r, y - r * 0.15, Math.sin(a) * r), trunkR * 0.25, 0.12, 3);
      }
    }
    return;
  }
  for (let i = 0; i < tiers; i++) {
    const t = i / tiers;
    const y0 = clear + usable * t;
    const r = (S / 2) * Math.pow(1 - t, 0.95) * range(rnd, 0.9, 1.08);
    const h = (usable / tiers) * 2.4;
    const g = new THREE.ConeGeometry(Math.max(1, r), h, 16, 2, true);
    const pos = g.getAttribute('position') as THREE.BufferAttribute;
    const ph = range(rnd, 0, 6.28);
    for (let k = 0; k < pos.count; k++) {
      const x = pos.getX(k);
      const y = pos.getY(k);
      const z = pos.getZ(k);
      if (y < h / 2 - 1e-6) {
        // Ragged, drooping branch tips; the middle ring bulges a little.
        const ang = Math.atan2(z, x);
        const tipRing = y < -h / 2 + 1e-3;
        const j = 1 + (tipRing ? 0.18 : 0.08) * Math.sin(ang * 3 + ph) + 0.1 * Math.sin(ang * 8 - ph);
        const droop = tipRing ? Math.abs(Math.sin(ang * 5 + ph)) * h * 0.1 : 0;
        pos.setXYZ(k, x * j * (tipRing ? 1 : 1.06), y - droop, z * j * (tipRing ? 1 : 1.06));
      }
    }
    g.computeVertexNormals();
    const m = new THREE.Matrix4().makeRotationY(range(rnd, 0, 6.28)).setPosition(0, y0 + h / 2, 0);
    c.foliage.addGeometry(g, m);
  }
  const tip = new THREE.ConeGeometry(Math.max(0.6, S * 0.03), usable / tiers * 1.4, 6, 1, true);
  c.foliage.addGeometry(tip, new THREE.Matrix4().makeTranslation(0, H - (usable / tiers) * 0.7, 0));
}

function pine(c: Ctx): void {
  const { rnd, S, H } = c;
  const trunkR = Math.max(1, Math.min(14, H * 0.013));
  limb(c.trunk, new THREE.Vector3(0, -2, 0), new THREE.Vector3(range(rnd, -1, 1) * trunkR, H * 0.9, range(rnd, -1, 1) * trunkR), trunkR, trunkR * 0.3, 7);
  const tiers = 5 + Math.floor(rnd() * 2);
  for (let i = 0; i < tiers; i++) {
    const t = i / (tiers - 1);
    const y = H * (0.42 + 0.5 * t);
    const reach = (S / 2) * (1 - 0.6 * t) * range(rnd, 0.8, 1.05);
    const arms = 3 + Math.floor(rnd() * 2);
    for (let k = 0; k < arms; k++) {
      const a = (k / arms) * Math.PI * 2 + range(rnd, 0, 1.5);
      const end = new THREE.Vector3(Math.cos(a) * reach, y + range(rnd, -0.04, 0.06) * H, Math.sin(a) * reach);
      limb(c.trunk, new THREE.Vector3(0, y - H * 0.03, 0), end, trunkR * 0.35, trunkR * 0.12, 5);
      blob(c.foliage, end, reach * 0.42, Math.max(reach * 0.2, H * 0.035), reach * 0.42, rnd, { rough: 0.3 });
    }
  }
  blob(c.foliage, new THREE.Vector3(0, H * 0.95, 0), S * 0.14, H * 0.06, S * 0.14, rnd, { rough: 0.3 });
}

function columnar(c: Ctx): void {
  const { rnd, S, H } = c;
  const R = S / 2;
  const pts: THREE.Vector2[] = [];
  const rows = 12;
  for (let k = 0; k <= rows; k++) {
    const t = k / rows;
    const r = t >= 1 ? 0.01 : R * (0.82 + 0.18 * Math.sin(Math.PI * t * 0.9)) * Math.pow(1 - t, 0.5);
    pts.push(new THREE.Vector2(Math.max(0.01, r), t * H));
  }
  const g = new THREE.LatheGeometry(pts, 14);
  const pos = g.getAttribute('position') as THREE.BufferAttribute;
  const ph = range(rnd, 0, 6.28);
  for (let k = 0; k < pos.count; k++) {
    const x = pos.getX(k);
    const y = pos.getY(k);
    const z = pos.getZ(k);
    const r = Math.hypot(x, z);
    if (r < 1e-3) continue;
    const ca = x / r;
    const sa = z / r;
    const j = 1 + 0.1 * Math.sin(ca * 3.1 + sa * 2.3 + y / (H * 0.12) + ph) + 0.06 * Math.sin((y / H) * 23 + ca * 5);
    pos.setXYZ(k, x * j, y, z * j);
  }
  g.computeVertexNormals();
  c.foliage.addGeometry(g);
}

/** A palm frond: a rachis arching out from `base` along azimuth `az`, at elevation `el`. */
function frond(acc: Acc, base: THREE.Vector3, az: number, el: number, L: number, width: number, droop: number, fan: boolean, rnd: Rand): void {
  const out = new THREE.Vector3(Math.cos(az), 0, Math.sin(az));
  const side = new THREE.Vector3(-out.z, 0, out.x);
  const P = (t: number): THREE.Vector3 =>
    new THREE.Vector3()
      .copy(base)
      .addScaledVector(out, L * t * Math.cos(el))
      .addScaledVector(UP, L * (t * Math.sin(el) - droop * t * t));
  if (!fan) {
    const n = 8;
    for (let i = 0; i < n; i++) {
      const t0 = i / n;
      const t1 = (i + 1) / n;
      const w0 = width * Math.pow(Math.sin(Math.PI * Math.min(1, t0 * 1.05)), 0.6);
      const w1 = width * Math.pow(Math.sin(Math.PI * Math.min(1, t1 * 1.05)), 0.6);
      const a0 = P(t0);
      const a1 = P(t1);
      for (const s of [1, -1]) {
        const e0 = a0.clone().addScaledVector(side, s * w0).addScaledVector(UP, -w0 * 0.35);
        const e1 = a1.clone().addScaledVector(side, s * w1).addScaledVector(UP, -w1 * 0.35);
        acc.quad(a0, a1, e1, e0);
      }
    }
    return;
  }
  // Fan palm: a petiole, then a pleated fan.
  const petiole = 0.42;
  const n = 6;
  for (let i = 0; i < n; i++) {
    const a = P((i / n) * petiole);
    const b = P(((i + 1) / n) * petiole);
    acc.quad(a.clone().addScaledVector(side, -0.6), b.clone().addScaledVector(side, -0.6), b.clone().addScaledVector(side, 0.6), a.clone().addScaledVector(side, 0.6));
  }
  // The blade faces outward (roughly square to the petiole), pleated, with
  // its segment tips drooping.
  const hub = P(petiole);
  const fwd = P(petiole + 0.05).sub(hub).normalize();
  const R = L * (1 - petiole) * 0.75;
  const wedges = 14;
  const up = new THREE.Vector3().crossVectors(side, fwd).normalize();
  if (up.y < 0) up.negate();
  const twist = range(rnd, -0.25, 0.25);
  const pt = (a: number, k: number): THREE.Vector3 => {
    const s = Math.sin(a + twist);
    const cth = Math.cos(a + twist);
    return hub
      .clone()
      .addScaledVector(side, s * R)
      .addScaledVector(up, cth * R * 0.85)
      .addScaledVector(fwd, (k % 2 ? 1 : -1) * R * 0.06 + R * 0.35 * (1 - cth))
      .addScaledVector(UP, -R * 0.35 * s * s);
  };
  for (let i = 0; i < wedges; i++) {
    const a0 = -Math.PI * 0.62 + (i / wedges) * Math.PI * 1.24;
    const a1 = -Math.PI * 0.62 + ((i + 1) / wedges) * Math.PI * 1.24;
    acc.tri(hub, pt(a0, i), pt(a1, i + 1));
  }
}

function palm(c: Ctx, fan: boolean): void {
  const { rnd, S, H } = c;
  const crownR = S / 2;
  const trunkTop = Math.max(H * 0.25, H - crownR * (fan ? 0.9 : 0.75));
  const trunkR = Math.max(2.5, Math.min(12, H * 0.012 + 2));
  const lean = new THREE.Vector3(range(rnd, -1, 1), 0, range(rnd, -1, 1)).normalize().multiplyScalar(trunkTop * range(rnd, 0.02, 0.07));
  const segs = 8;
  let prev = new THREE.Vector3(0, -2, 0);
  for (let i = 1; i <= segs; i++) {
    const t = i / segs;
    const p = new THREE.Vector3(lean.x * t * t, trunkTop * t, lean.z * t * t);
    const r0 = trunkR * (1.25 - 0.3 * ((i - 1) / segs));
    const r1 = trunkR * (1.25 - 0.3 * t);
    limb(c.trunk, prev, p, r0 * (i === 1 ? 1.25 : 1), r1, 8);
    prev = p;
  }
  // Crown shaft / boots.
  blob(c.trunk, prev.clone().add(new THREE.Vector3(0, trunkR * 0.8, 0)), trunkR * 1.3, trunkR * 2, trunkR * 1.3, rnd, { detail: 1, rough: 0.12 });
  const base = prev.clone().add(new THREE.Vector3(0, trunkR * 1.6, 0));
  const n = fan ? 21 : 14;
  for (let i = 0; i < n; i++) {
    const az = (i / n) * Math.PI * 2 + range(rnd, -0.2, 0.2);
    const layer = i % 3;
    const el = fan ? [1.2, 0.6, -0.05][layer] : [1.0, 0.45, 0.0][layer];
    const L = crownR * range(rnd, 1.0, 1.15) * (layer === 0 ? 0.85 : 1);
    frond(c.foliage, base, az, el + range(rnd, -0.1, 0.1), L, L * (fan ? 0.5 : 0.11), fan ? 0.25 : range(rnd, 0.45, 0.7), fan, rnd);
  }
}

function shrubMound(c: Ctx): void {
  if (c.bare) return shrubTwigs(c);
  const { rnd, S, H } = c;
  const id = c.sp.id;
  const dense = id === 'boxwood';
  const rx = S / 2;
  const n = dense ? 12 : 9;
  const cy = H * 0.48;
  for (let i = 0; i < n; i++) {
    const a = range(rnd, 0, Math.PI * 2);
    const rr = rx * (i === 0 ? 0 : range(rnd, 0.25, 0.55));
    const p = new THREE.Vector3(Math.cos(a) * rr, cy + range(rnd, -0.1, 0.18) * H, Math.sin(a) * rr);
    const k = range(rnd, 0.42, 0.55);
    blob(c.foliage, p, rx * k, H * 0.42, rx * k, rnd, { rough: dense ? 0.08 : 0.2, floor: 0.5 });
  }
  if (!c.sp.flower) return;
  const center = new THREE.Vector3(0, cy, 0);
  if (id === 'hydrangea') flowerDots(c, center, rx * 0.95, H * 0.5, rx * 0.95, 13, Math.min(S, H) * 0.12, -0.1);
  else if (id === 'knock-out-rose') flowerDots(c, center, rx * 0.95, H * 0.5, rx * 0.95, 24, S * 0.045, -0.2);
  else flowerDots(c, center, rx * 0.96, H * 0.52, rx * 0.96, 46, S * 0.035, -0.3);
}

function uprightShrub(c: Ctx): void {
  const { rnd, S, H } = c;
  const rx = S / 2;
  for (let i = 0; i < 5; i++) {
    const a = range(rnd, 0, Math.PI * 2);
    const top = new THREE.Vector3(Math.cos(a) * rx * 0.4, H * 0.55, Math.sin(a) * rx * 0.4);
    limb(c.trunk, new THREE.Vector3(Math.cos(a) * 2, 0, Math.sin(a) * 2), top, Math.max(0.6, S * 0.012), Math.max(0.3, S * 0.006), 5);
  }
  if (c.bare) return shrubTwigs(c);
  // A vase of foliage clusters from knee height to the top.
  const n = 22;
  for (let i = 0; i < n; i++) {
    const t = i < 6 ? range(rnd, 0.12, 0.35) : range(rnd, 0.3, 0.88);
    const a = range(rnd, 0, Math.PI * 2);
    const rr = rx * (0.2 + 0.6 * t) * range(rnd, 0.5, 1);
    const p = new THREE.Vector3(Math.cos(a) * rr, H * t, Math.sin(a) * rr);
    const r = Math.min(rx * range(rnd, 0.3, 0.42), H * 0.2);
    blob(c.foliage, p, r, r * 0.95, r, rnd);
  }
  if (c.sp.flower) {
    // Upright panicles over the outer canopy.
    for (let i = 0; i < 22; i++) {
      const u = dirAbove(rnd, 0.15);
      const p = new THREE.Vector3(u.x * rx * 0.82, H * 0.58 + u.y * H * 0.34, u.z * rx * 0.82);
      const dir = new THREE.Vector3(u.x * 0.4, 1, u.z * 0.4);
      spindle(c.flowers, p, dir, Math.max(2, S * 0.12), Math.max(0.8, S * 0.035));
    }
  }
}

/** Arching blades from the crown of a clump (grasses, daylilies, lavender). Returns each tip and its direction. */
function blades(acc: Acc, rnd: Rand, n: number, S: number, H: number, opts: { width: number; tilt: [number, number]; arch: number; spread?: number }): { tip: THREE.Vector3; dir: THREE.Vector3 }[] {
  const tips: { tip: THREE.Vector3; dir: THREE.Vector3 }[] = [];
  for (let i = 0; i < n; i++) {
    const az = range(rnd, 0, Math.PI * 2);
    const out = new THREE.Vector3(Math.cos(az), 0, Math.sin(az));
    const side = new THREE.Vector3(-out.z, 0, out.x);
    const base = new THREE.Vector3(out.x * S * (opts.spread ?? 0.1) * rnd(), 0, out.z * S * (opts.spread ?? 0.1) * rnd());
    const tilt = range(rnd, opts.tilt[0], opts.tilt[1]);
    const L = H * range(rnd, 0.7, 1.05);
    const segs = 4;
    const P = (t: number): THREE.Vector3 =>
      base
        .clone()
        .addScaledVector(out, L * Math.sin(tilt) * t * (1 + opts.arch * t))
        .addScaledVector(UP, L * Math.cos(tilt) * t - opts.arch * L * 0.45 * t * t * Math.sin(tilt));
    for (let k = 0; k < segs; k++) {
      const a = P(k / segs);
      const b = P((k + 1) / segs);
      const w0 = opts.width * (1 - k / segs);
      const w1 = opts.width * (1 - (k + 1) / segs);
      if (k === segs - 1) acc.tri(a.clone().addScaledVector(side, -w0), a.clone().addScaledVector(side, w0), b);
      else acc.quad(a.clone().addScaledVector(side, -w0), a.clone().addScaledVector(side, w0), b.clone().addScaledVector(side, w1), b.clone().addScaledVector(side, -w1));
    }
    const tip = P(1);
    tips.push({ tip, dir: tip.clone().sub(P(0.85)).normalize() });
  }
  return tips;
}

function grass(c: Ctx): void {
  const { rnd, S, H } = c;
  // Mounding grasses arch like a fountain; tall narrow ones stand upright.
  const fountain = c.sp.id === 'fountain-grass' || (c.sp.id !== 'feather-reed-grass' && S >= H * 0.6);
  const n = Math.round(Math.max(50, Math.min(110, 60 * (S / 30))));
  const width = Math.max(0.3, S * 0.014);
  if (fountain) {
    // A mound of arching blades, with bottlebrush plumes on arching stems when it flowers.
    blades(c.foliage, rnd, n, S, H * (c.sp.flower ? 0.8 : 1), { width, tilt: [0.35, 1.15], arch: 1.1 });
    if (!c.sp.flower) return;
    const stems = blades(c.flowers, rnd, 20, S, H, { width: width * 0.35, tilt: [0.25, 0.9], arch: 0.9 });
    for (const s of stems) spindle(c.flowers, s.tip.clone().addScaledVector(s.dir, -S * 0.05), s.dir, S * 0.14, S * 0.028);
    return;
  }
  // Upright: a clump of leaves, with tall, narrow plumes when it flowers.
  blades(c.foliage, rnd, n, S, H * (c.sp.flower ? 0.5 : 1), { width, tilt: [0.08, 0.5], arch: 0.4 });
  if (!c.sp.flower) return;
  for (let i = 0; i < 26; i++) {
    const a = range(rnd, 0, Math.PI * 2);
    const lean = range(rnd, 0.02, 0.12);
    const base = new THREE.Vector3(Math.cos(a) * S * 0.06, 0, Math.sin(a) * S * 0.06);
    const top = new THREE.Vector3(Math.cos(a) * H * lean, H * range(rnd, 0.88, 1.0), Math.sin(a) * H * lean);
    limb(c.flowers, base, top, 0.16, 0.1, 3);
    const dir = top.clone().sub(base).normalize();
    spindle(c.flowers, top.clone().addScaledVector(dir, -H * 0.09), dir, H * 0.2, Math.max(0.35, S * 0.022));
  }
}

function hosta(c: Ctx): void {
  const { rnd, S, H } = c;
  const n = 18;
  for (let i = 0; i < n; i++) {
    const az = i * 2.399 + range(rnd, -0.15, 0.15);
    const out = new THREE.Vector3(Math.cos(az), 0, Math.sin(az));
    const side = new THREE.Vector3(-out.z, 0, out.x);
    const inner = i < 6;
    const L = (S / 2) * (inner ? 0.62 : range(rnd, 0.85, 1));
    const rise = H * (inner ? 0.62 : 0.42);
    const width = L * 0.42;
    // Leaf midrib: up from the crown, then arching out and down to the tip.
    const P = (t: number): THREE.Vector3 => new THREE.Vector3().addScaledVector(out, L * t).addScaledVector(UP, rise * Math.sin(Math.PI * Math.min(1, t * 0.85)) * (1.1 - 0.35 * t));
    const segs = 6;
    for (let k = 0; k < segs; k++) {
      const t0 = 0.25 + (0.75 * k) / segs;
      const t1 = 0.25 + (0.75 * (k + 1)) / segs;
      const w0 = width * Math.sin(Math.PI * Math.pow((t0 - 0.25) / 0.75, 0.75));
      const w1 = width * Math.sin(Math.PI * Math.pow((t1 - 0.25) / 0.75, 0.75));
      const a = P(t0);
      const b = P(t1);
      // Cupped: the edges sit a little above the midrib.
      for (const s of [1, -1]) c.foliage.quad(a, b, b.clone().addScaledVector(side, s * w1).addScaledVector(UP, w1 * 0.3), a.clone().addScaledVector(side, s * w0).addScaledVector(UP, w0 * 0.3));
    }
    limb(c.foliage, new THREE.Vector3(0, 0, 0), P(0.25), 0.35, 0.3, 4);
  }
  if (c.sp.flower) {
    for (let i = 0; i < 4; i++) {
      const a = range(rnd, 0, Math.PI * 2);
      const top = new THREE.Vector3(Math.cos(a) * S * 0.12, H, Math.sin(a) * S * 0.12);
      limb(c.foliage, new THREE.Vector3(0, 0, 0), top, 0.25, 0.18, 4);
      for (let k = 0; k < 5; k++) blob(c.flowers, top.clone().add(new THREE.Vector3(Math.cos(a + k) * S * 0.015, -k * H * 0.07, Math.sin(a + k) * S * 0.015)), S * 0.022, H * 0.045, S * 0.022, rnd, { detail: 0, rough: 0.1 });
    }
  }
}

function fern(c: Ctx): void {
  const { rnd, S, H } = c;
  const n = 16;
  for (let i = 0; i < n; i++) {
    const az = (i / n) * Math.PI * 2 + range(rnd, -0.2, 0.2);
    const inner = i % 3 === 0;
    const el = inner ? range(rnd, 1.2, 1.35) : range(rnd, 0.95, 1.15);
    const L = Math.hypot(H, S / 2) * range(rnd, 0.85, 1.0);
    frond(c.foliage, new THREE.Vector3(0, 0, 0), az, el, L, L * 0.1, range(rnd, 0.45, 0.7), false, rnd);
  }
}

function spiky(c: Ctx): void {
  const { rnd, S, H } = c;
  // A dense silvery mound of narrow leaves...
  blades(c.foliage, rnd, 70, S * 0.9, H * 0.45, { width: Math.max(0.2, S * 0.012), tilt: [0.2, 1.1], arch: 0.5, spread: 0.18 });
  // ...under a haze of flower spikes on slim stems.
  for (let i = 0; i < 40; i++) {
    const u = dirAbove(rnd, 0.3);
    const base = new THREE.Vector3(u.x * S * 0.1, H * 0.2, u.z * S * 0.1);
    const top = new THREE.Vector3(u.x * S * 0.5, H * range(rnd, 0.82, 1.0), u.z * S * 0.5);
    limb(c.foliage, base, top, 0.14, 0.1, 3);
    const dir = top.clone().sub(base).normalize();
    spindle(c.flowers, top.clone().addScaledVector(dir, -H * 0.05), dir, H * 0.16, Math.max(0.3, S * 0.02));
  }
}

function strappy(c: Ctx): void {
  const { rnd, S, H } = c;
  blades(c.foliage, rnd, 48, S, H * 0.85, { width: Math.max(0.4, S * 0.035), tilt: [0.25, 1.1], arch: 1.0 });
  for (let i = 0; i < 11; i++) {
    const u = dirAbove(rnd, 0.45);
    const top = new THREE.Vector3(u.x * S * 0.3, H * range(rnd, 0.85, 1.0), u.z * S * 0.3);
    limb(c.foliage, new THREE.Vector3(0, H * 0.15, 0), top, 0.18, 0.14, 3);
    // Trumpet flowers facing up and out.
    const g = new THREE.ConeGeometry(S * 0.065, S * 0.1, 7, 1, true);
    const q = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, -1, 0), u.clone().normalize());
    c.flowers.addGeometry(g, new THREE.Matrix4().compose(top.clone().addScaledVector(u, S * 0.04), q, new THREE.Vector3(1, 1, 1)));
  }
}

function clumpFlower(c: Ctx): void {
  const { rnd, S, H } = c;
  // Leafy stems: overlapping clusters up to half height...
  for (let i = 0; i < 6; i++) {
    const a = range(rnd, 0, Math.PI * 2);
    const rr = S * range(rnd, 0.05, 0.2);
    blob(c.foliage, new THREE.Vector3(Math.cos(a) * rr, H * range(rnd, 0.15, 0.4), Math.sin(a) * rr), S * 0.24, H * 0.17, S * 0.24, rnd, { floor: 0.3 });
  }
  // ...then daisy flowers with domed centres.
  for (let i = 0; i < 11; i++) {
    const u = dirAbove(rnd, 0.5);
    const top = new THREE.Vector3(u.x * S * 0.42, H * range(rnd, 0.8, 1.0), u.z * S * 0.42);
    limb(c.foliage, new THREE.Vector3(u.x * S * 0.1, H * 0.3, u.z * S * 0.1), top, 0.2, 0.15, 4);
    const r = Math.max(1.2, S * 0.09);
    c.flowers.addGeometry(new THREE.CylinderGeometry(r, r * 0.55, r * 0.25, 12), new THREE.Matrix4().makeTranslation(top.x, top.y - r * 0.1, top.z));
    c.trunk.addGeometry(new THREE.SphereGeometry(r * 0.38, 8, 5, 0, Math.PI * 2, 0, Math.PI / 2), new THREE.Matrix4().makeTranslation(top.x, top.y, top.z));
  }
}

function mat(c: Ctx): void {
  const { rnd, S, H } = c;
  const n = Math.round(Math.max(6, Math.min(34, S / 5)));
  for (let i = 0; i < n; i++) {
    const a = range(rnd, 0, Math.PI * 2);
    const rr = (S / 2) * Math.sqrt(rnd()) * 0.75;
    const r = S * range(rnd, 0.12, 0.2);
    blob(c.foliage, new THREE.Vector3(Math.cos(a) * rr, H * 0.45, Math.sin(a) * rr), r, H * 0.55, r, rnd, { rough: 0.35, floor: 0.2 });
  }
  if (c.sp.flower) {
    // Flowering groundcovers are smothered in bloom.
    const m = Math.round(n * 6);
    for (let i = 0; i < m; i++) {
      const a = range(rnd, 0, Math.PI * 2);
      const rr = (S / 2) * Math.sqrt(rnd()) * 0.85;
      const s = Math.max(0.6, S * 0.032);
      blob(c.flowers, new THREE.Vector3(Math.cos(a) * rr, H * range(rnd, 0.75, 0.95), Math.sin(a) * rr), s, s * 0.6, s, rnd, { detail: 0, rough: 0.1 });
    }
  }
}

// ---------------------------------------------------------------------------

function toArrays(acc: Acc, fit: (x: number, y: number, z: number) => [number, number, number], nfit: (x: number, y: number, z: number) => [number, number, number]): PartArrays | null {
  if (!acc.pos.length) return null;
  const position = new Float32Array(acc.pos.length);
  const normal = new Float32Array(acc.nrm.length);
  for (let i = 0; i < acc.pos.length; i += 3) {
    const [x, y, z] = fit(acc.pos[i], acc.pos[i + 1], acc.pos[i + 2]);
    position[i] = x;
    position[i + 1] = y;
    position[i + 2] = z;
    const [nx, ny, nz] = nfit(acc.nrm[i], acc.nrm[i + 1], acc.nrm[i + 2]);
    normal[i] = nx;
    normal[i + 1] = ny;
    normal[i + 2] = nz;
  }
  return { position, normal };
}

export interface PlantOptions {
  /** Winter: deciduous trees and shrubs without leaves. */
  bare?: boolean;
  /** Leave the flowers off (out of season). */
  noFlowers?: boolean;
}

/** Generate a plant of a species fitted to width (x) × depth (z) × height (y), its crown centred over the trunk. */
export function generatePlant(sp: Species, width: number, depth: number, height: number, seed: number, opts: PlantOptions = {}): PlantGeometry {
  const S = Math.max(2, Math.max(width, depth));
  const H = Math.max(2, height);
  const bare = !!opts.bare && !sp.evergreen && (sp.type === 'deciduous-tree' || sp.type === 'shrub');
  const c: Ctx = { trunk: new Acc(), foliage: new Acc(), flowers: new Acc(), rnd: mulberry32(seed), S, H, sp, bare };
  switch (sp.form) {
    case 'round':
    case 'oval':
    case 'spreading':
    case 'weeping':
      broadleafTree(c, sp.form);
      break;
    case 'conical':
      conifer(c);
      break;
    case 'pine':
      pine(c);
      break;
    case 'columnar':
      columnar(c);
      break;
    case 'palm-fan':
      palm(c, true);
      break;
    case 'palm-feather':
      palm(c, false);
      break;
    case 'mound':
      shrubMound(c);
      break;
    case 'upright-shrub':
      uprightShrub(c);
      break;
    case 'grass':
      grass(c);
      break;
    case 'hosta':
      hosta(c);
      break;
    case 'fern':
      fern(c);
      break;
    case 'spiky':
      spiky(c);
      break;
    case 'strappy':
      strappy(c);
      break;
    case 'clump-flower':
      clumpFlower(c);
      break;
    case 'mat':
      mat(c);
      break;
  }
  if (opts.noFlowers || bare) c.flowers = new Acc();
  // Centre the crown over the trunk: shear it (not the trunk base) so the
  // canopy's middle sits straight above the origin.
  const crown = c.foliage.pos.length ? [c.foliage] : [c.trunk, c.flowers];
  let fx0 = Infinity;
  let fx1 = -Infinity;
  let fz0 = Infinity;
  let fz1 = -Infinity;
  let fy0 = Infinity;
  for (const acc of crown) {
    for (let i = 0; i < acc.pos.length; i += 3) {
      fx0 = Math.min(fx0, acc.pos[i]);
      fx1 = Math.max(fx1, acc.pos[i]);
      fy0 = Math.min(fy0, acc.pos[i + 1]);
      fz0 = Math.min(fz0, acc.pos[i + 2]);
      fz1 = Math.max(fz1, acc.pos[i + 2]);
    }
  }
  const shiftX = Number.isFinite(fx0) ? (fx0 + fx1) / 2 : 0;
  const shiftZ = Number.isFinite(fz0) ? (fz0 + fz1) / 2 : 0;
  const tree = sp.type === 'deciduous-tree' || sp.type === 'evergreen-tree' || sp.type === 'palm';
  const crownBase = tree && Number.isFinite(fy0) ? Math.max(1, fy0) : 0;
  const shear = (y: number): number => (crownBase > 0 ? Math.max(0, Math.min(1, y / crownBase)) : 1);
  // Fit the plant to its box: centred on the trunk in x/z, base at 0, top at height.
  let ex = 1e-3;
  let ez = 1e-3;
  let maxY = -Infinity;
  for (const acc of [c.trunk, c.foliage, c.flowers]) {
    for (let i = 0; i < acc.pos.length; i += 3) {
      const k = shear(acc.pos[i + 1]);
      acc.pos[i] -= shiftX * k;
      acc.pos[i + 2] -= shiftZ * k;
      ex = Math.max(ex, Math.abs(acc.pos[i]));
      ez = Math.max(ez, Math.abs(acc.pos[i + 2]));
      maxY = Math.max(maxY, acc.pos[i + 1]);
    }
  }
  const sx = Math.max(1e-3, width) / 2 / Math.max(ex, 1e-3);
  const sz = Math.max(1e-3, depth) / 2 / Math.max(ez, 1e-3);
  const sy = Math.max(1e-3, height) / Math.max(maxY, 1e-3);
  const fit = (x: number, y: number, z: number): [number, number, number] => [x * sx, y * sy, z * sz];
  const nfit = (x: number, y: number, z: number): [number, number, number] => {
    const nx = x / sx;
    const ny = y / sy;
    const nz = z / sz;
    const L = Math.hypot(nx, ny, nz) || 1;
    return [nx / L, ny / L, nz / L];
  };
  return {
    trunk: toArrays(c.trunk, fit, nfit),
    foliage: toArrays(c.foliage, fit, nfit),
    flowers: toArrays(c.flowers, fit, nfit),
    triangles: c.trunk.triangles + c.foliage.triangles + c.flowers.triangles,
  };
}
