// A small geometry collector for cabinet models: parts are added per material
// slot in the current local frame and merged into one mesh per slot, so a
// cabinet is a handful of draw calls however many doors, rails and pulls it has.

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';

interface Bucket {
  pos: number[];
  nrm: number[];
}

const tmpV = new THREE.Vector3();
const tmpN = new THREE.Vector3();
const E1 = new THREE.Vector3();
const E2 = new THREE.Vector3();
const N = new THREE.Vector3();

export class Parts {
  private buckets = new Map<string, Bucket>();
  private m = new THREE.Matrix4();
  private nm = new THREE.Matrix3();
  private identity = true;

  /** Run `fn` with an extra transform applied on top of the current one. */
  withFrame(m: THREE.Matrix4, fn: () => void): void {
    const savedM = this.m.clone();
    const savedId = this.identity;
    this.m = savedM.clone().multiply(m);
    this.nm.getNormalMatrix(this.m);
    this.identity = false;
    try {
      fn();
    } finally {
      this.m = savedM;
      this.nm.getNormalMatrix(this.m);
      this.identity = savedId;
    }
  }

  private bucket(slot: string): Bucket {
    let b = this.buckets.get(slot);
    if (!b) this.buckets.set(slot, (b = { pos: [], nrm: [] }));
    return b;
  }

  private push(b: Bucket, p: THREE.Vector3, n: THREE.Vector3): void {
    tmpV.copy(p);
    tmpN.copy(n);
    if (!this.identity) {
      tmpV.applyMatrix4(this.m);
      tmpN.applyMatrix3(this.nm).normalize();
    }
    b.pos.push(tmpV.x, tmpV.y, tmpV.z);
    b.nrm.push(tmpN.x, tmpN.y, tmpN.z);
  }

  /** One flat triangle facing `want` (winding is fixed up). */
  tri(slot: string, a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, want?: THREE.Vector3): void {
    E1.subVectors(b, a);
    E2.subVectors(c, a);
    N.crossVectors(E1, E2);
    if (N.lengthSq() < 1e-14) return;
    N.normalize();
    const bk = this.bucket(slot);
    if (want && N.dot(want) < 0) {
      N.negate();
      this.push(bk, a, N);
      this.push(bk, c, N);
      this.push(bk, b, N);
      return;
    }
    this.push(bk, a, N);
    this.push(bk, b, N);
    this.push(bk, c, N);
  }

  /** A flat quad (a, b, c, d around its edge) facing `want`. */
  quad(slot: string, a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, d: THREE.Vector3, want: THREE.Vector3): void {
    this.tri(slot, a, b, c, want);
    this.tri(slot, a, c, d, want);
  }

  /** An axis-aligned box in the current frame. */
  box(slot: string, x0: number, x1: number, y0: number, y1: number, z0: number, z1: number): void {
    if (x1 - x0 < 1e-4 || y1 - y0 < 1e-4 || z1 - z0 < 1e-4) return;
    const P = (x: number, y: number, z: number): THREE.Vector3 => new THREE.Vector3(x, y, z);
    const W = (x: number, y: number, z: number): THREE.Vector3 => new THREE.Vector3(x, y, z);
    this.quad(slot, P(x1, y0, z0), P(x1, y1, z0), P(x1, y1, z1), P(x1, y0, z1), W(1, 0, 0));
    this.quad(slot, P(x0, y0, z0), P(x0, y0, z1), P(x0, y1, z1), P(x0, y1, z0), W(-1, 0, 0));
    this.quad(slot, P(x0, y1, z0), P(x0, y1, z1), P(x1, y1, z1), P(x1, y1, z0), W(0, 1, 0));
    this.quad(slot, P(x0, y0, z0), P(x1, y0, z0), P(x1, y0, z1), P(x0, y0, z1), W(0, -1, 0));
    this.quad(slot, P(x0, y0, z1), P(x1, y0, z1), P(x1, y1, z1), P(x0, y1, z1), W(0, 0, 1));
    this.quad(slot, P(x0, y0, z0), P(x0, y1, z0), P(x1, y1, z0), P(x1, y0, z0), W(0, 0, -1));
  }

  /**
   * A frustum between two axis-aligned rectangles in planes z = za (base) and
   * z = zb (top), e.g. the raised field of a door panel. The base is open.
   */
  frustum(slot: string, a: [number, number, number, number], za: number, b: [number, number, number, number], zb: number): void {
    const [ax0, ax1, ay0, ay1] = a;
    const [bx0, bx1, by0, by1] = b;
    const V = (x: number, y: number, z: number): THREE.Vector3 => new THREE.Vector3(x, y, z);
    const out = zb > za ? 1 : -1;
    this.quad(slot, V(bx0, by0, zb), V(bx1, by0, zb), V(bx1, by1, zb), V(bx0, by1, zb), V(0, 0, out));
    this.quad(slot, V(ax0, ay0, za), V(ax1, ay0, za), V(bx1, by0, zb), V(bx0, by0, zb), V(0, -1, out * 0.3));
    this.quad(slot, V(ax0, ay1, za), V(bx0, by1, zb), V(bx1, by1, zb), V(ax1, ay1, za), V(0, 1, out * 0.3));
    this.quad(slot, V(ax0, ay0, za), V(bx0, by0, zb), V(bx0, by1, zb), V(ax0, ay1, za), V(-1, 0, out * 0.3));
    this.quad(slot, V(ax1, ay0, za), V(ax1, ay1, za), V(bx1, by1, zb), V(bx1, by0, zb), V(1, 0, out * 0.3));
  }

