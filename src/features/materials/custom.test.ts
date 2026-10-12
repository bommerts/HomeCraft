import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addWall, emptyPlan, migrate, PlanStore } from '../../core/model';
import { materialDefs, registerMaterial, type MaterialDef } from '../../core/registry';
import { blendedMaterial, paintBlended, PAINTED } from './blend';
import {
  customDef,
  draftFrom,
  isPlanOnly,
  originalDef,
  PLAN_CATEGORY,
  registerOriginal,
  sanitizeCustom,
  syncCustomMaterials,
  usageCount,
  type CustomMaterial,
} from './custom';
import { registerGenerators } from './texgen';
import { LIBRARY } from './library';
import { adoptUserMaterials, createPlanMaterialsLibrary, deleteFromLibrary, userEntries } from './user-library';

registerGenerators();
for (const m of LIBRARY) registerMaterial(m);

/** Load a plan the way the app does: the feature syncs the registry on every change. */
function open(store: PlanStore, plan: unknown): void {
  store.load(plan);
  syncCustomMaterials(store.data);
}

/** What a definition looks like in 3D (what createMaterial reads). */
function look(def: MaterialDef): unknown {
  const tex = !!def.texture;
  return {
    color: tex ? (def.tint ?? def.color) : def.color,
    roughness: def.roughness ?? 0.85,
    metalness: def.metalness ?? 0,
    opacity: def.opacity ?? 1,
    emissive: def.emissive ?? null,
    emissiveIntensity: def.emissive ? (def.emissiveIntensity ?? 1) : null,
    transmission: def.transmission ?? null,
    texture: def.texture ?? null,
    textureParams: tex ? def.textureParams : null,
    tile: tex ? def.tile : null,
    bump: def.bump ?? null,
  };
}

