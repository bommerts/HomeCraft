// Built-in plan templates: blank imperial and metric plans with sensible
// defaults, and starter houses (ranch, two-story, cottage/ADU, garage).
// Each template builds a fresh plan (new ids) every time it is used.

import { closestOnSegment, dist, dot, perp, sub, type Vec2 } from '../../core/geometry';
import { addLevel, addWall, clampOpening, emptyPlan, newId, samplePlan, wallDir, type Level, type Opening, type PlanData, type PlanSettings } from '../../core/model';
import { openingStyles, roomTypes } from '../../core/registry';

export type TemplateUnits = 'imperial' | 'metric';

export interface TemplateDef {
  id: string;
  name: string;
  description: string;
  units: TemplateUnits;
  /** After creating the plan, offer to switch the display units to the template's system. */
  offerUnits?: boolean;
  /** Plan data (a new copy each call). */
  build(): PlanData;
}

const MM = 1 / 25.4;
const ft = (n: number): number => n * 12;
const P = (x: number, y: number): Vec2 => ({ x: ft(x), y: ft(y) });

/** Metric-friendly defaults (stored in inches like every length). */
export const METRIC_SETTINGS: Pick<PlanSettings, 'exteriorWallThickness' | 'interiorWallThickness' | 'ceilingHeight' | 'floorThickness' | 'door' | 'window'> = {
  exteriorWallThickness: 200 * MM,
  interiorWallThickness: 100 * MM,
  ceilingHeight: 2400 * MM,
  floorThickness: 300 * MM,
  door: { width: 900 * MM, height: 2100 * MM },
  window: { width: 1200 * MM, height: 1200 * MM, sill: 900 * MM },
};

/** A small helper for drawing starter plans in feet. */
class Draft {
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
   * on the side nearer `hingeNear` (if given).
   */
  door(level: Level, at: Vec2, width: number, into: Vec2, hingeNear?: Vec2, extra: Partial<Opening> = {}): void {
    const w = this.wallAt(level, at);
    const n = perp(wallDir(w));
    const o = this.add(level, at, { kind: 'door', width, height: this.d.settings.door.height, sill: 0, ...extra });
    if (dot(sub(into, at), n) < 0) o.swingRight = true;
    if (hingeNear && dist(w.b, hingeNear) < dist(w.a, hingeNear)) o.hingeAtB = true;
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
  return t.d;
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
  return t.d;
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
  return t.d;
}

function blankMetric(): PlanData {
  const d = emptyPlan();
  Object.assign(d.settings, structuredCloneSafe(METRIC_SETTINGS));
  for (const l of d.levels) {
    l.height = d.settings.ceilingHeight;
    l.floorThickness = d.settings.floorThickness;
  }
  return d;
}

function structuredCloneSafe<T>(x: T): T {
  return JSON.parse(JSON.stringify(x)) as T;
}

export const BUILTIN_TEMPLATES: TemplateDef[] = [
  {
    id: 'blank',
    name: 'Blank (Imperial)',
    description: 'An empty plan with U.S. defaults: 6" exterior and 4 1/2" interior walls, 8\' ceilings, 3\'-0" × 6\'-8" doors.',
    units: 'imperial',
    offerUnits: true,
    build: () => emptyPlan(),
  },
  {
    id: 'blank-metric',
    name: 'Blank (Metric)',
    description: 'An empty plan with metric defaults: 200 mm exterior and 100 mm interior walls, 2.4 m ceilings, 900 × 2100 mm doors.',
    units: 'metric',
    offerUnits: true,
    build: blankMetric,
  },
  {
    id: 'ranch',
    name: 'Ranch Starter',
    description: "A 44' × 32' single-story house: great room, three bedrooms, bath and hall.",
    units: 'imperial',
    build: () => applyRoomTypes(samplePlan()),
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
