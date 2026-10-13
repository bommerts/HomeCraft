// Built-in plan templates: blank U.S. Units plans (9' and 8' plates, Chief
// Architect's template heights) and a blank metric plan with metric wall
// types and sizes, plus starter houses (ranch, two-story, cottage/ADU,
// garage). Each template builds a fresh plan (new ids) every time it is used.

import { closestOnSegment, dot, perp, sub, type Vec2 } from '../../core/geometry';
import { addLevel, addWall, clampOpening, emptyPlan, newId, samplePlan, wallDir, type Level, type Opening, type PlanData, type PlanSettings } from '../../core/model';
import { openingStyles, roomTypes } from '../../core/registry';
import type { WallLayer, WallType } from '../../core/shared';
import { defaultDisplay, type PlanUnits } from './plan-units';

export type TemplateUnits = PlanUnits;

export interface TemplateDef {
  id: string;
  name: string;
  description: string;
  units: TemplateUnits;
  /** Plan data (a new copy each call). */
  build(): PlanData;
}

const MM = 1 / 25.4;
const mm = (n: number): number => n * MM;
const ft = (n: number): number => n * 12;
const P = (x: number, y: number): Vec2 => ({ x: ft(x), y: ft(y) });

// ---------------------------------------------------------------------------
// Chief Architect's template heights (ca-x18-reference §3): the rough
// ceiling (subfloor to the top of the plates) of a 9' plate is 109 1/8",
// of an 8' plate 97 1/8"; the floor structure is 3/4" OSB over 11 7/8"
// I-joists.

export const PLATE_9 = 109.125;
export const PLATE_8 = 97.125;
export const FLOOR_STRUCTURE = 12.625;

/** Plan heights: settings, every floor, and the walls drawn at a floor's old height. */
export function setPlanHeights(d: PlanData, ceiling: number, floor: number, perLevel: Record<string, number> = {}): PlanData {
  d.settings.ceilingHeight = ceiling;
  d.settings.floorThickness = floor;
  for (const l of d.levels) {
    const old = l.height;
    l.height = perLevel[l.id] ?? ceiling;
    l.floorThickness = floor;
    for (const w of d.walls) if (w.levelId === l.id && Math.abs(w.height - old) < 1e-6) w.height = l.height;
  }
  return d;
}

// ---------------------------------------------------------------------------
// Metric plans: metric wall types, sizes and spacings (stored in inches like
// every length).

/** Metric-friendly defaults. */
export const METRIC_SETTINGS: Pick<PlanSettings, 'exteriorWallThickness' | 'interiorWallThickness' | 'ceilingHeight' | 'floorThickness' | 'door' | 'window'> = {
  exteriorWallThickness: mm(200),
  interiorWallThickness: mm(100),
  ceilingHeight: mm(2400),
  floorThickness: mm(260),
  door: { width: mm(900), height: mm(2100) },
  window: { width: mm(1200), height: mm(1200), sill: mm(900) },
};

const STUD_600 = mm(600);

const layer = (name: string, thicknessMm: number, material: string, role: WallLayer['role'] = 'standard', extra: Partial<WallLayer> = {}): WallLayer => ({
  name,
  thickness: mm(thicknessMm),
  material,
  role,
  ...extra,
});
const studs = (depthMm: number, insulated: boolean, spacing = STUD_600): WallLayer =>
  layer(`${depthMm} mm Studs`, depthMm, 'lumber-spf', 'framing', { stud: `${depthMm}x45`, spacing, ...(insulated ? { insulation: true } : {}) });
const plasterboard = (t = 12.5): WallLayer => layer('Plasterboard', t, 'drywall');

export const METRIC_EXTERIOR = 'm-weatherboard-200';
export const METRIC_INTERIOR = 'm-interior-100';

