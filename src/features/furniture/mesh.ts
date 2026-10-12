// 3D modelling helpers for library furniture. A `Model` collects parts per
// material slot (in the object's local inches: origin at the bottom centre,
// X across the width, Y up, front toward +Z) and merges every slot into one
// mesh, so a sofa is a handful of draw calls rather than dozens. Finished
// per-slot geometry is cached by item + size + options, so a scene rebuild
// only re-creates the objects that changed.

import * as THREE from 'three';
import { mergeGeometries, mergeVertices, toCreasedNormals } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { ModelKit, PlacedObject } from '../../core/registry';

export type V3 = readonly [number, number, number];
export type P2 = readonly [number, number];

/** Crease angle (radians) that shades the folds of pleated fabric (curtains, drapes) smoothly; prismXZ keeps the hem and top flat. */
export const FOLDS = 2.6;

export interface PartOpts {
  /** Rotation about the part's own centre in radians (applied Z, then X, then Y). */
  rx?: number;
  ry?: number;
  rz?: number;
}

// ---------------------------------------------------------------------------
// Primitive geometry

const roundedCache = new Map<string, THREE.BufferGeometry>();

/**
 * A box with rounded edges and corners (radius r, `seg` segments per
 * quarter round), centred at the origin. `puff` bulges each face outward by
 * up to that many inches at its centre (cushions, pillows, mattresses).
 */
export function roundedBoxGeometry(w: number, h: number, d: number, r: number, seg = 2, puff = 0): THREE.BufferGeometry {
  w = Math.max(w, 0.02);
  h = Math.max(h, 0.02);
  d = Math.max(d, 0.02);
  const half = [w / 2, h / 2, d / 2];
  r = Math.max(0, Math.min(r, half[0], half[1], half[2]));
  if (r < 0.01 && puff <= 0) return new THREE.BoxGeometry(w, h, d);
  const key = [w, h, d, r, puff].map((x) => x.toFixed(2)).join(',') + `|${seg}`;
  const hit = roundedCache.get(key);
  if (hit) return hit.clone();

  const inner = half.map((v) => Math.max(0, v - r));
  const flat = puff > 0 ? 4 : 1;
  const stops = (a: number): number[] => {
    const s: number[] = [];
    for (let k = seg; k >= 1; k--) s.push(-(inner[a] + r * Math.tan(((k / seg) * Math.PI) / 4)));
    for (let k = 0; k <= flat; k++) s.push(-inner[a] + (2 * inner[a] * k) / flat);
    for (let k = 1; k <= seg; k++) s.push(inner[a] + r * Math.tan(((k / seg) * Math.PI) / 4));
    return s;
  };
  const pos: number[] = [];
  const index: number[] = [];
  const p = [0, 0, 0];
  const q = [0, 0, 0];
  for (let k = 0; k < 3; k++) {
    const u = (k + 1) % 3;
    const v = (k + 2) % 3;
    const su = stops(u);
    const sv = stops(v);
    for (const sign of [1, -1]) {
      const base = pos.length / 3;
      for (let i = 0; i < su.length; i++) {
        for (let j = 0; j < sv.length; j++) {
          p[k] = sign * half[k];
          p[u] = su[i];
          p[v] = sv[j];
          for (let a = 0; a < 3; a++) q[a] = Math.max(-inner[a], Math.min(inner[a], p[a]));
          let nx = p[0] - q[0];
          let ny = p[1] - q[1];
          let nz = p[2] - q[2];
          const nl = Math.hypot(nx, ny, nz) || 1;
          nx /= nl;
          ny /= nl;
          nz /= nl;
          let push = r;
          if (puff > 0) {
            const fu = inner[u] > 1e-6 ? Math.max(0, 1 - (q[u] / inner[u]) ** 2) : 0;
            const fv = inner[v] > 1e-6 ? Math.max(0, 1 - (q[v] / inner[v]) ** 2) : 0;
            push += puff * fu * fv;
          }
          pos.push(q[0] + nx * push, q[1] + ny * push, q[2] + nz * push);
        }
      }
      const nv = sv.length;
      for (let i = 0; i < su.length - 1; i++) {
        for (let j = 0; j < nv - 1; j++) {
          const a = base + i * nv + j;
          const b = base + (i + 1) * nv + j;
          const c = base + (i + 1) * nv + j + 1;
          const dd = base + i * nv + j + 1;
          if (sign > 0) index.push(a, b, c, a, c, dd);
          else index.push(a, c, b, a, dd, c);
        }
      }
    }
  }
  let geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setIndex(index);
  geo = mergeVertices(geo, 1e-4);
  geo.computeVertexNormals();
  if (roundedCache.size > 400) roundedCache.clear();
  roundedCache.set(key, geo);
  return geo.clone();
}

