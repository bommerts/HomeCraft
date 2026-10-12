// Furniture and decor library: 90+ library objects (living, dining, bedroom,
// office, storage & laundry, garage, outdoor, decor, window treatments, bath
// accessories) with parametric 3D models and CAD-style plan symbols.
// Everything is a core library object (entity type 'object'); this folder
// adds the items, their materials, the Furniture layer, an Interior >
// Library… shortcut, the rug draw order, lamp-shade glow when interior
// lighting is on, and window treatments (treatments.ts): curtains and blinds
// on windows and patio doors, set in their Treatments panel or by dropping a
// library treatment on the window.

import type * as THREE from 'three';
import { getMaterial } from '../../core/materials';
import type { PlacedObject, PlanData } from '../../core/model';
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
import './items/treatments';
import './items/bath';
import { applyTreatment, openingUnder, type Treatments } from './treatments';

registerLayer({ id: FURNITURE_LAYER, name: 'Furniture', group: 'Interior', order: 51, has3d: true });
registerFurnitureMaterials();

/** The window treatment a library treatment object stands for (curtains or blinds). */
function treatmentOf(o: PlacedObject): Partial<Treatments> {
  const p = (o.props ?? {}) as Record<string, unknown>;
  if (o.catalogId === 'furn-curtains') return { curtains: p.state === 'closed' ? 'panels-closed' : 'panels' };
  const out: Partial<Treatments> = {};
  if (typeof p.curtains === 'string') out.curtains = p.curtains as Treatments['curtains'];
  if (typeof p.blinds === 'string') {
    out.blinds = p.blinds as Treatments['blinds'];
    out.lowered = undefined;
  }
  return out;
}

/**
 * Library curtains, blinds and shades dropped on a window become that
 * window's treatment (Chief applies them to the window and sizes them to
 * it); dropped anywhere else they stay free library objects.
 */
export function attachTreatments(d: PlanData): void {
  if (!Array.isArray(d.objects)) return;
  const applied = new Set<string>();
  for (const o of d.objects) {
    const p = o.props as Record<string, unknown> | undefined;
    if (!p || !('_attach' in p)) continue;
    delete p._attach;
    const op = openingUnder(d, o);
    if (!op) continue;
    applyTreatment(d, op.id, treatmentOf(o));
    applied.add(o.id);
  }
  if (applied.size) d.objects = d.objects.filter((o) => !applied.has(o.id));
}
registerNormalizer(attachTreatments);
// Placement markers never stay in saved plans.
registerMigration((d) => {
  for (const o of d.objects ?? []) if (o.props && '_attach' in o.props) delete o.props._attach;
});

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