/** Metric wall type definitions (Chief's metric templates: 140 mm studs, 200 mm exterior and 100 mm interior walls). */
export function metricWallTypes(): WallType[] {
  const ext = (id: string, name: string, finish: WallLayer[], core = 140): WallType => {
    const layers = [...finish, layer('Sheathing', 10, 'osb'), studs(core, true), plasterboard(10)];
    return { id, name, layers, main: layers.length - 2, use: 'exterior' };
  };
  return [
    ext(METRIC_EXTERIOR, 'Weatherboard-200', [layer('Weatherboards', 20, 'siding-lap-white', 'cladding'), layer('Cavity', 20, 'default', 'air')]),
    ext('m-brick-veneer-260', 'Brick Veneer-260', [layer('Brick Veneer', 110, 'brick-red'), layer('Cavity', 40, 'default', 'air')], 90),
    ext('m-render-200', 'Render-200', [layer('Render', 20, 'stucco-white', 'cladding'), layer('Cavity', 20, 'default', 'air')]),
    {
      id: 'm-block-200',
      name: 'Rendered Block-200',
      layers: [layer('Render', 10, 'stucco-white', 'cladding'), layer('Concrete Block', 190, 'block-concrete')],
      main: 1,
      use: 'exterior',
    },
    { id: METRIC_INTERIOR, name: 'Interior-100', layers: [plasterboard(), studs(75, false), plasterboard()], main: 1, use: 'interior' },
    { id: 'm-interior-115', name: 'Interior-115 (wet wall)', layers: [plasterboard(), studs(90, false), plasterboard()], main: 1, use: 'interior' },
    {
      id: 'm-garage-120',
      name: 'Garage-120',
      layers: [layer('Weatherboards', 20, 'siding-lap-white', 'cladding'), layer('Sheathing', 10, 'osb'), studs(90, false)],
      main: 2,
      use: 'exterior',
    },
    { id: 'm-foundation-200', name: 'Foundation-200', layers: [layer('Concrete', 200, 'concrete')], main: 0, use: 'foundation' },
    { id: 'm-railing', name: 'Railing', layers: [layer('Rail', 50, 'trim-white')], main: 0, use: 'railing' },
  ];
}

/** Every metric default the plan's features read (each feature's migration fills in the rest). */
export function applyMetricDefaults(d: PlanData): PlanData {
  const s = d.settings as PlanSettings & Record<string, unknown>;
  Object.assign(s, JSON.parse(JSON.stringify(METRIC_SETTINGS)));
  d.wallTypes = metricWallTypes();
  s.exteriorWallType = METRIC_EXTERIOR;
  s.interiorWallType = METRIC_INTERIOR;
  // Framing (Build > Framing): studs and rafters at 600 mm, joists at 450 mm.
  s.studSpacing = STUD_600;
  s.joistSpacing = mm(450);
  s.rafterSpacing = STUD_600;
  // Roofs: overhangs.
  s.eaveOverhang = mm(450);
  s.gableOverhang = mm(300);
  // Stairs and ramps.
  s.stairs = {
    width: mm(900),
    tread: mm(250),
    nosing: mm(25),
    railHeight: mm(900),
    railStyle: 'balusters',
    stringers: 'closed',
    targetRiser: mm(175),
    maxRiser: mm(190),
    // Shallowest tread Draw Stairs makes (code minimum going), a little under the default tread as in imperial plans.
    minTread: mm(240),
    headroom: mm(2000),
  };
  // Site: driveway, sidewalk, path widths and fence posts.
  s.site = { drivewayWidth: mm(3600), sidewalkWidth: mm(1200), pathWidth: mm(900), pavingThickness: mm(100), postSpacing: mm(2400) };
  // Foundation (Build > Floor > Build Foundation).
  (d as unknown as Record<string, unknown>).foundation = {
    stemHeight: mm(600),
    basementHeight: mm(2400),
    wallThickness: mm(200),
    footingWidth: mm(400),
    footingDepth: mm(200),
    slabThickness: mm(100),
  };
  setPlanHeights(d, METRIC_SETTINGS.ceilingHeight, METRIC_SETTINGS.floorThickness);
  d.units = 'metric';
  s.unitDisplay = defaultDisplay('metric');
  return d;
}

/** A U.S. Units plan: units, display and Chief's template heights for a plate height. */
function imperial(d: PlanData, plate = PLATE_9, perLevel: Record<string, number> = {}): PlanData {
  setPlanHeights(d, plate, FLOOR_STRUCTURE, perLevel);
  d.units = 'imperial';
  d.settings.unitDisplay = defaultDisplay('imperial');
  return d;
}

// ---------------------------------------------------------------------------

/** A small helper for drawing starter plans in feet. */
export class Draft {
  readonly d = emptyPlan();

  get first(): Level {
    return this.d.levels[0];
  }

