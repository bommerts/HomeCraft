// 3D Studio (.3ds) writer (File > Export > 3D Model, as in Chief): a binary
// chunk file with one triangle mesh object per exported mesh (split into
// pieces of at most 65,535 vertices and faces, the format's limit), coloured
// materials, and smoothing groups so curved surfaces stay smooth. Meshes come
// in world coordinates, Z up.

import * as THREE from 'three';
import { MaterialNamer } from './mesh-writers';

class Out {
  private parts: Uint8Array[] = [];
  private len = 0;
  push(b: Uint8Array): void {
    this.parts.push(b);
    this.len += b.length;
  }
  get length(): number {
    return this.len;
  }
  bytes(): Uint8Array {
    const out = new Uint8Array(this.len);
    let o = 0;
    for (const p of this.parts) {
      out.set(p, o);
      o += p.length;
    }
    return out;
  }
}

function u16(n: number): Uint8Array {
  const b = new Uint8Array(2);
  new DataView(b.buffer).setUint16(0, n, true);
  return b;
}
function u32(n: number): Uint8Array {
  const b = new Uint8Array(4);
  new DataView(b.buffer).setUint32(0, n, true);
  return b;
}
function f32s(list: ArrayLike<number>): Uint8Array {
  const b = new Uint8Array(list.length * 4);
  const v = new DataView(b.buffer);
  for (let i = 0; i < list.length; i++) v.setFloat32(i * 4, list[i], true);
  return b;
}
function cstr(s: string): Uint8Array {
  const out = new Uint8Array(s.length + 1);
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    out[i] = c < 128 ? c : 95;
  }
  return out;
}

/** A chunk: id, total length (6-byte header included), payload. */
function chunk(id: number, ...payload: Uint8Array[]): Uint8Array {
  const o = new Out();
  for (const p of payload) o.push(p);
  const body = o.bytes();
  const head = new Uint8Array(6);
  const v = new DataView(head.buffer);
  v.setUint16(0, id, true);
  v.setUint32(2, body.length + 6, true);
  const out = new Uint8Array(body.length + 6);
  out.set(head);
  out.set(body, 6);
  return out;
}

const rgb24 = (c: [number, number, number]): Uint8Array => chunk(0x0011, new Uint8Array(c.map((x) => Math.round(Math.max(0, Math.min(1, x)) * 255))));

/** Names at most `max` characters, unique (3DS readers truncate longer ones). */
function shortNamer(max: number): (s: string) => string {
  const used = new Set<string>();
  return (s) => {
    const base = (s.replace(/[^A-Za-z0-9_]+/g, '_').replace(/^_+|_+$/g, '') || 'obj').slice(0, max);
    let name = base;
    for (let i = 2; used.has(name.toLowerCase()); i++) {
      const suffix = String(i);
      name = base.slice(0, max - suffix.length) + suffix;
    }
    used.add(name.toLowerCase());
    return name;
  };
}

const MAX = 65535;

