// The Chief Architect X18 menu bar as data (docs/UI-REFERENCE.md §2): the twelve
// menus in Chief order, their submenus, item order, separators and labels,
// with each item bound BY ID to our commands and tools. The HTML menu bar and
// the native Electron menu are both generated from this table (menu-model.ts).
//
// Refs: a plain id is a command; "tool:<id>" activates a tool; "panel:<id>"
// shows a side panel; "view:<id>" switches to a workspace view. An item lists
// one or more refs and runs the first one that is registered (or the one its
// `pick` chooses for the active view). An item none of whose refs is
// registered is shown greyed out, like Chief's menus: that is how the
// "MISSING" items of the spec appear until somebody registers them. Many of
// them already name the id a feature should register (e.g. 'tools.angleSnaps').
//
// Anything registered that this table does not mention still appears: see
// FALLBACK_PATHS, which maps the old menu paths ("Openings", "Site",
// "Annotate"...) onto this tree, so features never vanish.

import type { App } from '../app';
import { THREE_D_KINDS } from './views-model';

export interface ItemSpec {
  kind: 'item';
  /** Chief's label. "&" marks the access key (else one is chosen); "&&" is a literal "&". */
  label: string;
  refs: string[];
  /** Choose among `refs` for the current view (default: the first registered). */
  pick?: (app: App) => string | undefined;
  /** Platform filter (default: everywhere). */
  only?: 'desktop' | 'browser' | 'mac' | 'not-mac';
  /** Native role (Electron), e.g. Exit = quit. */
  role?: 'quit';
}

export interface SubSpec {
  kind: 'sub';
  label: string;
  items: MenuSpec[];
  only?: ItemSpec['only'];
}

export interface SepSpec {
  kind: 'sep';
}

/** Items computed when the menu opens: the open-view list, extra side windows. */
export interface DynamicSpec {
  kind: 'dynamic';
  source: 'windows' | 'side-windows' | 'recent';
}

export type MenuSpec = ItemSpec | SubSpec | SepSpec | DynamicSpec;

export interface TopSpec {
  label: string;
  items: MenuSpec[];
  /** macOS treats these specially (the Window and Help menus). */
  role?: 'window' | 'help';
}

// ---------------------------------------------------------------------------
// Builders

const S: SepSpec = { kind: 'sep' };

function I(label: string, refs: string | string[] = [], opts: Partial<Omit<ItemSpec, 'kind' | 'label' | 'refs'>> = {}): ItemSpec {
  return { kind: 'item', label, refs: Array.isArray(refs) ? refs : [refs], ...opts };
}

function M(label: string, items: MenuSpec[], only?: SubSpec['only']): SubSpec {
  return only ? { kind: 'sub', label, items, only } : { kind: 'sub', label, items };
}

const T = (id: string): string => `tool:${id}`;

/** A Chief item we do not have (greyed out). */
const X = (label: string): ItemSpec => I(label);

// ---------------------------------------------------------------------------
// Which view is active (Agent C's view tabs when present, else our layouts).

interface ViewsLike {
  active?: unknown;
}

function activeKind(app: App): string {
  const views = (app as unknown as { views?: ViewsLike }).views;
  const a = views?.active as { kind?: string } | string | null | undefined;
  if (a && typeof a === 'object' && typeof a.kind === 'string') return a.kind;
  const l = app.layout;
  if (l === '3d' || l === 'walk') return 'camera';
  if (l === 'layout') return 'layout';
  if (l === 'materials-list') return 'materials-list';
  return 'plan';
}

/** A camera, overview, elevation, walk-through or ray-trace tab (or our 3D / walk layouts) is active. */
export function is3dActive(app: App): boolean {
  const k = activeKind(app);
  return k === '3d' || (THREE_D_KINDS as readonly string[]).includes(k);
}

export function isLayoutActive(app: App): boolean {
  return activeKind(app) === 'layout';
}

// ---------------------------------------------------------------------------
// The menus

/** Top-level order (§2): File · Edit · Build · Terrain · CAD · Tools · 3D · View · Window · Library · Help. */
export const MENU_ORDER = ['File', 'Edit', 'Build', 'Terrain', 'CAD', 'Tools', '3D', 'View', 'Window', 'Library', 'Help'] as const;

const FILE: MenuSpec[] = [
  I('Dashboard', 'file.dashboard'),
  S,
  I('&New Plan', 'file.new'),
  I('New &Layout', 'file.newLayout'),
  X('New Project'),
  M('&Templates', [
    I('New Plan From Template…', 'templates.new'),
    I('Save as Template…', 'templates.save'),
    I('Save Defaults as My Defaults', 'templates.saveDefaults'),
    S,
    X('New Layout From Template…'),
  ]),
  I('&Open Plan…', 'file.open'),
  I('Open La&yout…', ['layout.open', 'view.layout']),
  M('Open &Recent Documents', [{ kind: 'dynamic', source: 'recent' }, S, I('Clear Recent Documents', 'file.clearRecent'), X('Clear Pinned Documents')]),
  I('Open Sa&mple Plan', 'file.sample'),
  S,
  I('&Close View', ['window.closeView', 'view.close', 'cameras.exitView']),
  I('Close All 3D Views', ['window.closeAll3d', 'view.closeAll3d']),
  I('Close All Views', ['window.closeAll', 'view.closeAll']),
  S,
  I('&Save', 'file.save'),
  I('Save &As…', 'file.saveAs'),
  X('Save Thumbnail Image'),
  I('Backup Entire Plan…', 'file.backup'),
  I('Manage Auto Archives…', 'file.autoArchives'),
  M('Back Up and Restore', [X('Back Up Program Data…'), X('Restore Program Data…')]),
  S,
  M('&Import', [
    I('Import Drawing (DWG/DXF)…', 'cad.import'),
    I('Import IFC (BIM)…', 'ifc.import'),
    I('Import Chief Architect Plan (.plan)…', 'chiefPlan.import'),
    X('Import PDF…'),
    I('Import Picture…', 'cad.importPicture'),
    I('Import 3D Symbol…', 'library.import3dSymbol'),
    I('Import Texture as Material…', 'materials.import'),
    I('Import &Backdrop…', 'rendering.importBackdrop'),
    S,
    X('Import Metafile…'),
    X('Import Line Styles…'),
    X('Import Patterns…'),
    S,
    I('Terrain Data…', 'site.importTerrainData'),
    X('GPS Data…'),
    X('Import Room Planner File…'),
    X('Import As-Built File…'),
    S,
    I('Import Settings…', 'templates.importDefaults'),
    M('Legacy Settings Import', []),
    I('Hotkeys…', 'hotkeys.import'),
  ]),
  M('&Export', [
    M('Export Drawing', [I('Current View…', 'cad.exportDxf'), I('All Floors…', ['cad.exportDxfAll', 'cad.exportDxf'])]),
    I('Export IFC (BIM)…', 'ifc.export'),
    I('Export PDF…', ['layout.exportPlanPdf', 'layout.exportSheetsPdf'], { pick: (app) => (isLayoutActive(app) ? 'layout.exportSheetsPdf' : 'layout.exportPlanPdf') }),
    I('Export Picture…', ['cad.exportPlanImage', 'rendering.saveImage', 'cad.export3dImage'], {
      pick: (app) => (is3dActive(app) ? 'rendering.saveImage' : 'cad.exportPlanImage'),
    }),
    X('Export Metafile…'),
    I('3D Model…', 'cad.export3d'),
    I('Export 360 Panorama…', 'cameras.panorama'),
    X('Export 3D Viewer File…'),
    S,
    X('Export All Wall Framing…'),
    X('Thermal Envelope Data…'),
    S,
    I('Hotkeys…', 'hotkeys.export'),
  ]),
  I('Export Materials List…', 'estimating.export'),
  S,
  I('Sen&d to Layout', ['layout.sendToLayout', 'layout.addPlan', 'layout.add3d']),
  I('Show in Project Browser', ['window.showInProjectBrowser', 'view.showInProjectBrowser']),
  S,
  M('&Print', [
    I('&Print…', 'layout.print'),
    I('Print Pre&view', 'file.printPreview'),
    X('Print Image…'),
    I('Drawing Sheet Setup…', 'file.drawingSheetSetup'),
    X('Customize Sheet Sizes…'),
    X('Center Sheet'),
    X('Clear Printer Info'),
  ]),
  S,
  I('Vie&w File Information…', 'file.info'),
  S,
  I('E&xit', [], { role: 'quit', only: 'desktop' }),
];

