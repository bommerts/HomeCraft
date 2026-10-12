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
//   planes.ts     roof and ceiling plane entities, Roof Plane and Ceiling Plane tools
//   planespec.ts  Roof Plane Specification panels (planeedit.ts: interlocked heights)
//   ceilingplanes.ts  Ceiling Planes in plan, 3D and their specification
//   gablelines.ts Gable/Roof Lines and Gable Over Door/Window; join.ts Join Roof Planes
//   buildroof.ts  the Build Roof dialog; styles.ts its roof style presets
//   dialog.ts     Build > Roof commands, Wall Specification > Roof panel, defaults
//   skylights.ts, dormers.ts, estimate.ts

import './materials';
import './normalize';
import './planes';
import './planespec';
import './ceilingplanes';
import './gablelines';
import './join';
import './skylights';
import './dormers';
import './dialog';
import './estimate';
import type { App } from '../../core/app';
import { registerBuilder3D, registerDrawer, registerFeature, registerLayer, registerToolGroup, type MeshMeta } from '../../core/registry';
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

/**
 * Roof trim, gutters, dormers and skylights belong to their roof: they hide
 * with the Roof layer, and a view cut at a floor's ceiling (Floor Overview)
 * leaves out the roof of that floor whole, not just its part above the cut.
 */
export function hideRoofParts(app: App): void {
  const v = app.view3d;
  if (!v?.root) return;
  const roofOn = app.isLayerVisible3d(ROOF_LAYER);
  const cut = (v.renderer?.clippingPlanes ?? []).find((p) => p.normal.y < -0.99);
  if (roofOn && !cut) return;
  const cutY = cut ? cut.constant : Infinity;
  const plate = new Map(app.store.data.levels.map((l) => [l.id, l.elevation + l.height]));
  let changed = false;
  v.root.traverse((o) => {
    const meta = o.userData as MeshMeta;
    if (meta.layer !== ROOF_LAYER && meta.layer !== TRIM_LAYER) return;
    if (!o.visible) return;
    const top = meta.levelId ? plate.get(meta.levelId) : undefined;
    if (!roofOn || (top !== undefined && top >= cutY - 1)) {
      o.visible = false;
      changed = true;
    }
  });
  if (changed) v.updateHighlight();
}

registerFeature({
  id: 'roofs',
  init(app) {
    // Gable ends (and other walls under a roof edge) rise to the roof's underside.
    wallHooks.topProfile.push((ctx, wall) => roofWallProfile(ctx, wall));
    const v = app.view3d;
    if (v && typeof v.applyVisibility === 'function') {
      const before = v.applyVisibility.bind(v);
      v.applyVisibility = () => {
        before();
        try {
          hideRoofParts(app);
        } catch (err) {
          console.error('Roof visibility failed', err);
        }
      };
      v.applyVisibility();
    }
  },
});
