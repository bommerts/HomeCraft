// The Chief Architect X18 toolbar layout as data (docs/CHIEF-UI.md §3):
// rows of toolbars per view type and Toolbar Configuration, each toolbar a
// list of buttons (tool or command ids), parent buttons with their child
// families, and a few controls (floor, saved plan view, view tab, Tool
// Search). Ids that are not registered are skipped (with one console
// warning); entries marked `missing` are drawn greyed, like Chief's tools
// that are not available. Tools whose group is in no family fall into the
// Extended configuration (see fallbackFamilies), so nothing disappears.

import type { App } from '../app';
import { commands, toolGroups, tools } from '../registry';
import { THREE_D_KINDS } from './views-model';

export type ViewType = 'plan' | '3d' | 'layout' | 'materials-list';
export type ToolbarConfigId = 'default' | 'terrain' | 'extended';

/** A button that is not available yet; shown greyed (like a tool that cannot be used in this view). */
export interface MissingSpec {
  missing: true;
  id: string;
  label: string;
}

export type ChildSpec = string | MissingSpec;

export interface ParentSpec {
  /** Family id ('family.wall'); also the key for the remembered last-used child. */
  family: string;
  label: string;
  children: ChildSpec[];
  /** Double-click: a command id (e.g. a defaults dialog) or a Default Settings section id. */
  defaults?: string;
  /** Icon id when the family has no child to show yet. */
  icon?: string;
}

export interface ControlSpec {
  control: 'floor' | 'planView' | 'viewTab' | 'search';
}

export type ItemSpec = string | MissingSpec | ParentSpec | ControlSpec;

export interface ToolbarSpec {
  id: string;
  label: string;
  items: ItemSpec[];
  /** Pushed to the right end of its row (Tool Search). */
  right?: boolean;
}

export type RowSpec = ToolbarSpec[];

const miss = (id: string, label: string): MissingSpec => ({ missing: true, id, label });

// ---------------------------------------------------------------- families

