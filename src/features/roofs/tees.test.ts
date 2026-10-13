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
import { editTools } from '../../core/edit-tools';
import { dist } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, type PlanData, type Wall } from '../../core/model';
import { estimators, propsProviders, type Build3DContext, type PropSection } from '../../core/registry';
import { bothForms, ellPlan, FIXTURES, fixtureApp, polyKey, ptKey, segKey, sortedKeys, wholeForm } from '../../core/tee-fixtures';
import { topsDiffer, wallTopSamples, wallTopsAt } from '../ceilings/tees-kit';
import { fakeCtx } from '../ceilings/test-kit';
import { wallHooks } from '../walls/index';
import { exteriorMaterialId, roofWallProfile } from './build3d';
import { topOfPlate } from './planespec';
import { applyRoofStyle, STYLE_OPTIONS } from './styles';
import { roofSettings } from './types';

// The roofs feature adds its wall hook in init: walls under a roof edge rise to the roof.
wallHooks.topProfile.push((ctx: Build3DContext, w: Wall) => roofWallProfile(ctx, w));

const r2 = (x: number): number => Math.round(x * 100) / 100;

/** Every roof plane by its outline, pitch, slope direction and height. */
const planes = (s: PlanStore): string[] =>
  (s.data.roofPlanes ?? []).map((p) => `${p.levelId} ${polyKey(p.outline)} p${r2(p.pitch)} up${ptKey(p.up)} h${r2(p.baseHeight)}`).sort();

const tops = (s: PlanStore, pts = wallTopSamples(s)): Record<string, number> => wallTopsAt(fixtureApp(s), pts);

/** The roof directives over each exterior stretch, keyed by where the stretch is. */
const directives = (s: PlanStore): Record<string, string> => {
  const out: Record<string, string> = {};
  for (const level of s.data.levels) {
    for (const [id, list] of s.exteriorStretches(level.id)) for (const st of list) out[`${level.id} ${segKey(st.a, st.b)}`] = JSON.stringify(s.wall(id)?.roof ?? {});
  }
  return out;
};

