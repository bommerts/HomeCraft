// Painted sections of wall sides in 3D. Where other walls tee into a wall,
// one side of it can look into several rooms; paint on one room's part of
// it (`<wallId>:<side>@<roomId>`, rooms/faces.ts: the Material Painter's
// Component, Object and Room modes, a room's Walls material) shows as a thin
// panel over that part of the face, under the wall's top (raked, or raised
// to a gable) and cut around its doors and windows, as wall material
// regions are drawn (walls/regions.ts). The panel is the section's surface,
// so the painter and the eyedropper read and paint it.

import * as THREE from 'three';
import type { PlanData, Wall } from '../../core/model';
import { registerBuilder3D, wallKinds, type Build3DContext } from '../../core/registry';
import { faceSpans, parseSection, type WallSection } from '../rooms/faces';
import { wallHooks, type WallProfilePoint } from '../walls/index';
import { wallFrame } from '../walls/pieces';
import { regionQuads, type RegionQuad } from '../walls/regions';

/** The panel stands this far proud of the face (inches), so the two never fight. */
const PROUD = 0.06;

/** The wall's top as heights above its floor, from the wall hooks (raked tops, gables), or null when flat. */
function topProfile(ctx: Build3DContext, w: Wall, elevation: number): WallProfilePoint[] | null {
  for (const h of wallHooks.topProfile) {
    try {
      const p = h(ctx, w);
      if (p && p.length) return [...p].sort((a, b) => a.s - b.s).map((q) => ({ s: q.s, y: q.y - elevation }));
    } catch (err) {
      console.error('Wall hook failed', err);
    }
  }
  return null;
}

/** Doors, windows and the other holes through a wall (wallHooks.cuts). */
function holesIn(plan: PlanData, w: Wall): PlanData['openings'] {
  const out = plan.openings.filter((o) => o.wallId === w.id);
  for (const h of wallHooks.cuts) {
    try {
      for (const c of h(plan, w)) out.push({ ...c, wallId: w.id, kind: 'opening' });
    } catch (err) {
      console.error('Wall cut hook failed', err);
    }
  }
  return out;
}

/** One-sided quads on the face, facing out (world inches; X = plan x, Z = plan y). */
function panelGeometry(w: Wall, side: 'left' | 'right', quads: RegionQuad[], elevation: number): THREE.BufferGeometry {
  const { u, n } = wallFrame(w);
  const sg = side === 'left' ? 1 : -1;
  const d = w.thickness / 2 + PROUD;
  const P = (s: number, y: number): THREE.Vector3 => new THREE.Vector3(w.a.x + u.x * s + n.x * sg * d, elevation + y, w.a.y + u.y * s + n.y * sg * d);
  const out = new THREE.Vector3(n.x * sg, 0, n.y * sg);
  const pos: number[] = [];
  const e1 = new THREE.Vector3();
  const e2 = new THREE.Vector3();
  const tri = (a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3): void => {
    e1.subVectors(b, a);
    e2.subVectors(c, a);
    for (const p of e1.cross(e2).dot(out) < 0 ? [a, c, b] : [a, b, c]) pos.push(p.x, p.y, p.z);
  };
  for (const q of quads) {
    const c = [P(q.sa, q.bottom), P(q.sb, q.bottom), P(q.sb, q.topB), P(q.sa, q.topA)];
    tri(c[0], c[1], c[2]);
    tri(c[0], c[2], c[3]);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.computeVertexNormals();
  return geo;
}

registerBuilder3D({
  id: 'wall-sections',
  order: 11,
  build(ctx) {
    const byWall = new Map<string, { key: string; section: WallSection }[]>();
    for (const key of Object.keys(ctx.plan.materials)) {
      const section = parseSection(key);
      if (!section) continue;
      const list = byWall.get(section.wallId);
      if (list) list.push({ key, section });
      else byWall.set(section.wallId, [{ key, section }]);
    }
    for (const [wallId, sections] of byWall) {
      const w = ctx.store.wall(wallId);
      const level = w && ctx.store.level(w.levelId);
      // Kinds with their own 3D (railings, dividers, foundations) have no face to paint.
      if (!w || !level || wallKinds.get(w.kind ?? 'wall')?.build3d) continue;
      const outline = ctx.store.outlines(level.id).get(w.id);
      if (!outline) continue;
      const holes = holesIn(ctx.plan, w);
      const profile = topProfile(ctx, w, level.elevation);
      for (const { key, section } of sections) {
        // The parts of the side looking into the section's room, joined across a T on the far side.
        const runs: [number, number][] = [];
        for (const sp of faceSpans(ctx.store, w, section.side)) {
          if ((sp.room?.id ?? null) !== section.roomId) continue;
          const last = runs[runs.length - 1];
          if (last && sp.f0 <= last[1] + 0.01) last[1] = sp.f1;
          else runs.push([sp.f0, sp.f1]);
        }
        const quads = runs.flatMap(([s0, s1]) => regionQuads(w, { id: key, wallId: w.id, side: section.side, s0, s1, y0: 0, y1: Infinity }, outline, holes, profile));
        if (!quads.length) continue;
        const mesh = new THREE.Mesh(panelGeometry(w, section.side, quads, level.elevation), ctx.mat(key, 'paint-white'));
        ctx.add(mesh, { layer: 'walls', ref: { type: 'wall', id: w.id }, levelId: level.id, surface: key });
      }
    }
  },
});