export const FAMILIES: Record<string, ParentSpec> = {
  camera: { family: 'family.camera', label: 'Camera', children: ['camera', 'view.walk', 'walk-path'], defaults: 'cameras' },
  overview: {
    family: 'family.overview',
    label: 'Overview',
    children: ['view.3d', 'cameras.perspectiveOverview', 'cameras.floorOverview', 'framing.overview', 'cameras.orthoOverview', 'framing.overview2', 'cameras.isometric'],
    defaults: 'cameras',
  },
  section: {
    family: 'family.section',
    label: 'Cross Section/Elevation',
    children: [
      'section',
      miss('section.backClipped', 'Back Clipped Cross Section'),
      'wall-elevation',
      'cameras.elevationFront',
      'cameras.elevationBack',
      'cameras.elevationLeft',
      'cameras.elevationRight',
      'cameras.elevationAll',
    ],
    defaults: 'cameras',
  },
  wall: {
    family: 'family.wall',
    label: 'Wall',
    children: [
      'wall',
      'interior-wall',
      miss('wall.foundation', 'Straight Foundation Wall'),
      miss('wall.pony', 'Straight Pony Wall'),
      miss('wall.glass', 'Straight Glass Wall'),
      miss('wall.half', 'Straight Half-Wall'),
      'divider',
      miss('wall.curvedExterior', 'Curved Exterior Wall'),
      miss('wall.curvedInterior', 'Curved Interior Wall'),
      miss('room.polygon', 'Polygon Shaped Room'),
      'room-rect',
      miss('wall.hatching', 'Wall Hatching'),
      miss('wall.fixConnections', 'Fix Wall Connections'),
      'cad.toWalls',
      'wallTypes.edit',
    ],
    defaults: 'walls',
  },
  railing: {
    family: 'family.railing',
    label: 'Railing and Deck',
    children: ['railing', miss('railing.deck', 'Straight Deck Railing'), 'deck', 'porch', 'patio', 'site-fence'],
    defaults: 'foundation',
  },
  cabinet: {
    family: 'family.cabinet',
    label: 'Cabinet',
    children: [
      'cabinet-base',
      'cabinet-wall',
      'cabinet-tall',
      'cabinet-island',
      'cabinet-vanity',
      miss('cabinet.filler', 'Cabinet Filler'),
      'soffit',
      miss('cabinet.shelf', 'Shelf'),
      miss('cabinet.partition', 'Partition'),
    ],
    defaults: 'cabinets.defaults',
  },
  door: {
    family: 'family.door',
    label: 'Door',
    children: [
      'door',
      'opening',
      'sliding-door',
      'dwl.place.door-pocket',
      'dwl.place.door-bifold-2',
      'garage-door',
      'dwl.place.door-fixed',
      'dwl.place.door-barn',
      'dwl.place.door-shower',
    ],
    defaults: 'doors',
  },
  window: {
    family: 'family.window',
    label: 'Window',
    children: ['window', 'bay-window', 'dwl.place.window-box', 'bow-window', 'dwl.place.opening-pass-through', 'dwl.place.window-niche'],
    defaults: 'windows',
  },
  stairs: {
    family: 'family.stairs',
    label: 'Stairs',
    children: ['stair', 'stair-l', 'stair-u', 'stair-curved', 'stair-winder', 'stair-spiral', 'landing', 'ramp'],
    defaults: 'stairs',
  },
  roof: {
    family: 'family.roof',
    label: 'Roof',
    children: [
      'roofs.build',
      'roof-plane',
      'skylight',
      'dormer',
      miss('roof.floatingDormer', 'Auto Floating Dormer'),
      miss('roof.gableLine', 'Gable/Roof Line'),
      'ceilings.tray',
      miss('roof.ceilingPlane', 'Ceiling Plane'),
      'roofs.deleteAuto',
      'roofs.rebuild',
      'roofs.autoRebuild',
    ],
    defaults: 'roofs',
  },
  floor: {
    family: 'family.floor',
    label: 'Floor',
    children: ['levels.addAbove', 'levels.addBelow', 'levels.delete', 'foundation.build', 'foundation.delete'],
    // Chief: double-clicking the Floor parent opens the current floor's Floor Defaults.
    defaults: 'levels.settings',
    icon: 'family.floor',
  },
  framing: { family: 'family.framing', label: 'Framing', children: ['framing.settings', 'beam', 'column', 'framing.plan'], defaults: 'framing' },
  electrical: {
    family: 'family.electrical',
    label: 'Electrical',
    children: ['outlet', 'switch', 'light', 'wire', 'electrical.autoOutlets', 'electrical.autoLights'],
    defaults: 'electrical',
  },
  dimension: {
    family: 'family.dimension',
    label: 'Dimension',
    children: ['dim-manual', 'dim-end-to-end', miss('dim.p2p', 'Point to Point Dimension'), 'dim-interior', 'dim-angular', 'dim-tape', 'annotate.autoExterior'],
    defaults: 'annotate.dimDefaults',
  },
  text: {
    family: 'family.text',
    label: 'Text',
    children: ['text', miss('text.rich', 'Rich Text'), 'callout', 'label', 'arrow', 'north-arrow', 'revision-cloud'],
    defaults: 'text',
  },
  cad: { family: 'family.cad', label: 'CAD', children: ['cad-line', 'cad-polyline', 'cad-arc', 'cad-rect', 'cad-circle', miss('cad.box', 'Box')] },
  painter: { family: 'family.painter', label: 'Material Painter', children: ['paint', 'paint-eyedropper'] },
  // Extended configuration (OURS families)
  plumbing: {
    family: 'family.plumbing',
    label: 'Plumbing and HVAC',
    children: [
      'pipe',
      'plumbing.draw.cold',
      'plumbing.draw.hot',
      'plumbing.draw.drain',
      'plumbing.draw.vent',
      'plumbing.draw.gas',
      'duct',
      'hvac.draw.supply-duct',
      'hvac.draw.return-duct',
      'hvac.draw.flex-duct',
      'plumbing.connect',
    ],
    icon: 'family.plumbing',
  },
  structure: { family: 'family.structure', label: 'Structure', children: ['beam', 'column', 'soffit'], icon: 'family.structure' },
  technique: {
    family: 'family.technique',
    label: 'Rendering Technique',
    children: [
      'rendering.technique.standard',
      'rendering.technique.lines',
      'rendering.technique.pbr',
      'rendering.technique.clay',
      'rendering.technique.glass',
      'rendering.technique.technical',
      'rendering.technique.watercolor',
      'rendering.options',
    ],
  },
  walkthrough: {
    family: 'family.walkthrough',
    label: 'Walkthrough',
    children: ['cameras.recordStart', 'cameras.recordStop', 'cameras.playPath', 'cameras.stopPlayback', 'cameras.turntable', 'walk-path'],
  },
  // Terrain configuration
  elevation: {
    family: 'family.elevation',
    label: 'Elevation',
    children: ['site-terrain-perimeter', 'site.terrainSpec', 'site-build-terrain', 'site.deleteTerrain'],
    defaults: 'site',
    icon: 'family.elevation',
  },
  elevationData: { family: 'family.elevationData', label: 'Elevation Data', children: ['site-elev-point', 'site-elev-line'], defaults: 'site' },
  terrainModifier: {
    family: 'family.terrainModifier',
    label: 'Terrain Modifier',
    children: ['site-hill', 'site-valley', 'site-raised', 'site-lowered', 'site-flat'],
    defaults: 'site',
  },
  terrainFeature: { family: 'family.terrainFeature', label: 'Terrain Feature', children: ['site-patio', 'site-path'], defaults: 'site' },
  driveway: { family: 'family.driveway', label: 'Driveway', children: ['site-driveway'], defaults: 'site' },
  sidewalk: { family: 'family.sidewalk', label: 'Sidewalk', children: ['site-sidewalk'], defaults: 'site' },
  plant: { family: 'family.plant', label: 'Plant', children: ['plants.chooser', 'plants.growth', 'plants.library'], icon: 'family.plant' },
};