/** A square-section frustum (tapered leg), centred at the origin, with flat faces. */
export function taperGeometry(wTop: number, dTop: number, wBot: number, dBot: number, h: number): THREE.BufferGeometry {
  const g = new THREE.BoxGeometry(1, 1, 1);
  const pos = g.getAttribute('position') as THREE.BufferAttribute;
  for (let i = 0; i < pos.count; i++) {
    const top = pos.getY(i) > 0;
    pos.setXYZ(i, pos.getX(i) * (top ? wTop : wBot), pos.getY(i) * h, pos.getZ(i) * (top ? dTop : dBot));
  }
  g.computeVertexNormals();
  return g;
}

/** A closed lathe ring: `outer` profile up, then back down `inner` (both [radius, y]). */
export function shellProfile(outer: P2[], thickness: number): P2[] {
  const inner = outer.map(([r, y]) => [Math.max(0.01, r - thickness), y] as P2).reverse();
  return [...outer, ...inner, outer[0]];
}

// ---------------------------------------------------------------------------
// Model

/** Prepare a part for merging: non-indexed, position + normal (+ uv). */
function prep(g: THREE.BufferGeometry, keepUv: boolean): THREE.BufferGeometry {
  if (!g.getAttribute('normal')) g.computeVertexNormals();
  let geo = g.index ? g.toNonIndexed() : g;
  if (geo !== g) g.dispose();
  for (const name of Object.keys(geo.attributes)) {
    if (name === 'position' || name === 'normal' || (keepUv && name === 'uv')) continue;
    geo.deleteAttribute(name);
  }
  if (keepUv && !geo.getAttribute('uv')) geo.setAttribute('uv', new THREE.Float32BufferAttribute(new Float32Array(geo.getAttribute('position').count * 2), 2));
  geo.morphAttributes = {};
  geo.clearGroups();
  return geo;
}

/**
 * Smooth the shading of an extrusion's side walls across edges sharper than
 * `crease` radians, keeping its caps (ExtrudeGeometry group 0) flat, so
 * fabric folds read as soft curves while the hem and top stay crisp.
 */
function smoothSides(g: THREE.BufferGeometry, crease: number): THREE.BufferGeometry {
  if (g.index || !g.groups.length) return toCreasedNormals(g, crease);
  const pos = g.getAttribute('position');
  const nrm = g.getAttribute('normal');
  const parts: THREE.BufferGeometry[] = [];
  for (const gr of g.groups) {
    const a = Math.max(0, gr.start);
    const b = Math.min(pos.count, gr.start + gr.count);
    if (b <= a) continue;
    let part = new THREE.BufferGeometry();
    part.setAttribute('position', new THREE.Float32BufferAttribute(Array.from(pos.array).slice(a * 3, b * 3), 3));
    if (gr.materialIndex === 0 && nrm) part.setAttribute('normal', new THREE.Float32BufferAttribute(Array.from(nrm.array).slice(a * 3, b * 3), 3));
    else part = toCreasedNormals(part, crease);
    parts.push(part);
  }
  const merged = parts.length ? mergeGeometries(parts, false) : null;
  for (const p of parts) p.dispose();
  return merged ?? g;
}

interface CachedModel {
  slots: [string, THREE.BufferGeometry, boolean][];
}
const modelCache = new Map<string, CachedModel>();

/** Forget cached models (tests). */
export function clearModelCache(): void {
  modelCache.clear();
}

export class Model {
  private parts = new Map<string, THREE.BufferGeometry[]>();
  private uvSlots = new Set<string>();
  private cur = new THREE.Matrix4();
  private stack: THREE.Matrix4[] = [];
  readonly W: number;
  readonly D: number;
  readonly H: number;

  constructor(
    readonly o: PlacedObject,
    readonly kit: ModelKit,
  ) {
    this.W = Math.max(o.width, 0.5);
    this.D = Math.max(o.depth, 0.5);
    this.H = Math.max(o.height, 0.5);
  }

  /** An item option from o.props, with a default. */
  prop<T extends string | number | boolean>(key: string, def: T): T {
    const v = this.o.props?.[key];
    return typeof v === typeof def ? (v as T) : def;
  }

