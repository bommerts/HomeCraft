// IFC export of whole walls at T-junctions (Chief keeps a wall whole where
// another wall ends on its middle): doors and windows are external as on
// the plan split at its T's, and a wall is external when any stretch of it
// is (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, pointOnWall, type PlanData, type PlanStore, type Wall } from '../../core/model';
import { addSplitWall, bothForms, FIXTURES, joinSegments, ptKey, sortedKeys } from '../../core/tee-fixtures';
import { exportIfc } from './export';
import { GuidSource } from './guid';
import { parseStep, type StepRef, type StepValue } from './step';

const P = (x: number, y: number): Vec2 => ({ x, y });

const isTrue = (v: StepValue): boolean => {
  const x = v && typeof v === 'object' && 'value' in v ? v.value : v;
  return x === true || (!!x && typeof x === 'object' && 'enum' in x && x.enum === 'T');
};

/** What the export says is external: doors and windows by where they are, external walls by where they run. */
function externals(s: PlanStore): { openings: string[]; walls: string[] } {
  const f = parseStep(exportIfc(s, { timeStamp: new Date(0) }).text);
  // Living floors only: generated foundations differ between the forms (the foundations feature's own work).
  const floors = new Set(s.data.levels.filter((l) => l.kind === 'floor').map((l) => l.id));
  // A door's or window's GlobalId names its opening (the export's "fill:<opening id>").
  const seed = s.data.ifcProjectId || 'open-3d-house-designer';
  const byGuid = new Map(s.data.openings.map((o) => [new GuidSource(seed).get(`fill:${o.id}`, o.ifcGuid), o]));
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
  const openings: string[] = [];
  const walls = [];
  for (const e of f.entities.values()) {
    if (e.type === 'IFCDOOR' || e.type === 'IFCWINDOW') {
      const o = byGuid.get(e.args[0] as string)!;
      const wall = s.wall(o.wallId)!;
      if (floors.has(wall.levelId)) openings.push(`${e.type} ${ptKey(pointOnWall(wall, o.offset))} ${ext.get(e.id) ? 'external' : 'internal'}`);
    }
    if (e.type === 'IFCWALL' && ext.get(e.id)) walls.push(s.wall(e.args[7] as string)!);
  }
  return { openings: openings.sort(), walls: sortedKeys(joinSegments(walls.filter((w) => floors.has(w.levelId)))) };
}

/** The IfcSpace heights (Qto_SpaceBaseQuantities) of the rooms, in metres (not the crawl space under them). */
function spaceHeights(s: PlanStore): number[] {
  const f = parseStep(exportIfc(s, { timeStamp: new Date(0) }).text);
  return [...f.entities.values()]
    .filter((e) => e.type === 'IFCQUANTITYLENGTH' && e.args[0] === 'Height')
    .map((e) => Math.round((e.args[3] as number) * 1000) / 1000)
    .filter((h) => h > 2)
    .sort();
}

/** A box of 150" walls whose top wall is raked from 96" (x = 0) to 144" (x = 240), a wall teeing into it at x = 120. */
function rakedRooms(): PlanData {
  const d = emptyPlan();
  addSplitWall(d, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 } as Partial<Wall>);
  addSplitWall(d, 'L1', P(240, 0), P(240, 180), 6, 150);
  addSplitWall(d, 'L1', P(240, 180), P(0, 180), 6, 150);
  addSplitWall(d, 'L1', P(0, 180), P(0, 0), 6, 150);
  addSplitWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 150);
  d.roomTags.push({ id: 'r1', levelId: 'L1', at: P(60, 90), name: 'West', type: 'living' }, { id: 'r2', levelId: 'L1', at: P(180, 90), name: 'East', type: 'bedroom' });
  return d;
}

describe('IFC export of whole walls at T-junctions', () => {
  it('makes each space as high as the lowest wall top along it, raked or not', async () => {
    const { split, whole } = await bothForms(rakedRooms);
    expect(spaceHeights(split)).toEqual([2.438, 3.048]);
    expect(spaceHeights(whole)).toEqual(spaceHeights(split));
  });

  for (const name of Object.keys(FIXTURES)) {
    it(`marks the split form's doors, windows and walls external: ${name}`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      const want = externals(split);
      const got = externals(whole);
      expect(got.openings).toEqual(want.openings);
      // ell and garage: a wall exterior along part of its length is external as a whole (one wall, as in Chief),
      // while a door in its interior stretch is not.
      if (name === 'ell' || name === 'garage') {
        expect(got.walls).not.toEqual(want.walls);
        expect(want.openings.some((k) => k.startsWith('IFCDOOR') && k.endsWith(' internal'))).toBe(true);
      } else expect(got.walls).toEqual(want.walls);
    });
  }
});
