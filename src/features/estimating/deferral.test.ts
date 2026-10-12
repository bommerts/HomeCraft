// With the features that estimate their own objects and ceiling drywall
// loaded, this feature's takeoff leaves those lines to them.

import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import '../../core/materials';
import { PlanStore, samplePlan } from '../../core/model';
import { registerCatalogItem, registerEstimator } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import '../openings/index';
import { ceilingLines, objectLines } from './takeoff';

const noop = (): void => {};
for (const [id, name, category] of [
  ['test-sofa', 'Sofa', 'Furniture/Living Room'],
  ['test-fridge', 'Refrigerator', 'Appliances/Kitchen'],
  ['test-toilet', 'Toilet', 'Plumbing/Bath'],
  ['test-column', 'Column', 'Structure/Columns'],
] as const) {
  registerCatalogItem({ id, name, category, width: 30, depth: 30, height: 30, symbol: noop, model: () => ({}) as never });
}
// Stand-ins for the fixtures, structure and ceilings features' estimators.
for (const id of ['fixtures', 'structure', 'ceilings']) registerEstimator({ id, estimate: () => [] });

function fakeApp(): App {
  const store = new PlanStore();
  store.load(samplePlan());
  return { store, levelId: store.data.levels[0].id, selection: [] } as unknown as App;
}

describe('deferring to other estimators', () => {
  it('counts only the objects no loaded feature estimates', () => {
    const app = fakeApp();
    app.store.commit((d) => {
      for (const catalogId of ['test-sofa', 'test-fridge', 'test-toilet', 'test-column']) {
        d.objects.push({ id: `o${d.objects.length}`, levelId: d.levels[0].id, catalogId, x: 144, y: 96, rotation: 0, width: 30, depth: 30, height: 30, elevation: 0 });
      }
    });
    expect(objectLines(app).map((l) => l.item)).toEqual(['Sofa']);
  });

  it('keeps ceiling primer and paint but leaves the drywall to the ceilings feature', () => {
    const lines = ceilingLines(fakeApp());
    expect(lines.some((l) => l.code === 'drywall/ceiling')).toBe(false);
    expect(lines.some((l) => l.code.startsWith('paint/ceiling/'))).toBe(true);
    expect(lines.some((l) => l.code === 'primer/interior')).toBe(true);
  });
});
