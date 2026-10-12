import { describe, expect, it } from 'vitest';
import { emptyPlan, PlanStore, type PlacedObject } from '../../core/model';
import { catalog } from '../../core/registry';
import './index';
import { ID } from './ids';
import { elecMeta } from './items';
import { electricalSettings } from './types';
import { bowThrough, wireMid } from './wiring';

const obj = (id: string, catalogId: string, x: number, levelId = 'L1'): PlacedObject => ({
  id,
  levelId,
  catalogId,
  x,
  y: 0,
  rotation: 0,
  width: 3,
  depth: 1,
  height: 4.5,
  elevation: 46,
});

describe('electrical plan data', () => {
  it('adds the Electrical Plan layer set and default heights on load', () => {
    const store = new PlanStore();
    store.load(emptyPlan());
    expect(store.data.layerSets.some((s) => s.name === 'Electrical Plan')).toBe(true);
    expect(store.data.wires).toEqual([]);
    expect(store.data.settings.electrical?.outletHeight).toBe(14);
    expect(store.data.settings.electrical?.switchHeight).toBe(48);
  });

  it('keeps wires through save/load and drops them with their devices', () => {
    const d = emptyPlan();
    d.objects.push(obj('s', ID.switch1, 0), obj('l1', ID.flush, 50), obj('l2', ID.flush, 100));
    d.wires = [
      { id: 'w1', levelId: 'L1', from: 's', to: 'l1' },
      { id: 'w2', levelId: 'L1', from: 'l1', to: 'l2' },
      { id: 'dup', levelId: 'L1', from: 'l1', to: 's' },
      { id: 'dangling', levelId: 'L1', from: 's', to: 'missing' },
    ];
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(d)));
    store.commit(() => {});
    store.commit((x) => x.objects.push(obj('l3', ID.flush, 150)));
    expect(store.data.wires!.map((w) => w.id)).toEqual(['w1', 'w2']);
    // Save / load round trip.
    const again = new PlanStore();
    again.load(JSON.parse(JSON.stringify(store.data)));
    expect(again.data.wires).toEqual(store.data.wires);
    // Deleting a light removes its connections; undo brings both back.
    store.commit((x) => (x.objects = x.objects.filter((o) => o.id !== 'l1')));
    expect(store.data.wires).toEqual([]);
    store.undo();
    expect(store.data.wires!.length).toBe(2);
  });

  it('registers the whole library with electrical metadata', () => {
    for (const id of Object.values(ID)) {
      const item = catalog.get(id);
      expect(item, id).toBeDefined();
      expect(item!.layer).toBe(id === ID.addedLight ? 'light-sources' : 'electrical');
      expect(/^(Electrical|Lighting)\//.test(item!.category)).toBe(true);
      expect(elecMeta(id)).toBeDefined();
    }
    // Wall devices sit at code heights (to their centre).
    const centre = (id: string): number => catalog.get(id)!.elevation! + catalog.get(id)!.height / 2;
    expect(centre(ID.outletDuplex)).toBe(14);
    expect(centre(ID.switch1)).toBe(48);
    expect(catalog.get(ID.flush)!.lights!(obj('x', ID.flush, 0))[0].lumens).toBe(1600);
  });

  it('fills Electrical Defaults (Default Library Objects, heights, connection defaults) and keeps old counter heights', () => {
    const d = emptyPlan();
    d.settings.electrical = { counterHeight: 44, library: { lightCeiling: ID.recessed6 } as never };
    d.wires = [{ id: 'w', levelId: 'L1', from: 'a', to: 'b', bow: 0.35, label: 'A1' }];
    const store = new PlanStore();
    store.load(d);
    const s = electricalSettings(store.data.settings);
    expect(s.aboveCabinet).toBe(8);
    expect(s.cabinetSide).toBe(32);
    expect(s.useDefaultHeights).toBe(true);
    expect(s.library.lightCeiling).toBe(ID.recessed6);
    expect(s.library.outlet110).toBe(ID.outletDuplex);
    expect(s.library.outletGfci).toBe(ID.outletGfci);
    expect(s.curvature).toBe(0.2);
    expect(s.lineStyle).toBe('dashed');
    expect(s.lightSet).toBeNull();
    expect(store.data.lightSets).toEqual([]);
  });

  it('keeps a connection curvature and label through save and load', () => {
    const d = emptyPlan();
    d.objects.push(obj('s', ID.switch1, 0), obj('l1', ID.flush, 50));
    d.wires = [{ id: 'w1', levelId: 'L1', from: 's', to: 'l1', bow: -0.3, label: 'Circuit 3' }];
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(d)));
    expect(store.data.wires).toEqual([{ id: 'w1', levelId: 'L1', from: 's', to: 'l1', bow: -0.3, label: 'Circuit 3' }]);
  });

  it('bends a connection through its middle handle and back (Reset Curvature)', () => {
    const a = { x: 0, y: 0 };
    const b = { x: 100, y: 0 };
    const mid = wireMid(a, b, 0.2);
    expect(Math.abs(mid.y)).toBeCloseTo(20, 6);
    expect(bowThrough(a, b, mid)).toBeCloseTo(0.2, 6);
    // Dragging the handle to the other side flips the bow; the same from either end.
    expect(bowThrough(a, b, { x: 50, y: -mid.y })).toBeCloseTo(-0.2, 6);
    expect(wireMid(b, a, 0.2)).toEqual(mid);
  });
});
