// IFC4 export: writes the plan as an IFC4 STEP file (Reference View style).
//
//   IfcProject (metres, radians) > IfcSite > IfcBuilding > IfcBuildingStorey (one per level)
//   walls      IfcWall (Axis polyline + Body: the mitred outline extruded to the wall height),
//              IfcMaterialLayerSetUsage from plan.wallTypes, Pset_WallCommon.IsExternal
//   openings   IfcOpeningElement voiding the wall, filled by IfcDoor / IfcWindow
//   rooms      IfcSpace (name, type, area quantities) and an IfcSlab FLOOR under each room
//   roofs      IfcRoof aggregating IfcSlab ROOF faceted breps from plan.roofPlanes
//   stairs     IfcStair aggregating IfcStairFlight (tread blocks), IfcSlab LANDING and
//              IfcRailing HANDRAIL; ramps as IfcRamp / IfcRampFlight
//   decks      IfcSlab (decks, porches, patios) with IfcRailing GUARDRAIL and IfcStair steps
//   objects    library objects by kind: IfcOutlet, IfcSwitchingDevice, IfcLightFixture,
//              IfcSanitaryTerminal, IfcElectricAppliance, HVAC equipment, IfcFurniture
//              (cabinets, furniture), IfcColumn... (classes.ts); boxes of their size
//   site       IfcSite body = the terrain (IfcTriangulatedFaceSet), its FootPrint = the
//              property lines; paving IfcSlab, fences IfcRailing (FENCE) and plants
//              IfcGeographicElement, all contained in the IfcSite
//
// Plan coordinates map to IFC as X = x, Y = -y (plan y runs down the screen),
// Z = height, inches -> metres. Pure: needs a PlanStore, no DOM.

import './data';
import { ShapeUtils, Vector2 } from 'three';
import { add, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level, Opening, PlacedObject, PlanStore, Room, Wall } from '../../core/model';
import { catalog, materialDefs, openingStyles, roomKind, roomTypes, wallKindOf } from '../../core/registry';
import { roofHeightAt, type RoofPlane, type WallType } from '../../core/shared';
import { deckContextOf } from '../decks/context';
import { KIND_LABEL, type Deck } from '../decks/model';
import { stairInfo } from '../stairs/heights';
import { toPlan } from '../stairs/layout';
import { stairDefaults, type Stair } from '../stairs/model';
import { heightSampler, terrainField } from '../site/field';
import { ribbonPolygon } from '../site/geom';
import { FENCE_STYLES, PAVED_KINDS, siteLevelId, type Fence, type Paved, type PropertyLine } from '../site/model';
import { ifcClassOf, isPlantCategory } from './classes';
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
  /** Library objects (furniture, fixtures, electrical, MEP) as boxes of their class (default true). */
  objects?: boolean;
  /** Stairs, ramps and landings with their railings (default true). */
  stairs?: boolean;
  /** Decks, porches and patios with their railings and steps (default true). */
  decks?: boolean;
  /** The site: terrain, property lines, paving, fences and plants (default true). */
  site?: boolean;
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
  stairs: number;
  decks: number;
  /** Terrain surface exported (0 or 1). */
  terrain: number;
  propertyLines: number;
  paving: number;
  fences: number;
  plants: number;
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
    const next: P2[] = [];
    const n = pts.length;
    for (let i = 0; i < n; i++) {
      const a = next.length ? next[next.length - 1] : pts[n - 1];
      const b = pts[i];
      const c = pts[(i + 1) % n];
      const cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
      const scaleLen = Math.hypot(b[0] - a[0], b[1] - a[1]) * Math.hypot(c[0] - b[0], c[1] - b[1]);
      if (Math.abs(cross) <= 1e-9 * Math.max(scaleLen, 1e-12)) {
        changed = true;
        continue;
      }
      next.push(b);
    }
    pts = next;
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

/** IfcStairTypeEnum for our stair types. */
const STAIR_TYPE: Partial<Record<Stair['type'], string>> = {
  straight: 'STRAIGHT_RUN_STAIR',
  l: 'QUARTER_TURN_STAIR',
  u: 'HALF_TURN_STAIR',
  winder: 'QUARTER_WINDING_STAIR',
  spiral: 'SPIRAL_STAIR',
  curved: 'CURVED_RUN_STAIR',
};

