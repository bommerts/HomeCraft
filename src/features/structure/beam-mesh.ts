// 3D geometry for a beam: one box per ply of a built-up lumber beam (one box
// for a solid beam), with texture coordinates in inches that run the wood
// grain along the beam's length. The wood-grain textures draw their grain up
// the tile (along v), so v is the distance along the beam on every long face
// and u runs across it; each ply gets its own offset so the boards read as
// separate pieces of lumber.

import * as THREE from 'three';
import { add, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';

export interface BeamBox {
  a: Vec2;
  b: Vec2;
  width: number;
  /** Plies across the width (1 = a solid beam). */
  plies: number;
}

/**
 * The wood textures tile every 24-36" with a dozen or so growth rings; framing
 * lumber shows its grain lines a little under an inch apart, so the texture
 * is compressed across the grain.
 */
export const GRAIN_ACROSS = 2.5;

/** A small deterministic offset per ply (inches), so neighbouring boards don't share a grain pattern. */
const plyShift = (i: number): [number, number] => [((i * 7.3) % 11) + 0.6, ((i * 29.7) % 37) + 3.1];

/**
 * Geometry of a beam between absolute heights y0 (bottom) and y1 (top), in
 * world coordinates (X = plan x, Z = plan y), with position, normal and uv.
 */
export function beamGeometry(beam: BeamBox, y0: number, y1: number): THREE.BufferGeometry {
  const L = Math.hypot(beam.b.x - beam.a.x, beam.b.y - beam.a.y);
  const u = L > 1e-9 ? norm(sub(beam.b, beam.a)) : { x: 1, y: 0 };
  const n = perp(u);
  const plies = Math.max(1, Math.round(beam.plies));
  const pos: number[] = [];
  const nor: number[] = [];
  const uv: number[] = [];
  const P = (s: number, w: number, y: number): THREE.Vector3 => {
    const p = add(add(beam.a, scale(u, s)), scale(n, w));
    return new THREE.Vector3(p.x, y, p.y);
  };
  /** A quad (corners in order) facing `normal`, with uv per corner. */
  const quad = (c: THREE.Vector3[], t: [number, number][], normal: THREE.Vector3): void => {
    const e1 = c[1].clone().sub(c[0]);
    const e2 = c[2].clone().sub(c[0]);
    const flip = e1.cross(e2).dot(normal) < 0;
    const order = flip ? [0, 2, 1, 0, 3, 2] : [0, 1, 2, 0, 2, 3];
    for (const k of order) {
      pos.push(c[k].x, c[k].y, c[k].z);
      nor.push(normal.x, normal.y, normal.z);
      uv.push(t[k][0], t[k][1]);
    }
  };
  const side = new THREE.Vector3(n.x, 0, n.y);
  const along = new THREE.Vector3(u.x, 0, u.y);
  const up = new THREE.Vector3(0, 1, 0);
  const H = y1 - y0;
  for (let i = 0; i < plies; i++) {
    const w0 = -beam.width / 2 + (beam.width * i) / plies;
    const w1 = -beam.width / 2 + (beam.width * (i + 1)) / plies;
    const [du, dv] = plyShift(i);
    // Long faces: u across the face (height), v along the beam.
    const k = GRAIN_ACROSS;
    const ts: [number, number][] = [[du, dv], [du, dv + L], [du + H * k, dv + L], [du + H * k, dv]];
    if (i === plies - 1) quad([P(0, w1, y0), P(L, w1, y0), P(L, w1, y1), P(0, w1, y1)], ts, side);
    if (i === 0) quad([P(0, w0, y0), P(L, w0, y0), P(L, w0, y1), P(0, w0, y1)], ts, side.clone().negate());
    // Bottom and top: u across the ply, v along the beam.
    const tw: [number, number][] = [[du + w0 * k, dv], [du + w0 * k, dv + L], [du + w1 * k, dv + L], [du + w1 * k, dv]];
    quad([P(0, w0, y0), P(L, w0, y0), P(L, w1, y0), P(0, w1, y0)], tw, up.clone().negate());
    quad([P(0, w0, y1), P(L, w0, y1), P(L, w1, y1), P(0, w1, y1)], tw, up);
    // Ends (end grain): u across, v up.
    const te: [number, number][] = [[du + w0, y0], [du + w1, y0], [du + w1, y1], [du + w0, y1]];
    quad([P(0, w0, y0), P(0, w1, y0), P(0, w1, y1), P(0, w0, y1)], te, along.clone().negate());
    quad([P(L, w0, y0), P(L, w1, y0), P(L, w1, y1), P(L, w0, y1)], te, along);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  geo.computeBoundingBox();
  geo.computeBoundingSphere();
  return geo;
}