const F = FAMILIES;

// ---------------------------------------------------------------- toolbars

const ROW1: RowSpec = [
  { id: 'standard', label: 'Standard', items: ['file.new', 'file.open', 'file.save', 'layout.print'] },
  { id: 'edit', label: 'Edit', items: ['edit.undo', 'edit.redo', 'edit.cut', 'edit.copy', 'edit.paste', 'edit.delete'] },
  { id: 'view', label: 'View', items: ['window-zoom', 'window.zoomIn', 'window.zoomOut', 'window.undoZoom', 'view.fit', 'window.fillBuilding', 'window-pan'] },
  { id: 'floor', label: 'Floor', items: ['levels.down', { control: 'floor' }, 'levels.up', 'levels.reference'] },
  { id: '3d', label: '3D', items: [F.camera, F.overview, F.section] },
  { id: 'layout', label: 'Layout', items: ['layout.sendToLayout'] },
  { id: 'snaps', label: 'Snaps', items: ['tools.objectSnaps', 'tools.angleSnaps', 'tools.gridSnaps'] },
  { id: 'planView', label: 'Saved Plan View', items: [{ control: 'planView' }] },
  { id: 'viewTab', label: 'Select Current Tab', items: [{ control: 'viewTab' }] },
  { id: 'search', label: 'Tool Search', items: [{ control: 'search' }], right: true },
];

const SIDE: ToolbarSpec = { id: 'sideWindows', label: 'Side Windows', items: ['interior.library', 'cameras.panel', 'panel.layers'] };

const ARCH: ToolbarSpec = {
  id: 'architectural',
  label: 'Architectural',
  items: ['select', F.wall, F.railing, F.cabinet, F.door, F.window, F.stairs, F.roof, F.floor, F.framing, F.electrical],
};
const ANNOT: ToolbarSpec = { id: 'annotation', label: 'Annotation', items: [F.dimension, F.text, F.cad] };
const MATS: ToolbarSpec = { id: 'materials', label: 'Materials', items: [F.painter] };

const PLAN_ROW2: RowSpec = [ARCH, ANNOT, MATS, SIDE];

const TERRAIN_ROW2: RowSpec = [
  {
    id: 'terrain',
    label: 'Terrain',
    items: ['select', F.elevation, F.elevationData, F.terrainModifier, F.terrainFeature, F.driveway, F.sidewalk, F.plant, 'site-property-line', 'site-fence'],
  },
  ANNOT,
  MATS,
  SIDE,
];