  /**
   * The four sloped faces of a recess: from the rectangle `r` in the plane
   * z = zTop inward by `inset` down to z = zBottom (a bevelled inner edge of a
   * door frame), each facing into the recess and out of the face.
   */
  recess(slot: string, r: [number, number, number, number], zTop: number, inset: number, zBottom: number): void {
    const [x0, x1, y0, y1] = r;
    if (x1 - x0 <= 2 * inset || y1 - y0 <= 2 * inset) return;
    const V = (x: number, y: number, z: number): THREE.Vector3 => new THREE.Vector3(x, y, z);
    const a0 = x0 + inset;
    const a1 = x1 - inset;
    const b0 = y0 + inset;
    const b1 = y1 - inset;
    // Top edge faces down and out, bottom edge up and out, sides inward and out.
    this.quad(slot, V(x0, y1, zTop), V(x1, y1, zTop), V(a1, b1, zBottom), V(a0, b1, zBottom), V(0, -1, 1));
    this.quad(slot, V(x0, y0, zTop), V(a0, b0, zBottom), V(a1, b0, zBottom), V(x1, y0, zTop), V(0, 1, 1));
    this.quad(slot, V(x0, y0, zTop), V(x0, y1, zTop), V(a0, b1, zBottom), V(a0, b0, zBottom), V(1, 0, 1));
    this.quad(slot, V(x1, y0, zTop), V(a1, b0, zBottom), V(a1, b1, zBottom), V(x1, y1, zTop), V(-1, 0, 1));
  }

  /** Add a three.js geometry (any kind) in the current frame. */
  geometry(slot: string, geo: THREE.BufferGeometry): void {
    const g = geo.index ? geo.toNonIndexed() : geo;
    if (!g.getAttribute('normal')) g.computeVertexNormals();
    const pos = g.getAttribute('position');
    const nrm = g.getAttribute('normal');
    const bk = this.bucket(slot);
    const p = new THREE.Vector3();
    const n = new THREE.Vector3();
    for (let i = 0; i < pos.count; i++) {
      p.fromBufferAttribute(pos, i);
      n.fromBufferAttribute(nrm, i);
      this.push(bk, p, n);
    }
    if (g !== geo) g.dispose();
    geo.dispose();
  }

  /** A vertical prism of a plan polygon (local x, z = plan y) between heights y0..y1, with caps. */
  prism(slot: string, poly: Vec2[], y0: number, y1: number, holes: Vec2[][] = []): void {
    if (poly.length < 3 || y1 - y0 < 1e-4) return;
    const shape = new THREE.Shape(poly.map((p) => new THREE.Vector2(p.x, -p.y)));
    for (const h of holes) if (h.length >= 3) shape.holes.push(new THREE.Path(h.map((p) => new THREE.Vector2(p.x, -p.y))));
    const geo = new THREE.ExtrudeGeometry(shape, { depth: y1 - y0, bevelEnabled: false, curveSegments: 4 });
    geo.rotateX(-Math.PI / 2);
    geo.translate(0, y0, 0);
    this.geometry(slot, geo);
  }

  /** Triangles collected so far (all slots). */
  get triangles(): number {
    let n = 0;
    for (const b of this.buckets.values()) n += b.pos.length / 9;
    return n;
  }

  slots(): string[] {
    return [...this.buckets.keys()].filter((k) => this.buckets.get(k)!.pos.length > 0);
  }

  /** Axis-aligned bounds of everything collected (in the root frame). */
  bounds(): THREE.Box3 {
    const box = new THREE.Box3();
    const v = new THREE.Vector3();
    for (const b of this.buckets.values()) {
      for (let i = 0; i < b.pos.length; i += 3) box.expandByPoint(v.set(b.pos[i], b.pos[i + 1], b.pos[i + 2]));
    }
    return box;
  }

  /** One mesh per slot; `surface(slot)` names its material-painter key. */
  build(mat: (slot: string) => THREE.Material, surface: (slot: string) => string | null): THREE.Group {
    const g = new THREE.Group();
    for (const [slot, b] of this.buckets) {
      if (!b.pos.length) continue;
      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.Float32BufferAttribute(b.pos, 3));
      geo.setAttribute('normal', new THREE.Float32BufferAttribute(b.nrm, 3));
      geo.computeBoundingSphere();
      const mesh = new THREE.Mesh(geo, mat(slot));
      const key = surface(slot);
      if (key) mesh.userData.surface = key;
      mesh.name = slot;
      g.add(mesh);
    }
    return g;
  }
}

/** The matrix of a face frame: origin at plan point a (height 0), X along a->b, Y up, Z out of the face. */
export function faceMatrix(a: Vec2, b: Vec2): THREE.Matrix4 {
  const L = Math.hypot(b.x - a.x, b.y - a.y) || 1;
  const ux = (b.x - a.x) / L;
  const uy = (b.y - a.y) / L;
  const m = new THREE.Matrix4();
  m.makeBasis(new THREE.Vector3(ux, 0, uy), new THREE.Vector3(0, 1, 0), new THREE.Vector3(-uy, 0, ux));
  m.setPosition(a.x, 0, a.y);
  return m;
}