describe('custom materials', () => {
  it('sanitizes stored data', () => {
    const list = sanitizeCustom([
      { id: 'custom:a', name: 'A', color: '#AABBCC', roughness: 7, metalness: -1, opacity: 0 },
      { id: 'custom:a', name: 'duplicate' },
      { name: 'no id' },
      'junk',
      { id: 'custom:b', color: 'red', tile: [0, 'x'], materialClass: 'nonsense', angle: 'x' },
    ]);
    expect(list.map((m) => m.id)).toEqual(['custom:a', 'custom:b']);
    expect(list[0]).toMatchObject({ color: '#aabbcc', roughness: 1, metalness: 0, opacity: 0.02 });
    expect(list[1].name).toBe('Custom Material');
    expect(list[1].color).toBe('#c8c4bc');
    expect(list[1].tile).toEqual([0.1, 48]);
    expect(list[1].materialClass).toBeUndefined();
    expect(list[1].angle).toBe(0);
  });

  it('feeds the colours into the pattern and keeps the swatch colour', () => {
    const cm: CustomMaterial = { id: 'custom:x', name: 'X', color: '#336699', accent: '#eeeeee', roughness: 0.5, metalness: 0, opacity: 1, texture: 'brick', tile: [32, 32] };
    const def = customDef(cm);
    expect(def.category).toBe(PLAN_CATEGORY);
    expect(def.textureParams).toMatchObject({ color: '#336699', joint: '#eeeeee' });
    expect(def.tint).toBe('#ffffff');
    expect(def.color).toBe('#336699');
    // Blend with Texture multiplies a colour over the pattern.
    const blended = customDef({ ...cm, tint: '#ff0000' });
    expect(blended.tint).toBe('#ff0000');
    // Offset and angle are passed on for the texture.
    expect(customDef({ ...cm, offset: [6, 0], angle: 90 })).toMatchObject({ offset: [6, 0], angle: 90 });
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

  it('keeps every library material looking the same when the plan defines it', () => {
    for (const lib of LIBRARY) {
      const cm = draftFrom(lib, true);
      expect(cm.id).toBe(lib.id);
      expect(look(customDef(cm, lib)), lib.id).toEqual(look(lib));
      expect(customDef(cm, lib).category).toBe(lib.category);
    }
  });

  it('applies the Material Class', () => {
    const base: CustomMaterial = { id: 'custom:c', name: 'C', color: '#808080', roughness: 0.7, metalness: 0.4, opacity: 0.5, glow: 1 };
    expect(customDef({ ...base, materialClass: 'matte' })).toMatchObject({ metalness: 0, roughness: 0.7 });
    expect(customDef({ ...base, materialClass: 'matte' }).opacity).toBeUndefined();
    expect(customDef({ ...base, materialClass: 'mirror' })).toMatchObject({ metalness: 1, roughness: 0.02 });
    expect(customDef({ ...base, materialClass: 'transparent' }).transmission).toBeGreaterThan(0);
    expect(customDef({ ...base, materialClass: 'plastic' }).emissive).toBeUndefined();
    expect(customDef(base)).toMatchObject({ metalness: 0.4, opacity: 0.5, emissiveIntensity: 1 });
  });

  it('registers a plan’s custom materials when it loads, and survives a save/load round trip', () => {
    const plan = emptyPlan();
    plan.customMaterials = [{ id: 'custom:rt', name: 'Round Trip', color: '#123456', roughness: 0.4, metalness: 0.2, opacity: 1 }];
    plan.materials['w1:left'] = 'custom:rt';
    const store = new PlanStore();
    open(store, JSON.parse(JSON.stringify(plan)));
    expect(materialDefs.get('custom:rt')?.name).toBe('Round Trip');
    open(store, JSON.parse(JSON.stringify(store.data)));
    expect(store.data.customMaterials?.[0].color).toBe('#123456');
    expect(usageCount(store.data, 'custom:rt')).toBe(1);
  });

  it('drops a plan’s materials when another plan loads, and gives edited library materials back', () => {
    const lib = materialDefs.get('brick-red')!;
    const plan = emptyPlan();
    plan.customMaterials = [
      { id: 'custom:gone', name: 'Only Here', color: '#123456', roughness: 0.4, metalness: 0, opacity: 1 },
      { ...draftFrom(lib, true), name: 'House Brick', color: '#6a3020' },
    ];
    const store = new PlanStore();
    open(store, JSON.parse(JSON.stringify(plan)));
    expect(materialDefs.get('custom:gone')).toBeTruthy();
    expect(isPlanOnly('custom:gone')).toBe(true);
    expect(materialDefs.get('brick-red')?.name).toBe('House Brick');
    expect(materialDefs.get('brick-red')?.category).toBe(lib.category);
    expect(originalDef('brick-red')).toBe(lib);
    // File > New: nothing of the old plan is left in the registry.
    open(store, emptyPlan());
    expect(materialDefs.get('custom:gone')).toBeUndefined();
    expect(materialDefs.get('brick-red')).toBe(lib);
    // Undo of a deleted plan material brings it back.
    open(store, JSON.parse(JSON.stringify(plan)));
    store.commit((d) => (d.customMaterials = d.customMaterials!.filter((m) => m.id !== 'custom:gone')));
    syncCustomMaterials(store.data);
    expect(materialDefs.get('custom:gone')).toBeUndefined();
    store.undo();
    syncCustomMaterials(store.data);
    expect(materialDefs.get('custom:gone')?.name).toBe('Only Here');
    // Reading another plan (Import Defaults) leaves the open plan's materials alone.
    migrate(emptyPlan());
    expect(materialDefs.get('custom:gone')?.name).toBe('Only Here');
    open(store, emptyPlan());
  });

  it('re-registers its definition when the library loads after the plan (start-up order)', () => {
    const plan = emptyPlan();
    plan.customMaterials = [{ ...draftFrom(materialDefs.get('paint-red')!, true), name: 'Barn Red' }];
    const store = new PlanStore();
    open(store, plan);
    const lib = LIBRARY.find((m) => m.id === 'paint-red')!;
    registerMaterial(lib);
    syncCustomMaterials(store.data);
    expect(materialDefs.get('paint-red')?.name).toBe('Barn Red');
    open(store, emptyPlan());
    expect(materialDefs.get('paint-red')).toBe(lib);
  });
});

describe('blend colors with materials', () => {
  it('makes one blended plan material per texture and colour, and reuses it', () => {
    const plan = emptyPlan();
    const id = blendedMaterial(plan, 'brick-red', 'paint-blue')!;
    expect(plan.customMaterials).toHaveLength(1);
    const cm = plan.customMaterials![0];
    expect(cm.name).toBe(`${materialDefs.get('brick-red')!.name}${PAINTED}${materialDefs.get('paint-blue')!.name}`);
    expect(cm.tint).toBe(materialDefs.get('paint-blue')!.color);
    expect(cm.basedOn).toBe('brick-red');
    expect(blendedMaterial(plan, 'brick-red', 'paint-blue')).toBe(id);
    expect(plan.customMaterials).toHaveLength(1);
    // A solid material has nothing to blend into.
    expect(blendedMaterial(plan, 'paint-white', 'paint-blue')).toBeNull();
  });

  it('paints solid surfaces plainly and textured ones with a blend, in one undo step', () => {
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 120, y: 0 }, 6, 96);
    const store = new PlanStore();
    store.load(d);
    const w = store.wallsOn('L1')[0];
    const index = new Map([
      [`${w.id}:left`, { material: 'paint-white', levelId: 'L1' }],
      [`${w.id}:right`, { material: 'brick-red', levelId: 'L1' }],
    ]);
    expect(paintBlended(store, index, [`${w.id}:left`, `${w.id}:right`], 'paint-blue')).toBe(2);
    expect(store.data.materials[`${w.id}:left`]).toBe('paint-blue');
    const blended = store.data.materials[`${w.id}:right`];
    expect(store.data.customMaterials?.find((m) => m.id === blended)?.basedOn).toBe('brick-red');
    store.undo();
    expect(store.data.customMaterials ?? []).toHaveLength(0);
    expect(store.data.materials).toEqual({});
    open(store, emptyPlan());
  });
});

