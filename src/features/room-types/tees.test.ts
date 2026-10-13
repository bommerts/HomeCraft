// Whole walls at T-junctions: room areas, living area and the evidence
// Auto-Name Rooms reads are the same for a plan whose walls are split where
// other walls tee into them and for the same plan with those walls whole
// (core/tee-fixtures.ts). Rooms keep their ids in both forms.

import { describe, expect, it } from 'vitest';
import '../rooms/index';
import '../openings/index';
import type { PlanStore } from '../../core/model';
import { bothForms, ellPlan, FIXTURES, garagePlan } from '../../core/tee-fixtures';
import { areaRows, edgeIsExterior, floorSummaries } from './area';
import { roomEvidence } from './autoname';

function rows(s: PlanStore): Record<string, { interior: number; standard: number; living: boolean; conditioned: boolean }> {
  return Object.fromEntries(areaRows(s).map((r) => [r.roomId, { interior: r.interior, standard: r.standard, living: r.living, conditioned: r.conditioned }]));
}

describe('room areas of whole walls at T-junctions', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`gives each room the same standard area and the floors the same totals (${name})`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      const a = rows(split);
      const b = rows(whole);
      expect(Object.keys(b).sort()).toEqual(Object.keys(a).sort());
      for (const id of Object.keys(a)) {
        expect(b[id].interior, id).toBeCloseTo(a[id].interior, 6);
        expect(b[id].standard, id).toBeCloseTo(a[id].standard, 6);
        expect([b[id].living, b[id].conditioned]).toEqual([a[id].living, a[id].conditioned]);
      }
      const fa = floorSummaries(split);
      const fb = floorSummaries(whole);
      for (let i = 0; i < fa.length; i++) for (const k of ['living', 'garage', 'porch', 'exterior', 'other', 'conditioned', 'interior'] as const) expect(fb[i][k], k).toBeCloseTo(fa[i][k], 6);
    });

    it(`counts each room's own doors and its doors to the outside (${name})`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const level of split.data.levels) {
        for (const room of split.rooms(level.id)) {
          const e = (s: PlanStore): [number, number] => {
            const ev = roomEvidence(s, s.room(room.id)!);
            return [ev.doors, ev.exteriorDoors];
          };
          expect(e(whole), room.id).toEqual(e(split));
        }
      }
    });
  }

  it('measures a room to the outside face only where its wall is exterior', async () => {
    // The ell's kitchen: the box's right wall is exterior above the wing and interior beside it.
    const { whole } = await bothForms(ellPlan, { registries: false });
    const kitchen = whole.room('r2')!;
    const right = whole.wallsOn('L1').find((w) => w.a.x === 240 && w.b.x === 240)!;
    const edges = kitchen.edges.map((e, i) => ({ e, i })).filter(({ e }) => e.wallId === right.id);
    expect(edges.map(({ e }) => [Math.round(e.s0), Math.round(e.s1)])).toEqual([
      [0, 60],
      [60, 90],
    ]);
    expect(edges.map(({ i }) => edgeIsExterior(whole, kitchen, i))).toEqual([true, false]);
  });

  it('leaves the doors of the rooms beside a whole wall to those rooms', async () => {
    // The garage's walls tee into the house's right wall; its door is the kitchen's, the garage door the garage's.
    const { whole } = await bothForms(garagePlan, { registries: false });
    expect(roomEvidence(whole, whole.room('r2')!)).toMatchObject({ doors: 2, exteriorDoors: 0 });
    expect(roomEvidence(whole, whole.room('r3')!)).toMatchObject({ doors: 2, exteriorDoors: 1 });
  });
});
