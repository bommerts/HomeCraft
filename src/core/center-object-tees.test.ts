// Center Object on a wall that stays whole where others tee into it (Chief):
// the selection is centred between the T-junctions around the click, as on
// the wall split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import { editTools, runEditTool } from './edit-tools';
import { createTestEditor } from './editor-test-env';
import type { Vec2 } from './geometry';
import { pointOnWall, type PlanData } from './model';
import { ptKey, rakedPlan, wholeForm } from './tee-fixtures';

/** Center the opening `id` on the wall clicked at `at`; where it ends up in plan. */
async function centred(plan: PlanData, id: string, at: Vec2): Promise<string> {
  const t = await createTestEditor({ zoom: 1 });
  t.app.store.load(plan);
  t.app.setLevel('L1');
  t.app.select([{ type: 'opening', id }]);
  runEditTool(t.app, editTools.get('edit.center')!, t.app.selection);
  expect(t.app.tool).toBe('edit-center');
  t.click(at);
  const o = t.app.store.opening(id)!;
  return ptKey(pointOnWall(t.app.store.wall(o.wallId)!, o.offset));
}

describe('Center Object between T-junctions', () => {
  // The raked plan's top wall has walls teeing in at x = 120 (below) and x = 180 (above).
  for (const [id, at, want] of [
    ['o1', { x: 90, y: 0 }, '60.00,0.00'],
    ['o3', { x: 230, y: 0 }, '210.00,0.00'],
  ] as const) {
    it(`centres ${id} on the stretch clicked, whole or split`, async () => {
      expect(await centred(rakedPlan(), id, at)).toBe(want);
      expect(await centred(wholeForm(rakedPlan()), id, at)).toBe(want);
    });
  }
});