const EXTENDED_ROW2: RowSpec = [
  ARCH,
  { id: 'extendedBuild', label: 'Extended', items: [F.plumbing, F.structure] },
  ANNOT,
  MATS,
  { id: 'rendering', label: 'Rendering', items: [F.technique] },
  SIDE,
];

const VIEW3D_ROW2: RowSpec = [
  {
    id: '3dNavigation',
    label: '3D Navigation',
    items: ['select', 'view3d.orbit', 'view3d.pan', 'view3d.dolly', miss('view3d.tilt', 'Mouse-Tilt Camera'), miss('view3d.centerOnPoint', '3D Center Camera on Point'), miss('view3d.focus', '3D Focus on Object')],
  },
  { id: 'rendering', label: 'Rendering', items: [F.technique] },
  MATS,
  { id: 'walkthrough', label: 'Walkthrough', items: [F.walkthrough, 'cad.export3dImage'] },
  SIDE,
];

const LAYOUT_ROW2: RowSpec = [
  { id: 'pages', label: 'Pages', items: ['layout.prevSheet', 'layout.nextSheet', 'layout.newSheet', 'layout.duplicateSheet', 'layout.deleteSheet', 'layout.titleBlock'] },
  { id: 'layoutViews', label: 'Layout Views', items: ['layout.addPlan', 'layout.add3d', 'layout.addSchedule', 'layout.addImage', 'layout.refresh3d'] },
  { id: 'layoutDraw', label: 'Layout CAD', items: ['layout.draw.text', 'layout.draw.line', 'layout.draw.rect'] },
  { id: 'layoutZoom', label: 'Layout Zoom', items: ['layout.zoomOut', 'layout.zoomIn', 'layout.fitSheet'] },
  { id: 'layoutOutput', label: 'Output', items: ['layout.exportSheetsPdf', 'layout.print'] },
  SIDE,
];

const MATLIST_ROW2: RowSpec = [{ id: 'materialsList', label: 'Materials List', items: ['estimating.all', 'estimating.floor', 'estimating.prices', 'estimating.export', 'estimating.settings'] }, SIDE];

/** Rows for a configuration and view type. */
export function rowsFor(config: ToolbarConfigId, view: ViewType): RowSpec[] {
  if (view === '3d') return [ROW1, VIEW3D_ROW2];
  if (view === 'layout') return [ROW1, LAYOUT_ROW2];
  if (view === 'materials-list') return [ROW1, MATLIST_ROW2];
  if (config === 'terrain') return [ROW1, TERRAIN_ROW2];
  if (config === 'extended') return [ROW1, withFallbacks(EXTENDED_ROW2)];
  return [ROW1, PLAN_ROW2];
}

export const CONFIGS: { id: ToolbarConfigId; label: string }[] = [
  { id: 'default', label: 'Default Configuration' },
  { id: 'terrain', label: 'Terrain Configuration' },
  { id: 'extended', label: 'Extended Configuration' },
];

// ---------------------------------------------------------------- queries

export function isParent(it: ItemSpec): it is ParentSpec {
  return typeof it === 'object' && 'family' in it;
}
export function isControl(it: ItemSpec): it is ControlSpec {
  return typeof it === 'object' && 'control' in it;
}
export function isMissing(it: ItemSpec | ChildSpec): it is MissingSpec {
  return typeof it === 'object' && 'missing' in it;
}

/** Is an id a registered tool or command? */
export function isRegistered(id: string): boolean {
  return !!tools.get(id) || !!commands.get(id) || PSEUDO_IDS.has(id);
}

/** Toolbar buttons handled by the toolbar itself (side windows without a command). */
export const PSEUDO_IDS = new Set(['panel.layers']);

/** Every tool/command id placed on any toolbar in any configuration (for tests and Tool Search paths). */
export function placedIds(): Map<string, string> {
  const out = new Map<string, string>();
  const rows = [ROW1, PLAN_ROW2, TERRAIN_ROW2, EXTENDED_ROW2, VIEW3D_ROW2, LAYOUT_ROW2, MATLIST_ROW2];
  for (const row of rows)
    for (const tb of row)
      for (const it of tb.items) {
        if (typeof it === 'string') out.set(it, tb.label);
        else if (isParent(it)) for (const ch of it.children) if (typeof ch === 'string') out.set(ch, `${tb.label} › ${it.label}`);
      }
  return out;
}

