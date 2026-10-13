// Whole walls at T-junctions: the room and wall schedules and the living
// area are the same for a plan whose walls are split where other walls tee
// into them and for the same plan with those walls whole
// (core/tee-fixtures.ts). The wall schedule lists a whole wall as one row,
// as Chief does, so walls are compared by their totals.

import { describe, expect, it } from 'vitest';
import '../../core/materials';
import '../walls/index';
import '../rooms/index';
import '../openings/index';
import type { PlanStore } from '../../core/model';
import { bothForms, ellPlan, FIXTURES, fixtureApp } from '../../core/tee-fixtures';
import { roomFaceKeys } from '../rooms/faces';
import { livingArea } from './living-area';
import { roomFinishes, roomRows, wallRows } from './rows';

const round = (x: unknown): unknown => (typeof x === 'number' ? Math.round(x * 1000) / 1000 : x);

function roomTable(s: PlanStore): Record<string, unknown>[] {
  return roomRows(fixtureApp(s)).map((r) => Object.fromEntries(Object.entries(r).map(([k, v]) => [k, round(v)])));
}

/** Wall schedule totals per floor: length and one-side area. */
function wallTotals(s: PlanStore): Record<string, number> {
  const out: Record<string, number> = {};
  for (const r of wallRows(fixtureApp(s))) {
    const f = String(r.floor);
    out[`${f}|length`] = (out[`${f}|length`] ?? 0) + Number(r.length);
    out[`${f}|area`] = (out[`${f}|area`] ?? 0) + Number(r.area);
  }
  return out;
}

describe('schedules of whole walls at T-junctions', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`lists the same rooms, wall totals and living area (${name})`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      expect(roomTable(whole)).toEqual(roomTable(split));
      const a = wallTotals(split);
      const b = wallTotals(whole);
      expect(Object.keys(b).sort()).toEqual(Object.keys(a).sort());
      for (const k of Object.keys(a)) expect(b[k], k).toBeCloseTo(a[k], 6);
      for (const level of split.data.levels) expect(livingArea(fixtureApp(whole), level.id)?.area ?? 0).toBeCloseTo(livingArea(fixtureApp(split), level.id)?.area ?? 0, 6);
    });
  }

  it('lists the wall finish a room shows, not the one beside it on the same wall', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    for (const s of [split, whole]) {
      // Bedroom 2 (r3) shares the box's right wall with the kitchen above it.
      const keys = roomFaceKeys(s, s.room('r3')!);
      s.commit((d) => {
        for (const k of keys) d.materials[k] = 'paint-sage';
      });
      const app = fixtureApp(s);
      expect(roomFinishes(app, s.room('r3')!).walls).toBe('paint-sage');
      expect(roomFinishes(app, s.room('r2')!).walls).not.toContain('paint-sage');
    }
    expect(roomTable(whole)).toEqual(roomTable(split));
  });
});