  /** Run `fn` with parts placed relative to (x, y, z) and turned by ry (radians, about Y). */
  at(x: number, y: number, z: number, ry: number, fn: () => void): void {
    this.stack.push(this.cur.clone());
    this.cur.multiply(new THREE.Matrix4().makeTranslation(x, y, z)).multiply(new THREE.Matrix4().makeRotationY(ry));
    try {
      fn();
    } finally {
      this.cur = this.stack.pop()!;
    }
  }

  /** Add raw geometry (already in local inches) to a slot. */
  geo(slot: string, g: THREE.BufferGeometry, m?: THREE.Matrix4): this {
    const mat = m ? this.cur.clone().multiply(m) : this.cur;
    g.applyMatrix4(mat);
    let list = this.parts.get(slot);
    if (!list) this.parts.set(slot, (list = []));
    list.push(g);
    return this;
  }

  /**
   * Reshape every part added so far (e.g. taper a car body's corners). Normals
   * are recomputed, smooth across edges sharper than `crease` radians apart.
   */
  warp(fn: (v: THREE.Vector3) => void, crease = Math.PI / 5): this {
    const v = new THREE.Vector3();
    for (const [slot, list] of this.parts) {
      this.parts.set(
        slot,
        list.map((g) => {
          const pos = g.getAttribute('position') as THREE.BufferAttribute;
          for (let i = 0; i < pos.count; i++) {
            v.fromBufferAttribute(pos, i);
            fn(v);
            pos.setXYZ(i, v.x, v.y, v.z);
          }
          const out = toCreasedNormals(g, crease);
          if (out !== g) g.dispose();
          return out;
        }),
      );
    }
    return this;
  }

  /** Mark a slot as carrying its own UVs (in inches, e.g. artwork or a patterned rug). */
  keepUVs(slot: string): this {
    this.uvSlots.add(slot);
    return this;
  }

  private place(g: THREE.BufferGeometry, slot: string, cx: number, cy: number, cz: number, o?: PartOpts): this {
    const m = new THREE.Matrix4().makeTranslation(cx, cy, cz);
    if (o && (o.rx || o.ry || o.rz)) m.multiply(new THREE.Matrix4().makeRotationFromEuler(new THREE.Euler(o.rx ?? 0, o.ry ?? 0, o.rz ?? 0, 'YXZ')));
    return this.geo(slot, g, m);
  }

  /** A box with its bottom centre at (x, y, z). */
  box(slot: string, w: number, h: number, d: number, x: number, y: number, z: number, o?: PartOpts): this {
    if (w <= 0.001 || h <= 0.001 || d <= 0.001) return this;
    return this.place(new THREE.BoxGeometry(w, h, d), slot, x, y + h / 2, z, o);
  }

  /** A box between two corners (x0, y0, z0) .. (x1, y1, z1). */
  span(slot: string, x0: number, y0: number, z0: number, x1: number, y1: number, z1: number): this {
    return this.box(slot, Math.abs(x1 - x0), Math.abs(y1 - y0), Math.abs(z1 - z0), (x0 + x1) / 2, Math.min(y0, y1), (z0 + z1) / 2);
  }

  /** A rounded box with its bottom centre at (x, y, z). */
  rbox(slot: string, w: number, h: number, d: number, x: number, y: number, z: number, r: number, o?: PartOpts & { seg?: number; puff?: number }): this {
    if (w <= 0.001 || h <= 0.001 || d <= 0.001) return this;
    return this.place(roundedBoxGeometry(w, h, d, r, o?.seg ?? 2, o?.puff ?? 0), slot, x, y + h / 2, z, o);
  }

  /** A tapered square leg: top size wTop x dTop, bottom wBot x dBot, bottom centre at (x, y, z). */
  taper(slot: string, wTop: number, dTop: number, wBot: number, dBot: number, h: number, x: number, y: number, z: number, o?: PartOpts): this {
    if (h <= 0.001) return this;
    return this.place(taperGeometry(wTop, dTop, wBot, dBot, h), slot, x, y + h / 2, z, o);
  }

  /** A vertical cylinder / cone frustum with its bottom centre at (x, y, z). */
  cyl(slot: string, rTop: number, rBot: number, h: number, x: number, y: number, z: number, seg = 16, o?: PartOpts): this {
    if (h <= 0.001) return this;
    return this.place(new THREE.CylinderGeometry(rTop, rBot, h, seg, 1), slot, x, y + h / 2, z, o);
  }

  /** A sphere centred at (x, y, z), optionally scaled per axis. */
  sphere(slot: string, r: number, x: number, y: number, z: number, s: V3 = [1, 1, 1], seg = 14, o?: PartOpts): this {
    const g = new THREE.SphereGeometry(r, seg, Math.max(6, Math.round(seg * 0.6)));
    g.scale(s[0], s[1], s[2]);
    return this.place(g, slot, x, y, z, o);
  }