export function write3ds(meshes: THREE.Mesh[], opts: { name?: string } = {}): Uint8Array {
  void opts;
  const namer = new MaterialNamer();
  const matName = shortNamer(16);
  const matNames = new Map<string, string>();
  const objName = shortNamer(10);
  const objects: Uint8Array[] = [];

  for (const mesh of meshes) {
    const geo = mesh.geometry as THREE.BufferGeometry;
    const pos = geo.getAttribute('position');
    if (!pos) continue;
    const index = geo.getIndex();
    const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    const total = index ? index.count : pos.count;
    const groups = geo.groups.length && Array.isArray(mesh.material) ? geo.groups : [{ start: 0, count: total, materialIndex: 0 }];
    // Triangles with their material name.
    const tris: { a: number; b: number; c: number; m: string }[] = [];
    for (const g of groups) {
      const mat = mats[g.materialIndex ?? 0] ?? mats[0];
      if (!mat) continue;
      const info = namer.info(mat);
      let mn = matNames.get(info.name);
      if (!mn) matNames.set(info.name, (mn = matName(info.name)));
      const end = Math.min(total, g.start + g.count);
      for (let i = g.start; i + 2 < end; i += 3) {
        tris.push({ a: index ? index.getX(i) : i, b: index ? index.getX(i + 1) : i + 1, c: index ? index.getX(i + 2) : i + 2, m: mn });
      }
    }
    // Pieces within the 16-bit limits.
    let t = 0;
    while (t < tris.length) {
      const map = new Map<number, number>();
      const faces: number[] = [];
      const faceMat: string[] = [];
      while (t < tris.length && faces.length / 3 < MAX) {
        const tri = tris[t];
        const fresh = [tri.a, tri.b, tri.c].filter((v) => !map.has(v)).length;
        if (map.size + fresh > MAX) break;
        for (const v of [tri.a, tri.b, tri.c]) {
          let id = map.get(v);
          if (id === undefined) map.set(v, (id = map.size));
          faces.push(id);
        }
        faceMat.push(tri.m);
        t++;
      }
      if (!faces.length) break;
      const verts = new Float32Array(map.size * 3);
      for (const [v, id] of map) {
        verts[id * 3] = pos.getX(v);
        verts[id * 3 + 1] = pos.getY(v);
        verts[id * 3 + 2] = pos.getZ(v);
      }
      const nf = faces.length / 3;
      const faceBytes = new Uint8Array(2 + nf * 8);
      const fv = new DataView(faceBytes.buffer);
      fv.setUint16(0, nf, true);
      for (let f = 0; f < nf; f++) {
        fv.setUint16(2 + f * 8, faces[f * 3], true);
        fv.setUint16(4 + f * 8, faces[f * 3 + 1], true);
        fv.setUint16(6 + f * 8, faces[f * 3 + 2], true);
        fv.setUint16(8 + f * 8, 7, true); // edges AB, BC, CA visible
      }
      // Material groups.
      const byMat = new Map<string, number[]>();
      faceMat.forEach((m, f) => {
        const l = byMat.get(m);
        if (l) l.push(f);
        else byMat.set(m, [f]);
      });
      const matGroups = [...byMat].map(([m, list]) => {
        const b = new Uint8Array(2 + list.length * 2);
        const v = new DataView(b.buffer);
        v.setUint16(0, list.length, true);
        list.forEach((f, i) => v.setUint16(2 + i * 2, f, true));
        return chunk(0x4130, cstr(m), b);
      });
      // One smoothing group: shared vertices are smooth, split ones stay creased.
      const smooth = new Uint8Array(nf * 4);
      const sv = new DataView(smooth.buffer);
      for (let f = 0; f < nf; f++) sv.setUint32(f * 4, 1, true);
      const points = chunk(0x4110, u16(map.size), f32s(verts));
      const matrix = chunk(0x4160, f32s([1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]));
      const faceChunk = chunk(0x4120, faceBytes, ...matGroups, chunk(0x4150, smooth));
      objects.push(chunk(0x4000, cstr(objName(mesh.name || 'obj')), chunk(0x4100, points, matrix, faceChunk)));
    }
  }

  const materials = namer.all().map((m) => {
    const name = matNames.get(m.name);
    if (!name) return new Uint8Array(0);
    const spec: [number, number, number] = [0.1, 0.1, 0.1];
    const parts = [chunk(0xa000, cstr(name)), chunk(0xa010, rgb24(m.color.map((c) => c * 0.2) as [number, number, number])), chunk(0xa020, rgb24(m.color)), chunk(0xa030, rgb24(spec))];
    // Transparency as an integer percentage.
    parts.push(chunk(0xa050, chunk(0x0030, u16(Math.round((1 - m.opacity) * 100)))));
    parts.push(chunk(0xa081, new Uint8Array(0))); // two-sided
    return chunk(0xafff, ...parts);
  });

  const edit = chunk(0x3d3d, chunk(0x3d3e, u32(3)), ...materials, chunk(0x0100, f32s([1])), ...objects);
  return chunk(0x4d4d, chunk(0x0002, u32(3)), edit);
}
