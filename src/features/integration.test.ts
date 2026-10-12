// Features working together: hooks registered by different folders settle
// within one edit, whatever their load order.

import { describe, expect, it } from 'vitest';
import { PlanStore, samplePlan } from '../core/model';
import './walls/index';
import './openings/index';
import './rooms/index';
import './levels/index';
// Load order as in the app (alphabetical): foundations and roofs follow the
// walls, and wall types (loaded last) set the wall thicknesses.
import './foundations/index';
import './roofs/index';
import './wall-types/index';

describe('normalizers from several features', () => {
  it('settle the sample plan on load, so the first edit changes nothing else', () => {
    const store = new PlanStore();
    store.load(samplePlan());
    const before = JSON.stringify(store.data);
    store.commit(() => {});
    expect(JSON.stringify(store.data)).toBe(before);
  });
});