const STAIR_LABEL: Record<Stair['type'], string> = {
  straight: 'Straight Stair',
  l: 'L-Shaped Stair',
  u: 'U-Shaped Stair',
  winder: 'Winder Stair',
  spiral: 'Spiral Stair',
  curved: 'Curved Stair',
  ramp: 'Ramp',
  landing: 'Landing',
};

const stairLabel = (s: Stair): string => STAIR_LABEL[s.type] ?? 'Stair';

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
  const opts = { spaces: true, slabs: true, roofs: true, objects: true, stairs: true, decks: true, site: true, ...options };
  const plan = store.data;
  const w = new StepWriter();
  const guids = new GuidSource(plan.ifcProjectId || 'open-3d-house-designer');
  const counts: IfcExportCounts = {
    storeys: 0,
    walls: 0,
    railings: 0,
    doors: 0,
    windows: 0,
    openings: 0,
    spaces: 0,
    slabs: 0,
    roofs: 0,
    objects: 0,
    stairs: 0,
    decks: 0,
    terrain: 0,
    propertyLines: 0,
    paving: 0,
    fences: 0,
    plants: 0,
    skipped: 0,
  };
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
  const appOrg = w.add('IFCORGANIZATION', null, 'Open Architect', null, null, null);
  const pao = w.add('IFCPERSONANDORGANIZATION', person, org, null);
  const app = w.add('IFCAPPLICATION', appOrg, opts.appVersion ?? '0.1.0', 'Open Architect', 'OpenArchitect');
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
  let footCtx: StepRef | null = null;
  const footprintContext = (): StepRef => (footCtx ??= w.add('IFCGEOMETRICREPRESENTATIONSUBCONTEXT', 'FootPrint', 'Model', DERIVED, DERIVED, DERIVED, DERIVED, ctx, null, enm('PLAN_VIEW'), null));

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
    fixture: ['Fixture', [0.95, 0.95, 0.93], 0],
    equipment: ['Equipment', [0.72, 0.74, 0.76], 0],
    stair: ['Stair', [0.66, 0.5, 0.34], 0],
    deck: ['Decking', [0.55, 0.42, 0.3], 0],
    terrain: ['Terrain', [0.45, 0.6, 0.32], 0],
    paving: ['Paving', [0.7, 0.69, 0.66], 0],
    fence: ['Fence', [0.6, 0.47, 0.32], 0],
    foliage: ['Foliage', [0.3, 0.52, 0.24], 0],
    trunk: ['Trunk', [0.42, 0.3, 0.2], 0],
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
  /**
   * A closed faceted brep over a plan ring (IFC metres) whose vertices have
   * their own bottom and top heights: sloped slabs, railing and fence panels.
   */
  const prismBrep = (ringIn: P2[], zbIn: number[], ztIn: number[], style: keyof typeof STYLES): StepRef | null => {
    if (ringIn.length < 3 || Math.abs(signedArea(ringIn)) < 1e-10) return null;
    const ccw = signedArea(ringIn) > 0;
    const ring = ccw ? ringIn : [...ringIn].reverse();
    const zb = ccw ? zbIn : [...zbIn].reverse();
    const zt = ccw ? ztIn : [...ztIn].reverse();
    const top = ring.map((q, i) => point(q[0], q[1], zt[i]));
    const bottom = ring.map((q, i) => point(q[0], q[1], zb[i]));
    const faces: StepRef[] = [];
    const face = (pts: StepRef[]): void => void faces.push(w.add('IFCFACE', [w.add('IFCFACEOUTERBOUND', w.add('IFCPOLYLOOP', pts), true)]));
    face(top);
    face([...bottom].reverse());
    for (let i = 0; i < ring.length; i++) {
      const j = (i + 1) % ring.length;
      face([bottom[i], bottom[j], top[j], top[i]]);
    }
    const brep = w.add('IFCFACETEDBREP', w.add('IFCCLOSEDSHELL', faces));
    styled(brep, style);
    return brep;
  };
  /** A vertical panel along a plan segment (inches), `thick` wide, between bottom and top heights (inches) at each end. */
  const panelBrep = (a: Vec2, b: Vec2, zb: [number, number], zt: [number, number], thick: number, style: keyof typeof STYLES): StepRef | null => {
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const len = Math.hypot(dx, dy);
    if (len < 0.25) return null;
    const n = { x: (-dy / len) * (thick / 2), y: (dx / len) * (thick / 2) };
    const ring = [add(a, n), add(b, n), sub(b, n), sub(a, n)].map(toIfc);
    return prismBrep(ring, [m(zb[0]), m(zb[1]), m(zb[1]), m(zb[0])], [m(zt[0]), m(zt[1]), m(zt[1]), m(zt[0])], style);
  };
  /** A triangulated face set (IFC4 tessellation); coordinates in metres, triangles 0-based and counter-clockwise from outside. */
  const faceSet = (coords: [number, number, number][], tris: [number, number, number][], closed: boolean, style: keyof typeof STYLES): StepRef => {
    const list = w.add('IFCCARTESIANPOINTLIST3D', coords.map((c) => [c[0], c[1], c[2]]));
    const set = w.add('IFCTRIANGULATEDFACESET', list, null, closed, tris.map((t) => [int(t[0] + 1), int(t[1] + 1), int(t[2] + 1)]), null);
    styled(set, style);
    return set;
  };
  /** A slab-like solid over a plan polygon (inches) whose top follows `topAt` at each vertex, `depth` thick. */
  const drapedSolid = (poly: Vec2[], topAt: (p: Vec2) => number, depth: number, style: keyof typeof STYLES): StepRef | null => {
    const ring = cleanPolygon(poly.map(toIfc));
    if (!ring) return null;
    const contour = ring.map((q) => new Vector2(q[0], q[1]));
    const tris = ShapeUtils.triangulateShape(contour, []);
    if (!tris.length) return null;
    const n = ring.length;
    const zTop = ring.map((q) => m(topAt({ x: q[0] / M_PER_IN, y: -q[1] / M_PER_IN })));
    const coords: [number, number, number][] = [...ring.map((q, i): [number, number, number] => [q[0], q[1], zTop[i]]), ...ring.map((q, i): [number, number, number] => [q[0], q[1], zTop[i] - m(depth)])];
    const faces: [number, number, number][] = [];
    for (const t of tris) {
      const [a, b, c] = signedArea([ring[t[0]], ring[t[1]], ring[t[2]]]) >= 0 ? t : [t[0], t[2], t[1]];
      faces.push([a, b, c]); // top, counter-clockwise from above
      faces.push([c + n, b + n, a + n]); // bottom
    }
    for (let i = 0; i < n; i++) {
      const j = (i + 1) % n;
      faces.push([i, i + n, j + n], [i, j + n, j]);
    }
    return faceSet(coords, faces, true, style);
  };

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

  // The plan's unit system, so an import brings back a U.S. Units or Metric plan.
  addPset(project, 'O3HD_Plan', [['PlanUnits', typed('IFCLABEL', plan.units === 'metric' ? 'metric' : 'imperial')]]);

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
    opts.site ? siteShape() : null,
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
    if (opts.stairs) exportStairs(level, stPlacement, contained);
    if (opts.decks) exportDecks(level, stPlacement, contained);
    exportRoofs(level, stPlacement, contained);
    if (contained.length) w.add('IFCRELCONTAINEDINSPATIALSTRUCTURE', guids.get(`rel:contains:${level.id}`), oh, null, null, contained, storey);
    if (spaces.length) w.add('IFCRELAGGREGATES', guids.get(`rel:spaces:${level.id}`), oh, null, null, storey, spaces);
  });
  if (storeys.length) w.add('IFCRELAGGREGATES', guids.get('rel:building'), oh, null, null, building, storeys);
  if (opts.site) {
    const onSite: StepRef[] = [];
    exportSite(onSite);
    if (onSite.length) w.add('IFCRELCONTAINEDINSPATIALSTRUCTURE', guids.get('rel:contains:site'), oh, null, null, onSite, site);
  }

  // Shared property sets and material assignments.
  for (const { pset, objects } of psetCache.values()) w.add('IFCRELDEFINESBYPROPERTIES', guids.get(`psetrel:${pset.ref}`), oh, null, null, objects, pset);
  for (const [key, { usage, walls }] of usages) w.add('IFCRELASSOCIATESMATERIAL', guids.get(`matrel:${key}`), oh, null, null, walls, usage);

  // ------------------------------------------------------------ walls, doors, windows
  function exportWalls(level: Level, stPlacement: StepRef, contained: StepRef[]): void {
    const outlines = store.outlines(level.id);
    // A wall is external when any stretch of it is (Chief keeps a wall whole where others tee into it); a door or window when its own stretch is.
    const exterior = store.exteriorStretches(level.id);
    const openingExt = (o: Opening): boolean => (exterior.get(o.wallId) ?? []).some((st) => o.offset >= st.s0 - 0.5 && o.offset <= st.s1 + 0.5);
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
      for (const o of openings) if (o.wallId === wall.id) exportOpening(o, wall, ref, placement, openingExt(o), contained);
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
      // The lowest wall top where the room runs along it (a raked top slopes from `height` at a to `heightB` at b).
      const hs: number[] = [];
      room.wallIds.forEach((id, k) => {
        const wall = store.wall(id);
        if (!wall) return;
        const L = Math.hypot(wall.b.x - wall.a.x, wall.b.y - wall.a.y);
        const rise = typeof wall.heightB === 'number' && Number.isFinite(wall.heightB) && L > 0 ? (wall.heightB - wall.height) / L : 0;
        const e = room.edges?.[k];
        hs.push(Math.min(wall.height + rise * (e?.s0 ?? 0), wall.height + rise * (e?.s1 ?? L)));
      });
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
      if (isPlantCategory(item?.category)) continue; // on the site (exportSite)
      const cls = ifcClassOf(item?.category, item?.name ?? o.label);
      const [cx, cy] = toIfc({ x: o.x, y: o.y });
      const c = Math.cos(o.rotation);
      const s = Math.sin(o.rotation);
      // Plan local x = (cos r, sin r) -> IFC (cos r, -sin r).
      const pl = localPlacement(stPlacement, place3(cx, cy, m(o.elevation), [c, -s]));
      const style = cls.entity === 'IFCFURNISHINGELEMENT' || cls.entity === 'IFCFURNITURE' ? 'object' : cls.entity === 'IFCSANITARYTERMINAL' || cls.entity === 'IFCLIGHTFIXTURE' ? 'fixture' : 'equipment';
      const box = extrudeRect(0, 0, m(o.width), m(o.depth), m(o.height), style);
      const args: StepValue[] = [guids.get(`object:${o.id}`, o.ifcGuid), oh, o.label || item?.name || 'Object', null, item?.category ?? null, pl, bodyShape([box]), o.catalogId];
      if (cls.predefined) args.push(enm(cls.predefined));
      contained.push(w.add(cls.entity, ...args));
      counts.objects++;
    }
  }

  // ------------------------------------------------------------ stairs and ramps
  function exportStairs(level: Level, stPlacement: StepRef, contained: StepRef[]): void {
    const list = (plan.stairs ?? []).filter((s) => s.levelId === level.id);
    for (const s of list) {
      let info: ReturnType<typeof stairInfo>;
      try {
        info = stairInfo(plan, s);
      } catch (err) {
        console.warn(`Stair ${s.id} could not be exported`, err);
        continue;
      }
      const { h, L, f } = info;
      const base = h.base - level.elevation;
      const P = (p: Vec2): P2 => toIfc(toPlan(f, p));
      const parts: StepRef[] = [];
      const label = stairLabel(s);
      const pl = (): StepRef => localPlacement(stPlacement, identity3);

      // Treads in flights (blocks down to the tread below unless the risers are open) and landings.
      let flight: { items: StepRef[]; treads: number } | null = null;
      let flights = 0;
      let landings = 0;
      const closeFlight = (): void => {
        if (!flight || !flight.items.length) return;
        flights++;
        const n = flight.treads;
        parts.push(
          w.add(
            s.type === 'ramp' ? 'IFCRAMPFLIGHT' : 'IFCSTAIRFLIGHT',
            guids.get(`stairflight:${s.id}:${flights}`),
            oh,
            `Flight ${flights}`,
            null,
            null,
            pl(),
            bodyShape(flight.items, 'Brep'),
            null,
            ...(s.type === 'ramp'
              ? [enm('STRAIGHT')]
              : [int(n + 1), int(n), m(L.rH), m(L.t), enm(s.type === 'spiral' ? 'SPIRAL' : s.type === 'curved' ? 'CURVED' : s.type === 'winder' ? 'WINDER' : 'STRAIGHT')]),
          ),
        );
        flight = null;
      };
      for (const t of L.treads) {
        const ring = t.poly.map(P);
        const top = base + t.top;
        if (t.landing) {
          closeFlight();
          const thick = Math.max(L.treadThickness, Math.min(6.75, t.top));
          const brep = prismBrep(ring, ring.map(() => m(top - thick)), ring.map(() => m(top)), 'stair');
          if (!brep) continue;
          landings++;
          parts.push(w.add('IFCSLAB', guids.get(`landing:${s.id}:${landings}`), oh, `Landing ${landings}`, null, null, pl(), bodyShape([brep], 'Brep'), null, enm('LANDING')));
          continue;
        }
        const depth = s.openRisers ? L.treadThickness : Math.max(L.treadThickness, Math.min(L.rH, t.top));
        const brep = prismBrep(ring, ring.map(() => m(top - depth)), ring.map(() => m(top)), 'stair');
        if (!brep) continue;
        flight ??= { items: [], treads: 0 };
        flight.items.push(brep);
        flight.treads++;
      }
      // Ramps: a sloped slab over each ramp run.
      for (const piece of L.pieces) {
        if (piece.kind !== 'flight' || !piece.ramp) continue;
        const a = piece.a;
        const b = add(a, scale(piece.dir, piece.len));
        const c = add(b, scale(piece.across, piece.width));
        const d = add(a, scale(piece.across, piece.width));
        const z0 = base;
        const z1 = base + L.rise;
        const ring = [a, b, c, d].map(P);
        const brep = prismBrep(ring, [z0, z1, z1, z0].map((z) => m(z - 6)), [z0, z1, z1, z0].map(m), 'stair');
        if (!brep) continue;
        flight ??= { items: [], treads: 0 };
        flight.items.push(brep);
      }
      closeFlight();

      // Handrails on the climber's left and right.
      const railH = s.railHeight ?? stairDefaults(plan).railHeight;
      const sides: ['left' | 'right', boolean | undefined][] = [
        ['left', s.railLeft],
        ['right', s.railRight],
      ];
      for (const [side, on] of sides) {
        if (!on) continue;
        const items = L[side].segs
          .map((seg) => panelBrep(toPlan(f, seg.a), toPlan(f, seg.b), [base + seg.ha, base + seg.hb], [base + seg.ha + railH, base + seg.hb + railH], 1.5, 'railing'))
          .filter((x): x is StepRef => !!x);
        if (!items.length) continue;
        parts.push(w.add('IFCRAILING', guids.get(`stairrail:${s.id}:${side}`), oh, `Handrail (${side})`, null, null, pl(), bodyShape(items, 'Brep'), null, enm('HANDRAIL')));
        counts.railings++;
      }
      if (!parts.length) continue;
      if (s.type === 'landing' && parts.length === 1) {
        // A free-standing landing is just a landing slab.
        contained.push(parts[0]);
        counts.stairs++;
        continue;
      }
      const whole =
        s.type === 'ramp'
          ? w.add('IFCRAMP', guids.get(`stair:${s.id}`), oh, label, null, null, pl(), null, s.id, enm('STRAIGHT_RUN_RAMP'))
          : w.add('IFCSTAIR', guids.get(`stair:${s.id}`), oh, label, null, null, pl(), null, s.id, enm(STAIR_TYPE[s.type] ?? 'NOTDEFINED'));
      w.add('IFCRELAGGREGATES', guids.get(`rel:stair:${s.id}`), oh, null, null, whole, parts);
      contained.push(whole);
      counts.stairs++;
    }
  }

  // ------------------------------------------------------------ decks, porches and patios
  function exportDecks(level: Level, stPlacement: StepRef, contained: StepRef[]): void {
    const list = ((plan as { decks?: Deck[] }).decks ?? []).filter((d) => d.levelId === level.id && Array.isArray(d.pts) && d.pts.length >= 3);
    for (const deck of list) {
      let dc: ReturnType<typeof deckContextOf>;
      try {
        dc = deckContextOf(plan, deck);
      } catch (err) {
        console.warn(`Deck ${deck.id} could not be exported`, err);
        continue;
      }
      const { r, layout } = dc;
      const top = layout.top - level.elevation;
      const depth = r.kind === 'patio' ? r.thickness : 1 + r.joistDepth;
      const poly = cleanPolygon(layout.outline.map(toIfc));
      if (!poly) continue;
      const name = KIND_LABEL[r.kind] ?? 'Deck';
      const slab = w.add(
        'IFCSLAB',
        guids.get(`deck:${deck.id}`),
        oh,
        name,
        null,
        name,
        localPlacement(stPlacement, place3(0, 0, m(top - depth))),
        bodyShape([extrudePolygon(poly, m(depth), 'deck')]),
        deck.id,
        enm('FLOOR'),
      );
      contained.push(slab);
      counts.decks++;
      if (r.railing && layout.railRuns.length) {
        const items = layout.railRuns.map((sg) => panelBrep(sg.a, sg.b, [top, top], [top + r.railingHeight, top + r.railingHeight], 2, 'railing')).filter((x): x is StepRef => !!x);
        if (items.length) {
          contained.push(w.add('IFCRAILING', guids.get(`deckrail:${deck.id}`), oh, `${name} Railing`, null, null, localPlacement(stPlacement, identity3), bodyShape(items, 'Brep'), null, enm('GUARDRAIL')));
          counts.railings++;
        }
      }
      const steps = layout.steps;
      if (steps && steps.treads.length) {
        const items = steps.treads
          .map((t) => {
            const ring = t.poly.map(toIfc);
            const z = t.top - level.elevation;
            return prismBrep(ring, ring.map(() => m(z - 1)), ring.map(() => m(z)), 'deck');
          })
          .filter((x): x is StepRef => !!x);
        if (items.length) {
          const fl = w.add('IFCSTAIRFLIGHT', guids.get(`decksteps:${deck.id}:flight`), oh, `${name} Steps`, null, null, localPlacement(stPlacement, identity3), bodyShape(items, 'Brep'), null, int(steps.risers), int(Math.max(0, steps.risers - 1)), m(steps.rise), m(11), enm('STRAIGHT'));
          const st = w.add('IFCSTAIR', guids.get(`decksteps:${deck.id}`), oh, `${name} Steps`, null, null, localPlacement(stPlacement, identity3), null, null, enm('STRAIGHT_RUN_STAIR'));
          w.add('IFCRELAGGREGATES', guids.get(`rel:decksteps:${deck.id}`), oh, null, null, st, [fl]);
          contained.push(st);
          counts.stairs++;
        }
      }
    }
  }

  // ------------------------------------------------------------ site
  /** IfcSite's shape: the terrain surface (Body) and the property lines (FootPrint). */
  function siteShape(): StepRef | null {
    const reps: StepRef[] = [];
    const tin = terrainSurface();
    if (tin) {
      reps.push(w.add('IFCSHAPEREPRESENTATION', bodyCtx, 'Body', 'Tessellation', [tin]));
      counts.terrain = 1;
    }
    const lines = ((plan as { propertyLines?: PropertyLine[] }).propertyLines ?? []).filter((l) => Array.isArray(l.pts) && l.pts.length >= 2);
    if (lines.length) {
      const curves = lines.map((l) => polyline(l.pts.map(toIfc), !!l.closed && l.pts.length >= 3));
      reps.push(w.add('IFCSHAPEREPRESENTATION', footprintContext(), 'FootPrint', 'Curve2D', curves));
      counts.propertyLines = lines.length;
    }
    return reps.length ? w.add('IFCPRODUCTDEFINITIONSHAPE', 'Site', null, reps) : null;
  }

  /** The terrain as a triangulated surface (a grid over its perimeter, with a hole under the buildings). */
  function terrainSurface(): StepRef | null {
    const field = terrainField(store);
    if (!field || field.perimeter.length < 3) return null;
    let x0 = Infinity;
    let y0 = Infinity;
    let x1 = -Infinity;
    let y1 = -Infinity;
    for (const p of field.perimeter) {
      x0 = Math.min(x0, p.x);
      y0 = Math.min(y0, p.y);
      x1 = Math.max(x1, p.x);
      y1 = Math.max(y1, p.y);
    }
    const cell = Math.max(24, Math.max(x1 - x0, y1 - y0) / 72);
    const nx = Math.max(1, Math.ceil((x1 - x0) / cell));
    const ny = Math.max(1, Math.ceil((y1 - y0) / cell));
    const index = new Map<number, number>();
    const coords: [number, number, number][] = [];
    const vertex = (i: number, j: number): number => {
      const key = j * (nx + 1) + i;
      let k = index.get(key);
      if (k === undefined) {
        const x = Math.min(x1, x0 + i * cell);
        const y = Math.min(y1, y0 + j * cell);
        k = coords.length;
        coords.push([m(x), -m(y), m(field.heightAt(x, y))]);
        index.set(key, k);
      }
      return k;
    };
    const tris: [number, number, number][] = [];
    const add3 = (a: [number, number], b: [number, number], c: [number, number]): void => {
      const ax = Math.min(x1, x0 + a[0] * cell);
      const ay = Math.min(y1, y0 + a[1] * cell);
      const bx = Math.min(x1, x0 + b[0] * cell);
      const by = Math.min(y1, y0 + b[1] * cell);
      const gx = Math.min(x1, x0 + c[0] * cell);
      const gy = Math.min(y1, y0 + c[1] * cell);
      const cx = (ax + bx + gx) / 3;
      const cy = (ay + by + gy) / 3;
      if (!field.inside(cx, cy)) return;
      const t: [number, number, number] = [vertex(...a), vertex(...b), vertex(...c)];
      // Counter-clockwise seen from above (IFC Y is plan -y).
      const p = t.map((k) => [coords[k][0], coords[k][1]] as P2);
      tris.push(signedArea(p) >= 0 ? t : [t[0], t[2], t[1]]);
    };
    for (let j = 0; j < ny; j++) {
      for (let i = 0; i < nx; i++) {
        add3([i, j], [i + 1, j], [i + 1, j + 1]);
        add3([i, j], [i + 1, j + 1], [i, j + 1]);
      }
    }
    return tris.length ? faceSet(coords, tris, false, 'terrain') : null;
  }

  /** Paving, fences and plants, contained in the IfcSite. */
  function exportSite(onSite: StepRef[]): void {
    const ground = heightSampler(store);
    const groundAt = (p: Vec2): number => ground(p.x, p.y) + 0.6; // the 3D view lowers the ground 0.6" to avoid z-fighting
    const sitePl = (): StepRef => localPlacement(sitePlacement, identity3);
    const pd = plan as { paved?: Paved[]; fences?: Fence[] };
    for (const p of pd.paved ?? []) {
      if (!Array.isArray(p.pts) || p.pts.length < 2) continue;
      const poly = p.shape === 'area' ? p.pts : ribbonPolygon(p.pts, p.width);
      const solid = poly.length >= 3 ? drapedSolid(poly, (q) => groundAt(q) + 0.5, Math.max(1, p.thickness || 4), 'paving') : null;
      if (!solid) continue;
      const name = p.label || PAVED_KINDS[p.kind]?.label || 'Paving';
      onSite.push(w.add('IFCSLAB', guids.get(`paving:${p.id}`), oh, name, null, 'PAVING', sitePl(), bodyShape([solid], 'Tessellation'), p.id, enm('USERDEFINED')));
      counts.paving++;
    }
    for (const fe of pd.fences ?? []) {
      if (!Array.isArray(fe.pts) || fe.pts.length < 2) continue;
      const pts = fe.closed && fe.pts.length >= 3 ? [...fe.pts, fe.pts[0]] : fe.pts;
      const items: StepRef[] = [];
      for (let i = 0; i + 1 < pts.length; i++) {
        const a = pts[i];
        const b = pts[i + 1];
        const za = groundAt(a);
        const zb = groundAt(b);
        const brep = panelBrep(a, b, [za, zb], [za + fe.height, zb + fe.height], fe.style === 'chain-link' || fe.style === 'wrought-iron' ? 1 : 1.5, 'fence');
        if (brep) items.push(brep);
      }
      if (!items.length) continue;
      const name = `${FENCE_STYLES[fe.style]?.label ?? 'Fence'} Fence`;
      onSite.push(w.add('IFCRAILING', guids.get(`fence:${fe.id}`), oh, name, null, 'FENCE', sitePl(), bodyShape(items, 'Brep'), fe.id, enm('USERDEFINED')));
      counts.fences++;
    }
    const siteLevel = siteLevelId(plan);
    for (const o of plan.objects) {
      const item = catalog.get(o.catalogId);
      if (!isPlantCategory(item?.category) || !(o.width > 0 && o.height > 0)) continue;
      const level = store.level(o.levelId);
      const follows = (o.props as { followTerrain?: boolean } | undefined)?.followTerrain !== false && o.levelId === siteLevel;
      const z = follows ? groundAt({ x: o.x, y: o.y }) : (level?.elevation ?? 0) + o.elevation;
      const [cx, cy] = toIfc({ x: o.x, y: o.y });
      const shape = plantShape(o, item?.category ?? '');
      onSite.push(
        w.add(
          'IFCGEOGRAPHICELEMENT',
          guids.get(`object:${o.id}`, o.ifcGuid),
          oh,
          o.label || item?.name || 'Plant',
          null,
          item?.category ?? null,
          localPlacement(sitePlacement, place3(cx, cy, m(z))),
          shape,
          o.catalogId,
          enm('NOTDEFINED'),
        ),
      );
      counts.plants++;
    }
  }

  /** A plant: a trunk (trees and palms) under a crown (an ellipsoid). */
  function plantShape(o: PlacedObject, category: string): StepRef {
    const H = o.height;
    const tree = /trees/i.test(category);
    const palm = /palm/i.test(category);
    const trunkH = palm ? H * 0.75 : tree ? H * 0.35 : 0;
    const items: StepRef[] = [];
    if (trunkH > 0) {
      const radius = Math.max(1.5, Math.min(o.width, o.depth) * (palm ? 0.025 : 0.035));
      items.push(cylinder(m(radius), m(trunkH + (palm ? H * 0.05 : H * 0.1))));
    }
    const [zc, rz] = palm ? [H * 0.86, H * 0.14] : tree ? [H * 0.625, H * 0.375] : [H / 2, H / 2];
    items.push(ellipsoid(0, 0, m(zc), m(o.width / 2), m(o.depth / 2), m(rz)));
    return bodyShape(items, 'Tessellation');
  }

  /** A closed upright cylinder (a trunk) from z = 0 to `height`, in metres. */
  function cylinder(radius: number, height: number, seg = 8): StepRef {
    const coords: [number, number, number][] = [];
    for (const z of [0, height]) for (let j = 0; j < seg; j++) coords.push([radius * Math.cos((2 * Math.PI * j) / seg), radius * Math.sin((2 * Math.PI * j) / seg), z]);
    const tris: [number, number, number][] = [];
    for (let j = 0; j < seg; j++) {
      const k = (j + 1) % seg;
      tris.push([j, k, seg + k], [j, seg + k, seg + j]);
    }
    for (let j = 1; j + 1 < seg; j++) tris.push([0, j + 1, j], [seg, seg + j, seg + j + 1]);
    return faceSet(coords, tris, true, 'trunk');
  }

  /** A closed ellipsoid tessellation centred at (cx, cy, cz) in metres. */
  function ellipsoid(cx: number, cy: number, cz: number, rx: number, ry: number, rz: number, seg = 12, rings = 7): StepRef {
    const coords: [number, number, number][] = [[cx, cy, cz + rz]];
    for (let k = 1; k < rings; k++) {
      const th = (Math.PI * k) / rings;
      for (let j = 0; j < seg; j++) {
        const ph = (2 * Math.PI * j) / seg;
        coords.push([cx + rx * Math.sin(th) * Math.cos(ph), cy + ry * Math.sin(th) * Math.sin(ph), cz + rz * Math.cos(th)]);
      }
    }
    coords.push([cx, cy, cz - rz]);
    const ring = (k: number, j: number): number => 1 + (k - 1) * seg + (j % seg);
    const bottom = coords.length - 1;
    const tris: [number, number, number][] = [];
    for (let j = 0; j < seg; j++) tris.push([0, ring(1, j), ring(1, j + 1)]);
    for (let k = 1; k < rings - 1; k++) {
      for (let j = 0; j < seg; j++) {
        tris.push([ring(k, j), ring(k + 1, j), ring(k + 1, j + 1)], [ring(k, j), ring(k + 1, j + 1), ring(k, j + 1)]);
      }
    }
    for (let j = 0; j < seg; j++) tris.push([ring(rings - 1, j + 1), ring(rings - 1, j), bottom]);
    return faceSet(coords, tris, true, 'foliage');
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
    preprocessor: `Open Architect ${opts.appVersion ?? '0.1.0'}`,
    originatingSystem: 'Open Architect',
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
