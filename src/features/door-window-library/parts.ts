// A small mesh accumulator for door and window models. Parts are emitted in
// a local frame (a transform stack of THREE.Matrix4) and collected per
// material slot, so a whole door or window becomes one opaque mesh (one
// group per slot, each tagged with its material-painter surface key) plus
// one shadow-free glass mesh — fast to build and cheap to draw.

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';

export interface SlotInfo {
  mat: THREE.Material;
  /** Material-painter key ("o12:leaf"), or null for an unpaintable face. */
  surface: string | null;
  /** Goes into the separate, shadow-free glass mesh. */
  glass?: boolean;
}

interface Bucket {
  info: SlotInfo;
  pos: number[];
  nor: number[];
}

const tmpA = new THREE.Vector3();
const tmpB = new THREE.Vector3();
const tmpC = new THREE.Vector3();
const tmpN = new THREE.Vector3();
const e1 = new THREE.Vector3();
const e2 = new THREE.Vector3();

export type V3 = [number, number, number];

/** Matrix helpers. */
export const M = {
  T: (x: number, y: number, z: number): THREE.Matrix4 => new THREE.Matrix4().makeTranslation(x, y, z),
  S: (x: number, y: number, z: number): THREE.Matrix4 => new THREE.Matrix4().makeScale(x, y, z),
  RY: (a: number): THREE.Matrix4 => new THREE.Matrix4().makeRotationY(a),
  RX: (a: number): THREE.Matrix4 => new THREE.Matrix4().makeRotationX(a),
  RZ: (a: number): THREE.Matrix4 => new THREE.Matrix4().makeRotationZ(a),
  /** Local axes (need not be orthonormal or right-handed) and origin. */
  basis(x: V3, y: V3, z: V3, origin: V3 = [0, 0, 0]): THREE.Matrix4 {
    const m = new THREE.Matrix4().makeBasis(new THREE.Vector3(...x), new THREE.Vector3(...y), new THREE.Vector3(...z));
    m.setPosition(origin[0], origin[1], origin[2]);
    return m;
  },
  /**
   * A frame whose local x runs from (x0, z0) to (x1, z1) in the parent's x-z
   * plane (y stays up, local z is the horizontal normal: x turned toward +z
   * by -90°). Used for leaves at an angle, bay units, bifold panels.
   */
  alongXZ(x0: number, z0: number, x1: number, z1: number, y = 0): THREE.Matrix4 {
    const dx = x1 - x0;
    const dz = z1 - z0;
    const L = Math.hypot(dx, dz) || 1;
    const ux = dx / L;
    const uz = dz / L;
    return M.basis([ux, 0, uz], [0, 1, 0], [-uz, 0, ux], [x0, y, z0]);
  },
  mul(...ms: THREE.Matrix4[]): THREE.Matrix4 {
    const out = new THREE.Matrix4();
    for (const m of ms) out.multiply(m);
    return out;
  },
};

export class Parts {
  private m = new THREE.Matrix4();
  private nm = new THREE.Matrix3();
  private flip = false;
  private stack: THREE.Matrix4[] = [];
  private buckets = new Map<string, Bucket>();
  /** Triangles emitted so far. */
  tris = 0;

  constructor(
    private resolve: (slot: string) => SlotInfo,
    base?: THREE.Matrix4,
  ) {
    this.set(base ? base.clone() : new THREE.Matrix4());
  }

  private set(m: THREE.Matrix4): void {
    this.m = m;
    this.nm.getNormalMatrix(m);
    this.flip = m.determinant() < 0;
  }

  push(local: THREE.Matrix4): void {
    this.stack.push(this.m);
    this.set(this.m.clone().multiply(local));
  }

  pop(): void {
    const m = this.stack.pop();
    if (m) this.set(m);
  }

  /** Run `fn` with `local` applied on top of the current transform. */
  with(local: THREE.Matrix4, fn: () => void): void {
    this.push(local);
    try {
      fn();
    } finally {
      this.pop();
    }
  }

  private bucket(slot: string): Bucket {
    let b = this.buckets.get(slot);
    if (!b) {
      b = { info: this.resolve(slot), pos: [], nor: [] };
      this.buckets.set(slot, b);
    }
    return b;
  }

