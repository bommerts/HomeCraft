// Roofs on whole walls at T-junctions. Chief keeps a wall whole where another
// wall's end meets its middle, so one wall can be exterior along part of its
// length only (a wing or a garage tees into it). The split and whole forms of
// the parity fixtures (core/tee-fixtures.ts) must give the same roof planes,
// wall tops under the roof, Roof panel options and gables over openings,
// compared by where they are. Only the features the roof builds on are
// loaded: wall types give a partly exterior whole wall one type (and
// thickness) over its whole length, by design, which moves its faces.

import { describe, expect, it } from 'vitest';
import '../walls/index';
import '../rooms/index';
import '../decks/index';
import '../ceilings/index';
import './index';
import { dist } from '../../core/geometry';
import { PlanStore, type PlanData, type Wall } from '../../core/model';
import type { Build3DContext } from '../../core/registry';
import { bothForms, ellPlan, FIXTURES, fixtureApp, polyKey, ptKey, wholeForm } from '../../core/tee-fixtures';
import { wallTopSamples, wallTopsAt } from '../ceilings/tees-kit';
import { fakeCtx } from '../ceilings/test-kit';
import { wallHooks } from '../walls/index';
import { exteriorMaterialId, roofWallProfile } from './build3d';
import { applyRoofStyle, STYLE_OPTIONS } from './styles';
import { roofSettings } from './types';

// The roofs feature adds its wall hook in init: walls under a roof edge rise to the roof.
wallHooks.topProfile.push((ctx: Build3DContext, w: Wall) => roofWallProfile(ctx, w));

const r2 = (x: number): number => Math.round(x * 100) / 100;

/** Every roof plane by its outline, pitch, slope direction and height. */
const planes = (s: PlanStore): string[] =>
  (s.data.roofPlanes ?? []).map((p) => `${p.levelId} ${polyKey(p.outline)} p${r2(p.pitch)} up${ptKey(p.up)} h${r2(p.baseHeight)}`).sort();

const tops = (s: PlanStore, pts = wallTopSamples(s)): Record<string, number> => wallTopsAt(fixtureApp(s), pts);

/** Walls along x = 240 (the ell's box right wall: exterior above the wing, interior beside it). */
const along240 = (d: PlanData): Wall[] => d.walls.filter((w) => w.levelId === 'L1' && w.a.x === 240 && w.b.x === 240);

/** Draw the walls along x = 240 the other way (bottom to top): their left side faces the wing and the outside. */
function reverse240(d: PlanData): PlanData {
  for (const w of along240(d)) {
    const L = dist(w.a, w.b);
    [w.a, w.b] = [w.b, w.a];
    for (const o of d.openings) if (o.wallId === w.id) o.offset = L - o.offset;
  }
  return d;
}

const load = (d: PlanData): PlanStore => {
  const s = new PlanStore();
  s.load(d);
  return s;
};

describe('roofs on whole walls at T-junctions', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`${name}: the same roof planes and wall tops for every roof style`, async () => {
      for (const style of STYLE_OPTIONS) {
        const { split, whole } = await bothForms(builder, { registries: false });
        for (const s of [split, whole]) s.commit((d) => applyRoofStyle(d, style.value, 8, roofSettings(d.settings)));
        expect(planes(whole), style.value).toEqual(planes(split));
        const pts = wallTopSamples(whole);
        expect(tops(whole, pts), style.value).toEqual(tops(split, pts));
      }
    });
  }

  it('raises a partly exterior wall only along its exterior stretches', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    const pts = wallTopSamples(whole);
    const top = tops(whole, pts);
    expect(top).toEqual(tops(split, pts));
    // Beside the wing the wall is interior: it keeps its flat top under the roof.
    expect(top[`L1|${ptKey({ x: 240, y: 70 })}`]).toBe(96);
  });

  it('follows the roof down along the interior stretches of a knee wall', () => {
    // The box's right wall is 150" high: above the roof beside the wing, where a knee wall follows the roof down.
    const tall = (d: PlanData): PlanData => {
      for (const w of along240(d)) w.height = 150;
      return d;
    };
    const splitPlan = tall(ellPlan());
    for (const w of along240(splitPlan)) if (Math.max(w.a.y, w.b.y) > 60) w.roof = { knee: true };
    const wholePlan = wholeForm(tall(ellPlan()));
    expect(along240(wholePlan)).toHaveLength(1);
    along240(wholePlan)[0].roof = { knee: true };
    const split = load(splitPlan);
    const whole = load(wholePlan);
    expect(planes(whole)).toEqual(planes(split));
    const pts = wallTopSamples(whole);
    const top = tops(whole, pts);
    expect(top).toEqual(tops(split, pts));
    // Exterior above the wing: the wall keeps its 150" top; beside it the knee wall comes down to the roof.
    expect(top[`L1|${ptKey({ x: 240, y: 30 })}`]).toBe(150);
    expect(top[`L1|${ptKey({ x: 240, y: 70 })}`]).toBeLessThan(150);
  });

  it('takes the outside material from the outside face of an exterior stretch', () => {
    // The box's right wall first, painted differently on each side; drawn bottom to top its left side faces out.
    const paint = (d: PlanData): PlanData => {
      reverse240(d);
      const right = along240(d);
      d.walls = [...right, ...d.walls.filter((w) => !right.includes(w))];
      for (const w of right) {
        d.materials[`${w.id}:left`] = 'outside-paint';
        d.materials[`${w.id}:right`] = 'inside-paint';
      }
      return d;
    };
    for (const s of [load(paint(ellPlan())), load(paint(wholeForm(ellPlan())))]) {
      expect(exteriorMaterialId(fakeCtx(fixtureApp(s)), 'L1')).toBe('outside-paint');
    }
  });
});
