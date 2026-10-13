// Wall layer estimates of whole walls at T-junctions (Chief keeps a wall
// whole where another wall ends on its middle): the same quantities as the
// plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { PlanStore } from '../../core/model';
import { bothForms, FIXTURES } from '../../core/tee-fixtures';
import { estimateWallLayers } from './estimate';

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