  /** One triangle in local coordinates with local vertex normals (wound outward). */
  private emit(slot: string, a: V3, b: V3, c: V3, na: V3, nb: V3, nc: V3): void {
    const bk = this.bucket(slot);
    const P = [a, this.flip ? c : b, this.flip ? b : c];
    const N = [na, this.flip ? nc : nb, this.flip ? nb : nc];
    for (let k = 0; k < 3; k++) {
      tmpA.set(P[k][0], P[k][1], P[k][2]).applyMatrix4(this.m);
      bk.pos.push(tmpA.x, tmpA.y, tmpA.z);
      tmpN.set(N[k][0], N[k][1], N[k][2]).applyMatrix3(this.nm).normalize();
      bk.nor.push(tmpN.x, tmpN.y, tmpN.z);
    }
    this.tris += 1;
  }

  /** A flat triangle, flipped if needed so its normal faces `want`. */
  tri(slot: string, a: V3, b: V3, c: V3, want?: V3): void {
    tmpA.set(...a);
    tmpB.set(...b);
    tmpC.set(...c);
    e1.subVectors(tmpB, tmpA);
    e2.subVectors(tmpC, tmpA);
    const n = new THREE.Vector3().crossVectors(e1, e2);
    if (n.lengthSq() < 1e-14) return;
    if (want && n.x * want[0] + n.y * want[1] + n.z * want[2] < 0) {
      n.negate();
      const nn: V3 = [n.x, n.y, n.z];
      this.emit(slot, a, c, b, nn, nn, nn);
      return;
    }
    const nn: V3 = [n.x, n.y, n.z];
    this.emit(slot, a, b, c, nn, nn, nn);
  }

  quad(slot: string, a: V3, b: V3, c: V3, d: V3, want?: V3): void {
    this.tri(slot, a, b, c, want);
    this.tri(slot, a, c, d, want);
  }

