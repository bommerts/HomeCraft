// three.js geometry for framing members: every member is a box (with plumb
// cuts where asked), merged into one non-indexed geometry per material group
// so a whole house is a few dozen draw calls.

import * as THREE from 'three';
import { LUMBER } from './lumber';
import { memberCorners, type Member, type V3 } from './members';

// Box faces as corner indices (bits: end b, +width, +depth), wound outward
// for a right-handed (axis, width, depth) frame.
const FACES: [number, number, number, number][] = [
  [0, 1, 3, 2], // end a
  [4, 6, 7, 5], // end b
  [0, 4, 5, 1], // -width
  [2, 3, 7, 6], // +width
  [0, 2, 6, 4], // -depth
  [1, 5, 7, 3], // +depth
];

/** Append one box's triangles (positions + flat normals) to the arrays. */
function pushBox(c: V3[], pos: number[], nor: number[]): void {
  // Find the box's centre to orient each face outward regardless of handedness.
  let cx = 0;
  let cy = 0;
  let cz = 0;
  for (const p of c) {
    cx += p.x / 8;
    cy += p.y / 8;
    cz += p.z / 8;
  }
  for (const f of FACES) {
    const [a, b, cc, d] = f.map((i) => c[i]);
    // Normal from the two diagonals.
    const ux = cc.x - a.x;
    const uy = cc.y - a.y;
    const uz = cc.z - a.z;
    const vx = d.x - b.x;
    const vy = d.y - b.y;
    const vz = d.z - b.z;
    let nx = uy * vz - uz * vy;
    let ny = uz * vx - ux * vz;
    let nz = ux * vy - uy * vx;
    const l = Math.hypot(nx, ny, nz) || 1;
    nx /= l;
    ny /= l;
    nz /= l;
    const fx = (a.x + b.x + cc.x + d.x) / 4 - cx;
    const fy = (a.y + b.y + cc.y + d.y) / 4 - cy;
    const fz = (a.z + b.z + cc.z + d.z) / 4 - cz;
    const outward = nx * fx + ny * fy + nz * fz >= 0;
    const quad = outward ? [a, b, cc, d] : [a, d, cc, b];
    if (!outward) {
      nx = -nx;
      ny = -ny;
      nz = -nz;
    }
    for (const i of [0, 1, 2, 0, 2, 3]) {
      const p = quad[i];
      pos.push(p.x, p.y, p.z);
      nor.push(nx, ny, nz);
    }
  }
}

/** I-joists: two flanges and a thin web instead of one solid box. */
function iJoistParts(m: Member): Member[] {
  const flange = 1.375;
  const web = 0.375;
  const dd = m.depthDir;
  const off = (s: number): V3 => ({ x: dd.x * s, y: dd.y * s, z: dd.z * s });
  const shift = (p: V3, s: number): V3 => ({ x: p.x + off(s).x, y: p.y + off(s).y, z: p.z + off(s).z });
  const h = m.depth / 2 - flange / 2;
  return [
    { ...m, a: shift(m.a, h), b: shift(m.b, h), depth: flange },
    { ...m, a: shift(m.a, -h), b: shift(m.b, -h), depth: flange },
    { ...m, width: web, depth: m.depth - 2 * flange + 0.02 },
  ];
}

/** The member an I-joist web part was cut from. */
const webOf = new WeakMap<Member, Member>();

/** The member each triangle of a merged framing geometry belongs to (for picking one member in 3D). */
export const triangleMembers = new WeakMap<THREE.BufferGeometry, Member[]>();

/** Geometry for a list of members; I-joist webs go to `webs` when given. */
export function membersGeometry(members: Member[], webs?: Member[]): THREE.BufferGeometry | null {
  const pos: number[] = [];
  const nor: number[] = [];
  const tris: Member[] = [];
  const box = (part: Member, of: Member): void => {
    pushBox(memberCorners(part), pos, nor);
    for (let i = 0; i < 12; i++) tris.push(webOf.get(of) ?? of);
  };
  for (const m of members) {
    if (LUMBER[m.size]?.iJoist && m.role !== 'blocking' && m.role !== 'rim-joist' && webs) {
      const [top, bottom, web] = iJoistParts(m);
      box(top, m);
      box(bottom, m);
      webOf.set(web, m);
      webs.push(web);
      continue;
    }
    box(m, m);
  }
  if (!pos.length) return null;
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
  triangleMembers.set(geo, tris);
  return geo;
}

const BOX_EDGES: [number, number][] = [
  [0, 1], [1, 3], [3, 2], [2, 0],
  [4, 5], [5, 7], [7, 6], [6, 4],
  [0, 4], [1, 5], [2, 6], [3, 7],
];

/** The twelve edges of every member's box, so neighbouring members read as separate pieces. */
export function membersEdges(members: Member[]): THREE.BufferGeometry | null {
  const pos: number[] = [];
  for (const m of members) {
    const c = memberCorners(m);
    for (const [i, j] of BOX_EDGES) pos.push(c[i].x, c[i].y, c[i].z, c[j].x, c[j].y, c[j].z);
  }
  if (!pos.length) return null;
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  return geo;
}

/** Line segments outlining polygons at a height (subfloor outlines). */
export function outlineGeometry(polys: { pts: { x: number; y: number }[]; y: number }[]): THREE.BufferGeometry | null {
  const pos: number[] = [];
  for (const { pts, y } of polys) {
    for (let i = 0; i < pts.length; i++) {
      const p = pts[i];
      const q = pts[(i + 1) % pts.length];
      pos.push(p.x, y, p.y, q.x, y, q.y);
    }
  }
  if (!pos.length) return null;
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  return geo;
}
