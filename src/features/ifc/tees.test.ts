// IFC export of whole walls at T-junctions (Chief keeps a wall whole where
// another wall ends on its middle): doors and windows are external as on
// the plan split at its T's, and a wall is external when any stretch of it
// is (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { PlanStore } from '../../core/model';
import { bothForms, FIXTURES, joinSegments, sortedKeys } from '../../core/tee-fixtures';
import { exportIfc } from './export';
import { parseStep, type StepRef, type StepValue } from './step';

const isTrue = (v: StepValue): boolean => {
  const x = v && typeof v === 'object' && 'value' in v ? v.value : v;
  return x === true || (!!x && typeof x === 'object' && 'enum' in x && x.enum === 'T');
};

/** What the export says is external: doors and windows counted by kind, external walls by where they run. */
function externals(s: PlanStore): { openings: Record<string, number>; walls: string[] } {
  const f = parseStep(exportIfc(s, { timeStamp: new Date(0) }).text);
  const ext = new Map<number, boolean>();
  for (const e of f.entities.values()) {
    if (e.type !== 'IFCRELDEFINESBYPROPERTIES') continue;
    const pset = f.entities.get((e.args[5] as StepRef).ref)!;
    if (pset.type !== 'IFCPROPERTYSET' || !Array.isArray(pset.args[4])) continue;
    for (const p of pset.args[4] as StepRef[]) {
      const prop = f.entities.get(p.ref)!;
      if (prop.args[0] !== 'IsExternal') continue;
      for (const o of e.args[4] as StepRef[]) ext.set(o.ref, isTrue(prop.args[2]));
    }
  }
  const openings: Record<string, number> = {};
  const walls = [];
  for (const e of f.entities.values()) {
    if (e.type === 'IFCDOOR' || e.type === 'IFCWINDOW') {
      const k = `${e.type} ${ext.get(e.id) ? 'external' : 'internal'}`;
      openings[k] = (openings[k] ?? 0) + 1;
    }
    if (e.type === 'IFCWALL' && ext.get(e.id)) walls.push(s.wall(e.args[7] as string)!);
  }
  // Living floors only: generated foundations differ between the forms (the foundations feature's own work).
  const floors = new Set(s.data.levels.filter((l) => l.kind === 'floor').map((l) => l.id));
  return { openings, walls: sortedKeys(joinSegments(walls.filter((w) => floors.has(w.levelId)))) };
}

describe('IFC export of whole walls at T-junctions', () => {
  for (const name of Object.keys(FIXTURES)) {
    it(`marks the split form's doors, windows and walls external: ${name}`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      const want = externals(split);
      const got = externals(whole);
      expect(got.openings).toEqual(want.openings);
      // ell and garage: a wall exterior along part of its length is external as a whole (one wall, as in Chief).
      if (name === 'ell' || name === 'garage') expect(got.walls).not.toEqual(want.walls);
      else expect(got.walls).toEqual(want.walls);
    });
  }
});