  addFloor(height: number, name?: string): Level {
    const l = addLevel(this.d, 'above');
    l.height = height;
    if (name) l.name = name;
    return l;
  }

  wall(level: Level, a: Vec2, b: Vec2, exterior = false): void {
    const s = this.d.settings;
    addWall(this.d, level.id, a, b, exterior ? s.exteriorWallThickness : s.interiorWallThickness, level.height);
  }

  /** Closed exterior outline through the given corners. */
  outline(level: Level, pts: Vec2[]): void {
    for (let i = 0; i < pts.length; i++) this.wall(level, pts[i], pts[(i + 1) % pts.length], true);
  }

  private wallAt(level: Level, at: Vec2) {
    const w = this.d.walls.find((x) => x.levelId === level.id && closestOnSegment(at, x.a, x.b).d < 1);
    if (!w) throw new Error(`No wall at ${at.x / 12}', ${at.y / 12}' on ${level.name}`);
    return w;
  }

  private add(level: Level, at: Vec2, o: Omit<Opening, 'id' | 'wallId' | 'offset'>): Opening {
    const w = this.wallAt(level, at);
    const op: Opening = { id: newId('o'), wallId: w.id, offset: dot(sub(at, w.a), wallDir(w)), ...o };
    clampOpening(w, op);
    this.d.openings.push(op);
    return op;
  }

  /**
   * A door centred at `at`, swinging into the room containing `into`, hinged
   * on the side toward `hingeNear` (if given): toward the wall's end b when
   * that lies ahead of `at` along the wall, however long the wall runs on
   * (Chief keeps a wall whole past the walls teeing into it).
   */
  door(level: Level, at: Vec2, width: number, into: Vec2, hingeNear?: Vec2, extra: Partial<Opening> = {}): void {
    const w = this.wallAt(level, at);
    const n = perp(wallDir(w));
    const o = this.add(level, at, { kind: 'door', width, height: this.d.settings.door.height, sill: 0, ...extra });
    if (dot(sub(into, at), n) < 0) o.swingRight = true;
    if (hingeNear && dot(sub(hingeNear, at), wallDir(w)) > 0) o.hingeAtB = true;
  }

  window(level: Level, at: Vec2, width: number, height = this.d.settings.window.height, sill = this.d.settings.window.sill): void {
    this.add(level, at, { kind: 'window', width, height, sill });
  }

  /** A cased opening (no door). */
  opening(level: Level, at: Vec2, width: number, height = 84): void {
    this.add(level, at, { kind: 'opening', width, height, sill: 0 });
  }

  /** A named, typed room tag; returns its id (the room's id for surface keys like "<id>:floor"). */
  room(level: Level, at: Vec2, name: string, type: string): string {
    const id = newId('r');
    this.d.roomTags.push({ id, levelId: level.id, at, name, type });
    return id;
  }
}

/**
 * Give every typed room what its room type applies when picked in the
 * properties panel (features register defaults such as floor materials).
 */
export function applyRoomTypes(plan: PlanData): PlanData {
  for (const t of plan.roomTags) {
    if (!t.type) continue;
    try {
      roomTypes.get(t.type)?.apply?.(plan, t.id);
    } catch (err) {
      console.error(`Room type "${t.type}" failed to apply`, err);
    }
  }
  return plan;
}

// ---------------------------------------------------------------------------

