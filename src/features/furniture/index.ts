// Furniture and decor library: 80+ library objects (living, dining, bedroom,
// office, storage & laundry, garage, outdoor, decor) with parametric 3D
// models and CAD-style plan symbols. Everything is a core library object
// (entity type 'object'); this folder adds the items, their materials, the
// Furniture layer, an Interior > Library… shortcut, the rug draw order and
// lamp-shade glow when interior lighting is on.

import type * as THREE from 'three';
import { getMaterial } from '../../core/materials';
import type { PlanData } from '../../core/model';
import { registerCommand, registerFeature, registerLayer, registerMigration, registerNormalizer } from '../../core/registry';
import { FURNITURE_LAYER, underlayIds } from './define';
import { registerFurnitureMaterials } from './materials';
import './items/living';
import './items/dining';
import './items/bedroom';
import './items/office';
import './items/storage';
import './items/garage';
import './items/outdoor';
import './items/decor';

registerLayer({ id: FURNITURE_LAYER, name: 'Furniture', group: 'Interior', order: 51, has3d: true });
registerFurnitureMaterials();

/**
 * Keep floor coverings (rugs) at the start of the object list: objects draw
 * in list order, so furniture placed before a rug still draws on top of it.
 */
export function rugsFirst(d: PlanData): void {
  const objs = d.objects;
  if (!Array.isArray(objs)) return;
  let other = false;
  let needed = false;
  for (const o of objs) {
    const under = underlayIds.has(o.catalogId);
    if (under && other) {
      needed = true;
      break;
    }
    if (!under) other = true;
  }
  if (!needed) return;
  d.objects = [...objs.filter((o) => underlayIds.has(o.catalogId)), ...objs.filter((o) => !underlayIds.has(o.catalogId))];
}
registerMigration(rugsFirst);
registerNormalizer(rugsFirst);

registerCommand({
  id: 'interior.library',
  label: 'Library…',
  menu: 'Interior',
  order: 0,
  run: (app) => app.ui.showPanel('library'),
});

registerFeature({
  id: 'furniture',
  init(app) {
    // Lamp shades glow while interior lighting is on.
    app.view3d.frameHooks.push(() => {
      const m = getMaterial('furn-lampshade') as THREE.MeshStandardMaterial;
      const want = app.view3d.interiorLights ? 0.9 : 0;
      if (m.emissiveIntensity !== want) m.emissiveIntensity = want;
    });
  },
});
