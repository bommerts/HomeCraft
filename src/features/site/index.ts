// Site: terrain with elevations and slopes, property lines with surveyor
// bearings, roads, driveways, sidewalks and terrain features, fences,
// terrain walls, and terrain data import (Chief's Terrain menu). Plants live
// in features/plants.
//
// Site objects belong to the first floor's plan view and appear in 3D on
// every level. With a terrain, the endless core ground plane is hidden in
// orbit views so the terrain and its skirt read as a site model (Chief); it
// is kept, lowered to the bottom of the skirt, while walking.

import type { App } from '../../core/app';
import { registerDefaultsSection, registerFeature, registerLayer, registerSnapPoints, registerToolGroup, type Field } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import './site.css';
import './materials';
import { FENCE_STYLES, PAVING_MATERIALS, SITE_DEFAULTS, siteDefaults, siteLevelId, type FenceStyle, type SiteDefaults } from './model';
import './terrain';
import './property';
import './paths';
import './fences';
import './walls';
import './import';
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
      ...(d.terrainWalls ?? []).flatMap((w) => w.pts),
    ];
    if (d.terrain) out.push(...d.terrain.perimeter, ...d.terrain.points.map((e) => e.p), ...d.terrain.lines.flatMap((l) => l.pts), ...(d.terrain.breaks ?? []).flatMap((b) => b.pts));
    return out;
  },
});

// ---------------------------------------------------------------------------
// Default Settings ▸ Terrain: Terrain · Driveways · Sidewalks · Plants · Fencing [UI-REFERENCE §8.3]

export function setSiteDefault<K extends keyof SiteDefaults>(app: App, k: K, v: SiteDefaults[K]): void {
  app.store.commit((d) => {
    d.settings.site = { ...(d.settings.site ?? {}), [k]: v };
  });
}

const materialOptions = (): { value: string; label: string }[] => PAVING_MATERIALS.map((m) => ({ value: m.id, label: m.label }));

registerDefaultsSection({
  id: 'site',
  title: 'Terrain',
  order: 80,
  path: ['Terrain', 'Terrain'],
  keywords: ['terrain', 'skirt', 'pad', 'hill', 'valley', 'modifier', 'contour', 'terrain wall', 'curb'],
  fields(app): Field[] {
    const s = siteDefaults(app.store.data);
    const set = <K extends keyof SiteDefaults>(k: K, v: SiteDefaults[K]): void => setSiteDefault(app, k, v);
    return [
      { kind: 'material', label: 'Surface material', value: s.terrainMaterial, set: (v) => set('terrainMaterial', v ?? SITE_DEFAULTS.terrainMaterial) },
      { kind: 'material', label: 'Skirt material', value: s.skirtMaterial, set: (v) => set('skirtMaterial', v ?? SITE_DEFAULTS.skirtMaterial) },
      { kind: 'length', label: 'Skirt thickness', value: s.skirt, min: 1, max: 360, set: (v) => set('skirt', v) },
      { kind: 'checkbox', label: 'Flatten building pad', value: s.pad, set: (v) => set('pad', v) },
      { kind: 'length', label: 'Pad margin', value: s.padMargin, min: 0, max: 600, set: (v) => set('padMargin', v) },
      { kind: 'length', label: 'Hill height', value: s.hillHeight, min: 1, set: (v) => set('hillHeight', v) },
      { kind: 'length', label: 'Valley depth', value: s.valleyDepth, min: 1, set: (v) => set('valleyDepth', v) },
      { kind: 'length', label: 'Raised region height', value: s.raisedHeight, min: 1, set: (v) => set('raisedHeight', v) },
      { kind: 'length', label: 'Lowered region depth', value: s.loweredDepth, min: 1, set: (v) => set('loweredDepth', v) },
      { kind: 'length', label: 'Terrain wall height', value: s.terrainWallHeight, min: 1, set: (v) => set('terrainWallHeight', v) },
      { kind: 'length', label: 'Terrain curb height', value: s.curbHeight, min: 1, set: (v) => set('curbHeight', v) },
      {
        kind: 'button',
        label: 'Reset terrain and site defaults',
        run: () =>
          app.store.commit((d) => {
            d.settings.site = { ...SITE_DEFAULTS };
          }),
      },
    ];
  },
});

