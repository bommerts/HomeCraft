// Hide Camera-Facing Exterior Walls with whole walls at T-junctions (Chief
// keeps a wall whole where another wall ends on its middle): the walls
// hidden from a camera are those whose exterior stretches face it, as on
// the plan split at its T's (core/tee-fixtures.ts). A whole wall is hidden
// as a whole, by design (one wall, one model, as in Chief): the comparison is
// of the exterior stretches hidden.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, type PlanData, type PlanStore } from '../../core/model';
import { addSplitWall, bothForms, FIXTURES, fixtureApp, joinSegments, sortedKeys } from '../../core/tee-fixtures';
import { exteriorFaces } from '../../core/view3d';
import { facingExteriorWalls } from '../cameras/views';
import { hiddenForCamera } from './facing';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** Cameras all round the plan, far outside it. */
function eyes(s: PlanStore): Vec2[] {
  const xs = s.data.walls.flatMap((w) => [w.a.x, w.b.x]);
  const ys = s.data.walls.flatMap((w) => [w.a.y, w.b.y]);
  const c = { x: (Math.min(...xs) + Math.max(...xs)) / 2, y: (Math.min(...ys) + Math.max(...ys)) / 2 };
  const out: Vec2[] = [];
  for (let k = 0; k < 8; k++) out.push({ x: c.x + 3000 * Math.cos((k * Math.PI) / 4 + 0.1), y: c.y + 3000 * Math.sin((k * Math.PI) / 4 + 0.1) });
  return out;
}

/** The exterior stretches of these walls, joined where they run on. */
function exteriorOf(s: PlanStore, ids: Iterable<string>): string[] {
  const want = new Set(ids);
  // Living floors only: generated foundations differ between the forms (the foundations feature's own work).
  const segs = s.data.levels.filter((l) => l.kind === 'floor').flatMap((l) => [...s.exteriorStretches(l.id)].filter(([id]) => want.has(id)).flatMap(([, list]) => list));
  return sortedKeys(joinSegments(segs));
}

/** For each camera: the exterior stretches of the walls each of the three hiders hides. */
function hidden(s: PlanStore): { cameras: string[][]; rendering: string[][]; view3d: string[][] } {
  const app = fixtureApp(s);
  const faces = exteriorFaces(s);
  const at = eyes(s);
  return {
    cameras: at.map((eye) => exteriorOf(s, s.data.levels.flatMap((l) => facingExteriorWalls(s, l.id, eye)))),
    rendering: at.map((eye) => {
      const keys = hiddenForCamera(app, new THREE.Vector3(eye.x, 60, eye.y));
      return exteriorOf(s, [...keys].filter((k) => k.startsWith('wall:')).map((k) => k.slice(5)));
    }),
    view3d: at.map((eye) => exteriorOf(s, [...faces].filter(([, fs]) => fs.some((f) => (eye.x - f.mid.x) * f.out.x + (eye.y - f.mid.y) * f.out.y > 0)).map(([id]) => id))),
  };
}

/**
 * A house drawn clockwise on screen (its right wall runs up, so its left side
 * is outside) with a garage teeing into the middle of that wall: the wall's
 * middle has rooms on both sides.
 */
function garageLeft(): PlanData {
  const d = emptyPlan();
  const pts = [P(0, 0), P(0, 360), P(480, 360), P(480, 0)];
  for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  addSplitWall(d, 'L1', P(480, 72), P(720, 72), 6, 96);
  addSplitWall(d, 'L1', P(720, 72), P(720, 312), 6, 96);
  addSplitWall(d, 'L1', P(720, 312), P(480, 312), 6, 96);
  d.roomTags.push({ id: 'r1', levelId: 'L1', at: P(240, 180), name: 'House', type: 'living' }, { id: 'r2', levelId: 'L1', at: P(600, 192), name: 'Garage', type: 'garage' });
  return d;
}

describe('camera-facing exterior walls with whole walls at T-junctions', () => {
  for (const [name, builder] of [...Object.entries(FIXTURES), ['garageLeft', garageLeft] as const]) {
    it(`hides the split form's exterior stretches: ${name}`, async () => {
      const { split, whole } = await bothForms(builder);
      const want = hidden(split);
      expect(want.cameras.some((x) => x.length > 0)).toBe(true);
      expect(hidden(whole)).toEqual(want);
    });
  }
});