const EDIT: MenuSpec[] = [
  I('&Undo', 'edit.undo'),
  I('&Redo', 'edit.redo'),
  S,
  I('Cu&t', 'edit.cut'),
  I('&Copy', 'edit.copy'),
  I('Copy and Paste &in Place', 'edit.copyPasteInPlace'),
  M('&Paste', [I('&Paste', 'edit.paste'), I('Paste &Hold Position', 'edit.pasteHold'), I('Paste &Special…', 'edit.pasteSpecial'), I('&Duplicate', 'edit.duplicate')]),
  I('&Delete', 'edit.delete'),
  I('Delete &Objects…', 'edit.deleteObjects'),
  S,
  I('Select &All', 'edit.selectAll'),
  I('Select Ob&jects', T('select')),
  I('Open Object…', 'edit.openObject'),
  M('Edit Ar&ea', [I('Edit Area', 'edit.area'), X('Edit Area Visible'), X('Edit Area (All Floors)'), X('Edit Area (All Floors) Visible')]),
  I('Stretc&h CAD', T('edit-stretch-cad')),
  S,
  M('Edit &Behaviors', [
    I('&Default', 'behavior.default'),
    I('&Alternate', 'behavior.alternate'),
    I('&Move', 'behavior.move'),
    X('&Resize'),
    X('&Concentric'),
    X('&Fillet'),
    S,
    X('Connect CAD Segments'),
    X('Rotate/Resize About Current Point'),
  ]),
  M('Arc Creation &Modes', [I('&Free Form Arc', 'cad.arcMode.free'), I('&Center/Radius/End', 'cad.arcMode.center'), I('&Start/End/On Arc', 'cad.arcMode.startEndOn'), I('Start/&Tangent/End', 'cad.arcMode.tangent'), I('Arc &About Center', 'cad.arcMode.about')]),
  M('&Snap Settings', [I('&Object Snaps', 'tools.objectSnaps'), I('&Angle Snaps', 'tools.angleSnaps'), I('&Grid Snaps', 'tools.gridSnaps'), I('&Bumping/Pushing', 'snaps.bumping')]),
  S,
  I('&Find/Replace Text…', 'edit.findReplace'),
  X('Replace Fonts…'),
  S,
  I('Default Settin&gs…', 'edit.defaults'),
  I('Reset to Defaults…', 'templates.resetDefaults'),
  I('Prefere&nces…', 'edit.prefs', { only: 'not-mac' }),
];

const WALL: MenuSpec[] = [
  I('Straight E&xterior Wall', T('wall')),
  I('Straight &Interior Wall', T('interior-wall')),
  I('Straight &Foundation Wall', T('foundation-wall')),
  I('Straight &Slab Footing', T('slab-footing')),
  I('Straight &Pony Wall', T('pony-wall')),
  I('Straight Glass Pony Wall', T('glass-pony-wall')),
  I('Straight &Glass Wall', T('glass-wall')),
  I('Straight &Half-Wall', T('half-wall')),
  I('Room &Divider', T('divider')),
  S,
  I('Curved Exterior Wall', T('curved-wall')),
  I('Curved Interior Wall', T('curved-interior-wall')),
  I('Curved Foundation Wall', T('curved-foundation-wall')),
  I('Curved Pony Wall', T('curved-pony-wall')),
  I('Curved Half-Wall', T('curved-half-wall')),
  S,
  I('P&olygon Shaped Room…', ['walls.polygonRoom', T('polygon-room')]),
  I('&Rectangular Room', T('room-rect')),
  I('Wall Hatching', T('wall-hatching')),
  I('Wall &Material Region', T('wall-material-region')),
  I('Fix Wall &Connections', 'walls.fixConnections'),
  I('CAD &to Walls', 'cad.toWalls'),
  S,
  I('Define &Wall Types…', 'wallTypes.edit'),
  I('Re&verse Wall Layers', 'wallTypes.reverseLayers'),
];

const DOOR: MenuSpec[] = [
  I('&Hinged Door', T('door')),
  I('Door&way', T('opening')),
  I('&Sliding Door', T('sliding-door')),
  I('&Pocket Door', 'dwl.place.door-pocket'),
  I('&Bifold Door', 'dwl.place.door-bifold-2'),
  I('&Garage Door', T('garage-door')),
  I('&Fixed Door', 'dwl.place.door-fixed'),
  I('B&arn Door', 'dwl.place.door-barn'),
  I('Sh&ower Door', 'dwl.place.door-shower'),
  S,
  I('Change Opening/Hinge Si&de', 'openings.flipHinge'),
  I('Change Swi&ng Side', 'openings.flipSwing'),
];

const WINDOW_TOOLS: MenuSpec[] = [
  I('&Window', T('window')),
  I('B&ay Window', T('bay-window')),
  I('Bo&x Window', 'dwl.place.window-box'),
  I('B&ow Window', T('bow-window')),
  I('&Pass-Through', 'dwl.place.opening-pass-through'),
  I('Wall &Niche', 'dwl.place.window-niche'),
];

const CABINET: MenuSpec[] = [
  I('&Base Cabinet', T('cabinet-base')),
  I('&Wall Cabinet', T('cabinet-wall')),
  I('&Full Height Cabinet', T('cabinet-tall')),
  I('&Island Cabinet', T('cabinet-island')),
  I('&Vanity Cabinet', T('cabinet-vanity')),
  S,
  I('Cabinet Filler', T('cabinet-filler')),
  I('Wall Filler', T('wall-filler')),
  I('Full Height Filler', T('tall-filler')),
  I('&Soffit', T('soffit')),
  I('S&helf', T('shelf')),
  I('&Partition', T('partition')),
  S,
  I('Custom &Countertop', T('custom-countertop')),
  I('Custom Counter Ho&le', T('counter-hole')),
  I('Custom Bac&ksplash', T('custom-backsplash')),
  S,
  I('Cabinet &Defaults…', 'cabinets.defaults'),
];

const STAIRS: MenuSpec[] = [
  I('&Draw Stairs', T('stair')),
  I('&Straight Stairs', T('stair-straight')),
  I('&L-Shaped Stairs', T('stair-l')),
  I('&U-Shaped Stairs', T('stair-u')),
  I('&Curved Stairs', T('stair-curved')),
  I('&Winder Stairs', T('stair-winder')),
  I('S&piral Stairs', T('stair-spiral')),
  S,
  I('L&anding', T('landing')),
  I('&Ramp', T('ramp')),
];