  /** A faceted blob (foliage) centred at (x, y, z). */
  blob(slot: string, r: number, x: number, y: number, z: number, s: V3 = [1, 1, 1], detail = 1, o?: PartOpts): this {
    const g = new THREE.IcosahedronGeometry(r, detail);
    g.scale(s[0], s[1], s[2]);
    return this.place(g, slot, x, y, z, o);
  }

  /** Lathe a [radius, height] profile about a vertical axis through (x, y, z). */
  lathe(slot: string, profile: P2[], x: number, y: number, z: number, seg = 24, o?: PartOpts): this {
    const g = new THREE.LatheGeometry(
      profile.map(([r, h]) => new THREE.Vector2(Math.max(0, r), h)),
      seg,
    );
    return this.place(g, slot, x, y, z, o);
  }

  /** A flat ring in the XZ plane (torus) centred at (x, y, z). */
  torus(slot: string, R: number, r: number, x: number, y: number, z: number, seg = 24, tube = 6, arc = Math.PI * 2, o?: PartOpts): this {
    const g = new THREE.TorusGeometry(R, r, tube, seg, arc);
    g.rotateX(Math.PI / 2);
    return this.place(g, slot, x, y, z, o);
  }

  /** A round rod from a to b. */
  rod(slot: string, a: V3, b: V3, r: number, seg = 8, rb = r): this {
    const len = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    if (len < 0.001) return this;
    const g = new THREE.CylinderGeometry(rb, r, len, seg, 1);
    return this.geo(slot, g, along(a, b));
  }

  /** A rectangular bar from a to b, w wide (toward `side`) and t thick. */
  beam(slot: string, a: V3, b: V3, w: number, t: number, side: V3 = [1, 0, 0]): this {
    const len = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    if (len < 0.001) return this;
    return this.geo(slot, new THREE.BoxGeometry(w, len, t), along(a, b, side));
  }

  /**
   * Extrude a plan outline ([x, z] points) between heights y0 and y1.
   * `crease` (radians) smooths the shading across side faces that meet at a
   * smaller angle, e.g. the folds of a pleated drape; 0 keeps every face flat.
   */
  prismXZ(slot: string, outline: P2[], y0: number, y1: number, bevel = 0, crease = 0): this {
    if (y1 - y0 <= 0.001 || outline.length < 3) return this;
    const shape = new THREE.Shape(outline.map(([x, z]) => new THREE.Vector2(x, -z)));
    const bt = Math.min(bevel, (y1 - y0) / 2 - 0.001);
    let g: THREE.BufferGeometry = new THREE.ExtrudeGeometry(shape, {
      depth: y1 - y0 - 2 * Math.max(bt, 0),
      bevelEnabled: bt > 0,
      bevelThickness: Math.max(bt, 0),
      bevelSize: Math.max(bt, 0),
      bevelOffset: -Math.max(bt, 0),
      bevelSegments: 2,
      curveSegments: 8,
    });
    if (crease > 0) {
      const smooth = smoothSides(g, crease);
      if (smooth !== g) g.dispose();
      g = smooth;
    }
    g.rotateX(-Math.PI / 2);
    g.translate(0, y0 + Math.max(bt, 0), 0);
    return this.geo(slot, g);
  }

  /** Extrude a side profile ([z, y] points) across the width from x0 to x1. */
  extrudeX(slot: string, profile: P2[], x0: number, x1: number, bevel = 0): this {
    if (x1 - x0 <= 0.001 || profile.length < 3) return this;
    const shape = new THREE.Shape(profile.map(([z, y]) => new THREE.Vector2(-z, y)));
    const bt = Math.min(bevel, (x1 - x0) / 2 - 0.001);
    const g = new THREE.ExtrudeGeometry(shape, {
      depth: x1 - x0 - 2 * Math.max(bt, 0),
      bevelEnabled: bt > 0,
      bevelThickness: Math.max(bt, 0),
      bevelSize: Math.max(bt, 0),
      bevelOffset: -Math.max(bt, 0),
      bevelSegments: 3,
      curveSegments: 10,
    });
    g.rotateY(Math.PI / 2);
    g.translate(x0 + Math.max(bt, 0), 0, 0);
    return this.geo(slot, g);
  }