/** The roofing materials list. */
const estimate = (s: PlanStore): string[] => (estimators.get('roofs')?.estimate(fixtureApp(s)) ?? []).map((l) => `${l.code} ${l.qty} ${l.notes ?? ''}`);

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
    it(`${name}: the same roof planes, roofing and wall tops for every roof style`, async () => {
      for (const style of STYLE_OPTIONS) {
        const { split, whole } = await bothForms(builder, { registries: false });
        for (const s of [split, whole]) s.commit((d) => applyRoofStyle(d, style.value, 8, roofSettings(d.settings)));
        expect(directives(whole), style.value).toEqual(directives(split));
        expect(planes(whole), style.value).toEqual(planes(split));
        expect(estimate(whole), style.value).toEqual(estimate(split));
        const pts = wallTopSamples(whole);
        expect(topsDiffer(tops(whole, pts), tops(split, pts)), style.value).toEqual([]);
      }
    });
  }

  it('bears the roof on a raked wall where the stretch under each eave starts', async () => {
    // The raked fixture's top wall (96" up to 144"), with the wall inside teeing into it at x = 60 instead of
    // 120: the eave over the longer stretch, past the T, is the one that counts, as over the longer piece.
    const raked = (): PlanData => {
      const d = emptyPlan();
      const P = (x: number, y: number) => ({ x, y });
      addWall(d, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 } as Partial<Wall>);
      addWall(d, 'L1', P(240, 0), P(240, 180), 6, 96);
      addWall(d, 'L1', P(240, 180), P(0, 180), 6, 96);
      addWall(d, 'L1', P(0, 180), P(0, 0), 6, 96);
      addWall(d, 'L1', P(60, 0), P(60, 180), 4.5, 96);
      return d;
    };
    for (const gableLine of [false, true]) {
      const build = (): PlanData => {
        const d = raked();
        // A Gable/Roof Line outside the raked wall, over the longer stretch.
        if (gableLine) d.gableLines = [{ id: 'gl1', levelId: 'L1', a: { x: 120, y: -24 }, b: { x: 200, y: -24 } }];
        return d;
      };
      const { split, whole } = await bothForms(build, { registries: false });
      expect(whole.data.walls.length).toBe(split.data.walls.length - 2);
      expect(planes(whole)).toEqual(planes(split));
    }
    // The roof styles start upper pitches (gambrel, mansard, Dutch gable) over it at the same height.
    for (const style of STYLE_OPTIONS) {
      const { split, whole } = await bothForms(raked, { registries: false });
      for (const s of [split, whole]) s.commit((d) => applyRoofStyle(d, style.value, 8, roofSettings(d.settings)));
      expect(planes(whole), style.value).toEqual(planes(split));
    }
  });

  it('finds the same top plate under every roof plane', async () => {
    for (const [name, builder] of Object.entries(FIXTURES)) {
      const { split, whole } = await bothForms(builder, { registries: false });
      const plates = (s: PlanStore): string[] =>
        (s.data.roofPlanes ?? []).map((p) => `${polyKey(p.outline)} ${r2(topOfPlate(s.data, p, s.elevation(p.levelId)) ?? NaN)}`).sort();
      expect(plates(whole), name).toEqual(plates(split));
    }
  });

  it('raises a partly exterior wall only along its exterior stretches', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    const pts = wallTopSamples(whole);
    const top = tops(whole, pts);
    expect(topsDiffer(top, tops(split, pts))).toEqual([]);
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
    expect(topsDiffer(top, tops(split, pts))).toEqual([]);
    // Exterior above the wing: the wall keeps its 150" top; beside it the knee wall comes down to the roof.
    expect(top[`L1|${ptKey({ x: 240, y: 30 })}`]).toBe(150);
    expect(top[`L1|${ptKey({ x: 240, y: 70 })}`]).toBeLessThan(150);
  });

  it('offers the exterior Roof Options and Knee Wall by stretch', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    const provider = propsProviders.get('roofs-wall')!;
    const labels = (s: PlanStore, w: Wall): string[] => {
      const r = provider.sections(fixtureApp(s), { type: 'wall', id: w.id });
      return (r ? ([] as PropSection[]).concat(r) : []).flatMap((sec) => sec.fields.map((f) => f.label ?? ''));
    };
    const pieces = along240(split.data);
    expect(pieces).toHaveLength(3);
    for (const w of pieces) {
      const exterior = split.exteriorStretches('L1').has(w.id);
      expect(labels(split, w).includes('Roof over wall')).toBe(exterior);
      expect(labels(split, w).includes('Knee Wall')).toBe(!exterior);
    }
    // The whole wall is exterior above the wing and interior beside it: both.
    const [W] = along240(whole.data);
    expect(labels(whole, W)).toContain('Roof over wall');
    expect(labels(whole, W)).toContain('Knee Wall');
    const app = fixtureApp(whole);
    const sections = ([] as PropSection[]).concat(provider.sections(app, { type: 'wall', id: W.id }) ?? []);
    const knee = sections.flatMap((s) => s.fields).find((f) => f.label === 'Knee Wall')!;
    (knee as { set: (v: boolean) => void }).set(true);
    expect(whole.wall(W.id)!.roof?.knee).toBe(true);
  });

  it('makes gables over doors and windows on exterior stretches only, on the outside', async () => {
    const split = load(reverse240(ellPlan()));
    const whole = load(reverse240(wholeForm(ellPlan())));
    const tool = editTools.get('roofs.gableOverOpening')!;
    let made = 0;
    for (const o of split.data.openings) {
      const refs = [{ type: 'opening', id: o.id }];
      const applies = tool.appliesTo!(fixtureApp(split), refs);
      expect(tool.appliesTo!(fixtureApp(whole), refs), o.id).toBe(applies);
      if (!applies) continue;
      for (const s of [split, whole]) void tool.run!(fixtureApp(s), refs);
      made++;
    }
    // The window above the wing (and the ones in the outside walls) get gables; the door beside the wing does not.
    expect(made).toBe(5);
    expect(sortedKeys(whole.data.gableLines ?? [])).toEqual(sortedKeys(split.data.gableLines ?? []));
    const onRight = (whole.data.gableLines ?? []).filter((g) => Math.abs(g.a.x - g.b.x) < 1e-6 && g.a.x > 240);
    expect(onRight.map((g) => g.a.x)).toEqual([244, 364]);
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