const ROOF: MenuSpec[] = [
  I('&Build Roof…', 'roofs.build'),
  I('&Rebuild Roof', 'roofs.rebuild'),
  I('&Auto Rebuild Roofs', 'roofs.autoRebuild'),
  S,
  I('Roof &Plane', T('roof-plane')),
  I('Ce&iling Plane', T('roof.ceilingPlane')),
  I('&Gable/Roof Line', T('roof.gableLine')),
  I('&Tray Ceiling Polyline', 'ceilings.tray'),
  I('&Skylight', T('skylight')),
  I('Roof &Hole', T('roof.hole')),
  I('Auto &Dormer', T('dormer')),
  I('Auto &Floating Dormer', T('roof.floatingDormer')),
  M('Room &Ceiling', [
    I('&Flat', 'ceilings.flat'),
    I('&Vaulted', 'ceilings.vaulted'),
    I('&Cathedral', 'ceilings.cathedral'),
    I('C&offered', 'ceilings.coffered'),
    I('&None', 'ceilings.none'),
  ]),
  S,
  I('&Edit All Roof Planes…', 'roofs.editAll'),
  I('De&lete Roof Planes', 'roofs.deleteAuto'),
  I('Delete Ceili&ng Planes', 'roof.deleteCeilingPlanes'),
];

const FLOOR: MenuSpec[] = [
  I('&Build New Floor…', 'levels.addAbove'),
  I('&Insert New Floor…', 'levels.addBelow'),
  I('Exchange With Floor &Above', 'levels.exchangeAbove'),
  I('Exchange With Floor B&elow', 'levels.exchangeBelow'),
  I('&Delete Current Floor', 'levels.delete'),
  I('Floor De&faults…', 'levels.settings'),
  I('Room &Types…', 'levels.roomTypes'),
  S,
  I('Build Fo&undation…', 'foundation.build'),
  I('Auto Rebuild Foundation', 'foundation.auto'),
  I('&Select Foundation', 'foundation.select'),
  I('Delete Foundation', 'foundation.delete'),
  S,
  X('Floor/Ceiling Hole'),
  X('Floor Material Region'),
  I('&Rebuild Walls/Floors/Ceilings', 'build.rebuild'),
];

const FRAMING: MenuSpec[] = [
  I('&Build Framing…', 'framing.settings'),
  I('Build &All Framing', 'framing.buildAll'),
  I('Framing &Plan View', 'framing.plan'),
  S,
  I('&Joist', T('framing-joist')),
  I('&Rafter', T('framing-rafter')),
  I('Roof B&eam', T('framing-roof-beam')),
  I('B&locking', T('framing-blocking')),
  I('&General Framing', T('framing-general')),
  I('Bearing L&ine', T('framing-bearing-line')),
  I('Joist &Direction', T('framing-joist-direction')),
  I('Roof &Truss', T('framing-roof-truss')),
  I('Floor/Ceiling Tr&uss', T('framing-floor-truss')),
  I('Girder Tru&ss', T('framing-girder-truss')),
  I('Framing Re&ference Marker', T('framing-ref-marker')),
  I('Floor/&Ceiling Beam', T('beam')),
  I('P&ost', T('column')),
];

const ELECTRICAL: MenuSpec[] = [
  I('&Outlet (110V)', T('outlet')),
  I('&220V Outlet', T('outlet-220')),
  I('&GFCI Outlet', T('outlet-gfci')),
  I('&Switch', T('switch')),
  I('&Light', T('light')),
  X('Rope Light'),
  I('Electrical &Connection', T('wire')),
  S,
  I('Auto Place Outl&ets', ['electrical.autoOutlets', T('electrical.autoOutlets')]),
  I('Auto Place Outlets on This &Floor', 'electrical.autoOutletsFloor'),
  I('Auto Place Lig&hts', 'electrical.autoLights'),
  I('&Delete Electrical Connections on This Floor', 'electrical.deleteWiring'),
  S,
  I('Electrical Defa&ults…', 'electrical.defaults'),
];

const PLUMBING: MenuSpec[] = [
  I('&Pipe', T('pipe')),
  I('&Cold Water Pipe', 'plumbing.draw.cold'),
  I('&Hot Water Pipe', 'plumbing.draw.hot'),
  I('&Drain Pipe', 'plumbing.draw.drain'),
  I('&Vent Pipe', 'plumbing.draw.vent'),
  I('&Gas Pipe', 'plumbing.draw.gas'),
  S,
  I('D&uct', T('duct')),
  I('&Supply Duct', 'hvac.draw.supply-duct'),
  I('&Return Duct', 'hvac.draw.return-duct'),
  I('&Flex Duct', 'hvac.draw.flex-duct'),
  S,
  I('Co&nnect Fixtures…', 'plumbing.connect'),
  I('Connect Reg&isters…', 'hvac.connect'),
  I('Re&move Auto-Routed Pipes', 'plumbing.removeAuto'),
  S,
  I('Plumbing and HVAC Defaul&ts…', 'plumbing.defaults'),
];

const BUILD: MenuSpec[] = [
  M('&Wall', WALL),
  M('&Railing and Deck', [
    I('Straight &Railing', T('railing')),
    I('Straight &Deck Railing', T('deck-railing')),
    I('&Polygon Shaped Deck…', T('deck')),
    I('P&orch', T('porch')),
    S,
    X('Curved Railing'),
    X('Curved Deck Railing'),
  ]),
  M('&Fencing', [I('&Fencing', T('site-fence')), X('Curved Fencing')]),
  S,
  M('&Door', DOOR),
  M('Wi&ndow', WINDOW_TOOLS),
  M('&Cabinet', CABINET),
  S,
  M('&Stairs', STAIRS),
  M('R&oof', ROOF),
  M('F&loor', FLOOR),
  M('Fr&aming', FRAMING),
  S,
  M('&Electrical', ELECTRICAL),
  M('&Plumbing and HVAC', PLUMBING),
  S,
  M('&Trim', [
    I('Molding &Line', T('moldings.line')),
    I('Molding &Polyline', T('moldings.polyline')),
    I('&Corner Boards', T('moldings.cornerBoards')),
    I('&Quoins', T('moldings.quoins')),
    I('Auto Place Corner &Boards', 'moldings.autoCornerBoards'),
    I('Auto Place Q&uoins', 'moldings.autoQuoins'),
    I('Repl&ace Moldings', T('moldings.replace')),
    S,
    I('&Moldings of Selected Rooms…', 'moldings.editSelected'),
    I('&Reset Selected Rooms to Default Moldings', 'moldings.resetSelected'),
    I('Molding &Defaults…', 'moldings.defaults'),
  ]),
  M('Sla&b', [
    I('&Slab', T('slab')),
    I('Slab &Hole', T('slab-hole')),
    I('Slab With &Footing', T('slab-with-footing')),
    I('&Round Pier', T('pier-round')),
    I('S&quare Pad', T('pad-square')),
    S,
    I('&Patio Slab', T('patio')),
  ]),
  I('F&ireplace', 'fixtures.place.fx-fireplace-masonry'),
  S,
  M('&3D Solid', []),
  X('Distributed Object'),
  M('I&mage', []),
];

