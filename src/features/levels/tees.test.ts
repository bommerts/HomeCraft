// Deriving a floor from a plan whose walls stay whole at T-junctions (Chief):
// the same walls as from the plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, splitWall, type PlanData } from '../../core/model';
import { addSplitWall, bothForms, deckPlan, FIXTURES, joinSegments, segKey, sortedKeys } from '../../core/tee-fixtures';
import { buildNewFloor, exteriorParts } from './logic';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** Build Floor N+1 derived from Floor 1: its id. */
function derive(s: PlanStore): string {
  let id = '';
  s.commit((d) => void (id = buildNewFloor(d, { deriveFrom: 'L1' }, exteriorParts(s, 'L1')).id));
  return id;
}

/** Build Floor N+1 derived from Floor 1; its walls joined into runs, with their thickness. */
function derived(s: PlanStore): string[] {
  const walls = s.wallsOn(derive(s));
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

  it('keeps a break made with Add Break, and joins the pieces of a wall split where another tees in', () => {
    const box = (split: boolean): PlanData => {
      const d = emptyPlan();
      const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
      for (let i = 0; i < 4; i++) (split ? addSplitWall : addWall)(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
      if (split) addSplitWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 96);
      else splitWall(d, d.walls.find((w) => w.a.y === 0 && w.b.y === 0)!, P(120, 0));
      return d;
    };
    for (const [split, want] of [
      [false, [segKey(P(0, 0), P(120, 0)), segKey(P(120, 0), P(240, 0))]],
      [true, [segKey(P(0, 0), P(240, 0))]],
    ] as const) {
      const s = new PlanStore();
      s.load(box(split));
      const L2 = derive(s);
      expect(s.wallsOn('L1').filter((w) => w.a.y === 0 && w.b.y === 0), String(split)).toHaveLength(2);
      expect(
        s.wallsOn(L2)
          .filter((w) => w.a.y === 0 && w.b.y === 0)
          .map((w) => segKey(w.a, w.b))
          .sort(),
        String(split),
      ).toEqual([...want].sort());
    }
  });

  it('copies the wall behind a deck, which is an exterior wall (Chief), so the new floor is closed', async () => {
    const { split, whole } = await bothForms(deckPlan);
    for (const s of [split, whole]) {
      const L2 = derive(s);
      const walls = s.wallsOn(L2);
      expect(walls.some((w) => w.kind === 'deck-railing')).toBe(false);
      expect(sortedKeys(joinSegments(walls.filter((w) => w.a.y === 240 && w.b.y === 240)))).toEqual([segKey(P(0, 240), P(360, 240))]);
      expect(s.rooms(L2)).toHaveLength(1);
    }
  });
});