  /** An axis-aligned box in local coordinates. */
  box(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number, slot: string): void {
    if (x1 < x0) [x0, x1] = [x1, x0];
    if (y1 < y0) [y0, y1] = [y1, y0];
    if (z1 < z0) [z0, z1] = [z1, z0];
    if (x1 - x0 < 1e-3 || y1 - y0 < 1e-3 || z1 - z0 < 1e-3) return;
    this.quad(slot, [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1], [1, 0, 0]);
    this.quad(slot, [x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [-1, 0, 0]);
    this.quad(slot, [x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [0, 1, 0]);
    this.quad(slot, [x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], [0, -1, 0]);
    this.quad(slot, [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [0, 0, 1]);
    this.quad(slot, [x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0], [0, 0, -1]);
  }

  /**
   * A raised field facing +z: the rectangle (x0, y0)-(x1, y1) at z0 rises
   * with bevelled sides to a face inset by `inset` at z1 (raised door and
   * garage panels; the bevels catch the light in elevations).
   */
  raised(x0: number, y0: number, x1: number, y1: number, z0: number, z1: number, inset: number, slot: string): void {
    const i = Math.min(inset, (x1 - x0) / 3, (y1 - y0) / 3);
    if (i <= 0.01 || z1 - z0 < 1e-3) return;
    const A: V3[] = [
      [x0, y0, z0],
      [x1, y0, z0],
      [x1, y1, z0],
      [x0, y1, z0],
    ];
    const B: V3[] = [
      [x0 + i, y0 + i, z1],
      [x1 - i, y0 + i, z1],
      [x1 - i, y1 - i, z1],
      [x0 + i, y1 - i, z1],
    ];
    const out: V3[] = [
      [0, -1, 0.6],
      [1, 0, 0.6],
      [0, 1, 0.6],
      [-1, 0, 0.6],
    ];
    for (let k = 0; k < 4; k++) this.quad(slot, A[k], A[(k + 1) % 4], B[(k + 1) % 4], B[k], out[k]);
    this.quad(slot, B[0], B[1], B[2], B[3], [0, 0, 1]);
  }

  /** A bar of `width` along the x-y segment p-q, between z0 and z1 (muntins, braces). */
  bar(p: Vec2, q: Vec2, width: number, z0: number, z1: number, slot: string): void {
    const dx = q.x - p.x;
    const dy = q.y - p.y;
    const L = Math.hypot(dx, dy);
    if (L < 1e-3) return;
    const m = M.basis([dx / L, dy / L, 0], [-dy / L, dx / L, 0], [0, 0, 1], [p.x, p.y, 0]);
    this.with(m, () => this.box(0, -width / 2, z0, L, width / 2, z1, slot));
  }

  /**
   * Extrude a polygon (x-y, any winding) along z from z0 to z1, with holes.
   * `slots` gives the caps' slots and, per edge, the side slot (null skips that
   * side, e.g. faces buried in a wall). Side normals are smoothed across
   * shallow bends so curves (arches, round windows) shade smoothly.
   */
  prism(
    outline: Vec2[],
    z0: number,
    z1: number,
    slots: string | { front: string | null; back: string | null; side: ((edge: number, hole: number) => string | null) | string | null },
    holes: Vec2[][] = [],
  ): void {
    const s = typeof slots === 'string' ? { front: slots, back: slots, side: slots } : slots;
    const outer = clean(outline);
    if (outer.length < 3 || z1 - z0 < 1e-4) return;
    const hs = holes.map(clean).filter((h) => h.length >= 3);
    const contour = outer.map((p) => new THREE.Vector2(p.x, p.y));
    const holeV = hs.map((h) => h.map((p) => new THREE.Vector2(p.x, p.y)));
    const all = [...outer, ...hs.flat()];
    if (s.front || s.back) {
      const faces = THREE.ShapeUtils.triangulateShape(contour, holeV);
      for (const f of faces) {
        const [a, b, c] = f.map((k) => all[k]);
        if (s.front) this.tri(s.front, [a.x, a.y, z1], [b.x, b.y, z1], [c.x, c.y, z1], [0, 0, 1]);
        if (s.back) this.tri(s.back, [a.x, a.y, z0], [b.x, b.y, z0], [c.x, c.y, z0], [0, 0, -1]);
      }
    }
    if (!s.side) return;
    const loops = [outer, ...hs];
    loops.forEach((loop, li) => {
      const ccw = area(loop) > 0 ? 1 : -1;
      // The solid is inside the outer loop and outside the holes.
      const sign = li === 0 ? ccw : -ccw;
      const n = loop.length;
      const en = loop.map((p, i) => {
        const q = loop[(i + 1) % n];
        const dx = q.x - p.x;
        const dy = q.y - p.y;
        const L = Math.hypot(dx, dy) || 1;
        return { x: (sign * dy) / L, y: (-sign * dx) / L };
      });
      const vn = (iv: number, e: number): V3 => {
        // Smooth with the other edge at vertex iv when the bend is shallow (< ~35°).
        const other = e === iv ? (iv - 1 + n) % n : iv;
        const a = en[e];
        const b = en[other];
        if (a.x * b.x + a.y * b.y > 0.82) {
          const x = a.x + b.x;
          const y = a.y + b.y;
          const L = Math.hypot(x, y) || 1;
          return [x / L, y / L, 0];
        }
        return [a.x, a.y, 0];
      };
      for (let i = 0; i < n; i++) {
        const slot = typeof s.side === 'function' ? s.side(i, li) : s.side;
        if (!slot) continue;
        const p = loop[i];
        const q = loop[(i + 1) % n];
        const want: V3 = [en[i].x, en[i].y, 0];
        const A: V3 = [p.x, p.y, z0];
        const B: V3 = [q.x, q.y, z0];
        const C: V3 = [q.x, q.y, z1];
        const D: V3 = [p.x, p.y, z1];
        const nA = vn(i, i);
        const nB = vn((i + 1) % n, i);
        // Orient by the flat normal, keep the smoothed vertex normals.
        tmpA.set(...A);
        e1.set(B[0] - A[0], B[1] - A[1], B[2] - A[2]);
        e2.set(C[0] - A[0], C[1] - A[1], C[2] - A[2]);
        tmpN.crossVectors(e1, e2);
        if (tmpN.x * want[0] + tmpN.y * want[1] >= 0) {
          this.emit(slot, A, B, C, nA, nB, nB);
          this.emit(slot, A, C, D, nA, nB, nA);
        } else {
          this.emit(slot, A, C, B, nA, nB, nB);
          this.emit(slot, A, D, C, nA, nA, nB);
        }
      }
    });
  }

  /** Add a three.js geometry (spheres, cylinders...) transformed by `local`. */
  geometry(geo: THREE.BufferGeometry, slot: string, local?: THREE.Matrix4): void {
    const g = geo.index ? geo.toNonIndexed() : geo;
    if (!g.getAttribute('normal')) g.computeVertexNormals();
    const pos = g.getAttribute('position');
    const nor = g.getAttribute('normal');
    const apply = (fn: () => void): void => (local ? this.with(local, fn) : fn());
    apply(() => {
      for (let i = 0; i + 2 < pos.count; i += 3) {
        const P = [0, 1, 2].map((k) => [pos.getX(i + k), pos.getY(i + k), pos.getZ(i + k)] as V3);
        const N = [0, 1, 2].map((k) => [nor.getX(i + k), nor.getY(i + k), nor.getZ(i + k)] as V3);
        this.emit(slot, P[0], P[1], P[2], N[0], N[1], N[2]);
      }
    });
    if (g !== geo) g.dispose();
    geo.dispose();
  }

  /** A cylinder along local y from y0 to y1 centred at (x, z). */
  cylinderY(x: number, z: number, y0: number, y1: number, r: number, slot: string, segments = 12): void {
    if (y1 - y0 < 1e-3 || r <= 0) return;
    this.geometry(new THREE.CylinderGeometry(r, r, y1 - y0, segments), slot, M.T(x, (y0 + y1) / 2, z));
  }

  /** A cylinder along local z from z0 to z1 centred at (x, y). */
  cylinderZ(x: number, y: number, z0: number, z1: number, r: number, slot: string, segments = 12): void {
    if (Math.abs(z1 - z0) < 1e-3 || r <= 0) return;
    this.geometry(new THREE.CylinderGeometry(r, r, Math.abs(z1 - z0), segments), slot, M.mul(M.T(x, y, (z0 + z1) / 2), M.RX(Math.PI / 2)));
  }

  /** A cylinder along local x from x0 to x1 centred at (y, z). */
  cylinderX(y: number, z: number, x0: number, x1: number, r: number, slot: string, segments = 12): void {
    if (Math.abs(x1 - x0) < 1e-3 || r <= 0) return;
    this.geometry(new THREE.CylinderGeometry(r, r, Math.abs(x1 - x0), segments), slot, M.mul(M.T((x0 + x1) / 2, y, z), M.RZ(Math.PI / 2)));
  }

  sphere(x: number, y: number, z: number, r: number, slot: string): void {
    this.geometry(new THREE.SphereGeometry(r, 12, 8), slot, M.T(x, y, z));
  }

  /** Build the accumulated parts: one opaque mesh and one glass mesh (either may be null). */
  meshes(): { solid: THREE.Mesh | null; glass: THREE.Mesh | null } {
    const make = (glass: boolean): THREE.Mesh | null => {
      if (![...this.buckets.values()].some((b) => !!b.info.glass === glass && b.pos.length)) return null;
      const geo = new THREE.BufferGeometry();
      const pos: number[] = [];
      const nor: number[] = [];
      const mats: THREE.Material[] = [];
      const keys: (string | null)[] = [];
      const slots: string[] = [];
      for (const [slot, b] of this.buckets) {
        if (!!b.info.glass !== glass || !b.pos.length) continue;
        geo.addGroup(pos.length / 3, b.pos.length / 3, mats.length);
        mats.push(b.info.mat);
        keys.push(b.info.surface);
        slots.push(slot);
        for (const v of b.pos) pos.push(v);
        for (const v of b.nor) nor.push(v);
      }
      geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
      geo.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
      const mesh = new THREE.Mesh(geo, mats);
      mesh.userData.surfaces = keys;
      mesh.userData.slots = slots;
      return mesh;
    };
    return { solid: make(false), glass: make(true) };
  }
}

function area(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

function clean(poly: Vec2[]): Vec2[] {
  const out: Vec2[] = [];
  for (const p of poly) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(last.x - p.x, last.y - p.y) > 1e-5) out.push(p);
  }
  if (out.length > 1 && Math.hypot(out[0].x - out[out.length - 1].x, out[0].y - out[out.length - 1].y) <= 1e-5) out.pop();
  return out;
}