const TERRAIN: MenuSpec[] = [
  I('Create Terrain &Perimeter', T('site-terrain-perimeter')),
  I('Terrain &Specification…', 'site.terrainSpec'),
  I('&Build Terrain', ['site.buildTerrain', T('site-build-terrain')]),
  I('&Clear Terrain', ['site.clearTerrain', 'site.deleteTerrain']),
  I('Show C&ontours', 'site.showContours'),
  S,
  M('Elevation &Data', [
    I('Elevation &Point', T('site-elev-point')),
    I('Elevation &Line', T('site-elev-line')),
    I('Elevation &Spline', T('site-elev-spline')),
    I('Elevation &Region', T('site-elev-region')),
    I('Terrain &Break', T('site-terrain-break')),
  ]),
  M('&Modifier', [I('&Hill', T('site-hill')), I('&Valley', T('site-valley')), I('&Raised Region', T('site-raised')), I('&Lowered Region', T('site-lowered')), I('&Flat Region', T('site-flat'))]),
  M('Terrain &Feature', [I('&Polyline Feature', T('site-patio')), I('&Round Feature', T('site-feature-round')), I('&Kidney Shaped Feature', T('site-feature-kidney')), I('Terrain &Hole', T('site-hole'))]),
  M('&Garden Bed', [I('&Polyline Garden Bed', T('site-garden-bed')), I('&Round Garden Bed', T('site-garden-bed-round')), I('&Kidney Shaped Garden Bed', T('site-garden-bed-kidney'))]),
  M('Grass Region', [I('&Polyline Grass Region', T('site-grass')), I('&Round Grass Region', T('site-grass-round'))]),
  M('Water Feature', [I('&Polyline Pond', T('site-pond')), I('&Round Pond', T('site-pond-round')), I('&Kidney Shaped Pond', T('site-pond-kidney')), X('Stream')]),
  M('Stepping Stones', [I('&Polyline Stepping Stone', T('site-stepping')), I('&Round Stepping Stone', T('site-stepping-round'))]),
  M('Terrain Wall/Curb', [
    I('Straight &Terrain Wall', T('site-terrain-wall')),
    I('&Spline Terrain Wall', T('site-terrain-wall-spline')),
    I('Straight &Retaining Wall', T('site-retaining-wall')),
    I('&Curved Retaining Wall', T('site-retaining-wall-curved')),
    I('Straight Terrain C&urb', T('site-terrain-curb')),
    I('Spli&ne Terrain Curb', T('site-terrain-curb-spline')),
  ]),
  S,
  M('&Road', []),
  M('Dri&veway', [I('&Straight Driveway', T('site-driveway')), I('S&pline Driveway', T('site-driveway-spline')), I('P&olyline Driveway', T('site-driveway-polyline'))]),
  M('Side&walk', [I('&Straight Sidewalk', T('site-sidewalk')), I('S&pline Sidewalk', T('site-sidewalk-spline')), I('P&olyline Sidewalk', T('site-sidewalk-polyline')), I('&Garden Path', T('site-path'))]),
  M('Property &Line', [I('Property &Line', T('site-property-line')), I('Property Line by &Bearings…', 'site.propertyBearings')]),
  S,
  M('Pl&ant', [I('Plant &Chooser…', 'plants.chooser'), I('Create Plant &Image…', 'plants.createImage'), I('&Grow All Plants…', 'plants.growth'), I('Plant &Library', 'plants.library'), I('Show &Hardiness Zones', 'plants.hardinessZones')]),
  M('Sprin&kler', []),
];

const CAD: MenuSpec[] = [
  M('&Points', [I('&Place Point', T('cad-point')), I('&Input Point…', 'cad.inputPoint'), I('Point &Marker', T('cad-point-marker')), I('&Delete Temporary Points', 'cad.deleteTempPoints')]),
  M('&Lines', [
    // In a layout window the CAD tools draw on the layout page (Chief's layout has its own CAD).
    I('&Draw Line', [T('cad-line'), 'layout.draw.line'], { pick: (app) => (isLayoutActive(app) ? 'layout.draw.line' : T('cad-line')) }),
    I('&Polyline', T('cad-polyline')),
    I('Line With &Arrow', T('cad-line-arrow')),
    I('&Input Line…', 'cad.inputLine'),
    I('Input A&rc…', 'cad.inputArc'),
    I('&Construction Line', T('cad-construction')),
    X('Disconnect Edges'),
    X('Line Style Management'),
  ]),
  M('&Arcs', [I('&Draw Arc', T('cad-arc'))]),
  M('&Boxes', [
    I('&Rectangular Polyline', [T('cad-rect'), 'layout.draw.rect'], { pick: (app) => (isLayoutActive(app) ? 'layout.draw.rect' : T('cad-rect')) }),
    I('&Box', T('cad-box')),
  ]),
  M('&Circles', [I('&Circle', T('cad-circle')), I('Circle &About Center', T('cad-circle-center')), I('&Ellipse', T('cad-ellipse')), I('&Oval', T('cad-oval'))]),
  I('Spl&ine', T('cad-spline')),
  I('&Revision Cloud', T('revision-cloud')),
  S,
  M('&Dimensions', [
    I('&Manual Dimension', T('dim-manual')),
    I('&End-to-End Dimension', T('dim-end-to-end')),
    I('&Point to Point Dimension', T('dim-point-to-point')),
    I('&Interior Dimension', T('dim-interior')),
    I('&Baseline Dimension', T('dim-baseline')),
    I('&Running Dimension', T('dim-running')),
    I('&Centerline Dimension', T('dim-centerline')),
    X('Elevation Marker'),
    I('&Angular Dimension', T('dim-angular')),
    I('&Tape Measure', T('dim-tape')),
    S,
    I('&Delete Dimensions…', 'annotate.deleteAllDims'),
    I('Dimension De&faults…', 'annotate.dimDefaults'),
  ]),
  M('Auto&matic Dimensions', [
    I('Auto &Exterior Dimensions', 'annotate.autoExterior'),
    I('Auto &Interior Dimensions', 'annotate.autoInterior'),
    I('&Delete Auto Dimensions', 'annotate.deleteAutoDims'),
    X('Auto Elevation Dimensions'),
    X('Auto Story Pole Dimensions'),
  ]),
  M('&Text', [
    I('&Text', [T('text'), 'layout.draw.text'], { pick: (app) => (isLayoutActive(app) ? 'layout.draw.text' : T('text')) }),
    I('&Rich Text', T('rich-text')),
    I('&Callout', T('callout')),
    I('&Marker', T('marker')),
    I('Text Line with &Arrow', T('arrow')),
    I('&Note', T('note')),
    I('&Leader Line', T('leader-line')),
    I('Note T&ype Management…', 'annotate.noteTypes'),
    I('Te&xt Macro Management…', 'annotate.textMacros'),
    I('La&bel', T('label')),
  ]),
  S,
  I('&North Pointer', T('north-arrow')),
  I('&Sun Angle', T('sun-angle')),
  I('Plan &Footprint', 'cad.planFootprint'),
  X('CAD Detail'),
  X('CAD Detail From View'),
  I('CAD Detail Management', 'cad.detailManagement'),
  M('CAD Bloc&ks', [X('Add Insertion Point')]),
  I('CAD Block Mana&gement…', 'cad.blockManagement'),
  M('Patt&erns', []),
  X('Current CAD Layer'),
  X('Auto Detail'),
];

