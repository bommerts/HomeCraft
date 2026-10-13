// Wall types: walls built of layers (siding, sheathing, studs, drywall...)
// as in Chief Architect's Wall Type Definitions, and pony (split) walls.
//
// - plan.wallTypes holds the library (core/shared.ts WallType); new plans and
//   older plans get the default library (Siding-6, Brick-10, Interior-4...).
// - Every wall has a type: chosen automatically by location (exterior walls
//   face no room on one side) or by hand. Its thickness is the type's total;
//   typing another thickness gives the wall a copy of its type (Chief).
// - Exterior walls turn their exterior layer outside; Reverse Layers flips it.
// - Plan: thin lines between layers and masonry hatches (layer 'wall-layers').
// - 3D: wall faces default to the outer/inner layer's material; pony walls
//   get their lower type below the split.
// - Build > Walls > Wall Types… edits the library; the wall's "Wall Type" and
//   "Pony Wall" property sections; Default Settings > Wall Types; estimates.

import './wall-types.css';
import './hooks';
import './textures';
import './tools';
import type { App } from '../../core/app';
import { autoMergeField } from '../../core/commands';
import {
  materialDefs,
  registerBuilder3D,
  registerCommand,
  registerDefaultsSection,
  registerDrawer,
  registerEstimator,
  registerFeature,
  registerLayer,
  registerMaterial,
  registerProps,
} from '../../core/registry';
import { wallHooks } from '../walls/index';
import { fmtThk, openWallTypesDialog } from './dialog';
import { estimateWallLayers } from './estimate';
import { displayMaterial, FALLBACK_MATERIALS } from './library';
import { defaultType, faceLayer, faceOnSide, findType } from './logic';
import { drawWallLayers } from './plan2d';
import { buildPonyWalls } from './pony3d';
import { typeLabel, wallTypeSections } from './props';

// Simple stand-ins for the layer materials (the Materials feature supplies richer ones).
for (const m of FALLBACK_MATERIALS) if (!materialDefs.get(m.id)) registerMaterial(m);

registerLayer({ id: 'wall-layers', name: 'Wall Layers', group: 'Architectural', order: 30.5 });

registerDrawer({ id: 'wall-layers', order: 31, draw: drawWallLayers });

registerBuilder3D({ id: 'wall-types-pony', order: 11, build: buildPonyWalls });

registerProps({ id: 'wall-types', type: 'wall', order: 1, sections: (app, ref) => wallTypeSections(app, ref.id) });

registerCommand({
  id: 'wallTypes.edit',
  label: 'Wall Types…',
  menu: 'Build/Walls',
  order: 90,
  separator: true,
  run: (app) => {
    const w = app.selection.length === 1 && app.selection[0].type === 'wall' ? app.store.wall(app.selection[0].id) : undefined;
    return openWallTypesDialog(app, w?.typeId).then(() => app.ui.refreshPanels());
  },
});

const typedWallsSelected = (app: App): string[] =>
  app.selection.filter((r) => r.type === 'wall' && findType(app.store.data, app.store.wall(r.id)?.typeId)).map((r) => r.id);

registerCommand({
  id: 'wallTypes.reverseLayers',
  label: 'Reverse Wall Layers',
  menu: 'Build/Walls',
  order: 91,
  enabled: (app) => typedWallsSelected(app).length > 0,
  run: (app) => {
    const ids = new Set(typedWallsSelected(app));
    app.store.commit((d) => {
      for (const w of d.walls) {
        if (!ids.has(w.id)) continue;
        if (w.reverseLayers) delete w.reverseLayers;
        else w.reverseLayers = true;
      }
    });
  },
});

registerEstimator({
  id: 'wall-types',
  estimate: (app) =>
    estimateWallLayers(
      app.store.data,
      (w) => app.store.outline(w.id),
      (id) => materialDefs.get(id)?.name ?? id,
    ),
});

registerFeature({
  id: 'wall-types',
  init(app) {
    // Default face materials of typed walls: the outermost layer outside, the innermost inside.
    wallHooks.faceMaterial.push((w, side) => {
      const t = findType(app.store.data, w.typeId);
      if (!t) return undefined;
      const face = side === 'end' ? 'interior' : faceOnSide(w, side);
      const layer = faceLayer(t, face);
      return layer ? displayMaterial(layer.material) : undefined;
    });
    // The core "Walls" defaults section becomes the wall-type defaults (thicknesses follow the types).
    registerDefaultsSection({
      id: 'walls',
      title: 'Wall Types',
      order: 0,
      fields: (a) => {
        const d = a.store.data;
        const options = (d.wallTypes ?? []).map((t) => ({ value: t.id, label: typeLabel(t) }));
        const ext = defaultType(d, 'exterior');
        const int = defaultType(d, 'interior');
        return [
          {
            kind: 'select',
            label: 'Exterior walls',
            value: ext?.id ?? '',
            options,
            set: (v) => a.store.commit((dd) => (dd.settings.exteriorWallType = v)),
          },
          {
            kind: 'select',
            label: 'Interior walls',
            value: int?.id ?? '',
            options,
            set: (v) => a.store.commit((dd) => (dd.settings.interiorWallType = v)),
          },
          {
            kind: 'info',
            label: 'Thicknesses',
            value: `${fmtThk(d.settings.exteriorWallThickness)} exterior, ${fmtThk(d.settings.interiorWallThickness)} interior`,
          },
          {
            kind: 'custom',
            render: (el) => {
              const p = document.createElement('p');
              p.className = 'muted wt-note';
              p.textContent = 'Walls whose type is automatic follow these defaults; new walls are drawn at these thicknesses.';
              el.append(p);
            },
          },
          { kind: 'button', label: 'Edit Wall Types…', run: () => void openWallTypesDialog(a) },
          autoMergeField(a),
        ];
      },
    });
  },
});