  /** Merge every slot into one mesh each. `fit` scales the result to exactly W x H x D. */
  build(opts: { fit?: boolean } = {}): THREE.Group {
    const slots: [string, THREE.BufferGeometry, boolean][] = [];
    for (const [slot, list] of this.parts) {
      const keep = this.uvSlots.has(slot);
      const ready = list.map((g) => prep(g, keep));
      const merged = ready.length === 1 ? ready[0] : mergeGeometries(ready, false);
      if (ready.length > 1) for (const g of ready) g.dispose();
      if (merged) slots.push([slot, merged, keep]);
    }
    // Feet rest on the floor: splayed legs, tilted posts and puffed bottoms that
    // dip a fraction below y = 0 are flattened onto it.
    for (const [, g] of slots) {
      const pos = g.getAttribute('position') as THREE.BufferAttribute;
      for (let i = 0; i < pos.count; i++) {
        const y = pos.getY(i);
        if (y < 0 && y > -1.5) pos.setY(i, 0);
      }
    }
    if (opts.fit && slots.length) {
      const box = new THREE.Box3();
      for (const [, g] of slots) {
        g.computeBoundingBox();
        box.union(g.boundingBox!);
      }
      const size = box.getSize(new THREE.Vector3());
      const sx = size.x > 1e-6 ? this.W / size.x : 1;
      const sy = size.y > 1e-6 ? this.H / size.y : 1;
      const sz = size.z > 1e-6 ? this.D / size.z : 1;
      const cx = (box.min.x + box.max.x) / 2;
      const cz = (box.min.z + box.max.z) / 2;
      for (const [, g] of slots) {
        g.translate(-cx, -box.min.y, -cz);
        g.scale(sx, sy, sz);
      }
    }
    return this.meshes(slots);
  }

  /** Meshes for finished slot geometry (each mesh gets its own geometry copy). */
  meshes(slots: [string, THREE.BufferGeometry, boolean][], copy = false): THREE.Group {
    const group = new THREE.Group();
    for (const [slot, geo, keep] of slots) {
      const mesh = new THREE.Mesh(copy ? geo.clone() : geo, this.kit.mat(slot));
      mesh.userData.surface = `${this.o.id}:${slot}`;
      if (keep) mesh.userData.keepUVs = true;
      mesh.name = slot;
      group.add(mesh);
    }
    return group;
  }

  /** Build through the model cache: `make` runs only for a new item / size / option combination. */
  static cached(o: PlacedObject, kit: ModelKit, make: (m: Model) => void, opts: { fit?: boolean } = {}): THREE.Object3D {
    const key = `${o.catalogId}|${o.width.toFixed(3)}|${o.depth.toFixed(3)}|${o.height.toFixed(3)}|${JSON.stringify(o.props ?? {})}`;
    const m = new Model(o, kit);
    const hit = modelCache.get(key);
    if (hit) {
      modelCache.delete(key);
      modelCache.set(key, hit);
      return m.meshes(hit.slots, true);
    }
    make(m);
    const group = m.build(opts);
    const slots: [string, THREE.BufferGeometry, boolean][] = group.children.map((c) => {
      const mesh = c as THREE.Mesh;
      return [mesh.name, mesh.geometry.clone(), !!mesh.userData.keepUVs];
    });
    modelCache.set(key, { slots });
    while (modelCache.size > 300) {
      const first = modelCache.keys().next().value as string;
      for (const [, g] of modelCache.get(first)!.slots) g.dispose();
      modelCache.delete(first);
    }
    return group;
  }
}

/** A matrix taking a unit Y-axis part centred at the origin onto the segment a..b. */
function along(a: V3, b: V3, side: V3 = [1, 0, 0]): THREE.Matrix4 {
  const A = new THREE.Vector3(...a);
  const B = new THREE.Vector3(...b);
  const dir = B.clone().sub(A).normalize();
  let x = new THREE.Vector3(...side);
  x.sub(dir.clone().multiplyScalar(x.dot(dir)));
  if (x.lengthSq() < 1e-8) {
    x = new THREE.Vector3(0, 0, 1);
    x.sub(dir.clone().multiplyScalar(x.dot(dir)));
    if (x.lengthSq() < 1e-8) x = new THREE.Vector3(1, 0, 0);
  }
  x.normalize();
  const z = new THREE.Vector3().crossVectors(x, dir).normalize();
  const m = new THREE.Matrix4().makeBasis(x, dir, z);
  m.setPosition(A.add(B).multiplyScalar(0.5));
  return m;
}

/** Deterministic pseudo-random numbers (plants, books). */
export function rng(seed: number): () => number {
  let s = Math.max(1, Math.floor(Math.abs(seed)) % 2147483647);
  return () => {
    s = (s * 16807) % 2147483647;
    return (s - 1) / 2147483646;
  };
}

export const clamp = (v: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, v));
