// IFC4 export: writes the plan as an IFC4 STEP file (Reference View style).
//
//   IfcProject (metres, radians) > IfcSite > IfcBuilding > IfcBuildingStorey (one per level)
//   walls      IfcWall (Axis polyline + Body: the mitred outline extruded to the wall height),
//              IfcMaterialLayerSetUsage from plan.wallTypes, Pset_WallCommon.IsExternal
//   openings   IfcOpeningElement voiding the wall, filled by IfcDoor / IfcWindow
//   rooms      IfcSpace (name, type, area quantities) and an IfcSlab FLOOR under each room
//   roofs      IfcRoof aggregating IfcSlab ROOF faceted breps from plan.roofPlanes
//   objects    IfcFurnishingElement boxes for library objects
//
// Plan coordinates map to IFC as X = x, Y = -y (plan y runs down the screen),
// Z = height, inches -> metres. Pure: needs a PlanStore, no DOM.

import './data';
import { add, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level, Opening, PlanStore, Room, Wall } from '../../core/model';
import { catalog, materialDefs, openingStyles, roomKind, roomTypes, wallKindOf } from '../../core/registry';
import { roofHeightAt, type RoofPlane, type WallType } from '../../core/shared';
import { compressGuid, GuidSource } from './guid';
import { DERIVED, enm, int, StepWriter, typed, type StepRef, type StepValue } from './step';

/** Inches to metres. */
export const M_PER_IN = 0.0254;

export interface IfcExportOptions {
  projectName?: string;
  buildingName?: string;
  siteName?: string;
  author?: string;
  organization?: string;
  /** File name written into the header. */
  fileName?: string;
  /** Rooms as IfcSpace (default true). */
  spaces?: boolean;
  /** A floor slab under each room (default true). */
  slabs?: boolean;
  /** Roof planes (default true). */
  roofs?: boolean;
  /** Library objects as furnishing boxes (default true). */
  objects?: boolean;
  /** Header time stamp (default now). */
  timeStamp?: Date;
  appVersion?: string;
}

export interface IfcExportCounts {
  storeys: number;
  walls: number;
  railings: number;
  doors: number;
  windows: number;
  openings: number;
  spaces: number;
  slabs: number;
  roofs: number;
  objects: number;
  /** Walls not exported (invisible room dividers). */
  skipped: number;
}

export interface IfcExportResult {
  text: string;
  counts: IfcExportCounts;
}

type P2 = [number, number];

const m = (inches: number): number => inches * M_PER_IN;
/** Plan point (inches) -> IFC plan coordinates (metres, Y up). */
export const toIfc = (p: Vec2): P2 => [p.x * M_PER_IN, -p.y * M_PER_IN];

function signedArea(pts: P2[]): number {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const [x0, y0] = pts[i];
    const [x1, y1] = pts[(i + 1) % pts.length];
    a += x0 * y1 - x1 * y0;
  }
  return a / 2;
}

/** Drop repeated and collinear points; counter-clockwise; null if degenerate. */
export function cleanPolygon(input: P2[]): P2[] | null {
  let pts = input.filter((p, i) => {
    const q = input[(i + 1) % input.length];
    return Math.hypot(p[0] - q[0], p[1] - q[1]) > 1e-6;
  });
  let changed = true;
  while (changed && pts.length >= 3) {
    changed = false;
    for (let i = 0; i < pts.length; i++) {
      const a = pts[(i + pts.length - 1) % pts.length];
      const b = pts[i];
      const c = pts[(i + 1) % pts.length];
      const cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
      const scaleLen = Math.hypot(b[0] - a[0], b[1] - a[1]) * Math.hypot(c[0] - b[0], c[1] - b[1]);
      if (Math.abs(cross) <= 1e-9 * Math.max(scaleLen, 1e-12)) {
        pts = pts.filter((_, k) => k !== i);
        changed = true;
        break;
      }
    }
  }
  if (pts.length < 3) return null;
  const area = signedArea(pts);
  if (Math.abs(area) < 1e-10) return null;
  return area < 0 ? pts.reverse() : pts;
}

/** Degrees -> IfcCompoundPlaneAngleMeasure (degrees, minutes, seconds, millionths of a second). */
export function compoundAngle(deg: number): StepValue {
  const sign = deg < 0 ? -1 : 1;
  // Whole millionths of a second first, so rounding carries into seconds, minutes and degrees.
  let micro = Math.round(Math.abs(deg) * 3600 * 1e6);
  const d = Math.floor(micro / 3.6e9);
  micro -= d * 3.6e9;
  const mi = Math.floor(micro / 6e7);
  micro -= mi * 6e7;
  const s = Math.floor(micro / 1e6);
  micro -= s * 1e6;
  return [int(sign * d), int(sign * mi), int(sign * s), int(sign * micro)];
}

