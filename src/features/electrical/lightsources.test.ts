import { describe, expect, it } from 'vitest';
import { emptyPlan, type PlacedObject } from '../../core/model';
import { catalog, type CatalogItem } from '../../core/registry';
import './index';
import { ID } from './ids';
import { fixtureSources, lightState, setBrightness, setFixtureKelvin, setFixtureLumens, setLightsOn, sourceDir, sourceLocal, specToSource } from './lightsources';
import { electricalSettings } from './types';

const place = (catalogId: string, extra: Partial<PlacedObject> = {}): PlacedObject => {
  const item = catalog.get(catalogId)!;
  return { id: 'f1', levelId: 'L1', catalogId, x: 0, y: 0, rotation: 0, width: item.width, depth: item.depth, height: item.height, elevation: 80, props: { ...(item.defaultProps ?? {}) }, ...extra };
};

describe('light sources (LIGHT DATA)', () => {
  it('turns library light specs into editable sources and back to the same position', () => {
    for (const id of [ID.flush, ID.recessed6, ID.sconce, ID.pathLight, ID.fanLight]) {
      const o = place(id);
      const item = catalog.get(id) as CatalogItem;
      const specs = item.lights!(o);
      const srcs = fixtureSources(o, item);
      expect(srcs).toHaveLength(specs.length);
      const mount = item.mount === 'wall' ? 'wall' : item.mount === 'ceiling' ? 'ceiling' : 'floor';
      specs.forEach((spec, i) => {
        const p = sourceLocal(o, mount, srcs[i]);
        expect(p[0]).toBeCloseTo(spec.position[0], 1);
        expect(p[1]).toBeCloseTo(spec.position[1], 1);
        expect(p[2]).toBeCloseTo(spec.position[2], 1);
      });
    }
  });

  it('describes a downlight as a spot pointing straight down with its full cone angle', () => {
    const o = place(ID.recessed6);
    const [src] = fixtureSources(o, catalog.get(ID.recessed6));
    expect(src.type).toBe('spot');
    expect(src.tilt).toBeCloseTo(-90, 3);
    expect(src.cutoff).toBe(116);
    const d = sourceDir(src);
    expect(d[1]).toBeCloseTo(-1, 6);
  });

  it('measures the direction of an aimed spot in plan, counter-clockwise from the right', () => {
    const spec = { type: 'spot' as const, position: [0, 10, 0] as [number, number, number], target: [0, 10, 100] as [number, number, number], lumens: 500 };
    // Rotation 0: local +z (the object's front) is plan +y, i.e. down the screen: 270 degrees.
    const a = specToSource(place(ID.flood), catalog.get(ID.flood), spec, 0, 500, 3000);
    expect(a.tilt).toBeCloseTo(0, 3);
    expect(a.direction).toBeCloseTo(270, 3);
    const d = sourceDir(a);
    expect(d[2]).toBeCloseTo(1, 6);
    // Rotated a quarter turn clockwise, the front points to plan -x: 180 degrees.
    const b = specToSource(place(ID.flood, { rotation: Math.PI / 2 }), catalog.get(ID.flood), spec, 0, 500, 3000);
    expect(b.direction).toBeCloseTo(180, 3);
  });

  it('scales the fixture total and recolours every source', () => {
    const o = place(ID.vanity);
    const item = catalog.get(ID.vanity);
    const before = fixtureSources(o, item);
    setFixtureLumens(o, item, 3000);
    expect(fixtureSources(o, item).reduce((s, x) => s + x.lumens, 0)).toBeCloseTo(3000, -1);
    setFixtureKelvin(o, item, 4000);
    expect(fixtureSources(o, item).every((s) => s.kelvin === 4000)).toBe(true);
    expect(fixtureSources(o, item)).toHaveLength(before.length);
  });

  it('keeps On and Brightness per Light Set, the Default Set on the fixture', () => {
    const d = emptyPlan();
    const o = place(ID.flush);
    d.objects.push(o);
    expect(lightState(d, o)).toEqual({ on: true, brightness: 1 });
    setBrightness(d, [o.id], 50);
    expect(lightState(d, o).brightness).toBe(0.5);
    d.lightSets = [{ id: 's1', name: 'Night', on: {}, brightness: {} }];
    d.settings.electrical = { ...electricalSettings(d.settings), lightSet: 's1' };
    expect(lightState(d, d.objects[0]).on).toBe(false);
    setLightsOn(d, [o.id], true);
    expect(lightState(d, d.objects[0])).toEqual({ on: true, brightness: 1 });
    // The fixture's own (Default Set) state is untouched.
    expect(d.objects[0].props?.brightness).toBe(50);
    d.settings.electrical = { ...electricalSettings(d.settings), lightSet: null };
    expect(lightState(d, d.objects[0]).brightness).toBe(0.5);
  });
});