registerDefaultsSection({
  id: 'site-driveways',
  title: 'Driveways',
  order: 81,
  path: ['Terrain', 'Driveways'],
  keywords: ['driveway', 'road', 'paving'],
  fields(app): Field[] {
    const s = siteDefaults(app.store.data);
    return [
      { kind: 'length', label: 'Width', value: s.drivewayWidth, min: 24, max: 600, set: (v) => setSiteDefault(app, 'drivewayWidth', v) },
      { kind: 'select', label: 'Material', value: s.drivewayMaterial, options: materialOptions(), set: (v) => setSiteDefault(app, 'drivewayMaterial', v) },
      { kind: 'length', label: 'Thickness', value: s.drivewayThickness, min: 1, max: 24, set: (v) => setSiteDefault(app, 'drivewayThickness', v) },
      { kind: 'checkbox', label: 'Curbs', value: s.drivewayCurb, set: (v) => setSiteDefault(app, 'drivewayCurb', v) },
    ];
  },
});

registerDefaultsSection({
  id: 'site-sidewalks',
  title: 'Sidewalks',
  order: 82,
  path: ['Terrain', 'Sidewalks'],
  keywords: ['sidewalk', 'path', 'walkway'],
  fields(app): Field[] {
    const s = siteDefaults(app.store.data);
    return [
      { kind: 'length', label: 'Width', value: s.sidewalkWidth, min: 12, max: 240, set: (v) => setSiteDefault(app, 'sidewalkWidth', v) },
      { kind: 'select', label: 'Material', value: s.sidewalkMaterial, options: materialOptions(), set: (v) => setSiteDefault(app, 'sidewalkMaterial', v) },
      { kind: 'length', label: 'Thickness', value: s.sidewalkThickness, min: 1, max: 12, set: (v) => setSiteDefault(app, 'sidewalkThickness', v) },
      { kind: 'length', label: 'Garden path width', value: s.pathWidth, min: 12, max: 240, set: (v) => setSiteDefault(app, 'pathWidth', v) },
      { kind: 'length', label: 'Garden path thickness', value: s.pavingThickness, min: 1, max: 12, set: (v) => setSiteDefault(app, 'pavingThickness', v) },
    ];
  },
});

function fencingSection(): void {
  registerDefaultsSection({
    id: 'site-fencing',
    title: 'Fencing',
    order: 84,
    path: ['Terrain', 'Fencing'],
    keywords: ['fence', 'fencing', 'gate', 'post'],
    fields(app): Field[] {
      const s = siteDefaults(app.store.data);
      return [
        {
          kind: 'select',
          label: 'Style',
          value: s.fenceStyle,
          options: (Object.keys(FENCE_STYLES) as FenceStyle[]).map((k) => ({ value: k, label: FENCE_STYLES[k].label })),
          set: (v) =>
            app.store.commit((d) => {
              d.settings.site = { ...(d.settings.site ?? {}), fenceStyle: v as FenceStyle, fenceHeight: null };
            }),
        },
        { kind: 'length', label: 'Height', value: s.fenceHeight ?? FENCE_STYLES[s.fenceStyle].height, min: 12, max: 144, set: (v) => setSiteDefault(app, 'fenceHeight', v) },
        { kind: 'length', label: 'Post spacing (max)', value: s.postSpacing, min: 24, max: 192, set: (v) => setSiteDefault(app, 'postSpacing', v) },
      ];
    },
  });
}

registerFeature({
  id: 'site',
  init(app) {
    // After the Plants defaults (registered by the plants feature's init), as in Chief's tree.
    fencingSection();
    // Lower the core ground plane under the terrain and, outside walk mode,
    // hide it (re-checked every frame: the terrain can change, or its 3D
    // layer be hidden, without a rebuild). Like the core ground, the terrain
    // hides while a level below grade is viewed from outside, so basements
    // stay visible.
    let root: unknown = null;
    let terrainMeshes: { visible: boolean }[] = [];
    app.view3d.frameHooks.push(() => {
      const v = app.view3d;
      const ground = v.ground;
      const d = app.store.data;
      const walking = v.mode === 'walk';
      const belowGrade = !walking && app.level().elevation < gradeOf(d.settings) - 1;
      let y = gradeOf(d.settings) - 0.6;
      const field = d.terrain && !d.terrain.cleared && app.isLayerVisible3d('terrain') ? terrainField(app.store) : null;
      if (field) y = groundBelowTerrain(d, field);
      if (ground.position.y !== y) {
        ground.position.y = y;
        ground.updateMatrixWorld(true);
      }
      const visible = app.isLayerVisible3d('ground') && !belowGrade && !(field && !walking);
      if (ground.visible !== visible) ground.visible = visible;
      if (v.root !== root) {
        root = v.root;
        terrainMeshes = v.root.children.filter((o) => (o.userData as { layer?: string }).layer === 'terrain');
      }
      if (terrainMeshes.length && belowGrade) for (const m of terrainMeshes) m.visible = false;
    });
  },
});