describe('User Catalog', () => {
  it('copies a User Catalog material (and its image) into a plan that paints with it', () => {
    userEntries().push({
      material: { id: 'user:t1', name: 'My Tile', color: '#aabbcc', roughness: 0.5, metalness: 0, opacity: 1, texture: 'asset:txu1', tile: [12, 12] },
      image: { id: 'txu1', name: 'My Tile', dataUrl: 'data:image/jpeg;base64,AAAA', width: 12, height: 12 },
    });
    const plan = emptyPlan();
    plan.materials['w1:left'] = 'user:t1';
    adoptUserMaterials(plan);
    expect(plan.customMaterials?.map((m) => m.id)).toEqual(['user:t1']);
    expect(plan.textures.map((t) => t.id)).toEqual(['txu1']);
    adoptUserMaterials(plan);
    expect(plan.customMaterials).toHaveLength(1);
    expect(plan.textures).toHaveLength(1);
    userEntries().pop();
  });

  const fakeApp = (store: PlanStore): App =>
    ({ store, ui: { toast: () => undefined, confirm: async () => true } }) as unknown as App;

  it('Create Plan Materials Library files the plan materials under the plan name, once', () => {
    const store = new PlanStore();
    open(store, emptyPlan());
    const app = fakeApp(store);
    const n0 = userEntries().length;
    expect(createPlanMaterialsLibrary(app, ['brick-red', 'floor-oak'], 'Smith House.plan')).toBe(2);
    const added = userEntries().slice(n0);
    expect(added.map((e) => e.material.name)).toEqual([materialDefs.get('brick-red')!.name, materialDefs.get('floor-oak')!.name]);
    expect(added.map((e) => materialDefs.get(e.material.id)?.category)).toEqual(['My Materials/Smith House', 'My Materials/Smith House']);
    expect(createPlanMaterialsLibrary(app, ['brick-red'], 'Smith House.plan')).toBe(0);
    for (const e of added) userEntries().splice(userEntries().indexOf(e), 1);
    for (const e of added) materialDefs.remove(e.material.id);
  });

  it('deletes a User Catalog material; a plan using it keeps its own copy until it closes', async () => {
    const store = new PlanStore();
    open(store, emptyPlan());
    const app = fakeApp(store);
    const n0 = userEntries().length;
    createPlanMaterialsLibrary(app, ['brick-red'], 'Lib');
    const id = userEntries()[n0].material.id;
    // Paint with it: the plan adopts a copy.
    store.commit((d) => (d.materials['w9:left'] = id));
    syncCustomMaterials(store.data);
    expect(store.data.customMaterials?.map((m) => m.id)).toContain(id);
    expect(await deleteFromLibrary(app, id)).toBe(true);
    expect(userEntries().some((e) => e.material.id === id)).toBe(false);
    // Still painted in this plan, now as a plan material.
    expect(materialDefs.get(id)?.category).toBe(`${PLAN_CATEGORY}/Lib`);
    expect(isPlanOnly(id)).toBe(true);
    open(store, emptyPlan());
    expect(materialDefs.get(id)).toBeUndefined();
  });

  it('editing a User Catalog material keeps an open plan’s copy in the registry', () => {
    const store = new PlanStore();
    open(store, emptyPlan());
    const app = fakeApp(store);
    const n0 = userEntries().length;
    createPlanMaterialsLibrary(app, ['floor-oak'], 'Lib');
    const entry = userEntries()[n0];
    store.commit((d) => (d.materials['w9:left'] = entry.material.id));
    syncCustomMaterials(store.data);
    const planName = materialDefs.get(entry.material.id)!.name;
    registerOriginal(customDef({ ...entry.material, name: 'Renamed in library' }, undefined, true));
    expect(materialDefs.get(entry.material.id)!.name).toBe(planName);
    open(store, emptyPlan());
    expect(materialDefs.get(entry.material.id)!.name).toBe('Renamed in library');
    userEntries().splice(n0, 1);
    materialDefs.remove(entry.material.id);
  });
});
