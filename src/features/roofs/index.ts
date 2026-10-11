// Roofs: automatic roofs from the exterior walls (hip, gable, Dutch gable,
// shed, gambrel, mansard, saltbox, flat; per-wall directives), manual roof
// planes, skylights, dormers, and the trim that makes them read as a real
// roof — fascia, boxed or sloped soffits, ridge caps, gutters and downspouts.
//
//   types.ts      data (Wall.roof, roof settings, skylights, dormers)
//   skeleton.ts   weighted straight skeleton (planes, ridges, hips, valleys)
//   generate.ts   automatic roof: regions per level, wall rules, overhangs
//   normalize.ts  defaults on load; rebuild after edits; dormer planes, holes
//   analysis.ts   eaves / rakes / ridges / hips / valleys of the planes
//   build3d.ts    slabs, soffits, fascia, caps, gutters, gable wall profiles
//   draw2d.ts     plan linework and pitch labels
//   planes.ts     roof plane entity, properties, Roof Plane tool
//   skylights.ts, dormers.ts, dialog.ts (Build Roof, wall Roof panel), estimate.ts

import './materials';
import './normalize';
import './planes';
import './skylights';
import './dormers';
import './dialog';
import './estimate';
import { registerBuilder3D, registerDrawer, registerFeature, registerLayer, registerToolGroup } from '../../core/registry';
import { wallHooks } from '../walls/index';
import { buildRoofs, roofWallProfile, ROOF_LAYER, TRIM_LAYER } from './build3d';
import { drawRoofs } from './draw2d';

registerLayer({ id: ROOF_LAYER, name: 'Roof', group: 'Architectural', order: 60, has3d: true });
registerLayer({ id: TRIM_LAYER, name: 'Roof Trim & Gutters', group: 'Architectural', order: 61, has3d: true });
registerToolGroup({ id: 'roof', label: 'Roof', order: 35 });

registerDrawer({
  id: 'roofs',
  order: 60,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    drawRoofs(app, d, level.id, opts);
  },
});

registerBuilder3D({ id: 'roofs', order: 40, build: (ctx) => buildRoofs(ctx) });

registerFeature({
  id: 'roofs',
  init() {
    // Gable ends (and other walls under a roof edge) rise to the roof's underside.
    wallHooks.topProfile.push((ctx, wall) => roofWallProfile(ctx, wall));
  },
});