/** Default style per opening kind (as the openings feature uses). */
const DEFAULT_STYLE: Record<Opening['kind'], string> = { door: 'hinged', window: 'double-hung', opening: 'cased-opening' };

const roomLabel = (room: Room): string => {
  const t = room.tag?.type && room.tag.type !== 'unspecified' ? roomTypes.get(room.tag.type)?.label : undefined;
  return room.tag?.name || t || 'Room';
};

/** How a wall kind is exported. */
function wallClass(w: Wall): 'wall' | 'railing' | 'skip' {
  const k = wallKindOf(w);
  const label = (k.label || '').toLowerCase();
  if (/divider|separation|invisible/.test(label)) return 'skip';
  if (/rail|fence|balust/.test(label)) return 'railing';
  return 'wall';
}

/** IFC door operation type for a style. */
function doorOperation(o: Opening): string {
  const id = `${o.style ?? ''} ${openingStyles.get(o.style ?? '')?.label ?? ''}`.toLowerCase();
  if (/garage|overhead|roll/.test(id)) return 'ROLLINGUP';
  if (/bifold|folding/.test(id)) return 'FOLDING_TO_LEFT';
  if (/pocket|slid|barn|patio/.test(id)) return 'SLIDING_TO_LEFT';
  if (/double|french/.test(id)) return 'DOUBLE_DOOR_SINGLE_SWING';
  // Hinge on the left when looking in the swing direction (see the door placement below).
  return !!o.swingRight !== !!o.hingeAtB ? 'SINGLE_SWING_LEFT' : 'SINGLE_SWING_RIGHT';
}

function windowPartitioning(o: Opening): string {
  const id = `${o.style ?? ''} ${openingStyles.get(o.style ?? '')?.label ?? ''}`.toLowerCase();
  if (/double-hung|double hung|single-hung|single hung|awning|hopper/.test(id) || !o.style) return 'DOUBLE_PANEL_HORIZONTAL';
  if (/slider|sliding|double casement/.test(id)) return 'DOUBLE_PANEL_VERTICAL';
  if (/casement|picture|fixed/.test(id)) return 'SINGLE_PANEL';
  return 'NOTDEFINED';
}

