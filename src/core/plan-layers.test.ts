import { describe, expect, it } from 'vitest';
import type { Prim } from './drawing';
import { emptyPlan, PlanStore } from './model';
import { addUserLayer, applyLayerOverrides, layerOverride, syncUserLayers, USER_LAYER_GROUP } from './plan-layers';
import { layers } from './registry';

describe('user layers and object layers', () => {
  it('registers the plan’s user layers and drops deleted ones', () => {
    const d = emptyPlan();
    const id = addUserLayer(d, 'Electrical Notes');
    syncUserLayers(d);
    expect(layers.get(id)).toMatchObject({ name: 'Electrical Notes', group: USER_LAYER_GROUP });
    d.userLayers = [];
    syncUserLayers(d);
    expect(layers.get(id)).toBeUndefined();
  });

  it('draws an entity on the layer it was put on', () => {
    const d = emptyPlan();
    d.objectLayers = { 'object:o1': 'user:x' };
    const prims: Prim[] = [
      { k: 'poly', pts: [], layer: 'objects', ref: { type: 'object', id: 'o1' } },
      { k: 'poly', pts: [], layer: 'objects', ref: { type: 'object', id: 'o2' } },
      { k: 'poly', pts: [], layer: 'walls' },
    ];
    applyLayerOverrides(d, prims);
    expect(prims.map((p) => p.layer)).toEqual(['user:x', 'objects', 'walls']);
    expect(layerOverride(d, { type: 'object', id: 'o1' })).toBe('user:x');
  });

  it('forgets the layer of deleted objects and of deleted user layers, and undoes with the plan', () => {
    const s = new PlanStore();
    const d = emptyPlan();
    d.objects = [{ id: 'o1', levelId: 'L1', catalogId: 'x', x: 0, y: 0, rotation: 0, width: 1, depth: 1, height: 1, elevation: 0 }];
    s.load(d);
    let layer = '';
    s.commit((p) => {
      layer = addUserLayer(p, 'Notes');
      p.objectLayers = { 'object:o1': layer, 'object:gone': 'cad' };
    });
    expect(s.data.objectLayers).toEqual({ 'object:o1': layer });
    s.commit((p) => (p.userLayers = []));
    expect(s.data.objectLayers).toBeUndefined();
    s.undo();
    expect(s.data.objectLayers).toEqual({ 'object:o1': layer });
  });
});