const TOOLS: MenuSpec[] = [
  M('&Space Planning', [X('Space Planning'), X('Build House')]),
  S,
  M('Active &View', [I('&Edit Active View…', 'view.editActive'), I('&Save Active View', 'view.saveActive'), I('Save Active View &As…', 'cameras.save')]),
  I('&New Plan View', 'view.newPlanView'),
  X('Active Defaults…'),
  X('Default Sets…'),
  S,
  M('&Floor/Reference Display', [
    I('&Up One Floor', 'levels.up'),
    I('&Down One Floor', 'levels.down'),
    I('&Change Floor/Reference…', 'levels.change'),
    I('&Reference Display', 'levels.reference'),
    X('Edit Reference Document Offset'),
  ]),
  M('&Layer Settings', [I('&Display Options…', ['window.side.layers', 'view.layerDisplay', 'panel:layers']), X('Layer Set Management'), I('Layer &Painter', T('layer-painter')), I('Layer &Eyedropper', T('layer-eyedropper')), X('Layer Hider')]),
  S,
  M('&Checks', [
    I('&Plan Check…', 'tools.planCheck'),
    I('&Auto-Name Rooms', 'rooms.autoName'),
    I('A&rea Summary…', 'rooms.areaSummary'),
    X('Spell Check'),
    X('Missing Files Check'),
    X('Reset Notification Icons'),
  ]),
  I('&Reverse Plan', 'tools.reversePlan'),
  X('Rotate Plan View…'),
  S,
  M('Sc&hedules', [
    I('&Schedules…', 'schedules.open'),
    S,
    I('&Door Schedule', 'schedules.door'),
    I('&Window Schedule', 'schedules.window'),
    I('&Room Finish Schedule', 'schedules.roomFinish'),
    I('W&all Schedule', 'schedules.wall'),
    I('&Note Schedule', 'schedules.note'),
    I('&Cabinet Schedule', 'cabinets.schedule'),
    I('&Electrical Schedule', 'electrical.schedule'),
    I('&Plumbing Fixture Schedule', 'plumbing.schedule'),
    I('&HVAC Schedule', 'hvac.schedule'),
    I('&Molding Report', 'moldings.report'),
    I('Place N&ote Schedule', T('note-schedule')),
    S,
    I('Send Schedule to &Layout…', 'layout.addSchedule'),
    X('Manage Custom Schedule Categories'),
  ]),
  M('&Materials List', [
    I('Calculate Materials for &All Floors', 'estimating.all'),
    I('Calculate Materials for &Current Floor', 'estimating.floor'),
    I('Calculate Materials From &Selection', 'estimating.selection'),
    I('Calculate Materials for &Room', 'estimating.room'),
    S,
    I('&Master List…', 'estimating.prices'),
    I('Materials List Ma&nagement…', 'estimating.settings'),
    I('&Generate a Report…', 'estimating.report'),
    I('Update &From Master List', 'estimating.fromMaster'),
    I('Update &to Master List', 'estimating.toMaster'),
    X('Materials List Polyline'),
    X('Structural Member Reporting'),
  ]),
  M('La&yout', [
    I('Page &Up', 'layout.prevSheet'),
    I('Page &Down', 'layout.nextSheet'),
    I('&Change Layout Page…', 'layout.changePage'),
    I('Insert Page &Before', 'layout.insertBefore'),
    I('Insert Page &After', 'layout.newSheet'),
    I('Du&plicate Page', 'layout.duplicateSheet'),
    I('D&elete Page', 'layout.deleteSheet'),
    I('Exchange With Previous Page', 'layout.exchangePrev'),
    I('Exchange With Next Page', 'layout.exchangeNext'),
    I('&Renumber Pages', 'layout.renumber'),
    I('Create De&fault Pages', 'layout.defaultSheets'),
    I('Edit Page &Information…', 'layout.titleBlock'),
    I('Title Bloc&k…', 'layout.editTitleBlock'),
    I('Edit Page Te&mplate (Page 0)', 'layout.masterPage'),
    I('Layout Page Display &Options…', 'layout.displayOptions'),
    M('Update Layout &Views', [I('Update &All Views', 'layout.refresh3d'), I('Update All &Live Views', 'layout.updateLive'), I('Update All &Plot Line Views', 'layout.updatePlotLines')]),
    M('Layout Page Tools', [
      I('Add &Image…', 'layout.addImage'),
      I('Add &Elevation View…', 'layout.addElevation'),
      S,
      I('&Text', 'layout.draw.text'),
      I('&Callout', 'layout.draw.callout'),
      I('&Manual Dimension', 'layout.draw.dim'),
      I('&Line', 'layout.draw.line'),
      I('&Arrow', 'layout.draw.arrow'),
      I('&Box', 'layout.draw.rect'),
      I('Ci&rcle', 'layout.draw.circle'),
      I('Re&vision Cloud', 'layout.draw.cloud'),
      S,
      I('&Zoom In', 'layout.zoomIn'),
      I('Zoom &Out', 'layout.zoomOut'),
      I('&Fill Window', 'layout.fitSheet'),
    ]),
    I('Export Current Page as PDF…', 'layout.exportSheetPdf'),
    S,
    I('Layout Page &Table', 'layout.draw.pageTable'),
    I('Layout Revisio&n Table', 'layout.draw.revisionTable'),
    I('Add Layout Revi&sion…', 'layout.addRevision'),
    X('Referenced Plan Files'),
  ]),
  S,
  M('&Object Painter', []),
  X('Fill Style Painter'),
  X('Color Chooser'),
  M('Screen Ca&pture', [I('&Capture View', 'tools.captureView')]),
  M('Sym&bol', []),
  M('Plan D&atabase', []),
  X('Loan Calculator'),
  M('Time &Tracker', []),
  X('Ruby Console'),
  I('Pro&ject Information…', 'tools.projectInfo'),
  S,
  M('Toolbars and Hot&keys', [
    I('Customize &Toolbars…', 'toolbars.customize'),
    I('Customize &Hotkeys…', 'hotkeys.customize'),
    I('Create Hotkey &List', 'help.keys'),
    I('L&ock Toolbars', 'toolbars.lock'),
    I('Tool &Search', 'tools.toolSearch'),
    X('Gamepad Settings…'),
  ]),
];

