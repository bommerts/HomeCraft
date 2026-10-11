// Site: terrain with elevations and slopes (Site > Terrain), property lines
// with surveyor bearings (Site > Property), driveways, sidewalks and paths
// (Site > Paths) and fences (Site > Fences). Plants live in features/plants.
//
// Site objects belong to the first floor's plan view and appear in 3D on
// every level. The terrain lowers the core ground plane to the bottom of its
// soil skirt so valleys never show the lawn plane through them.

import { registerDefaultsSection, registerFeature, registerLayer, registerSnapPoints, registerToolGroup, type Field } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import './site.css';
import './materials';
import { FENCE_STYLES, SITE_DEFAULTS, siteDefaults, siteLevelId, type FenceStyle, type SiteDefaults } from './model';
import './terrain';
import './property';
import './paths';
import './fences';
import './estimate';
import { groundBelowTerrain, terrainField } from './field';

registerLayer({ id: 'terrain', name: 'Terrain', group: 'Site', order: 1, has3d: true });
registerLayer({ id: 'contours', name: 'Terrain Contours', group: 'Site', order: 2 });
registerLayer({ id: 'site', name: 'Property Lines, Paths & Fences', group: 'Site', order: 3, has3d: true });
registerToolGroup({ id: 'site', label: 'Site', order: 90 });

// Corners of site objects are snap targets on the site level.
registerSnapPoints({
  id: 'site',
  points(app, levelId) {
    const d = app.store.data;
    if (levelId !== siteLevelId(d)) return [];
    const out = [
      ...(d.propertyLines ?? []).flatMap((p) => p.pts),
      ...(d.fences ?? []).flatMap((f) => f.pts),
      ...(d.paved ?? []).flatMap((p) => p.pts),
    ];
    if (d.terrain) out.push(...d.terrain.perimeter, ...d.terrain.points.map((e) => e.p), ...d.terrain.lines.flatMap((l) => l.pts));
    return out;
  },
});

registerDefaultsSection({
  id: 'site',
  title: 'Site',
  order: 80,
  fields(app): Field[] {
    const s = siteDefaults(app.store.data);
    const set = <K extends keyof SiteDefaults>(k: K, v: SiteDefaults[K]): void =>
      app.store.commit((d) => {
        d.settings.site = { ...(d.settings.site ?? {}), [k]: v };
      });
    return [
      { kind: 'length', label: 'Driveway width', value: s.drivewayWidth, min: 24, max: 600, set: (v) => set('drivewayWidth', v) },
      { kind: 'length', label: 'Sidewalk width', value: s.sidewalkWidth, min: 12, max: 240, set: (v) => set('sidewalkWidth', v) },
      { kind: 'length', label: 'Path width', value: s.pathWidth, min: 12, max: 240, set: (v) => set('pathWidth', v) },
      { kind: 'length', label: 'Paving thickness', value: s.pavingThickness, min: 1, max: 12, set: (v) => set('pavingThickness', v) },
      {
        kind: 'select',
        label: 'Fence style',
        value: s.fenceStyle,
        options: (Object.keys(FENCE_STYLES) as FenceStyle[]).map((k) => ({ value: k, label: FENCE_STYLES[k].label })),
        set: (v) => set('fenceStyle', v as FenceStyle),
      },
      { kind: 'length', label: 'Fence post spacing', value: s.postSpacing, min: 24, max: 192, set: (v) => set('postSpacing', v) },
      {
        kind: 'button',
        label: 'Reset site defaults',
        run: () =>
          app.store.commit((d) => {
            d.settings.site = { ...SITE_DEFAULTS };
          }),
      },
    ];
  },
});

registerFeature({
  id: 'site',
  init(app) {
    // Lower the core ground plane under the terrain (re-checked every frame:
    // the terrain can change, or its 3D layer be hidden, without a rebuild).
    // Like the core ground, the terrain hides while a level below grade is
    // viewed from outside, so basements stay visible.
    let root: unknown = null;
    let terrainMeshes: { visible: boolean }[] = [];
    app.view3d.frameHooks.push(() => {
      const v = app.view3d;
      const ground = v.ground;
      const d = app.store.data;
      let y = gradeOf(d.settings) - 0.6;
      if (d.terrain && app.isLayerVisible3d('terrain')) {
        const field = terrainField(app.store);
        if (field) y = groundBelowTerrain(d, field);
      }
      if (ground.position.y !== y) {
        ground.position.y = y;
        ground.updateMatrixWorld(true);
      }
      if (v.root !== root) {
        root = v.root;
        terrainMeshes = v.root.children.filter((o) => (o.userData as { layer?: string }).layer === 'terrain');
      }
      if (terrainMeshes.length && v.mode !== 'walk' && app.level().elevation < gradeOf(d.settings) - 1) for (const m of terrainMeshes) m.visible = false;
    });
  },
});
