// Framing of whole walls at T-junctions with every feature loaded (wall
// types, roofs, ceilings, foundations...): the same members as the same
// plans split at their T's, compared by geometry (tees.test.ts loads the
// walls feature, rooms and framing only).

import { describe, expect, it } from 'vitest';
import { closestOnSegment } from '../../core/geometry';
import { emptyPlan, PlanStore, type PlanData, type Wall } from '../../core/model';
import { addSplitWall, bothForms, deckPlan, ellPlan, FIXTURES, fixtureApp, garagePlan, rakedPlan, wholeForm, type PlanBuilder } from '../../core/tee-fixtures';
import { framingEstimate } from './estimate';
import type { Member } from './members';
import { buildFraming, deriveFraming } from './model';

const r2 = (x: number): string => (Math.round(x * 100) / 100 + 0).toFixed(2);
const pt = (p: Member['a']): string => `${r2(p.x)},${r2(p.y)},${r2(p.z)}`;

/** The members of `ms` with no match in `others`: same role, size and section, ends within 0.02" either way round. */
function unmatched(ms: Member[], others: Member[]): string[] {
  const kind = (m: Member): string => `${m.group}|${m.role}|${m.size}|${r2(m.width)}|${r2(m.depth)}`;
  const pool = new Map<string, Member[]>();
  for (const m of others) {
    const list = pool.get(kind(m)) ?? [];
    list.push(m);
    pool.set(kind(m), list);
  }
  const close = (p: Member['a'], q: Member['a']): boolean => Math.abs(p.x - q.x) < 0.02 && Math.abs(p.y - q.y) < 0.02 && Math.abs(p.z - q.z) < 0.02;
  const out: string[] = [];
  for (const m of ms) {
    const list = pool.get(kind(m)) ?? [];
    const i = list.findIndex((o) => (close(m.a, o.a) && close(m.b, o.b)) || (close(m.a, o.b) && close(m.b, o.a)));
    if (i < 0) out.push(`${m.group} ${m.role} ${m.size} ${pt(m.a)} ${pt(m.b)}`);
    else list.splice(i, 1);
  }
  return out.sort();
}

function expectSameMembers(whole: Member[], split: Member[]): void {
  expect({ whole: unmatched(whole, split), split: unmatched(split, whole) }).toEqual({ whole: [], split: [] });
}

const derived = (s: PlanStore): Member[] => deriveFraming(s, fixtureApp(s)).members;
const estimate = (s: PlanStore): string[] => framingEstimate(buildFraming(s, fixtureApp(s))).map((l) => `${l.item}: ${l.qty}`);

/**
 * A fixture whose walls are all of the type the whole form gives them, chosen
 * by hand. A whole wall has one type over its length (Chief), so where only
 * part of it is exterior its split pieces would otherwise be typed by their
 * own position (thinner, without siding) and framed with other studs.
 */
async function typedLikeWhole(builder: PlanBuilder): Promise<{ split: PlanStore; whole: PlanStore }> {
  const ref = (await bothForms(builder)).whole.data;
  const typed = (): PlanData => {
    const d = builder();
    d.wallTypes = JSON.parse(JSON.stringify(ref.wallTypes));
    for (const p of d.walls) {
      const w = ref.walls.find((x) => x.levelId === p.levelId && closestOnSegment(p.a, x.a, x.b).d < 0.5 && closestOnSegment(p.b, x.a, x.b).d < 0.5);
      if (!w?.typeId) continue;
      Object.assign(p, { typeId: w.typeId, thickness: w.thickness });
      if (w.reverseLayers) p.reverseLayers = true;
    }
    return d;
  };
  const split = new PlanStore();
  split.load(typed());
  const whole = new PlanStore();
  whole.load(wholeForm(typed()));
  return { split, whole };
}

describe('framing of whole walls at T-junctions, every feature loaded', () => {
  for (const name of ['sample', 'twoFloor', 'raked', 'crossEnds']) {
    it(`frames the ${name} fixture the same in both forms`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      expectSameMembers(derived(whole), derived(split));
      expect(estimate(whole)).toEqual(estimate(split));
    });
  }

  it('frames the deck fixture the same in both forms (but its collar ties)', async () => {
    // Collar ties go on every other rafter of whichever of two opposing roof
    // planes has the smaller id, and generated planes are named after wall ids.
    const { split, whole } = await bothForms(deckPlan);
    const ties = (m: Member): boolean => m.role !== 'collar-tie';
    expectSameMembers(derived(whole).filter(ties), derived(split).filter(ties));
    expect(estimate(whole)).toEqual(estimate(split));
  });

  for (const [name, builder] of [
    ['ell', ellPlan],
    ['garage', garagePlan],
  ] as const) {
    it(`frames the ${name} fixture's walls, floors and ceilings the same in both forms, typed alike`, async () => {
      const { split, whole } = await typedLikeWhole(builder);
      const notRoof = (m: Member): boolean => m.group !== 'roof';
      expectSameMembers(derived(whole).filter(notRoof), derived(split).filter(notRoof));
    });
  }

  it('bears trusses on the top of the exterior walls, a raked wall as split at its T\'s', async () => {
    // A Roof Truss drawn across the raked fixture: its bottom chord sits on the highest exterior
    // wall top, 132" where the raked wall's last stretch starts (as its last piece's height).
    const trussed: PlanBuilder = () => {
      const d = rakedPlan();
      d.framingLines = [{ id: 'tr', kind: 'roof-truss', levelId: 'L1', a: { x: 200, y: -30 }, b: { x: 200, y: 210 } }];
      return d;
    };
    const { split, whole } = await bothForms(trussed);
    const chords = (s: PlanStore): Member[] => buildFraming(s, fixtureApp(s)).members.filter((m) => m.owner === 'line:tr' && m.chord === 'bottom');
    expect(chords(split)).toHaveLength(1);
    expect(chords(split)[0].a.y).toBeCloseTo(132 + 1.75, 6);
    expectSameMembers(chords(whole), chords(split));
  });

  it('bears trusses on a raked wall as split at the T of a wall that bounds no room', async () => {
    // A box whose top wall rises from 96" to 144", a No Room Definition wall teeing into it at
    // x = 180: no room stretch starts there, but the piece of the split wall starts at 132".
    const trussed: PlanBuilder = () => {
      const d = emptyPlan();
      addSplitWall(d, 'L1', { x: 0, y: 0 }, { x: 240, y: 0 }, 6, 96, { heightB: 144 });
      addSplitWall(d, 'L1', { x: 240, y: 0 }, { x: 240, y: 180 }, 6, 96);
      addSplitWall(d, 'L1', { x: 240, y: 180 }, { x: 0, y: 180 }, 6, 96);
      addSplitWall(d, 'L1', { x: 0, y: 180 }, { x: 0, y: 0 }, 6, 96);
      addSplitWall(d, 'L1', { x: 180, y: 0 }, { x: 180, y: 90 }, 4.5, 96, { noRoomDef: true } as Partial<Wall>);
      d.framingLines = [{ id: 'tr', kind: 'roof-truss', levelId: 'L1', a: { x: 60, y: -30 }, b: { x: 60, y: 210 } }];
      return d;
    };
    const { split, whole } = await bothForms(trussed);
    const chords = (s: PlanStore): Member[] => buildFraming(s, fixtureApp(s)).members.filter((m) => m.owner === 'line:tr' && m.chord === 'bottom');
    expect(chords(split)).toHaveLength(1);
    expect(chords(split)[0].a.y).toBeCloseTo(132 + 1.75, 6);
    expectSameMembers(chords(whole), chords(split));
  });
});