const THREE_D: MenuSpec[] = [
  M('Create &Perspective View', [
    I('&Full Camera', T('camera')),
    I('&Walkthrough Camera', 'view.walk'),
    I('Perspective Full &Overview', ['cameras.perspectiveOverview', 'view.3d']),
    I('Perspective F&loor Overview', 'cameras.floorOverview'),
    I('Perspective Fr&aming Overview', 'framing.overview'),
  ]),
  M('Create &Orthographic View', [
    I('&Cross Section/Elevation', T('section')),
    I('&Back Clipped Cross Section', T('section-back-clipped')),
    I('&Wall Elevation', T('wall-elevation')),
    I('Orthographic Full &Overview', 'cameras.orthoOverview'),
    I('Orthographic F&loor Overview', 'cameras.orthoFloorOverview'),
    I('Orthographic Fr&aming Overview', 'framing.overview2'),
    I('&Isometric Overviews', 'cameras.isometric'),
  ]),
  M('Create &Auto Elevations', [
    I('&Front Elevation', 'cameras.elevationFront'),
    I('&Back Elevation', 'cameras.elevationBack'),
    I('&Left Elevation', 'cameras.elevationLeft'),
    I('&Right Elevation', 'cameras.elevationRight'),
    S,
    I('&All Elevations', 'cameras.elevationAll'),
  ]),
  S,
  M('Move Camera With &Mouse', [
    I('Mouse-&Orbit Camera', 'view3d.orbit'),
    I('Mouse-&Pan Camera', 'view3d.pan'),
    I('Mouse-&Dolly Camera', 'view3d.dolly'),
    I('Mouse-&Tilt Camera', ['view3d.mouseTilt', 'view3d.tilt']),
    S,
    I('3D &Center Camera on Point', 'view3d.centerOnPoint'),
    I('3D &Focus on Object', 'view3d.focus'),
  ]),
  M('Move Camera With &Keyboard', [
    I('Keyboard-&Orbit Camera', 'view3d.keyOrbit'),
    I('Keyboard-&Pan Camera', 'view3d.keyPan'),
    I('Keyboard-&Dolly Camera', 'view3d.keyDolly'),
    I('Keyboard-&Tilt Camera', 'view3d.keyTilt'),
  ]),
  M('Move &Camera', [
    I('&Forward', 'view3d.moveForward'),
    I('&Back', 'view3d.moveBack'),
    I('&Left', 'view3d.moveLeft'),
    I('&Right', 'view3d.moveRight'),
    I('&Up', 'view3d.moveUp'),
    I('&Down', 'view3d.moveDown'),
  ]),
  M('Or&bit Camera', [
    I('&In', 'view3d.orbitIn'),
    I('&Out', 'view3d.orbitOut'),
    I('&Upward', 'view3d.orbitUp'),
    I('&Downward', 'view3d.orbitDown'),
    I('&Left', 'view3d.orbitLeft'),
    I('&Right', 'view3d.orbitRight'),
  ]),
  M('&Tilt Camera', [I('Tilt &Up', 'view3d.tiltUp'), I('Tilt &Down', 'view3d.tiltDown'), I('Turn &Left', 'view3d.turnLeft'), I('Turn &Right', 'view3d.turnRight')]),
  S,
  M('&Rendering Techniques', [
    I('&Standard', 'rendering.technique.standard'),
    I('&Vector View', 'rendering.technique.lines'),
    I('&Physically Based', ['rendering.technique.pbr', 'rendering.raytrace']),
    I('&Clay', 'rendering.technique.clay'),
    I('&Glass House', 'rendering.technique.glass'),
    I('&Technical Illustration', 'rendering.technique.technical'),
    I('&Watercolor', 'rendering.technique.watercolor'),
    I('&Hand Drawn Lines', 'rendering.technique.handdrawn'),
    I('&Duotone', 'rendering.technique.duotone'),
    S,
    I('&Next Rendering Technique', 'rendering.technique.next'),
    I('P&revious Rendering Technique', 'rendering.technique.prev'),
    S,
    I('Rendering Technique &Options…', 'rendering.options'),
  ]),
  M('Camera &View Options', [
    I('Toggle &Shadows', 'view3d.shadows'),
    I('Toggle R&eflections', 'rendering.reflections'),
    I('&Depth Cue…', 'rendering.depthCue'),
    I('Cross Section S&lider…', 'rendering.slider'),
    I('&Hide Camera-Facing Exterior Walls', 'view3d.hideFacingWalls'),
    X('Clip Sides'),
    I('Denoise Vie&w', 'rendering.denoise'),
    I('R&otate Spherical Backdrop', 'rendering.backdrop.rotate'),
    I('Toggle Hand Drawn Li&nes on Top', 'rendering.handDrawnOnTop'),
    I('Bac&kdrop and Depth of Field…', 'rendering.backdrop'),
    S,
    I('&Ambient Occlusion', 'rendering.ao'),
    I('&Bloom', 'rendering.bloom'),
    I('&Generated Sky', 'rendering.sun.sky'),
    I('Rendering &Toolbar in 3D Views', 'rendering.showBar'),
    I('Camera &Info Bar in 3D Views', 'cameras.showBar'),
    S,
    I('Reset Saved &Camera (All)', 'cameras.resetSavedAll'),
    I('Reset Saved Ca&mera (Position)', 'cameras.resetSavedPosition'),
    S,
    I('Show &Floors Above', 'view.levelsAbove'),
    I('Show F&raming', 'framing.show3d'),
    I('Show &Plumbing', 'plumbing.show3d'),
    I('Show H&VAC', 'hvac.show3d'),
    I('Plumbing and HVAC &X-Ray', 'mep.xray'),
  ]),
  I('Rebuil&d 3D', 'view.rebuild3d'),
  S,
  M('&Lighting', [
    I('Adjust &Sunlight…', 'rendering.sun.settings'),
    I('Sun &Date, Time and Location…', 'rendering.sun.dateTime'),
    I('Set Sun to &Current Date and Time', 'rendering.sun.now'),
    I('&Toggle Sunlight', 'rendering.sun.toggle'),
    I('&Move Sun', 'rendering.sun.move'),
    I('Move Moo&n', 'rendering.moon.move'),
    S,
    I('Adjust &Lights…', 'electrical.adjustLights'),
    I('Add Li&ghts', T('add-light')),
    I('&Interior Lights', 'electrical.interiorLights'),
    I('Interior Lights On &After Sunset', 'rendering.sun.nightLights'),
    I('Turn &On All Lights on This Floor', 'electrical.lightsOn'),
    I('Turn O&ff All Lights on This Floor', 'electrical.lightsOff'),
  ]),
  M('Material Pai&nter', [
    I('&Material Painter', T('paint')),
    I('Material &Eyedropper', T('paint-eyedropper')),
    I('&Blend Colors With Materials', 'materials.blend'),
    S,
    I('&Component Mode', 'materials.scope.component'),
    I('&Object Mode', 'materials.scope.object'),
    I('&Room Mode', 'materials.scope.room'),
    I('&Floor Mode', 'materials.scope.floor'),
    I('&Plan Mode', 'materials.scope.plan'),
    S,
    I('Only Replace the Clicked Material', 'materials.match'),
  ]),
  M('Mat&erials', [
    I('&Plan Materials…', 'materials.planMaterials'),
    I('&Define New Material…', 'materials.new'),
    I('&Adjust Material Definition…', [T('paint-adjust'), 'materials.edit']),
    I('&Replace Material in Plan…', 'materials.replace'),
    I('Remove &Unused Textures…', 'materials.purgeTextures'),
    X('Convert Textures'),
    I('Create Plan Materials &Library', 'materials.createPlanLibrary'),
  ]),
  X('Material Builder…'),
  M('Adjust 3D Cladding', []),
  S,
  M('&Walkthroughs', [
    I('Create &Walkthrough Path', T('walk-path')),
    I('Create &Orbital Walkthrough Path', 'cameras.turntable'),
    I('Create &Stationary Walkthrough', 'rendering.sun.study'),
    I('Save Shadow Study &Images…', 'rendering.sun.images'),
    S,
    I('&Record Walkthrough', 'cameras.recordStart'),
    I('P&ause Recording', 'cameras.recordPause'),
    I('S&top Recording', 'cameras.recordStop'),
    I('&Play Walkthrough', 'cameras.playPath'),
    I('Record Walkthrough Along Pat&h…', 'cameras.recordPath'),
    I('Stop P&layback', 'cameras.stopPlayback'),
    I('Save &Frame', 'cameras.saveFrame'),
    S,
    I('Walkthrough Pre&view', 'window.side.walkthrough-preview'),
  ]),
  I('V&irtual Reality', 'cameras.vr'),
  S,
  I('3D View De&faults…', ['cameras.viewDefaults', 'edit.defaults']),
];

const VIEW: MenuSpec[] = [
  I('&Refresh Display', 'view.refresh'),
  S,
  I('&Library Browser', ['window.side.library-browser', 'view.libraryBrowser', 'interior.library']),
  I('&Project Browser', ['window.side.project-browser', 'view.projectBrowser', 'cameras.panel']),
  I('&Tool Palette', 'view.toolPalette'),
  I('Active Layer &Display Options', ['window.side.layers', 'view.layerDisplay', 'panel:layers']),
  I('Walkthrough Pre&view', 'window.side.walkthrough-preview'),
  I('Action &History', 'view.actionHistory'),
  I('Object Propert&ies', ['window.side.properties', 'view.objectProperties', 'panel:properties']),
  { kind: 'dynamic', source: 'side-windows' },
  I('Restore Side Windows', 'window.restoreSideWindows'),
  S,
  I('&Status Bar', 'view.statusBar'),
  X('Scrollbars'),
  I('Tool&bars', 'view.toolbars'),
  S,
  I('&Color', 'view.color'),
  I('Cr&osshairs', 'view.crosshairs'),
  M('Coordinate System Indicator', [I('&Floating', 'view.axesFloating'), I('Fi&xed', 'view.axesFixed'), I('&Origin', 'view.axesOrigin')]),
  I('Reference &Grid', 'view.grid'),
  X('Angle Snap Grid'),
  I('Te&mporary Dimensions', 'annotate.tempDims'),
  X('Arc Centers and Ends'),
  I('Line &Weights', 'view.lineWeights'),
  I('Drawing Sh&eet', 'view.drawingSheet'),
  X('Watermarks'),
];