export function exportIfc(store: PlanStore, options: IfcExportOptions = {}): IfcExportResult {
  const opts = { spaces: true, slabs: true, roofs: true, objects: true, ...options };
  const plan = store.data;
  const w = new StepWriter();
  const guids = new GuidSource(plan.ifcProjectId || 'open-3d-house-designer');
  const counts: IfcExportCounts = { storeys: 0, walls: 0, railings: 0, doors: 0, windows: 0, openings: 0, spaces: 0, slabs: 0, roofs: 0, objects: 0, skipped: 0 };
  const now = opts.timeStamp ?? new Date();

  // ------------------------------------------------------------ basics
  const point = (...c: number[]): StepRef => w.add('IFCCARTESIANPOINT', c);
  const dir = (...c: number[]): StepRef => w.add('IFCDIRECTION', c);
  const origin3 = point(0, 0, 0);
  const origin2 = point(0, 0);
  const zAxis = dir(0, 0, 1);
  const identity3 = w.add('IFCAXIS2PLACEMENT3D', origin3, null, null);
  const place3 = (x: number, y: number, z: number, xDir?: P2): StepRef =>
    w.add('IFCAXIS2PLACEMENT3D', x === 0 && y === 0 && z === 0 ? origin3 : point(x, y, z), xDir ? zAxis : null, xDir ? dir(xDir[0], xDir[1], 0) : null);
  const localPlacement = (relTo: StepRef | null, rel: StepRef): StepRef => w.add('IFCLOCALPLACEMENT', relTo, rel);

  const author = (opts.author ?? '').trim();
  const orgName = (opts.organization ?? '').trim();
  const person = w.add('IFCPERSON', null, null, author || 'Designer', null, null, null, null, null);
  const org = w.add('IFCORGANIZATION', null, orgName || 'Unknown', null, null, null);
  const appOrg = w.add('IFCORGANIZATION', null, 'Open 3D House Designer', null, null, null);
  const pao = w.add('IFCPERSONANDORGANIZATION', person, org, null);
  const app = w.add('IFCAPPLICATION', appOrg, opts.appVersion ?? '0.1.0', 'Open 3D House Designer', 'Open3DHouseDesigner');
  const oh = w.add('IFCOWNERHISTORY', pao, app, null, enm('ADDED'), null, null, null, int(Math.floor(now.getTime() / 1000)));

  const units = w.add('IFCUNITASSIGNMENT', [
    w.add('IFCSIUNIT', DERIVED, enm('LENGTHUNIT'), null, enm('METRE')),
    w.add('IFCSIUNIT', DERIVED, enm('AREAUNIT'), null, enm('SQUARE_METRE')),
    w.add('IFCSIUNIT', DERIVED, enm('VOLUMEUNIT'), null, enm('CUBIC_METRE')),
    w.add('IFCSIUNIT', DERIVED, enm('PLANEANGLEUNIT'), null, enm('RADIAN')),
  ]);

  // True north: plan settings give degrees clockwise from plan "up" (+Y in IFC).
  const north = ((plan.settings.northAngle ?? 0) * Math.PI) / 180;
  const ctx = w.add('IFCGEOMETRICREPRESENTATIONCONTEXT', null, 'Model', int(3), 1e-5, identity3, dir(Math.sin(north), Math.cos(north)));
  const bodyCtx = w.add('IFCGEOMETRICREPRESENTATIONSUBCONTEXT', 'Body', 'Model', DERIVED, DERIVED, DERIVED, DERIVED, ctx, null, enm('MODEL_VIEW'), null);
  const axisCtx = w.add('IFCGEOMETRICREPRESENTATIONSUBCONTEXT', 'Axis', 'Model', DERIVED, DERIVED, DERIVED, DERIVED, ctx, null, enm('GRAPH_VIEW'), null);

  // The project's GlobalId is the plan's seed itself, so an imported plan keeps every derived id.
  const project = w.add('IFCPROJECT', guids.get('project', seedGuid(plan.ifcProjectId)), oh, opts.projectName || 'House', null, null, null, null, [ctx], units);

  // ------------------------------------------------------------ styles
  const styleCache = new Map<string, StepRef>();
  const surfaceStyle = (name: string, rgb: [number, number, number], transparency = 0): StepRef => {
    let s = styleCache.get(name);
    if (!s) {
      const colour = w.add('IFCCOLOURRGB', null, rgb[0], rgb[1], rgb[2]);
      const shading = w.add('IFCSURFACESTYLESHADING', colour, transparency);
      s = w.add('IFCSURFACESTYLE', name, enm('BOTH'), [shading]);
      styleCache.set(name, s);
    }
    return s;
  };
  const STYLES: Record<string, [string, [number, number, number], number]> = {
    wall: ['Wall', [0.93, 0.92, 0.89], 0],
    railing: ['Railing', [0.42, 0.4, 0.37], 0],
    door: ['Door', [0.58, 0.43, 0.29], 0],
    window: ['Window', [0.62, 0.8, 0.92], 0.55],
    slab: ['Floor', [0.74, 0.73, 0.7], 0],
    roof: ['Roof', [0.33, 0.32, 0.31], 0],
    space: ['Space', [0.55, 0.75, 0.95], 0.85],
    object: ['Furnishing', [0.8, 0.74, 0.64], 0],
  };
  const styled = (item: StepRef, kind: keyof typeof STYLES): void => {
    const [name, rgb, t] = STYLES[kind];
    w.add('IFCSTYLEDITEM', item, [surfaceStyle(name, rgb, t)], null);
  };

  // ------------------------------------------------------------ geometry helpers
  const polyline = (pts: P2[], closed: boolean): StepRef => {
    const refs = pts.map((p) => point(p[0], p[1]));
    return w.add('IFCPOLYLINE', closed ? [...refs, refs[0]] : refs);
  };
  const extrudePolygon = (poly: P2[], depth: number, style: keyof typeof STYLES | null): StepRef => {
    const profile = w.add('IFCARBITRARYCLOSEDPROFILEDEF', enm('AREA'), null, polyline(poly, true));
    const solid = w.add('IFCEXTRUDEDAREASOLID', profile, identity3, zAxis, depth);
    if (style) styled(solid, style);
    return solid;
  };
  /** A box: a rectangle centred at (cx, cy) of xDim by yDim, extruded up by depth. */
  const extrudeRect = (cx: number, cy: number, xDim: number, yDim: number, depth: number, style: keyof typeof STYLES | null): StepRef => {
    const pos = w.add('IFCAXIS2PLACEMENT2D', cx === 0 && cy === 0 ? origin2 : point(cx, cy), null);
    const profile = w.add('IFCRECTANGLEPROFILEDEF', enm('AREA'), null, pos, xDim, yDim);
    const solid = w.add('IFCEXTRUDEDAREASOLID', profile, identity3, zAxis, depth);
    if (style) styled(solid, style);
    return solid;
  };
  const bodyShape = (items: StepRef[], type = 'SweptSolid', extra: StepRef[] = []): StepRef =>
    w.add('IFCPRODUCTDEFINITIONSHAPE', null, null, [...extra, w.add('IFCSHAPEREPRESENTATION', bodyCtx, 'Body', type, items)]);

  // ------------------------------------------------------------ properties
  const psetCache = new Map<string, { pset: StepRef; objects: StepRef[] }>();
  /** Shared property sets: one per distinct (name, values). */
  const addPset = (obj: StepRef, name: string, props: [string, StepValue][]): void => {
    const key = `${name}|${JSON.stringify(props)}`;
    let entry = psetCache.get(key);
    if (!entry) {
      const values = props.map(([n, v]) => w.add('IFCPROPERTYSINGLEVALUE', n, null, v, null));
      entry = { pset: w.add('IFCPROPERTYSET', guids.get(`pset:${key}`), oh, name, null, values), objects: [] };
      psetCache.set(key, entry);
    }
    entry.objects.push(obj);
  };
  const addQuantities = (obj: StepRef, name: string, key: string, q: { len?: [string, number][]; area?: [string, number][]; vol?: [string, number][] }): void => {
    const items = [
      ...(q.len ?? []).map(([n, v]) => w.add('IFCQUANTITYLENGTH', n, null, null, v, null)),
      ...(q.area ?? []).map(([n, v]) => w.add('IFCQUANTITYAREA', n, null, null, v, null)),
      ...(q.vol ?? []).map(([n, v]) => w.add('IFCQUANTITYVOLUME', n, null, null, v, null)),
    ];
    const eq = w.add('IFCELEMENTQUANTITY', guids.get(`qto:${key}`), oh, name, null, null, items);
    w.add('IFCRELDEFINESBYPROPERTIES', guids.get(`qtorel:${key}`), oh, null, null, [obj], eq);
  };

  // ------------------------------------------------------------ materials
  const materialCache = new Map<string, StepRef>();
  const material = (id: string, fallbackName: string): StepRef => {
    let r = materialCache.get(id);
    if (!r) {
      r = w.add('IFCMATERIAL', materialDefs.get(id)?.name ?? fallbackName, null, null);
      materialCache.set(id, r);
    }
    return r;
  };
  const wallTypes = new Map<string, WallType>((plan.wallTypes ?? []).map((t) => [t.id, t]));
  const layerSets = new Map<string, { set: StepRef; total: number }>();
  const usages = new Map<string, { usage: StepRef; walls: StepRef[] }>();
  const layerSetFor = (wall: Wall): { key: string; set: StepRef; total: number } => {
    const type = wall.typeId ? wallTypes.get(wall.typeId) : undefined;
    if (type && type.layers.length) {
      const key = `type:${type.id}`;
      let s = layerSets.get(key);
      if (!s) {
        const layers = type.layers.map((l) =>
          w.add('IFCMATERIALLAYER', material(l.material, l.name), m(l.thickness), l.role === 'air' ? enm('T') : null, l.name, null, null, null),
        );
        s = { set: w.add('IFCMATERIALLAYERSET', layers, type.name, null), total: type.layers.reduce((t, l) => t + l.thickness, 0) };
        layerSets.set(key, s);
      }
      return { key, ...s };
    }
    const t = Math.round(wall.thickness * 16) / 16;
    const key = `generic:${t}`;
    let s = layerSets.get(key);
    if (!s) {
      const name = `Generic Wall ${Math.round(t * 25.4)} mm`;
      const layer = w.add('IFCMATERIALLAYER', material('ifc-generic-wall', 'Generic Wall'), m(t), null, 'Core', null, null, null);
      s = { set: w.add('IFCMATERIALLAYERSET', [layer], name, null), total: t };
      layerSets.set(key, s);
    }
    return { key, ...s };
  };
  const assignLayers = (wall: Wall, ref: StepRef): void => {
    const ls = layerSetFor(wall);
    // Layers run exterior -> interior from the wall's plan-left side, which is
    // IFC local -Y (plan y is flipped), unless reverseLayers puts them on the right.
    const reverse = !!wall.reverseLayers && !ls.key.startsWith('generic:');
    const ukey = `${ls.key}|${reverse}`;
    let u = usages.get(ukey);
    if (!u) {
      const usage = reverse
        ? w.add('IFCMATERIALLAYERSETUSAGE', ls.set, enm('AXIS2'), enm('NEGATIVE'), m(ls.total / 2), null)
        : w.add('IFCMATERIALLAYERSETUSAGE', ls.set, enm('AXIS2'), enm('POSITIVE'), -m(ls.total / 2), null);
      u = { usage, walls: [] };
      usages.set(ukey, u);
    }
    u.walls.push(ref);
  };

  // ------------------------------------------------------------ spatial structure
  const sitePlacement = localPlacement(null, identity3);
  const lat = plan.settings.latitude;
  const lon = plan.settings.longitude;
  const site = w.add(
    'IFCSITE',
    guids.get('site'),
    oh,
    opts.siteName || 'Site',
    null,
    null,
    sitePlacement,
    null,
    null,
    enm('ELEMENT'),
    Number.isFinite(lat) ? compoundAngle(lat) : null,
    Number.isFinite(lon) ? compoundAngle(lon) : null,
    0,
    null,
    null,
  );
  const buildingPlacement = localPlacement(sitePlacement, identity3);
  const building = w.add(
    'IFCBUILDING',
    guids.get('building'),
    oh,
    opts.buildingName || opts.projectName || 'House',
    null,
    null,
    buildingPlacement,
    null,
    null,
    enm('ELEMENT'),
    0,
    typeof plan.settings.grade === 'number' ? m(plan.settings.grade) : null,
    null,
  );
  w.add('IFCRELAGGREGATES', guids.get('rel:project'), oh, null, null, project, [site]);
  w.add('IFCRELAGGREGATES', guids.get('rel:site'), oh, null, null, site, [building]);

  const storeys: StepRef[] = [];
  const levels = plan.levels;
  const roofPlanes = (opts.roofs ? plan.roofPlanes ?? [] : []).filter((r) => Array.isArray(r.outline) && r.outline.length >= 3);

  levels.forEach((level, li) => {
    const elev = level.elevation;
    const stPlacement = localPlacement(buildingPlacement, place3(0, 0, m(elev)));
    const storey = w.add('IFCBUILDINGSTOREY', guids.get(`storey:${level.id}`, level.ifcGuid), oh, level.name, null, null, stPlacement, null, level.name, enm('ELEMENT'), m(elev));
    storeys.push(storey);
    counts.storeys++;
    const above = levels[li + 1];
    addQuantities(storey, 'Qto_BuildingStoreyBaseQuantities', `storey:${level.id}`, {
      len: [
        ['GrossHeight', m(above ? above.elevation - elev : level.height + level.floorThickness)],
        ['NetHeight', m(level.height)],
      ],
    });

    const contained: StepRef[] = [];
    const spaces: StepRef[] = [];
    exportWalls(level, stPlacement, contained);
    if (opts.slabs || opts.spaces) exportRooms(level, stPlacement, contained, spaces);
    if (opts.objects) exportObjects(level, stPlacement, contained);
    exportRoofs(level, stPlacement, contained);
    if (contained.length) w.add('IFCRELCONTAINEDINSPATIALSTRUCTURE', guids.get(`rel:contains:${level.id}`), oh, null, null, contained, storey);
    if (spaces.length) w.add('IFCRELAGGREGATES', guids.get(`rel:spaces:${level.id}`), oh, null, null, storey, spaces);
  });
  if (storeys.length) w.add('IFCRELAGGREGATES', guids.get('rel:building'), oh, null, null, building, storeys);

  // Shared property sets and material assignments.
  for (const { pset, objects } of psetCache.values()) w.add('IFCRELDEFINESBYPROPERTIES', guids.get(`psetrel:${pset.ref}`), oh, null, null, objects, pset);
  for (const [key, { usage, walls }] of usages) w.add('IFCRELASSOCIATESMATERIAL', guids.get(`matrel:${key}`), oh, null, null, walls, usage);

  // ------------------------------------------------------------ walls, doors, windows
  function exportWalls(level: Level, stPlacement: StepRef, contained: StepRef[]): void {
    const outlines = store.outlines(level.id);
    const exterior = new Set(store.exteriorWalls(level.id).map((x) => x.id));
    const openings = store.openingsOn(level.id);
    for (const wall of store.wallsOn(level.id)) {
      const cls = wallClass(wall);
      const outline = outlines.get(wall.id);
      if (cls === 'skip' || !outline) {
        counts.skipped++;
        continue;
      }
      const A = toIfc(wall.a);
      const B = toIfc(wall.b);
      const L = Math.hypot(B[0] - A[0], B[1] - A[1]);
      if (L < 1e-4) continue;
      const U: P2 = [(B[0] - A[0]) / L, (B[1] - A[1]) / L];
      const V: P2 = [-U[1], U[0]];
      const local = (p: Vec2): P2 => {
        const q = toIfc(p);
        const dx = q[0] - A[0];
        const dy = q[1] - A[1];
        return [dx * U[0] + dy * U[1], dx * V[0] + dy * V[1]];
      };
      const placement = localPlacement(stPlacement, place3(A[0], A[1], 0, U));
      const poly = cleanPolygon([outline.aLeft, outline.bLeft, wall.b, outline.bRight, outline.aRight, wall.a].map(local)) ?? cleanPolygon([
        local(add(wall.a, scale(perp(dirOf(wall)), wall.thickness / 2))),
        local(add(wall.b, scale(perp(dirOf(wall)), wall.thickness / 2))),
        local(sub(wall.b, scale(perp(dirOf(wall)), wall.thickness / 2))),
        local(sub(wall.a, scale(perp(dirOf(wall)), wall.thickness / 2))),
      ]);
      if (!poly) continue;
      const axis = w.add('IFCSHAPEREPRESENTATION', axisCtx, 'Axis', 'Curve2D', [polyline([[0, 0], [L, 0]], false)]);
      const solid = extrudePolygon(poly, m(wall.height), cls === 'railing' ? 'railing' : 'wall');
      const shape = bodyShape([solid], 'SweptSolid', [axis]);
      const type = wall.typeId ? wallTypes.get(wall.typeId) : undefined;
      const isExt = exterior.has(wall.id);
      const kindLabel = wallKindOf(wall).label;
      const name = type?.name ?? (cls === 'railing' ? kindLabel : isExt ? 'Exterior Wall' : 'Interior Wall');
      const objectType = wall.kind && wall.kind !== 'wall' ? kindLabel : type?.name ?? null;
      let ref: StepRef;
      if (cls === 'railing') {
        ref = w.add('IFCRAILING', guids.get(`wall:${wall.id}`, wall.ifcGuid), oh, name, null, objectType, placement, shape, wall.id, enm('GUARDRAIL'));
        counts.railings++;
      } else {
        ref = w.add('IFCWALL', guids.get(`wall:${wall.id}`, wall.ifcGuid), oh, name, null, objectType, placement, shape, wall.id, enm('STANDARD'));
        counts.walls++;
        assignLayers(wall, ref);
        const props: [string, StepValue][] = [['IsExternal', typed('IFCBOOLEAN', isExt)]];
        if (type) props.unshift(['Reference', typed('IFCIDENTIFIER', type.name)]);
        addPset(ref, 'Pset_WallCommon', props);
      }
      contained.push(ref);
      if (cls !== 'wall') continue;
      for (const o of openings) if (o.wallId === wall.id) exportOpening(o, wall, ref, placement, isExt, contained);
    }
  }

  function exportOpening(o: Opening, wall: Wall, wallRef: StepRef, wallPlacement: StepRef, isExt: boolean, contained: StepRef[]): void {
    const s0 = o.offset - o.width / 2;
    const width = m(o.width);
    const height = m(o.height);
    const opPlacement = localPlacement(wallPlacement, place3(m(s0), 0, m(o.sill)));
    const opSolid = extrudeRect(width / 2, 0, width, m(wall.thickness + 2), height, null);
    const opening = w.add('IFCOPENINGELEMENT', guids.get(`opening:${o.id}`), oh, o.kind === 'opening' ? 'Opening' : `${o.kind === 'door' ? 'Door' : 'Window'} Opening`, null, null, opPlacement, bodyShape([opSolid]), null, enm('OPENING'));
    w.add('IFCRELVOIDSELEMENT', guids.get(`void:${o.id}`), oh, null, null, wallRef, opening);
    counts.openings++;
    if (o.kind === 'opening') return;
    const style = openingStyles.get(o.style ?? DEFAULT_STYLE[o.kind]);
    const label = style?.label ?? (o.kind === 'door' ? 'Door' : 'Window');
    const name = `${label} ${Math.round(o.width)}x${Math.round(o.height)}`;
    let fill: StepRef;
    if (o.kind === 'door') {
      // Local +Y is the swing direction; the leaf spans local x 0..width.
      // The wall's plan-left side is local -Y of the wall (plan y is flipped).
      const swingPositive = !!o.swingRight;
      const pl = localPlacement(opPlacement, swingPositive ? identity3 : place3(width, 0, 0, [-1, 0]));
      const leaf = extrudeRect(width / 2, 0, width, m(1.75), height, 'door');
      fill = w.add('IFCDOOR', guids.get(`fill:${o.id}`, o.ifcGuid), oh, name, null, label, pl, bodyShape([leaf]), o.style ?? DEFAULT_STYLE.door, height, width, enm('DOOR'), enm(doorOperation(o)), null);
      counts.doors++;
      addPset(fill, 'Pset_DoorCommon', [['IsExternal', typed('IFCBOOLEAN', isExt)]]);
    } else {
      const pl = localPlacement(opPlacement, identity3);
      const frame = extrudeRect(width / 2, 0, width, m(3), height, 'window');
      fill = w.add('IFCWINDOW', guids.get(`fill:${o.id}`, o.ifcGuid), oh, name, null, label, pl, bodyShape([frame]), o.style ?? DEFAULT_STYLE.window, height, width, enm('WINDOW'), enm(windowPartitioning(o)), null);
      counts.windows++;
      addPset(fill, 'Pset_WindowCommon', [['IsExternal', typed('IFCBOOLEAN', isExt)]]);
    }
    w.add('IFCRELFILLSELEMENT', guids.get(`fills:${o.id}`), oh, null, null, opening, fill);
    contained.push(fill);
  }

  // ------------------------------------------------------------ rooms
  function exportRooms(level: Level, stPlacement: StepRef, contained: StepRef[], spaces: StepRef[]): void {
    const rooms = store.rooms(level.id);
    rooms.forEach((room, i) => {
      const kind = roomKind(room);
      const name = roomLabel(room);
      const typeLabel = room.tag?.type && room.tag.type !== 'unspecified' ? roomTypes.get(room.tag.type)?.label ?? null : null;
      if (opts.slabs && kind !== 'open-below' && level.floorThickness > 0) {
        const poly = cleanPolygon(room.center.map(toIfc));
        if (poly) {
          const pl = localPlacement(stPlacement, place3(0, 0, -m(level.floorThickness)));
          const solid = extrudePolygon(poly, m(level.floorThickness), 'slab');
          const slab = w.add('IFCSLAB', guids.get(`slab:${room.id}`), oh, `Floor: ${name}`, null, null, pl, bodyShape([solid]), null, enm('FLOOR'));
          contained.push(slab);
          counts.slabs++;
        }
      }
      if (!opts.spaces) return;
      const inner = cleanPolygon(room.inner.map(toIfc));
      if (!inner) return;
      const hs = room.wallIds.map((id) => store.wall(id)?.height).filter((h): h is number => typeof h === 'number');
      const ceiling = hs.length ? Math.min(...hs) : level.height;
      const pl = localPlacement(stPlacement, identity3);
      const solid = extrudePolygon(inner, m(ceiling), 'space');
      const external = kind === 'exterior' || kind === 'porch';
      const number = String((levels.indexOf(level) + 1) * 100 + i + 1);
      const space = w.add(
        'IFCSPACE',
        guids.get(`space:${room.id}`, room.tag?.ifcGuid),
        oh,
        number,
        null,
        typeLabel,
        pl,
        bodyShape([solid]),
        name,
        enm('ELEMENT'),
        enm(external ? 'EXTERNAL' : 'INTERNAL'),
        null,
      );
      spaces.push(space);
      counts.spaces++;
      const netArea = Math.abs(signedArea(inner));
      const grossArea = Math.abs(signedArea(room.center.map(toIfc)));
      let perimeter = 0;
      for (let k = 0; k < inner.length; k++) {
        const a = inner[k];
        const b = inner[(k + 1) % inner.length];
        perimeter += Math.hypot(b[0] - a[0], b[1] - a[1]);
      }
      addQuantities(space, 'Qto_SpaceBaseQuantities', `space:${room.id}`, {
        len: [
          ['Height', m(ceiling)],
          ['FinishCeilingHeight', m(ceiling)],
          ['GrossPerimeter', perimeter],
        ],
        area: [
          ['GrossFloorArea', grossArea],
          ['NetFloorArea', netArea],
        ],
        vol: [['NetVolume', netArea * m(ceiling)]],
      });
      addPset(space, 'Pset_SpaceCommon', [
        ['IsExternal', typed('IFCBOOLEAN', external)],
        ...(typeLabel ? ([['Reference', typed('IFCIDENTIFIER', typeLabel)]] as [string, StepValue][]) : []),
      ]);
    });
  }

  // ------------------------------------------------------------ library objects
  function exportObjects(level: Level, stPlacement: StepRef, contained: StepRef[]): void {
    for (const o of store.objectsOn(level.id)) {
      if (!(o.width > 0 && o.depth > 0 && o.height > 0)) continue;
      const item = catalog.get(o.catalogId);
      const [cx, cy] = toIfc({ x: o.x, y: o.y });
      const c = Math.cos(o.rotation);
      const s = Math.sin(o.rotation);
      // Plan local x = (cos r, sin r) -> IFC (cos r, -sin r).
      const pl = localPlacement(stPlacement, place3(cx, cy, m(o.elevation), [c, -s]));
      const box = extrudeRect(0, 0, m(o.width), m(o.depth), m(o.height), 'object');
      const el = w.add(
        'IFCFURNISHINGELEMENT',
        guids.get(`object:${o.id}`, o.ifcGuid),
        oh,
        o.label || item?.name || 'Object',
        null,
        item?.category ?? null,
        pl,
        bodyShape([box]),
        o.catalogId,
      );
      contained.push(el);
      counts.objects++;
    }
  }

  // ------------------------------------------------------------ roofs
  function exportRoofs(level: Level, stPlacement: StepRef, contained: StepRef[]): void {
    const planes = roofPlanes.filter((r) => r.levelId === level.id || (!levels.some((l) => l.id === r.levelId) && level === levels[levels.length - 1]));
    if (!planes.length) return;
    const slabs: StepRef[] = [];
    for (const plane of planes) {
      const brep = roofBrep(plane, level.elevation);
      if (!brep) continue;
      styled(brep, 'roof');
      const pl = localPlacement(stPlacement, identity3);
      const slab = w.add('IFCSLAB', guids.get(`roofslab:${plane.id}`), oh, `Roof Plane ${slabs.length + 1}`, null, null, pl, bodyShape([brep], 'Brep'), null, enm('ROOF'));
      slabs.push(slab);
    }
    if (!slabs.length) return;
    const allFlat = planes.every((p) => Math.abs(p.pitch) < 1e-6);
    const roof = w.add('IFCROOF', guids.get(`roof:${level.id}`), oh, 'Roof', null, null, localPlacement(stPlacement, identity3), null, null, enm(allFlat ? 'FLAT_ROOF' : 'NOTDEFINED'));
    w.add('IFCRELAGGREGATES', guids.get(`rel:roof:${level.id}`), oh, null, null, roof, slabs);
    contained.push(roof);
    counts.roofs += slabs.length;
  }

  /** A roof plane as a closed faceted brep: sloped top, parallel bottom, vertical edges. */
  function roofBrep(plane: RoofPlane, elevation: number): StepRef | null {
    const outline = cleanPolygon(plane.outline.map(toIfc));
    if (!outline) return null;
    const thickness = plane.thickness > 0 ? plane.thickness : 8;
    const zTop = (q: P2): number => m(roofHeightAt(plane, { x: q[0] / M_PER_IN, y: -q[1] / M_PER_IN }) - elevation);
    const ring = (pts: P2[]): { top: StepRef[]; bottom: StepRef[] } => ({
      top: pts.map((q) => point(q[0], q[1], zTop(q))),
      bottom: pts.map((q) => point(q[0], q[1], zTop(q) - m(thickness))),
    });
    const loop = (pts: StepRef[]): StepRef => w.add('IFCPOLYLOOP', pts);
    const outer = ring(outline);
    const holes = (plane.holes ?? [])
      .map((h) => cleanPolygon(h.map(toIfc)))
      .filter((h): h is P2[] => !!h)
      .map((h) => ({ pts: h, ...ring(h) }));
    const faces: StepRef[] = [];
    const face = (outerLoop: StepRef[], inner: StepRef[][] = []): void => {
      const bounds = [w.add('IFCFACEOUTERBOUND', loop(outerLoop), true), ...inner.map((l) => w.add('IFCFACEBOUND', loop(l), true))];
      faces.push(w.add('IFCFACE', bounds));
    };
    // Top (counter-clockwise from above), bottom (reversed); holes wind the other way.
    face(outer.top, holes.map((h) => [...h.top].reverse()));
    face([...outer.bottom].reverse(), holes.map((h) => h.bottom));
    const sides = (top: StepRef[], bottom: StepRef[], outward: boolean): void => {
      for (let i = 0; i < top.length; i++) {
        const j = (i + 1) % top.length;
        face(outward ? [bottom[i], bottom[j], top[j], top[i]] : [bottom[j], bottom[i], top[i], top[j]]);
      }
    };
    sides(outer.top, outer.bottom, true);
    for (const h of holes) sides(h.top, h.bottom, false);
    return w.add('IFCFACETEDBREP', w.add('IFCCLOSEDSHELL', faces));
  }

  const text = w.toString({
    description: ['ViewDefinition [ReferenceView_V1.2]'],
    name: opts.fileName ?? `${opts.projectName || 'House'}.ifc`,
    timeStamp: now.toISOString().slice(0, 19),
    author: [author],
    organization: [orgName],
    preprocessor: `Open 3D House Designer ${opts.appVersion ?? '0.1.0'}`,
    originatingSystem: 'Open 3D House Designer',
    authorization: '',
    schema: 'IFC4',
  });
  return { text, counts };
}

function seedGuid(seed: string | undefined): string | undefined {
  try {
    return seed ? compressGuid(seed) : undefined;
  } catch {
    return undefined;
  }
}

function dirOf(w: Wall): Vec2 {
  const dx = w.b.x - w.a.x;
  const dy = w.b.y - w.a.y;
  const l = Math.hypot(dx, dy) || 1;
  return { x: dx / l, y: dy / l };
}
