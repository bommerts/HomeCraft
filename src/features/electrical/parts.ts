// A small model builder for library objects: parts are collected per
// material slot and merged into ONE mesh per slot, so a fixture made of
// dozens of pieces costs a handful of draw calls. Each mesh carries the
// material-painter key "<objectId>:<slot>" like the core ModelKit's parts.

import * as THREE from 'three';
import type { PlacedObject } from '../../core/model';
import type { ModelKit } from '../../core/registry';

export type V3 = [number, number, number];

/** A transform: translate to (x, y, z) after rotating by Euler angles (radians, XYZ). */
export function xf(x = 0, y = 0, z = 0, rx = 0, ry = 0, rz = 0): THREE.Matrix4 {
  return new THREE.Matrix4().compose(new THREE.Vector3(x, y, z), new THREE.Quaternion().setFromEuler(new THREE.Euler(rx, ry, rz)), new THREE.Vector3(1, 1, 1));
}

const UP = new THREE.Vector3(0, 1, 0);

export class Parts {
  private bySlot = new Map<string, THREE.BufferGeometry[]>();

  constructor(
    readonly o: PlacedObject,
    private kit: ModelKit,
  ) {}

  /** Slot of a glowing diffuser: lit unless the light is switched off. */
  get lens(): string {
    return this.o.props?.on === false ? 'lensOff' : 'lens';
  }

  /** Slot of a visible bulb: lit unless the light is switched off. */
  get bulb(): string {
    return this.o.props?.on === false ? 'bulbOff' : 'bulb';
  }

  /** Add a geometry (optionally transformed) to a slot. */
  add(slot: string, geo: THREE.BufferGeometry, m?: THREE.Matrix4): this {
    if (m) geo.applyMatrix4(m);
    let g = geo;
    if (geo.index) {
      g = geo.toNonIndexed();
      geo.dispose();
    }
    if (!g.getAttribute('normal')) g.computeVertexNormals();
    let list = this.bySlot.get(slot);
    if (!list) this.bySlot.set(slot, (list = []));
    list.push(g);
    return this;
  }

  /** A box centred at (x, y, z), optionally rotated about its centre. */
  box(slot: string, w: number, h: number, d: number, x: number, y: number, z: number, rot: V3 = [0, 0, 0]): this {
    return this.add(slot, new THREE.BoxGeometry(Math.max(w, 0.01), Math.max(h, 0.01), Math.max(d, 0.01)), xf(x, y, z, ...rot));
  }

  /** A cylinder (along Y unless rotated) centred at (x, y, z). */
  cyl(slot: string, rTop: number, rBottom: number, h: number, x: number, y: number, z: number, seg = 20, rot: V3 = [0, 0, 0], open = false): this {
    return this.add(slot, new THREE.CylinderGeometry(rTop, rBottom, Math.max(h, 0.01), seg, 1, open), xf(x, y, z, ...rot));
  }

  /** A disc facing +Z (wall devices) centred at (x, y, z). */
  disc(slot: string, r: number, t: number, x: number, y: number, z: number, seg = 20): this {
    return this.cyl(slot, r, r, t, x, y, z, seg, [Math.PI / 2, 0, 0]);
  }

  sphere(slot: string, r: number, x: number, y: number, z: number, ws = 16, hs = 10, stretchY = 1): this {
    const g = new THREE.SphereGeometry(r, ws, hs);
    if (stretchY !== 1) g.scale(1, stretchY, 1);
    return this.add(slot, g, xf(x, y, z));
  }

  /**
   * A surface of revolution about the vertical axis through (x, z). Profile
   * points are [radius, height]; listed bottom-to-top the surface faces
   * outward/down, listed top-to-bottom it faces inward (e.g. inside a shade).
   */
  lathe(slot: string, profile: [number, number][], seg = 28, x = 0, z = 0): this {
    const g = new THREE.LatheGeometry(profile.map(([r, y]) => new THREE.Vector2(Math.max(0, r), y)), seg);
    return this.add(slot, g, xf(x, 0, z));
  }

  torus(slot: string, R: number, r: number, x: number, y: number, z: number, rot: V3 = [Math.PI / 2, 0, 0], seg = 24): this {
    return this.add(slot, new THREE.TorusGeometry(R, r, 6, seg), xf(x, y, z, ...rot));
  }

  /** A round rod from a to b. */
  rod(slot: string, a: V3, b: V3, r: number, seg = 8): this {
    const A = new THREE.Vector3(...a);
    const B = new THREE.Vector3(...b);
    const dir = B.clone().sub(A);
    const len = dir.length();
    if (len < 1e-4) return this;
    const g = new THREE.CylinderGeometry(r, r, len, seg, 1, true);
    const q = new THREE.Quaternion().setFromUnitVectors(UP, dir.normalize());
    const m = new THREE.Matrix4().compose(A.clone().add(B).multiplyScalar(0.5), q, new THREE.Vector3(1, 1, 1));
    return this.add(slot, g, m);
  }

  /** Any geometry transformed by m. */
  geo(slot: string, g: THREE.BufferGeometry, m: THREE.Matrix4): this {
    return this.add(slot, g, m);
  }

  /** One merged mesh per slot. */
  build(): THREE.Group {
    const group = new THREE.Group();
    for (const [slot, geos] of this.bySlot) {
      const merged = mergeNonIndexed(geos);
      const mesh = new THREE.Mesh(merged, this.kit.mat(slot));
      mesh.userData.surface = `${this.o.id}:${slot}`;
      group.add(mesh);
    }
    this.bySlot.clear();
    return group;
  }
}

/** Concatenate non-indexed geometries (position + normal). */
export function mergeNonIndexed(geos: THREE.BufferGeometry[]): THREE.BufferGeometry {
  let count = 0;
  for (const g of geos) count += g.getAttribute('position').count;
  const pos = new Float32Array(count * 3);
  const nor = new Float32Array(count * 3);
  let off = 0;
  for (const g of geos) {
    const p = g.getAttribute('position') as THREE.BufferAttribute;
    const n = g.getAttribute('normal') as THREE.BufferAttribute;
    for (let i = 0; i < p.count; i++) {
      pos[(off + i) * 3] = p.getX(i);
      pos[(off + i) * 3 + 1] = p.getY(i);
      pos[(off + i) * 3 + 2] = p.getZ(i);
      nor[(off + i) * 3] = n.getX(i);
      nor[(off + i) * 3 + 1] = n.getY(i);
      nor[(off + i) * 3 + 2] = n.getZ(i);
    }
    off += p.count;
    g.dispose();
  }
  const out = new THREE.BufferGeometry();
  out.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  out.setAttribute('normal', new THREE.BufferAttribute(nor, 3));
  return out;
}
