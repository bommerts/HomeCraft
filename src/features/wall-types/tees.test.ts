// Wall layer estimates of whole walls at T-junctions (Chief keeps a wall
// whole where another wall ends on its middle): the same quantities as the
// plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import { DrawingBuilder, type PolyPrim } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, type PlanData, type PlanStore } from '../../core/model';
import type { DrawOptions } from '../../core/registry';
import { addSplitWall, bothForms, FIXTURES, fixtureApp, polyKey, segKey } from '../../core/tee-fixtures';
import { estimateWallLayers } from './estimate';
import { drawWallLayers } from './plan2d';

const lines = (s: PlanStore): Record<string, number> => Object.fromEntries(estimateWallLayers(s.data, (w) => s.outline(w.id), (id) => id).map((l) => [l.code, l.qty]));

describe('wall layer estimate: whole walls at T-junctions', () => {
  // ell and garage: a partly exterior wall has one type over its whole length (by design), so below with one type everywhere.
  for (const name of ['sample', 'deck', 'twoFloor', 'raked', 'crossEnds']) {
    it(`gives the split form's quantities: ${name}`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      expect(lines(whole)).toEqual(lines(split));
    });
  }

  for (const name of ['ell', 'garage']) {
    it(`gives the split form's quantities with one wall type throughout: ${name}`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      // The Interior type has the same layers both sides, so a wall's one layer side matches its pieces'.
      for (const s of [split, whole]) s.commit((d) => d.walls.forEach((w) => (w.typeAuto = 'interior')));
      expect(lines(split)['drywall-0.5']).toBeGreaterThan(0);
      expect(lines(whole)).toEqual(lines(split));
    });
  }
});

describe('wall layers in plan: whole walls at T-junctions', () => {
  const P = (x: number, y: number): Vec2 => ({ x, y });

  /**
   * A 20' x 15' box with a partition from its top wall to its bottom wall at
   * x = 120 and a wall teeing into its left wall at a slant, split at their
   * T's (as older plans have them).
   */
  function plan(): PlanData {
    const d = emptyPlan();
    const L = d.levels[0].id;
    const box = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
    for (let i = 0; i < 4; i++) addSplitWall(d, L, box[i], box[(i + 1) % 4], 6, 109);
    addSplitWall(d, L, P(120, 0), P(120, 180), 4.5, 109);
    addSplitWall(d, L, P(0, 60), P(60, 120), 4.5, 109);
    return d;
  }

  /** The box's walls given `type` by hand. */
  function typed(s: PlanStore, type: string): PlanStore {
    s.commit((d) => {
      for (const w of d.walls) {
        if (w.levelId !== 'L1' || w.typeId !== 'siding-6') continue;
        w.typeId = type;
        delete w.typeAuto;
      }
    });
    return s;
  }

  /** The layer lines and the hatched polygons drawn, by geometry. */
  function drawn(s: PlanStore): { lines: string[]; hatches: string[] } {
    const d = new DrawingBuilder();
    drawWallLayers(fixtureApp(s), d, s.level('L1')!, { ghost: false, print: false, zoom: 10 } as DrawOptions);
    const prims = d.prims.filter((p): p is PolyPrim => p.k === 'poly');
    return {
      lines: prims.filter((p) => !p.closed).map((p) => segKey(p.pts[0], p.pts[1])).sort(),
      hatches: prims.filter((p) => p.closed).map((p) => polyKey(p.pts, { collinear: false })).sort(),
    };
  }

  it('breaks the layer lines and hatches of a wall where others tee into it, as at the joint of the wall split there', async () => {
    for (const type of ['siding-6', 'brick-10']) {
      const forms = await bothForms(plan);
      const [split, whole] = [typed(forms.split, type), typed(forms.whole, type)];
      expect(whole.wallsOn('L1').length, type).toBeLessThan(split.wallsOn('L1').length);
      const want = drawn(split);
      expect(want.lines.length, type).toBeGreaterThan(0);
      if (type === 'brick-10') expect(want.hatches.length).toBeGreaterThan(0);
      expect(drawn(whole), type).toEqual(want);
    }
  });
});
