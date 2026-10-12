import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addLevel, PlanStore, samplePlan } from '../../core/model';
import { entityTypes } from '../../core/registry';
import './normalize';
import './planes';

function fakeApp(): App {
  const store = new PlanStore();
  store.load(samplePlan());
  return { store, levelId: store.data.levels[0].id, editor: { zoom: 1 } } as unknown as App;
}

const roofPlane = entityTypes.get('roofPlane')!;

describe('roof plane entity', () => {
  it('stays automatic when moved with its walls, becomes manual when moved alone', () => {
    const app = fakeApp();
    const id = app.store.data.roofPlanes![0].id;
    app.store.commit((d) => roofPlane.translate!(d, id, { x: 12, y: 0 }, [{ type: 'roofPlane', id }]));
    const moved = app.store.data.roofPlanes!.find((p) => p.id === id)!;
    expect(moved.auto).toBe(false);
    // The automatic roof does not put another plane over the one the user moved.
    expect(app.store.data.roofPlanes!.filter((p) => p.id === id)).toHaveLength(1);
    const app2 = fakeApp();
    const id2 = app2.store.data.roofPlanes![0].id;
    app2.store.commit((d) => roofPlane.translate!(d, id2, { x: 12, y: 0 }, [{ type: 'roofPlane', id: id2 }, { type: 'wall', id: d.walls[0].id }]));
    expect(app2.store.data.roofPlanes!.find((p) => p.id === id2)!.auto).toBe(true);
  });

  it('pastes a manual copy on another floor at that floor’s height', () => {
    const app = fakeApp();
    let upper = '';
    app.store.commit((d) => {
      upper = addLevel(d, 'above').id;
    });
    const src = app.store.data.roofPlanes![0];
    const data = JSON.parse(JSON.stringify(roofPlane.copy!(app, src.id)));
    let newId: string | null = null;
    app.store.commit((d) => {
      newId = roofPlane.paste!(d, data, upper, { x: 0, y: 0 });
    });
    const copy = app.store.data.roofPlanes!.find((p) => p.id === newId)!;
    expect(copy.auto).toBe(false);
    expect(copy.levelId).toBe(upper);
    expect(copy.baseHeight - src.baseHeight).toBeCloseTo(app.store.elevation(upper), 6);
  });

  it('deleting an automatic plane turns auto rebuild off so the delete sticks', () => {
    const app = fakeApp();
    const id = app.store.data.roofPlanes![0].id;
    app.store.commit((d) => roofPlane.remove!(d, id));
    expect(app.store.data.settings.autoRoof).toBe(false);
    expect(app.store.data.roofPlanes!.some((p) => p.id === id)).toBe(false);
    app.store.undo();
    expect(app.store.data.settings.autoRoof).toBe(true);
    expect(app.store.data.roofPlanes!.some((p) => p.id === id)).toBe(true);
  });
});