const WINDOW: MenuSpec[] = [
  I('&Zoom', T('window-zoom')),
  I('Zoom &In', 'window.zoomIn'),
  I('Zoom &Out', 'window.zoomOut'),
  I('&Undo Zoom', 'window.undoZoom'),
  I('&Fill Window', ['window.fillWindow', 'view.fit', 'view.frame3d']),
  I('Fill Window &Building Only', 'window.fillBuilding'),
  I('Fill Window &Selected Objects', 'window.fillSelected'),
  I('&Pan Window', T('window-pan')),
  S,
  I('S&wap Views', 'window.swap'),
  I('Select &Next Tab', 'window.nextTab'),
  I('Select Pre&vious Tab', 'window.prevTab'),
  S,
  I('&Tab Windows', 'window.tabWindows'),
  I('Tile &Horizontally', 'window.tileH'),
  I('Tile V&ertically', ['window.tileV', 'view.split']),
  S,
  { kind: 'dynamic', source: 'windows' },
];

const QUICK_PLACE: MenuSpec[] = [
  M('&Appliances', [
    I('&Refrigerator', 'fixtures.place.fx-fridge-french-36'),
    I('R&ange', 'fixtures.place.fx-range-gas-30'),
    I('&Cooktop', 'fixtures.place.fx-cooktop-gas-30'),
    I('Wall &Oven', 'fixtures.place.fx-wall-oven-double-30'),
    I('&Microwave', 'fixtures.place.fx-microwave-otr-30'),
    I('&Dishwasher', 'fixtures.place.fx-dishwasher-24'),
    I('Range &Hood', 'fixtures.place.fx-hood-wall-30'),
    I('&Washer', 'fixtures.place.fx-washer-front-27'),
    I('Dr&yer', 'fixtures.place.fx-dryer-front-27'),
    S,
    I('More in the &Library…', 'fixtures.library.appliances'),
  ]),
  M('&Bath and Kitchen Fixtures', [
    I('&Toilet', 'fixtures.place.fx-toilet-elongated'),
    I('&Bathtub', 'fixtures.place.fx-tub-alcove-60x30'),
    I('&Shower', 'fixtures.place.fx-shower-48x36'),
    I('Bathroom S&ink', 'fixtures.place.fx-sink-pedestal'),
    I('&Kitchen Sink', 'fixtures.place.fx-sink-kitchen-double-33'),
    S,
    I('More in the &Library…', 'fixtures.library.plumbing-fixtures'),
  ]),
  M('&Fireplaces', [
    I('&Masonry Fireplace', 'fixtures.place.fx-fireplace-masonry'),
    I('&Corner Fireplace', 'fixtures.place.fx-fireplace-corner'),
    I('&Zero-Clearance Fireplace', 'fixtures.place.fx-fireplace-zero-clearance'),
    I('Linear &Gas Fireplace', 'fixtures.place.fx-fireplace-linear-60'),
    I('&Wood Stove', 'fixtures.place.fx-wood-stove'),
    S,
    I('More in the &Library…', 'fixtures.library.fireplaces'),
  ]),
  S,
  M('&Doors', [
    I('&Hinged Door', 'dwl.place.hinged'),
    I('&Slab Door', 'dwl.place.door-slab'),
    I('Shaker &2-Panel Door', 'dwl.place.door-shaker'),
    I('Double &French Door', 'dwl.place.door-double'),
    I('&Entry Door with Sidelights', 'dwl.place.door-entry'),
    I('Sliding &Glass Door', 'dwl.place.door-sliding-2'),
    I('B&ypass Closet Doors', 'dwl.place.door-bypass'),
    I('&Pocket Door', 'dwl.place.door-pocket'),
    I('&Bifold Door', 'dwl.place.door-bifold-2'),
    I('B&arn Door', 'dwl.place.door-barn'),
    I('Garage Door', 'dwl.place.door-garage-16'),
    I('Fi&xed Door / Sidelite', 'dwl.place.door-fixed'),
    I('Sh&ower Door', 'dwl.place.door-shower'),
  ]),
  M('&Windows', [
    I('&Double-Hung Window', 'dwl.place.double-hung'),
    I('&Single-Hung Window', 'dwl.place.window-single-hung'),
    I('&Picture Window', 'dwl.place.window-fixed'),
    I('&Casement Window', 'dwl.place.window-casement'),
    I('&Awning Window', 'dwl.place.window-awning'),
    I('&Hopper Window', 'dwl.place.window-hopper'),
    I('S&liding Window', 'dwl.place.window-sliding-2'),
    I('&Bay Window', 'dwl.place.window-bay'),
    I('Bo&x Window', 'dwl.place.window-box'),
    I('B&ow Window', 'dwl.place.window-bow'),
    I('&Garden Window', 'dwl.place.window-garden'),
    I('Arched &Round-Top Window', 'dwl.place.window-round-top'),
    I('&Transom Window', 'dwl.place.window-transom'),
    I('Octago&n Window', 'dwl.place.window-octagon'),
    I('Ro&und Window', 'dwl.place.window-round'),
  ]),
  M('Doorwa&ys and Niches', [
    I('&Cased Opening', 'dwl.place.cased-opening'),
    I('&Arched Opening', 'dwl.place.opening-arched'),
    I('&Drywall-Wrapped Opening', 'dwl.place.opening-wrapped'),
    I('&Pass-Through', 'dwl.place.opening-pass-through'),
    I('Wall &Niche', 'dwl.place.window-niche'),
  ]),
  S,
  I('&Cabinets…', 'cabinets.library'),
  I('Doors and Windows…', 'dwl.library'),
  I('&Materials…', 'materials.library'),
];

const LIBRARY: MenuSpec[] = [
  X('Get Additional Content'),
  X('Install Core Content'),
  X('Update Library Catalogs'),
  I('&Import Library…', 'library.import'),
  S,
  M('&Quick Place', QUICK_PLACE),
];


const HELP: MenuSpec[] = [
  I('&Launch Help', 'help.launch'),
  I('View &Reference Manual', 'help.manual'),
  I('View &Tutorial Guide', 'help.tutorial'),
  X('View Online Help Videos'),
  S,
  X('Technical Support'),
  X('Community Forum'),
  I('&Export Logs', 'help.exportLogs'),
  X('Download Program Updates'),
  I('Visit &Web Site', 'help.website'),
  S,
  I('&About Open Architect', 'help.about'),
];

export const MENU_BAR: readonly TopSpec[] = [
  { label: '&File', items: FILE },
  { label: '&Edit', items: EDIT },
  { label: '&Build', items: BUILD },
  { label: 'Te&rrain', items: TERRAIN },
  { label: '&CAD', items: CAD },
  { label: '&Tools', items: TOOLS },
  { label: '&3D', items: THREE_D },
  { label: '&View', items: VIEW },
  { label: '&Window', items: WINDOW, role: 'window' },
  { label: '&Library', items: LIBRARY },
  { label: '&Help', items: HELP, role: 'help' },
];

// ---------------------------------------------------------------------------
// Fallbacks for items this table does not name

/**
 * Old menu path (prefix) → place in the Chief tree. The longest matching
 * prefix wins; the rest of the old path becomes nested submenus there.
 * An old top-level menu not listed goes to Tools > <its name>.
 */
