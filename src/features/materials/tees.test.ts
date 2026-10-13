// Whole walls at T-junctions: the Material Painter paints the same wall
// faces for a plan whose walls are split where other walls tee into them and
// for the same plan with those walls whole (core/tee-fixtures.ts). Chief:
// Component, Object and Room modes "only paint the section of the wall that
// defines the room" clicked; a whole wall gets a section key for that part
// of its side, drawn over the face in 3D (wall-sections.ts).

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { buildScene } from '../../core/build3d';
import '../../core/materials';
import '../walls/index';
import '../rooms/index';
import '../openings/index';
import './wall-sections';
import { add, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { emptyPlan, type PlanData, type PlanStore, type Wall } from '../../core/model';
import { registerMaterial, wallKinds } from '../../core/registry';
import { addSplitWall, bothForms, ellPlan, FIXTURES, garagePlan, joinSegments, segKey, sortedKeys } from '../../core/tee-fixtures';
import { faceSpans, paintedFace, parseSection, shownFaceKey } from '../rooms/faces';
import { applyPaint, roomAlongSide, scopeSurfaces, wallFaceAt, wallFaceOf, type Scope, type SurfaceIndex } from './painter-core';

registerMaterial({ id: 'paint-sage', name: 'Sage Green', category: 'Paint', color: '#9caf88' });

/** Where wall faces show a material (each part of a side shows its room's section, else the side's paint), joined. */
function painted(s: PlanStore, material: string): string[] {
  const segs: { a: Vec2; b: Vec2 }[] = [];
  for (const level of s.data.levels) {
    for (const w of s.wallsOn(level.id)) {
      const u = norm(sub(w.b, w.a));
      for (const side of ['left', 'right'] as const) {
        const off = scale(perp(u), (side === 'left' ? 1 : -1) * (w.thickness / 2));
        for (const sp of faceSpans(s, w, side)) {
          if (paintedFace(s.data, w.id, side, sp.room?.id ?? null) === material) segs.push({ a: add(add(w.a, scale(u, sp.f0)), off), b: add(add(w.a, scale(u, sp.f1)), off) });
        }
      }
    }
  }
  return sortedKeys(joinSegments(segs));
}

/**
 * Points just off every face of every stretch of the plan's standard walls
 * (the same in both forms); `rooms`: faces looking into a room only,
 * `outside`: faces looking into none.
 */
function clickPoints(s: PlanStore, faces: 'all' | 'rooms' | 'outside' = 'all'): { levelId: string; p: Vec2 }[] {
  const out: { levelId: string; p: Vec2 }[] = [];
  for (const level of s.data.levels) {
    for (const w of s.wallsOn(level.id)) {
      if (wallKinds.get(w.kind ?? 'wall')?.build3d) continue;
      const n = perp(norm(sub(w.b, w.a)));
      for (const st of s.wallStretches(level.id).get(w.id) ?? []) {
        const mid = scale(add(st.a, st.b), 0.5);
        for (const sg of [1, -1]) {
          const room = sg === 1 ? st.left : st.right;
          if (faces === 'all' || (faces === 'rooms') === !!room) out.push({ levelId: level.id, p: add(mid, scale(n, sg * (w.thickness / 2 + 1))) });
        }
      }
    }
  }
  return out;
}

/** The surfaces a click on a wall face at p, as the plan's painter makes it, paints in a scope; and the wall clicked. */
function keysAt(s: PlanStore, levelId: string, p: Vec2, scope: Scope, match: boolean): { wall: Wall; keys: string[] } {
  const walls = s.wallsOn(levelId).filter((w) => !wallKinds.get(w.kind ?? 'wall')?.build3d);
  const face = wallFaceAt(walls, p, 2)!;
  const surface = shownFaceKey(s.data, face.wall.id, face.side, roomAlongSide(s, face.wall, face.side, face.at));
  return { wall: face.wall, keys: scopeSurfaces(s, new Map(), { surface, levelId, at: face.at }, scope, match) };
}

/** Click a wall face at p in a scope; paint it and return where the paint shows. */
function paintAt(s: PlanStore, levelId: string, p: Vec2, scope: Scope, match: boolean): string[] {
  applyPaint(s, keysAt(s, levelId, p, scope, match).keys, 'paint-sage');
  const out = painted(s, 'paint-sage');
  s.undo();
  return out;
}

/** A box with a wall teeing in at 45 degrees across one corner and one at about 27 degrees to the top wall across another. */
function slantedPlan(): PlanData {
  const d = emptyPlan();
  const P = (x: number, y: number): Vec2 => ({ x, y });
  const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
  for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  addSplitWall(d, 'L1', P(100, 0), P(240, 140), 4.5, 96);
  addSplitWall(d, 'L1', P(0, 120), P(120, 180), 4.5, 96);
  return d;
}

describe('the Material Painter on whole walls at T-junctions', () => {
  for (const [name, builder] of Object.entries({ ...FIXTURES, slanted: slantedPlan })) {
    for (const [scope, match] of [
      ['component', true],
      ['room', false],
      ['room', true],
    ] as const) {
      it(`paints the same faces in ${scope} mode${match ? ' (matching)' : ''} (${name})`, async () => {
        const { split, whole } = await bothForms(builder, { registries: false });
        // Room mode outside the building has no room: it paints the clicked wall's face, a whole wall's whole face (below).
        for (const { levelId, p } of clickPoints(split, scope === 'room' ? 'rooms' : 'all')) {
          const at = `${p.x},${p.y}`;
          expect(paintAt(whole, levelId, p, scope, match), at).toEqual(paintAt(split, levelId, p, scope, match));
        }
      });
    }

    it(`paints in room mode from outside only the clicked wall's faces looking outside (${name})`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const s of [split, whole]) {
        for (const { levelId, p } of clickPoints(s, 'outside')) {
          for (const match of [false, true]) {
            const at = `${p.x},${p.y}`;
            const { wall, keys } = keysAt(s, levelId, p, 'room', match);
            // No room's floor, ceiling or walls: the face the click is on (a whole wall's part of it looking outside).
            expect(keys, at).toHaveLength(1);
            const face = wallFaceOf(s, keys[0])!;
            expect(face.wall.id, at).toBe(wall.id);
            const spans = faceSpans(s, wall, face.side).filter((sp) => !face.section || (sp.room?.id ?? null) === face.section.roomId);
            expect(spans.length, at).toBeGreaterThan(0);
            expect(spans.every((sp) => sp.room === null), at).toBe(true);
          }
        }
      }
    });
  }

  it('paints only the clicked room’s part of a side shared with other rooms', async () => {
    const { whole } = await bothForms(ellPlan, { registries: false });
    // The box's right wall at x = 240 (running +y: its left side is west), from Bedroom 2's side below the y = 90 wall.
    const w = whole.wallsOn('L1').find((x) => x.a.x === 240 && x.b.x === 240)!;
    const keys = scopeSurfaces(whole, new Map(), { surface: `${w.id}:left`, levelId: 'L1', at: { x: 235, y: 135 } }, 'component', true);
    expect(keys).toHaveLength(1);
    expect(parseSection(keys[0])?.roomId).toBe('r3');
    expect(painted(whole, 'paint-sage')).toEqual([]);
    applyPaint(whole, keys, 'paint-sage');
    expect(painted(whole, 'paint-sage')).toEqual([segKey({ x: 237, y: 92.25 }, { x: 237, y: 177 })]);
    // Painting back to the default removes the section.
    applyPaint(whole, keys, null);
    expect(Object.keys(whole.data.materials).filter((k) => parseSection(k))).toEqual([]);
  });

  it('paints in object mode the clicked part and, across it, the faces of the rooms beyond', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    // From Bedroom 2 onto the box's right wall: its part of the west side, and Bedroom 1's face of the east side.
    const shown = (s: PlanStore): string[] => paintAt(s, 'L1', { x: 236, y: 135 }, 'object', true);
    const bed1 = segKey({ x: 243, y: 63 }, { x: 243, y: 177 });
    expect(shown(whole)).toEqual([segKey({ x: 237, y: 92.25 }, { x: 237, y: 177 }), bed1].sort());
    // A wall split at its T's paints the far side of the clicked piece only (by design: one whole wall is one object).
    expect(shown(split)).toEqual([segKey({ x: 237, y: 92.25 }, { x: 237, y: 177 }), segKey({ x: 243, y: 90 }, { x: 243, y: 177 })].sort());
  });

  it('paints in object mode the wall’s other surfaces too (a pony wall’s lower faces and cap)', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    for (const s of [split, whole]) {
      // The box's right wall where it runs down Bedroom 2's side (x = 240, y = 90 to 180), with the surfaces a pony wall shows in 3D.
      const w = s.wallsOn('L1').find((x) => x.a.x === 240 && x.b.x === 240 && Math.max(x.a.y, x.b.y) === 180)!;
      const index: SurfaceIndex = new Map();
      for (const slot of ['left', 'right', 'lower-left', 'cap']) index.set(`${w.id}:${slot}`, { material: 'paint-white', levelId: 'L1' });
      index.set(`${w.id}:lower-right`, { material: 'paint-sage', levelId: 'L1' });
      const keys = (match: boolean): string[] => {
        const target = { surface: `${w.id}:left`, levelId: 'L1', at: { x: 234, y: 135 } };
        return scopeSurfaces(s, index, target, 'object', match).map((k) => k.slice(w.id.length + 1).replace(/@.*/, '')).sort();
      };
      expect(keys(false)).toEqual(['cap', 'left', 'lower-left', 'lower-right', 'right']);
      // Matching: those showing the clicked side's material.
      expect(keys(true)).toEqual(['cap', 'left', 'lower-left', 'right']);
    }
  });

  it('shows a painted section in 3D over that part of the face, cut around its doors', async () => {
    const { whole } = await bothForms(garagePlan, { registries: false });
    // The house's right wall (x = 480, running +y): paint the garage's part of its right side.
    const w = whole.wallsOn('L1').find((x) => x.a.x === 480 && x.b.x === 480) as Wall;
    const keys = scopeSurfaces(whole, new Map(), { surface: `${w.id}:right`, levelId: 'L1', at: { x: 486, y: 150 } }, 'component', true);
    expect(keys.map((k) => parseSection(k)?.roomId)).toEqual(['r3']);
    applyPaint(whole, keys, 'paint-sage');
    // Plain floors: their wood texture needs a canvas.
    whole.commit((d) => {
      for (const r of whole.rooms('L1')) d.materials[`${r.id}:floor`] = 'paint-white';
    });
    const meshes: THREE.Mesh[] = [];
    buildScene({ store: whole } as unknown as App).root.traverse((o) => {
      if ((o as THREE.Mesh).isMesh && o.userData.surface === keys[0]) meshes.push(o as THREE.Mesh);
    });
    expect(meshes).toHaveLength(1);
    const box = new THREE.Box3().setFromObject(meshes[0]);
    // Between the garage walls' faces (y = 75 to 309), just proud of the wall's face, up to its top.
    expect(box.min.z).toBeCloseTo(75, 3);
    expect(box.max.z).toBeCloseTo(309, 3);
    expect(box.min.x).toBeCloseTo(483.06, 3);
    expect(box.max.y).toBeCloseTo(96, 3);
    expect((meshes[0].material as THREE.Material).name).toBe('paint-sage');
  });
});