function twoStory(): PlanData {
  const t = new Draft();
  const f1 = t.first;
  f1.height = 108;
  const f2 = t.addFloor(96);
  const W = 36;
  const D = 28;
  const box = [P(0, 0), P(W, 0), P(W, D), P(0, D)];

  // First floor: kitchen/dining and living on the left; office, foyer, powder room and laundry on the right.
  t.outline(f1, box);
  t.wall(f1, P(22, 0), P(22, D));
  t.wall(f1, P(0, 13), P(22, 13));
  t.wall(f1, P(22, 10), P(W, 10));
  t.wall(f1, P(30, 10), P(30, D));
  t.wall(f1, P(30, 17), P(W, 17));
  t.door(f1, P(26, D), 36, P(26, 20), P(23, D));
  t.opening(f1, P(11, 13), 96);
  t.opening(f1, P(22, 20), 72);
  t.door(f1, P(26, 10), 32, P(26, 5), P(23, 10));
  t.door(f1, P(30, 13.5), 28, P(33, 13.5), P(30, 11));
  t.door(f1, P(30, 22.5), 30, P(33, 22.5), P(30, 18));
  t.window(f1, P(6, D), 48, 60, 24);
  t.window(f1, P(16, D), 48, 60, 24);
  t.window(f1, P(6, 0), 48);
  t.window(f1, P(15, 0), 36, 36, 44);
  t.window(f1, P(29, 0), 48);
  t.window(f1, P(0, 6.5), 36);
  t.window(f1, P(0, 20.5), 48, 60, 24);
  t.window(f1, P(W, 5), 36);
  t.window(f1, P(W, 13.5), 24, 30, 54);
  t.window(f1, P(W, 23), 30, 36, 44);
  t.room(f1, P(11, 6.5), 'Kitchen / Dining', 'kitchen');
  t.room(f1, P(11, 20.5), 'Living Room', 'living');
  t.room(f1, P(29, 5), 'Office', 'office');
  t.room(f1, P(26, 19), 'Foyer', 'hall');
  t.room(f1, P(33, 13.5), 'Powder Room', 'bath');
  t.room(f1, P(33, 22.5), 'Laundry', 'laundry');

  // Second floor: three bedrooms, two baths and a hall/loft over the foyer.
  t.outline(f2, box);
  t.wall(f2, P(0, 12), P(W, 12));
  t.wall(f2, P(12, 0), P(12, 12));
  t.wall(f2, P(20, 0), P(20, 12));
  t.wall(f2, P(0, 16), P(22, 16));
  t.wall(f2, P(22, 16), P(22, D));
  t.wall(f2, P(14, 16), P(14, D));
  t.door(f2, P(8, 12), 30, P(8, 6), P(11, 12));
  t.door(f2, P(16, 12), 28, P(16, 6), P(13, 12));
  t.door(f2, P(25, 12), 30, P(25, 6), P(21, 12));
  t.door(f2, P(4, 16), 30, P(4, 22), P(1, 16));
  t.door(f2, P(14, 24), 28, P(18, 24), P(14, 27));
  t.window(f2, P(6, 0), 36);
  t.window(f2, P(16, 0), 30, 36, 44);
  t.window(f2, P(28, 0), 48);
  t.window(f2, P(W, 6), 36);
  t.window(f2, P(0, 6), 36);
  t.window(f2, P(4, D), 36);
  t.window(f2, P(10, D), 36);
  t.window(f2, P(18, D), 30, 36, 44);
  t.window(f2, P(0, 22), 36);
  t.window(f2, P(29, D), 48);
  t.window(f2, P(W, 20), 36);
  t.room(f2, P(6, 6), 'Bedroom 2', 'bedroom');
  t.room(f2, P(16, 6), 'Bath', 'bath');
  t.room(f2, P(28, 6), 'Bedroom 3', 'bedroom');
  t.room(f2, P(7, 22), 'Primary Bedroom', 'bedroom');
  t.room(f2, P(18, 22), 'Primary Bath', 'bath');
  t.room(f2, P(29, 20), 'Hall / Loft', 'hall');
  // A 9' plate downstairs, an 8' plate upstairs.
  return imperial(t.d, PLATE_8, { [f1.id]: PLATE_9 });
}

function cottage(): PlanData {
  const t = new Draft();
  const f = t.first;
  t.outline(f, [P(0, 0), P(24, 0), P(24, 20), P(0, 20)]);
  t.wall(f, P(11, 0), P(11, 20));
  t.wall(f, P(0, 12), P(11, 12));
  t.door(f, P(18, 20), 36, P(18, 15), P(21, 20));
  t.door(f, P(11, 9), 30, P(7, 9), P(11, 11));
  t.door(f, P(11, 15), 28, P(7, 15), P(11, 13));
  t.window(f, P(15, 20), 48, 60, 24);
  t.window(f, P(5.5, 0), 48);
  t.window(f, P(17.5, 0), 36, 36, 44);
  t.window(f, P(24, 10), 60, 60, 24);
  t.window(f, P(0, 6), 36);
  t.window(f, P(0, 16), 24, 30, 54);
  t.room(f, P(5.5, 6), 'Bedroom', 'bedroom');
  t.room(f, P(5.5, 16), 'Bath', 'bath');
  t.room(f, P(17.5, 10), 'Living / Kitchen', 'living');
  return imperial(t.d, PLATE_8);
}

