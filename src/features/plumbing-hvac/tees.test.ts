// Connect Fixtures with whole walls at T-junctions (Chief keeps a wall whole
// where another wall ends on its middle): the same routing lines and runs
// as on the plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, type PlacedObject, type PlanData, type PlanStore } from '../../core/model';
import { catalog } from '../../core/registry';
import { addSplitWall, bothForms, FIXTURES, joinSegments, ptKey, sortedKeys } from '../../core/tee-fixtures';
import { planFixtureRuns, routeWalls, type ConnectOptions } from './connect';

const ALL: ConnectOptions = { supply: true, drains: true, vents: true, gas: true, stack: 'auto', route: 'joists', replace: true };

/** Routing lines by thickness, exterior or not and which way is out, joined where they run on (a T cut them or not). */
function lines(s: PlanStore, levelId: string): string[] {
  const groups = new Map<string, { a: Vec2; b: Vec2 }[]>();
  for (const w of routeWalls(s.data, levelId)) {
    const k = `${w.half} ${w.exterior ? `ext ${ptKey(w.outside!)}` : 'int'}`;
    groups.set(k, [...(groups.get(k) ?? []), w]);
  }
  return [...groups].flatMap(([k, ws]) => sortedKeys(joinSegments(ws)).map((seg) => `${seg} ${k}`)).sort();
}

function put(catalogId: string, x: number, y: number): PlacedObject {
  const it = catalog.get(catalogId)!;
  return { id: `o-${catalogId}`, levelId: 'L1', catalogId, x, y, rotation: 0, width: it.width, depth: it.depth, height: it.height, elevation: it.elevation ?? 0 };
}

/** A 40' x 30' house with a partition at x = 300 teeing into the north and south walls, a kitchen and a bath along the north wall. */
function house(): PlanData {
  const d = emptyPlan();
  const w = (a: Vec2, b: Vec2, t = 6): void => void addSplitWall(d, 'L1', a, b, t, 96);
  w({ x: 0, y: 0 }, { x: 480, y: 0 });
  w({ x: 480, y: 0 }, { x: 480, y: 360 });
  w({ x: 480, y: 360 }, { x: 0, y: 360 });
  w({ x: 0, y: 360 }, { x: 0, y: 0 });
  w({ x: 300, y: 0 }, { x: 300, y: 360 }, 4);
  d.objects.push(
    put('mep-water-heater-50', 30, 330),
    put('cab-sink-base', 150, 15),
    put('fx-range-gas-30', 80, 17),
    put('fx-toilet-elongated', 340, 18),
    put('cab-vanity-double', 420, 13.5),
  );
  return d;
}

describe('plumbing routes with whole walls at T-junctions', () => {
  for (const name of Object.keys(FIXTURES)) {
    it(`routes beside the split form's walls: ${name}`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      // In ell and garage a partly exterior wall has one type (and thickness) over its whole length, by design.
      if (name === 'ell' || name === 'garage') for (const s of [split, whole]) s.commit((d) => d.walls.forEach((w) => (w.typeAuto = 'interior')));
      for (const l of split.data.levels.filter((x) => x.kind === 'floor')) expect(lines(whole, l.id)).toEqual(lines(split, l.id));
    });
  }

  it('connects fixtures along the same runs', async () => {
    const { split, whole } = await bothForms(house);
    expect(lines(whole, 'L1')).toEqual(lines(split, 'L1'));
    const runs = (s: PlanStore): string[] =>
      planFixtureRuns(s.data, 'L1', ALL)
        .runs.map((r) => `${r.kind} ${r.elevation} ${r.pts.map(ptKey).join(' ')}`)
        .sort();
    expect(runs(split).length).toBeGreaterThan(0);
    expect(runs(whole)).toEqual(runs(split));
  });
});
