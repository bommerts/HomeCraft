import { describe, expect, it } from 'vitest';
import { emptyPlan, PlanStore } from '../../core/model';
import { materialDefs } from '../../core/registry';
import { customDef, draftFrom, sanitizeCustom, usageCount, type CustomMaterial } from './custom';
import { LIBRARY } from './library';

describe('custom materials', () => {
  it('sanitizes stored data', () => {
    const list = sanitizeCustom([
      { id: 'custom:a', name: 'A', color: '#AABBCC', roughness: 7, metalness: -1, opacity: 0 },
      { id: 'custom:a', name: 'duplicate' },
      { name: 'no id' },
      'junk',
      { id: 'custom:b', color: 'red', tile: [0, 'x'] },
    ]);
    expect(list.map((m) => m.id)).toEqual(['custom:a', 'custom:b']);
    expect(list[0]).toMatchObject({ color: '#aabbcc', roughness: 1, metalness: 0, opacity: 0.02 });
    expect(list[1].name).toBe('Custom Material');
    expect(list[1].color).toBe('#c8c4bc');
    expect(list[1].tile).toEqual([0.1, 48]);
  });

  it('feeds the colours into the pattern and keeps the swatch colour', () => {
    const cm: CustomMaterial = { id: 'custom:x', name: 'X', color: '#336699', accent: '#eeeeee', roughness: 0.5, metalness: 0, opacity: 1, texture: 'brick', tile: [32, 32] };
    const def = customDef(cm);
    expect(def.category).toBe('My Materials');
    expect(def.textureParams).toMatchObject({ color: '#336699', joint: '#eeeeee' });
    expect(def.tint).toBe('#ffffff');
    expect(def.color).toBe('#336699');
  });

  it('blends imported images with their tint', () => {
    const def = customDef({ id: 'asset:t1', name: 'Img', color: '#808080', imageColor: '#808080', tint: '#ff0000', roughness: 0.8, metalness: 0, opacity: 1, texture: 'asset:t1', tile: [48, 30] });
    expect(def.texture).toBe('asset:t1');
    expect(def.tint).toBe('#ff0000');
    expect(def.color).toBe('#800000');
    expect(def.tile).toEqual([48, 30]);
  });

  it('copies a library material into an editable draft', () => {
    const brick = LIBRARY.find((m) => m.id === 'brick-red')!;
    const d = draftFrom(brick);
    expect(d.id.startsWith('custom:')).toBe(true);
    expect(d.basedOn).toBe('brick-red');
    expect(d.color).toBe(String(brick.textureParams!.color));
    expect(d.accent).toBe(String(brick.textureParams!.joint));
    const def = customDef(d);
    expect(def.textureParams).toMatchObject(brick.textureParams!);
  });

  it('registers a plan’s custom materials when it loads, and survives a save/load round trip', () => {
    const plan = emptyPlan();
    plan.customMaterials = [{ id: 'custom:rt', name: 'Round Trip', color: '#123456', roughness: 0.4, metalness: 0.2, opacity: 1 }];
    plan.materials['w1:left'] = 'custom:rt';
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(plan)));
    expect(materialDefs.get('custom:rt')?.name).toBe('Round Trip');
    store.load(JSON.parse(JSON.stringify(store.data)));
    expect(store.data.customMaterials?.[0].color).toBe('#123456');
    expect(usageCount(store.data, 'custom:rt')).toBe(1);
  });
});