/** A door style for a garage door if a feature registered one (else a cased opening). */
function garageStyle(): { kind: Opening['kind']; style?: string } {
  const s = openingStyles.all().find((x) => x.kind === 'door' && /garage|overhead/i.test(`${x.id} ${x.label}`));
  return s ? { kind: 'door', style: s.id } : { kind: 'opening' };
}

function garage(): PlanData {
  const t = new Draft();
  const f = t.first;
  f.height = 108;
  t.outline(f, [P(0, 0), P(24, 0), P(24, 24), P(0, 24)]);
  const g = garageStyle();
  const w = t.d.walls.find((x) => closestOnSegment(P(12, 24), x.a, x.b).d < 1)!;
  const big: Opening = { id: newId('o'), wallId: w.id, kind: g.kind, offset: dot(sub(P(12, 24), w.a), wallDir(w)), width: ft(16), height: ft(7), sill: 0 };
  if (g.style) big.style = g.style;
  clampOpening(w, big);
  t.d.openings.push(big);
  t.door(f, P(24, 19), 36, P(20, 19), P(24, 22));
  t.window(f, P(0, 12), 36, 36, 48);
  t.window(f, P(12, 0), 48, 36, 48);
  const g2 = t.room(f, P(12, 12), 'Garage', 'garage');
  // A concrete slab (a room type's own defaults, applied afterwards, may refine it).
  t.d.materials[`${g2}:floor`] = 'concrete';
  return imperial(t.d, PLATE_9);
}

const imperialBlank = (plate: number) => (): PlanData => imperial(emptyPlan(), plate);

export const BUILTIN_TEMPLATES: TemplateDef[] = [
  {
    id: 'blank',
    name: 'Blank (Imperial)',
    description: 'An empty U.S. Units plan: Siding-6 exterior and Interior-4 walls, 9\' plate (109 1/8" ceilings), 12 5/8" floor structure, 3\'-0" × 6\'-8" doors.',
    units: 'imperial',
    build: imperialBlank(PLATE_9),
  },
  {
    id: 'blank-8ft',
    name: "Blank, 8' Plate (Imperial)",
    description: 'An empty U.S. Units plan with 8\' plates (97 1/8" ceilings) and a 12 5/8" floor structure; otherwise like Blank (Imperial).',
    units: 'imperial',
    build: imperialBlank(PLATE_8),
  },
  {
    id: 'blank-metric',
    name: 'Blank (Metric)',
    description: 'An empty metric plan: 200 mm exterior (140 mm studs) and 100 mm interior walls, studs at 600 mm, 2400 mm ceilings, 900 × 2100 mm doors.',
    units: 'metric',
    build: () => applyMetricDefaults(emptyPlan()),
  },
  {
    id: 'ranch',
    name: 'Ranch Starter',
    description: "A 44' × 32' single-story house with 8' plates: great room, three bedrooms, bath and hall.",
    units: 'imperial',
    build: () => applyRoomTypes(imperial(samplePlan(), PLATE_8)),
  },
  {
    id: 'two-story',
    name: 'Two-Story Starter',
    description: "A 36' × 28' two-story house: living, kitchen, office and powder room downstairs; three bedrooms and two baths upstairs.",
    units: 'imperial',
    build: () => applyRoomTypes(twoStory()),
  },
  {
    id: 'cottage',
    name: 'Small Cottage / ADU',
    description: "A 24' × 20' (480 sq ft) backyard cottage: open living and kitchen, one bedroom, one bath.",
    units: 'imperial',
    build: () => applyRoomTypes(cottage()),
  },
  {
    id: 'garage',
    name: 'Two-Car Garage',
    description: "A detached 24' × 24' garage with a 16' × 7' door, a side entry door and two windows.",
    units: 'imperial',
    build: () => applyRoomTypes(garage()),
  },
];

export function builtinTemplate(id: string): TemplateDef | undefined {
  return BUILTIN_TEMPLATES.find((t) => t.id === id);
}

/** The blank template of a system (the fallback default for new plans). */
export const BLANK_TEMPLATE: Record<TemplateUnits, string> = { imperial: 'blank', metric: 'blank-metric' };
