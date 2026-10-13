// Deriving a floor from a plan whose walls stay whole at T-junctions (Chief):
// the same walls as from the plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { PlanStore } from '../../core/model';
import { bothForms, FIXTURES, joinSegments, sortedKeys } from '../../core/tee-fixtures';
import { buildNewFloor, exteriorParts } from './logic';

/** Build Floor N+1 derived from Floor 1; its walls joined into runs, with their thickness. */
function derived(s: PlanStore): string[] {
  let id = '';
  s.commit((d) => void (id = buildNewFloor(d, { deriveFrom: 'L1' }, exteriorParts(s, 'L1')).id));
  const walls = s.wallsOn(id);
  const byThickness = new Map<number, typeof walls>();
  for (const w of walls) byThickness.set(w.thickness, [...(byThickness.get(w.thickness) ?? []), w]);
  return [...byThickness].flatMap(([t, ws]) => sortedKeys(joinSegments(ws)).map((k) => `${t} ${k}`)).sort();
}

describe('Build New Floor (derive) from whole walls at T-junctions', () => {
  for (const name of Object.keys(FIXTURES)) {
    it(`copies the split form's exterior walls: ${name}`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      const want = derived(split);
      expect(want.length).toBeGreaterThan(0);
      expect(derived(whole)).toEqual(want);
    });
  }

  it("copies only the exterior part of a wall a wing tees into (ell: the box's right wall above the wing)", async () => {
    const { whole } = await bothForms(FIXTURES.ell);
    const parts = exteriorParts(whole, 'L1').filter((w) => w.a.x === 240 && w.b.x === 240);
    expect(parts.map((w) => [w.a.y, w.b.y])).toEqual([[0, 60]]);
  });
});