/** The family a tool or command id belongs to (first match), for Tool Search paths and the palette. */
export function familyOf(id: string): ParentSpec | undefined {
  return Object.values(FAMILIES).find((f) => f.children.some((c) => c === id));
}

/** The Child Tool Palette's family in a layout window: the layout page's own drawing and view tools. */
export const LAYOUT_PALETTE: ParentSpec = {
  family: 'family.layoutPage',
  label: 'Layout Page Tools',
  children: ['layout.draw.text', 'layout.draw.line', 'layout.draw.rect', 'layout.addImage', 'layout.addPlan', 'layout.add3d', 'layout.addSchedule', 'layout.refresh3d'],
};

const childId = (c: ChildSpec): string => (typeof c === 'string' ? c : c.id);

/** Keys (in FAMILIES) of the families shown as parent buttons in a configuration's plan toolbars. */
export function familiesInConfig(config: ToolbarConfigId): string[] {
  const out: string[] = [];
  for (const row of rowsFor(config, 'plan'))
    for (const tb of row)
      for (const it of tb.items)
        if (isParent(it)) {
          const k = Object.keys(FAMILIES).find((key) => FAMILIES[key].family === it.family);
          if (k && !out.includes(k)) out.push(k);
        }
  return out;
}

/**
 * The family the Child Tool Palette shows for the active tool [M p.159]:
 * `current` while it already holds the tool, else the tool's family —
 * preferring one on the current configuration's toolbars when a tool sits
 * in several (Beam: Framing and Structure). Undefined for a tool in no
 * family (Select Objects): the previous family stays.
 */
export function paletteFamilyFor(toolId: string, current: string, config: ToolbarConfigId): string | undefined {
  if (!toolId || toolId === 'select') return undefined;
  const has = (k: string): boolean => !!FAMILIES[k]?.children.some((c) => childId(c) === toolId);
  if (has(current)) return current;
  const keys = Object.keys(FAMILIES).filter(has);
  if (!keys.length) return undefined;
  const shown = familiesInConfig(config);
  return keys.find((k) => shown.includes(k)) ?? keys[0];
}

/**
 * Tool groups that are in no family yet (registered by features after this
 * table was written) become extra parents in the Extended configuration.
 */
export function fallbackFamilies(): ParentSpec[] {
  const placed = placedIds();
  const extra = new Map<string, string[]>();
  for (const t of tools.all()) {
    if (!t.group || t.id === 'place-object' || placed.has(t.id)) continue;
    const list = extra.get(t.group) ?? [];
    list.push(t.id);
    extra.set(t.group, list);
  }
  return [...extra.entries()].map(([g, ids]) => ({ family: `family.group.${g}`, label: toolGroups.get(g)?.label ?? g, children: ids }));
}

function withFallbacks(row: RowSpec): RowSpec {
  const extra = fallbackFamilies();
  if (!extra.length) return row;
  return [...row.slice(0, -1), { id: 'more', label: 'More Tools', items: extra }, row[row.length - 1]];
}

/** Warn once per unknown id (layout typo or a feature that is not loaded). */
const warned = new Set<string>();
export function warnUnknown(id: string): void {
  if (warned.has(id)) return;
  warned.add(id);
  console.warn(`Toolbar: "${id}" is not a registered tool or command; skipped.`);
}

/** The view type of the active view: a tab's kind (when tabs exist), else the layout. */
export function activeViewType(app: App, focused?: 'plan' | '3d'): ViewType {
  const views = (app as unknown as { views?: { active?: { kind?: string } | null } }).views;
  const kind = views?.active?.kind;
  if (kind) {
    if ((THREE_D_KINDS as readonly string[]).includes(kind)) return '3d';
    if (kind === 'layout') return 'layout';
    if (kind === 'materials-list') return 'materials-list';
    return 'plan';
  }
  const lay = app.layout;
  if (lay === '3d' || lay === 'walk') return '3d';
  if (lay === 'layout') return 'layout';
  if (lay === 'materials-list') return 'materials-list';
  if (lay === 'split' && focused === '3d') return '3d';
  return 'plan';
}
