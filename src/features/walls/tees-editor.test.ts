// Whole walls at T-junctions in the plan editor, every feature loaded
// (tees.test.ts compares the walls feature alone): the end of a wall teeing
// into a whole wall, dragged by its handle or from a press on that wall near
// the T, slides along it just as along the pieces of a wall split there; and
// continuous drawing goes on from a corner on a whole wall's middle.

import { describe, expect, it } from 'vitest';
import { createTestEditor, type TestEditor } from '../../core/editor-test-env';
import { closestOnSegment, dist, type Vec2 } from '../../core/geometry';
import { clone, emptyPlan, type PlanData } from '../../core/model';
import { features, layers } from '../../core/registry';
import { addSplitWall, joinSegments, mergeAtTees, segKey, sortedKeys, wholeForm } from '../../core/tee-fixtures';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** A 30' x 20' box; a wall at x = 120 tees into the middle of its top and bottom walls, split there (as older plans have them). */
function teePlan(): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const box = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addSplitWall(d, L, box[i], box[(i + 1) % 4], 6, 96);
  addSplitWall(d, L, P(120, 0), P(120, 240), 4.5, 96);
  return d;
}

/**
 * A plan editor at 1 px per inch on `plan` with the walls feature started
 * (its corner press hook) and Select Objects active, the automatic roof
 * hidden (its planes would cover the walls' outer faces).
 */
async function editor(plan: PlanData): Promise<TestEditor> {
  const t = await createTestEditor();
  const app = t.app as unknown as { isLayerVisible: (id: string, setId?: string) => boolean };
  app.isLayerVisible = (id) => id !== 'roof' && (layers.get(id)?.visible ?? true);
  t.app.store.load(plan);
  features.get('walls')?.init?.(t.app);
  t.editor.invalidate();
  t.setTool('select');
  return t;
}

/** The walls as joined runs, by thickness. */
function shapes(t: TestEditor): string[] {
  const by = new Map<number, Vec2[][]>();
  for (const w of t.app.store.wallsOn(t.app.levelId)) by.set(w.thickness, [...(by.get(w.thickness) ?? []), [w.a, w.b]]);
  return [...by].flatMap(([k, segs]) => sortedKeys(joinSegments(segs.map(([a, b]) => ({ a, b })))).map((x) => `${k} ${x}`)).sort();
}

/** The same gesture on the plan split at its T's and on the plan with those walls whole: the walls come out the same. */
async function bothForms(gesture: (t: TestEditor) => void): Promise<{ split: string[]; whole: string[] }> {
  const plan = teePlan();
  const out: string[][] = [];
  for (const form of [clone(plan), wholeForm(plan)]) {
    const t = await editor(form);
    gesture(t);
    out.push(shapes(t));
  }
  return { split: out[0], whole: out[1] };
}

describe('the end of a wall teeing into a whole wall', () => {
  it('slides along that wall when its end handle is dragged, as along the pieces of a split wall', async () => {
    // To Allowed Angles of the wall turning about its far end: 15° either way, 30°.
    for (const to of [P(185, 5), P(55, -3), P(258, 10)]) {
      const { split, whole } = await bothForms((t) => {
        const stem = t.app.store.wallsOn(t.app.levelId).find((w) => w.a.x === 120 && w.b.x === 120)!;
        t.app.select({ type: 'wall', id: stem.id });
        t.drag(P(120, 0), to, { steps: 8 });
      });
      expect(whole, `${to.x},${to.y}`).toEqual(split);
      // The top wall is still one straight run from corner to corner, and the end moved.
      expect(whole.some((k) => k.endsWith(segKey(P(0, 0), P(360, 0))))).toBe(true);
      expect(whole.some((k) => k.endsWith(segKey(P(120, 0), P(120, 240))))).toBe(false);
    }
  });

  it('slides along it from a press on that wall near the T', async () => {
    for (const [press, to] of [
      [P(123, 1), P(170, 40)],
      [P(117, -1), P(80, 30)],
    ]) {
      const { split, whole } = await bothForms((t) => t.drag(press, to, { steps: 8 }));
      expect(whole, `${press.x},${press.y}`).toEqual(split);
      expect(whole.some((k) => k.endsWith(segKey(P(0, 0), P(360, 0))))).toBe(true);
    }
  });
});

describe('continuous drawing', () => {
  it('goes on from a corner on the middle of a whole wall (a T)', async () => {
    const t = await editor(wholeForm(teePlan()));
    t.setTool('wall');
    t.click(P(60, -120), { alt: true });
    t.click(P(60, 0));
    const at = (p: Vec2): boolean => t.app.store.wallsOn(t.app.levelId).some((w) => closestOnSegment(p, w.a, w.b).d < 0.5 && dist(p, w.a) > 1 && dist(p, w.b) > 1);
    // The top wall is whole again (as Auto Merge Collinear Walls will keep it): the corner drawing goes on from is on its middle.
    t.app.store.commit((d) => void mergeAtTees(d));
    expect(at(P(60, 0))).toBe(true);
    t.click(P(180, -120));
    // A wall from that corner to the click (at 45°, on the snap grid).
    const drawn = (w: { a: Vec2; b: Vec2 }): boolean => (dist(w.a, P(60, 0)) < 0.5 && dist(w.b, P(180, -120)) < 1) || (dist(w.b, P(60, 0)) < 0.5 && dist(w.a, P(180, -120)) < 1);
    expect(t.app.store.wallsOn(t.app.levelId).some(drawn)).toBe(true);
  });
});