export const FALLBACK_PATHS: readonly (readonly [string, readonly string[]])[] = [
  ['File/Import', ['File', 'Import']],
  ['File/Export', ['File', 'Export']],
  ['File', ['File']],
  ['Edit', ['Edit']],
  ['View', ['View']],
  ['Build/Walls', ['Build', 'Wall']],
  ['Build/Railings', ['Build', 'Railing and Deck']],
  ['Build/Decks', ['Build', 'Railing and Deck']],
  ['Build/Stairs', ['Build', 'Stairs']],
  ['Build/Roof', ['Build', 'Roof']],
  ['Build/Ceilings', ['Build', 'Roof', 'Room Ceiling']],
  ['Build/Floors', ['Build', 'Floor']],
  ['Build/Foundation', ['Build', 'Floor']],
  ['Build/Framing', ['Build', 'Framing']],
  ['Build/Structure', ['Build', 'Framing']],
  ['Build/Plumbing', ['Build', 'Plumbing and HVAC']],
  ['Build/HVAC', ['Build', 'Plumbing and HVAC']],
  ['Build', ['Build']],
  ['Openings/Windows', ['Build', 'Window']],
  ['Openings/Doors', ['Build', 'Door']],
  ['Openings/Doorways & Niches', ['Build', 'Door']],
  ['Openings', ['Build', 'Door']],
  ['Electrical', ['Build', 'Electrical']],
  ['Interior/Cabinets', ['Build', 'Cabinet']],
  ['Interior/Moldings', ['Build', 'Trim']],
  ['Interior', ['Library', 'Quick Place']],
  ['Site/Plants', ['Terrain', 'Plant']],
  ['Site/Paths', ['Terrain', 'Sidewalk']],
  ['Site/Fences', ['Build', 'Fencing']],
  ['Site/Terrain', ['Terrain']],
  ['Site/Property', ['Terrain']],
  ['Site', ['Terrain']],
  ['Annotate/Dimensions', ['CAD', 'Dimensions']],
  ['Annotate/Text', ['CAD', 'Text']],
  ['Annotate/CAD', ['CAD', 'Lines']],
  ['Annotate', ['CAD']],
  ['3D/Cameras', ['3D', 'Create Perspective View']],
  ['3D/Views', ['3D', 'Create Orthographic View']],
  ['3D/Record', ['3D', 'Walkthroughs']],
  ['3D/Materials/Painter Scope', ['3D', 'Material Painter']],
  ['3D/Materials', ['3D', 'Materials']],
  ['3D/Sun', ['3D', 'Lighting']],
  ['3D/Rendering/Technique', ['3D', 'Rendering Techniques']],
  ['3D/Rendering', ['3D', 'Camera View Options']],
  ['3D', ['3D']],
  ['Tools/Materials List', ['Tools', 'Materials List']],
  ['Tools/Layout', ['Tools', 'Layout']],
  ['Tools', ['Tools']],
  ['Window', ['Window']],
  ['Library', ['Library']],
  ['Help', ['Help']],
];

/** Toolbar group → menu, for tools that name a group but no menu path. */
export const GROUP_FALLBACK: Readonly<Record<string, readonly string[]>> = {
  select: ['Edit'],
  walls: ['Build', 'Wall'],
  doors: ['Build', 'Door'],
  windows: ['Build', 'Window'],
  dimensions: ['CAD', 'Dimensions'],
  text: ['CAD', 'Text'],
  cabinets: ['Build', 'Cabinet'],
  cad: ['CAD', 'Lines'],
  cameras: ['3D', 'Create Perspective View'],
  foundation: ['Build', 'Railing and Deck'],
  electrical: ['Build', 'Electrical'],
  materials: ['3D', 'Material Painter'],
  plumbing: ['Build', 'Plumbing and HVAC'],
  roof: ['Build', 'Roof'],
  site: ['Terrain'],
  stairs: ['Build', 'Stairs'],
  structure: ['Build', 'Framing'],
};

/** Where an old menu path goes in the Chief tree (labels without access-key marks). */
export function fallbackPath(oldPath: string, label = ''): string[] {
  const parts = oldPath
    .split('/')
    .map((s) => s.trim())
    .filter(Boolean);
  if (!parts.length) return ['Tools'];
  for (let n = parts.length; n > 0; n--) {
    const prefix = parts.slice(0, n).join('/');
    const hit = FALLBACK_PATHS.find(([p]) => p.toLowerCase() === prefix.toLowerCase());
    if (hit) {
      let target = [...hit[1]];
      // Old "Openings" mixed doors and windows: windows go to Build > Window.
      if (parts[0].toLowerCase() === 'openings' && n === 1 && /window/i.test(label)) target = ['Build', 'Window'];
      return [...target, ...parts.slice(n)];
    }
  }
  return ['Tools', ...parts];
}

/**
 * Ids placed outside the menu bar on purpose (toolbar-only, hotkey-only or
 * internal), so the completeness check does not expect them in a menu.
 */
export const PLACED_ELSEWHERE: Readonly<Record<string, string>> = {
  'tool:place-object': 'internal: Library Browser placement mode',
  'tool:place-opening': 'internal: Library Browser / menu preset door and window placement mode',
  'tool:paste-mode': 'internal: Edit > Paste mode (click to place the clipboard)',
  'tool:edit-p2p-move': 'Edit Toolbar: Point to Point Move click mode',
  'tool:edit-center': 'Edit Toolbar: Center Objects click mode',
  'tool:edit-break': 'Edit Toolbar: Break Line click mode',
  'tool:edit-parallel': 'Edit Toolbar: Make Parallel/Perpendicular click mode',
  'tool:edit-reflect': 'Edit Toolbar: Reflect About Object click mode',
  'tool:edit-roof-join': 'Edit Toolbar: Join Roof Planes click mode',
  'tool:edit-cad-pick': 'Edit Toolbar: CAD edit click modes (Add Break, Join, Fillet, Chamfer, Trim, Extend)',
  'tool:edit-insert-cad-block': 'CAD > CAD Block Management: Insert click mode',
  // Hotkey-only in X18 (no menu item; a toolbar button can be added).
  'tool:edit-break-wall': 'hotkey Ctrl+B: the legacy Wall Break tool',
  'defaults.generalWall': 'hotkey Alt+Q: General Wall Defaults',
  'defaults.foundation': 'hotkey Ctrl+Shift+U: Foundation Defaults (also in Edit > Default Settings)',
  'view3d.spin': 'hotkey Ctrl+Alt+S: Start Camera Spin',
};

/** Refs the dynamic open-view list falls back to when there are no view tabs. */
export const WINDOW_LIST_FALLBACK: readonly { label: string; ref: string }[] = [
  { label: 'Floor Plan', ref: 'view.plan' },
  { label: '3D Overview', ref: 'view.3d' },
  { label: 'Walkthrough Camera', ref: 'view.walk' },
  { label: 'Layout', ref: 'view:layout' },
  { label: 'Materials List', ref: 'view:materials-list' },
];

/** Side panels the View menu already covers (by id). Others are listed after Object Properties. */
export const KNOWN_SIDE_PANELS: readonly string[] = ['library', 'cameras', 'properties', 'layers', 'openings-library', 'estimate', 'materials', 'library-browser', 'project-browser', 'tool-palette', 'walkthrough-preview'];

/**
 * Commands that menus show through a dynamic list rather than by id: the view
 * tabs' open-view list (window.view1…8) and the side-window toggles
 * (window.side.<panel>) that the View menu lists after Object Properties.
 */
export function isDynamicRef(id: string): boolean {
  return /^window\.view\d+$/.test(id) || id === 'window.moreWindows' || id.startsWith('window.side.');
}

/** Every ref the static table names (for completeness checks and fallbacks). */
export function layoutRefs(): Set<string> {
  const out = new Set<string>();
  const walk = (items: readonly MenuSpec[]): void => {
    for (const s of items) {
      if (s.kind === 'item') s.refs.forEach((r) => out.add(r));
      else if (s.kind === 'sub') walk(s.items);
    }
  };
  for (const t of MENU_BAR) walk(t.items);
  for (const w of WINDOW_LIST_FALLBACK) out.add(w.ref);
  return out;
}

