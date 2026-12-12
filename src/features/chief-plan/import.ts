// Chief Architect .plan importer: converts a parsed .plan binary into an Open Architect PlanData.
// Pure: no DOM, no Node APIs. Returns the plan (ready for app.loadPlan) and an import summary.

import { closestOnSegment, dist, dot, norm, pointInPolygon, sub, type Vec2 } from '../../core/geometry';
import { addWallPieces, emptyPlan, PlanStore, restackLevels, type Level, type Opening, type OpeningKind, type PlanData, type PlacedObject, type RoomTag, type Wall } from '../../core/model';
import { catalog, openingStyles, roomTypes } from '../../core/registry';
import type { WallType } from '../../core/shared';
import { foundationOf } from '../foundations/model';
import { MOLDING_DEFAULTS } from '../moldings/settings';
import { defaultWallTypes } from '../wall-types/library';
import { importStructures, type StructureCounts } from './structures';
import {
  parseChiefPlan,
  type ChiefBoxObject,
  type ChiefElectrical,
  type ChiefOpening,
  type ParsedChiefPlan,
} from './parser';

export interface ChiefImportSkip {
  type: string;
  count: number;
  reason: string;
}

export interface ChiefImportSummary extends StructureCounts {
  version: number;
  product: string;
  build: string;
  levels: number;
  walls: number;
  wallTypes: number;
  doors: number;
  windows: number;
  openings: number;
  rooms: number;
  cabinets: number;
  fixtures: number;
  electrical: number;
  dimensions: number;
  lines: number;
  notes: number;
  skipped: ChiefImportSkip[];
  warnings: string[];
}

export interface ChiefImportResult {
  plan: PlanData;
  summary: ChiefImportSummary;
}

const round3 = (n: number): number => Math.round(n * 1000) / 1000;

/** Chief Architect uses Y-up inches; Open Architect uses Y-down inches. */
const toPlanPt = (x: number, y: number): Vec2 => ({ x, y: -y });

// ---------------------------------------------------------------------------
// Wall type mapping

function makeCustomWallType(id: string, name: string, thickness: number, use: WallType['use'], material: string): WallType {
  const t = Math.max(0.5, thickness);
  if (use === 'foundation') {
    return { id, name, layers: [{ name: 'Concrete', thickness: t, material, role: 'standard' }], main: 0, use };
  }
  if (use === 'railing') {
    return { id, name, layers: [{ name: 'Rail', thickness: t, material: 'trim-white', role: 'standard' }], main: 0, use };
  }
  if (t >= 2) {
    const core = Math.max(1, t - 1);
    return {
      id,
      name,
      layers: [
        { name: use === 'exterior' ? 'Exterior Finish' : 'Drywall', thickness: 0.5, material, role: use === 'exterior' ? 'cladding' : 'standard' },
        { name: 'Framing', thickness: core, material: 'lumber-spf', role: 'framing', stud: core >= 5 ? '2x6' : '2x4', spacing: 16, insulation: use === 'exterior' },
        { name: 'Drywall', thickness: 0.5, material: 'drywall', role: 'standard' },
      ],
      main: 1,
      use,
    };
  }
  return { id, name, layers: [{ name, thickness: t, material, role: 'standard' }], main: 0, use };
}

function wallTypeTotal(wt: WallType): number {
  return wt.layers.reduce((sum, l) => sum + l.thickness, 0);
}

interface WallMapping {
  kind?: string;
  typeId?: string;
  thickness: number;
}

function mapWallType(
  rawName: string | undefined,
  rawThickness: number | undefined,
  layers: number[] | undefined,
  wallTypes: WallType[],
  customByKey: Map<string, WallType>,
): WallMapping {
  const name = (rawName ?? '').trim();
  const lower = name.toLowerCase();

  if (/divider|invisible/.test(lower)) {
    return { kind: 'divider', thickness: 0.5 };
  }

  if (/railing|fence/.test(lower)) {
    return { kind: 'railing', typeId: 'railing', thickness: rawThickness && rawThickness > 0.5 ? rawThickness : 3.5 };
  }

  if (/glass/.test(lower)) {
    return { typeId: 'glass-wall', thickness: rawThickness && rawThickness > 0.1 ? rawThickness : 0.5 };
  }

  const isFoundation = /stem wall|foundation|concrete|cmu|block|footing/.test(lower);
  const isBrick = /brick/.test(lower);
  const isStone = /stone/.test(lower);
  const isStucco = /stucco/.test(lower);
  const isSiding = /siding|icf|sip|exterior|garage/.test(lower);
  const isExterior = isBrick || isStone || isStucco || isSiding;

  let baseId = 'interior-4';
  if (isFoundation) baseId = 'foundation-8';
  else if (isBrick) baseId = 'brick-10';
  else if (isStone) baseId = 'stone-8';
  else if (isStucco) baseId = 'stucco-6';
  else if (isSiding) baseId = 'siding-6';
  else if (/6\b/.test(lower) || (rawThickness !== undefined && rawThickness >= 5.75)) baseId = 'interior-6';

  const base = wallTypes.find((w) => w.id === baseId);
  const baseThick = base ? wallTypeTotal(base) : 4.5;
  const targetThick = rawThickness !== undefined && rawThickness >= 0.5 ? rawThickness : baseThick;

  if (base && Math.abs(targetThick - baseThick) < 1e-6 &&
      (!layers || (layers.length === base.layers.length && layers.every((t, i) => Math.abs(t - base.layers[i].thickness) < 1e-6)))) {
    return {
      kind: isFoundation ? 'foundation' : undefined,
      typeId: base.id,
      thickness: baseThick,
    };
  }

  const key = `${name || baseId}:${targetThick}:${layers?.join(',')}`;
  let custom = customByKey.get(key);
  if (!custom) {
    const id = `chief-wt-${customByKey.size + 1}`;
    const mat = isFoundation ? 'concrete' : isBrick ? 'brick-red' : isStone ? 'stone-ledgestone' : isStucco ? 'stucco-white' : isSiding ? 'siding-lap-gray' : 'drywall';
    const use: WallType['use'] = isFoundation ? 'foundation' : isExterior ? 'exterior' : 'interior';
    custom = makeCustomWallType(id, name || `Wall ${round3(targetThick)}"`, targetThick, use, mat);
    if (layers?.length && base) {
      // Chief often includes a thin wrap immediately outside the sheathing.
      const template = [...base.layers];
      const wrap = template.findIndex(l => l.material === 'osb');
      if (wrap >= 0 && layers.length === template.length + 1 && layers[wrap] <= 0.1) {
        template.splice(wrap, 0, { name: 'Housewrap', material: 'default', role: 'standard', thickness: layers[wrap] });
      }
      if (layers.length === template.length) {
        custom.layers = template.map((l, i) => ({ ...l, thickness: layers[i] }));
        custom.main = template.indexOf(base.layers[base.main]);
        const framing = custom.layers[custom.main];
        if (framing.role === 'framing' && framing.thickness !== base.layers[base.main].thickness) {
          framing.name = 'Framing';
          framing.stud = framing.thickness >= 7 ? '2x8' : framing.thickness >= 5 ? '2x6' : '2x4';
        }
      } else {
        custom.layers = layers.map((thickness, i) => ({ name: `Layer ${i + 1}`, thickness, material: 'default', role: 'standard' }));
        custom.main = layers.indexOf(Math.max(...layers));
      }
    }
    customByKey.set(key, custom);
    wallTypes.push(custom);
  }
  return {
    kind: isFoundation ? 'foundation' : undefined,
    typeId: custom.id,
    thickness: wallTypeTotal(custom),
  };
}

// ---------------------------------------------------------------------------
// Opening style mapping

function validStyle(kind: OpeningKind, style: string): string | undefined {
  const s = openingStyles.get(style);
  return s && s.kind === kind ? style : undefined;
}

function classifyOpening(op: ChiefOpening): { kind: OpeningKind; style?: string } {
  const text = op.labels.join(' ').toLowerCase();
  if (op.kind === 'door') {
    if (/\bdoorway\b|\bcased opening\b|\bpass.?through\b/.test(text)) {
      return { kind: 'opening', style: validStyle('opening', 'cased-opening') };
    }
    if (/garage/.test(text) || (op.width >= 96 && !/sliding|slider|patio|glass|french|bifold|bi-fold/.test(text))) {
      const id = op.width >= 144 ? 'door-garage-16' : 'door-garage-9';
      return { kind: 'door', style: validStyle('door', id) };
    }
    if (/pocket/.test(text)) return { kind: 'door', style: validStyle('door', 'door-pocket') };
    if (/bifold|bi-fold/.test(text)) {
      return { kind: 'door', style: validStyle('door', op.width >= 48 ? 'door-bifold-4' : 'door-bifold-2') };
    }
    if (/barn/.test(text)) return { kind: 'door', style: validStyle('door', 'door-barn') };
    if (/shower/.test(text)) return { kind: 'door', style: validStyle('door', 'door-shower') };
    if (/french/.test(text)) return { kind: 'door', style: validStyle('door', 'door-double') };
    if (/sliding|slider|patio/.test(text)) {
      return { kind: 'door', style: validStyle('door', op.width >= 96 ? 'door-sliding-3' : 'door-sliding-2') };
    }
    if (/bypass/.test(text)) return { kind: 'door', style: validStyle('door', 'door-bypass') };
    if (op.width >= 54 && /glass/.test(text)) {
      return { kind: 'door', style: validStyle('door', 'door-double') };
    }
    if (op.width >= 54) {
      return { kind: 'door', style: validStyle('door', 'door-double-panel') ?? validStyle('door', 'hinged') };
    }
    if (/glass/.test(text)) {
      return { kind: 'door', style: validStyle('door', 'door-full-lite') ?? validStyle('door', 'hinged') };
    }
    return { kind: 'door', style: validStyle('door', 'hinged') };
  }

  // Windows (including mulled window units)
  if (/bay/.test(text)) return { kind: 'window', style: validStyle('window', 'window-bay') };
  if (/bow/.test(text)) return { kind: 'window', style: validStyle('window', 'window-bow') };
  if (/awning/.test(text)) return { kind: 'window', style: validStyle('window', 'window-awning') };
  if (/hopper/.test(text)) return { kind: 'window', style: validStyle('window', 'window-hopper') };
  if (/sliding|slider|glider/.test(text)) {
    return { kind: 'window', style: validStyle('window', op.mulledCount >= 3 ? 'window-sliding-3' : 'window-sliding-2') };
  }
  if (/fixed|picture/.test(text)) return { kind: 'window', style: validStyle('window', 'window-fixed') };
  if (op.mulledCount >= 3) return { kind: 'window', style: validStyle('window', 'window-casement-triple') ?? validStyle('window', 'double-hung') };
  if (op.mulledCount === 2) return { kind: 'window', style: validStyle('window', 'window-casement-double') ?? validStyle('window', 'double-hung') };
  if (/casement/.test(text)) return { kind: 'window', style: validStyle('window', 'window-casement') };
  return { kind: 'window', style: validStyle('window', 'double-hung') };
}

// ---------------------------------------------------------------------------
// Catalog mapping for cabinets, fixtures, furniture, and electrical

function pickCatalog(candidates: string[], fallback = 'shape-box'): string {
  for (const id of candidates) {
    if (catalog.get(id)) return id;
  }
  return catalog.get(fallback) ? fallback : candidates[0] ?? 'shape-box';
}

function classifyCabinet(c: ChiefBoxObject): { catalogId: string; label?: string } {
  const text = c.labels.join(' ').toLowerCase();
  const elev = Math.max(0, c.top - c.height);

  // Wall (upper) cabinets
  if (elev >= 36) {
    if (/microwave/.test(text)) return { catalogId: pickCatalog(['cab-wall-microwave', 'cab-wall']) };
    if (/corner/.test(text)) return { catalogId: pickCatalog(['cab-wall-corner', 'cab-wall']) };
    if (/glass/.test(text)) return { catalogId: pickCatalog(['cab-wall-glass', 'cab-wall']) };
    if (/open|shelf/.test(text)) return { catalogId: pickCatalog(['cab-wall-open', 'cab-wall']) };
    return { catalogId: pickCatalog(['cab-wall']) };
  }

  // Full-height / tall cabinets
  if (c.height >= 60) {
    if (/oven/.test(text)) return { catalogId: pickCatalog(['cab-oven', 'cab-pantry']) };
    if (/fridge|refrigerator/.test(text)) return { catalogId: pickCatalog(['cab-fridge', 'cab-pantry']) };
    if (/linen/.test(text)) return { catalogId: pickCatalog(['cab-linen', 'cab-pantry']) };
    return { catalogId: pickCatalog(['cab-pantry']) };
  }

  // Bathroom vanities
  if (/vanity|bathroom sink|oval sink|bathroom fixture/.test(text)) {
    const id = c.width >= 54 ? 'cab-vanity-double' : 'cab-vanity';
    return { catalogId: pickCatalog([id, 'cab-vanity', 'cab-base']) };
  }

  if (/island/.test(text) || (c.depth >= 30 && c.width >= 48)) {
    return { catalogId: pickCatalog(['cab-island', 'cab-base']) };
  }
  if (/sink/.test(text)) return { catalogId: pickCatalog(['cab-sink-base', 'cab-base']) };
  if (/corner/.test(text)) return { catalogId: pickCatalog(['cab-corner-base', 'cab-base']) };
  if (/drawer/.test(text)) return { catalogId: pickCatalog(['cab-drawer-base', 'cab-base']) };
  if (/filler/.test(text)) return { catalogId: pickCatalog(['cab-filler-base', 'cab-base']) };
  return { catalogId: pickCatalog(['cab-base']) };
}

const FIXTURE_RULES: [RegExp, string[]][] = [
  [/floor register/, ['mep-floor-register']],
  [/tub.shower/, ['fx-tub-alcove-60x30', 'fx-tub-alcove-60x32']],
  [/fireplace|mantel|hearth/, ['fx-fireplace-zero-clearance', 'fx-fireplace-masonry']],
  [/wood stove/, ['fx-wood-stove', 'fx-fireplace-masonry']],
  [/refrigerator|fridge/, ['fx-fridge-french-36', 'fx-fridge-side-36', 'fx-fridge-top-30']],
  [/wine|beverage/, ['fx-wine-cooler-24', 'fx-beverage-center-24']],
  [/dishwasher/, ['fx-dishwasher-24']],
  [/microwave/, ['fx-microwave-otr-30']],
  [/range hood|vent hood|hood/, ['fx-hood-wall-36', 'fx-hood-wall-30']],
  [/cooktop/, ['fx-cooktop-gas-36', 'fx-cooktop-gas-30']],
  [/wall oven|double oven/, ['fx-wall-oven-double-30', 'fx-wall-oven-single-30']],
  [/range|stove|oven/, ['fx-range-gas-36', 'fx-range-gas-30', 'fx-range-electric-30']],
  [/washer.*dryer|stacked/, ['fx-washer-dryer-stacked-27']],
  [/washer|washing/, ['fx-washer-front-27', 'fx-washer-top-27']],
  [/dryer/, ['fx-dryer-front-27', 'fx-dryer-console-27']],
  [/laundry sink|utility sink/, ['fx-laundry-sink-25', 'fx-sink-utility-24']],
  [/farmhouse|apron.*sink/, ['fx-sink-farmhouse-33']],
  [/pedestal.*sink/, ['fx-sink-pedestal']],
  [/toilet|water closet|\bwc\b/, ['fx-toilet-elongated', 'fx-toilet-round']],
  [/bidet/, ['fx-bidet']],
  [/bathtub|garden tub|slipper|clawfoot|freestanding.*tub|soaking|\btub\b/, ['fx-tub-freestanding-66', 'fx-tub-alcove-60x32', 'fx-tub-drop-in-72']],
  [/shower/, ['fx-shower-walk-in-60x36', 'fx-shower-48x36', 'fx-shower-36x36']],
  [/sink|lavatory/, ['fx-sink-undermount-bath', 'fx-sink-drop-in-oval']],
  [/sectional/, ['furn-sectional', 'furn-sofa']],
  [/loveseat/, ['furn-loveseat', 'furn-sofa']],
  [/sofa|couch/, ['furn-sofa']],
  [/recliner/, ['furn-recliner', 'furn-armchair']],
  [/office chair|desk chair|swivel/, ['furn-office-chair']],
  [/bar stool|counter stool|stool/, ['furn-counter-stool', 'furn-bar-stool']],
  [/armchair|chair/, ['furn-armchair']],
  [/ottoman/, ['furn-ottoman']],
  [/king.*bed|queen.*bed|\bbed\b|mattress/, ['furn-bed-queen', 'furn-bed-king', 'furn-sofa']],
  [/l-desk|l shaped desk|corner desk/, ['furn-l-desk', 'furn-desk']],
  [/desk/, ['furn-desk']],
  [/coffee table/, ['furn-coffee-table']],
  [/end table|side table|nightstand/, ['furn-end-table']],
  [/dining.*table|table/, ['furn-dining-table', 'furn-console-table', 'furn-coffee-table']],
  [/bookcase|bookshelf/, ['furn-bookcase', 'furn-bookshelf']],
  [/filing|file cabinet/, ['furn-filing-cabinet']],
  [/shelf|shelving|closet rod|rack/, ['furn-shelving-unit', 'furn-closet-shelf-rod']],
  [/workbench/, ['furn-workbench']],
  [/\btv\b|television|monitor/, ['furn-tv-65']],
  [/media|credenza|buffet|console/, ['furn-media-console', 'furn-buffet']],
  [/piano/, ['furn-piano']],
  [/mirror/, ['furn-wall-mirror']],
  [/rug|carpet/, ['furn-rug-5x8', 'furn-rug-round']],
  [/grill|bbq/, ['furn-grill']],
  [/hot tub|spa/, ['furn-hot-tub']],
  [/plant|tree|ficus/, ['furn-plant-ficus']],
];

function classifyFixture(f: ChiefBoxObject): { catalogId: string; label?: string } {
  const text = f.labels.join(' ').toLowerCase();
  const displayLabel = f.labels.find((s) => s.length >= 3 && !/^\d/.test(s) && !/%/.test(s));
  for (const [re, ids] of FIXTURE_RULES) {
    if (re.test(text)) {
      return { catalogId: pickCatalog(ids), label: displayLabel };
    }
  }
  return { catalogId: 'shape-box', label: displayLabel };
}

const ELECTRICAL_RULES: [RegExp, string[]][] = [
  [/ceiling fan/, ['el-fan-light']],
  [/bath.*fan|exhaust/, ['el-bath-fan']],
  [/fan/, ['el-fan-light']],
  [/recessed|can light|down light/, ['el-light-recessed-6', 'el-light-recessed-4']],
  [/chandelier/, ['el-light-chandelier']],
  [/pendant/, ['el-light-pendant']],
  [/sconce/, ['el-light-sconce']],
  [/vanity/, ['el-light-vanity']],
  [/track/, ['el-light-track']],
  [/flood|exterior/, ['el-light-flood', 'el-light-lantern']],
  [/smoke/, ['el-smoke']],
  [/thermostat/, ['el-thermostat']],
  [/gfci|gfi/, ['el-outlet-gfci']],
  [/220v|range|dryer/, ['el-outlet-dryer', 'el-outlet-range']],
  [/duplex|outlet|receptacle/, ['el-outlet-duplex']],
  [/dimmer/, ['el-switch-dimmer']],
  [/3-way|3 way|three way/, ['el-switch-3way']],
  [/switch/, ['el-switch']],
];

function classifyElectrical(e: ChiefElectrical): string {
  const text = e.labels.join(' ').toLowerCase();
  for (const [re, ids] of ELECTRICAL_RULES) {
    if (re.test(text)) return pickCatalog(ids);
  }
  return pickCatalog(['el-light-flush', 'el-light-recessed-6']);
}

// ---------------------------------------------------------------------------
// Room type guessing

const ROOM_GUESS: [RegExp, string][] = [
  [/kitchen/, 'kitchen'],
  [/pantry/, 'pantry'],
  [/dining/, 'dining'],
  [/nook|breakfast/, 'nook'],
  [/master|primary|bedroom|\bbed\b|\bbr\b/, 'bedroom'],
  [/bath|powder|toilet|\bwc\b|shower/, 'bath'],
  [/closet|wardrobe|wic/, 'closet'],
  [/laundry|utility/, 'laundry'],
  [/mud\s*room|mudroom/, 'mudroom'],
  [/garage|carport/, 'garage'],
  [/study/, 'study'],
  [/office/, 'office'],
  [/family/, 'family'],
  [/great/, 'great-room'],
  [/living/, 'living'],
  [/foyer|entry|vestibule/, 'entry'],
  [/hall|corridor/, 'hall'],
  [/porch/, 'porch'],
  [/patio/, 'patio'],
  [/deck/, 'deck'],
  [/basement|cellar/, 'basement'],
  [/attic/, 'attic'],
  [/bonus/, 'bonus'],
  [/media|theater/, 'media'],
  [/gym|exercise/, 'gym'],
  [/den/, 'den'],
  [/storage|mech/, 'storage'],
];

function guessRoomType(name: string): string | undefined {
  const n = name.trim().toLowerCase();
  if (!n) return undefined;
  for (const rt of roomTypes.all()) {
    if (rt.label.toLowerCase() === n || rt.id.toLowerCase() === n) return rt.id;
  }
  for (const [re, id] of ROOM_GUESS) {
    if (re.test(n) && roomTypes.get(id)) return id;
  }
  return undefined;
}

// ---------------------------------------------------------------------------
// At a junction of different wall types Chief can stop one centerline short
// of the next one. Only extend along the original axis, within the joint.
function healWallEndpoints(walls: { a: Vec2; b: Vec2; map: WallMapping }[]): void {
  for (const w of walls) {
    for (const p of [w.a, w.b]) {
      let best: { wall: typeof w; end: 'a' | 'b'; gap: number } | undefined;
      for (const other of walls) {
        if (other === w) continue;
        const { d } = closestOnSegment(p, other.a, other.b);
        if (d < 0.001) { best = undefined; break; }
        if (d > Math.max(w.map.thickness, other.map.thickness) / 2 + 0.001 || (best && d >= best.gap)) continue;
        const axis = norm(sub(other.b, other.a));
        if (Math.abs(dot(norm(sub(w.b, w.a)), axis)) > 0.9999) continue;
        const delta = sub(p, other.a);
        if (Math.abs(delta.x * axis.y - delta.y * axis.x) > 0.001) continue;
        best = { wall: other, end: dot(delta, axis) < 0 ? 'a' : 'b', gap: d };
      }
      if (best) best.wall[best.end] = { ...p };
    }
  }
}

// ---------------------------------------------------------------------------
// Main converter

const RECORD_NAMES: Record<number, string> = {
  6: 'Walls', 9: 'Doors', 10: 'Windows', 15: 'Cabinets', 21: 'Electrical', 24: 'Dimensions',
  31: 'Lines', 33: 'Boxes', 38: 'Page boundaries', 46: 'Stair flights', 47: 'Landings', 48: 'Leaders',
  50: 'Roof planes', 52: 'CAD outlines', 55: 'Mulled units',
  67: 'Markers', 75: 'Pictures', 79: 'Sheet details', 93: 'Moldings', 123: 'Fixtures', 320: 'Rich text',
};

export function importChiefPlan(input: ArrayBuffer | Uint8Array): ChiefImportResult {
  const parsed: ParsedChiefPlan = parseChiefPlan(input);
  const warnings: string[] = [];

  if (parsed.isLayout) {
    throw new Error('This is a Chief Architect .layout sheet file, not a .plan floor plan. Open the .plan file instead.');
  }

  // Keep non-empty floors (ignore Chief's empty placeholder Attic floor when it has nothing on it)
  const nonEmptyFloors = parsed.floors.filter(
    (f) => f.walls.length || f.cabinets.length || f.fixtures.length || f.electrical.length ||
      f.dimensions.length || f.lines.length || f.notes.length || f.labels.length || f.roofs.length || f.stairs.length,
  );
  if (!parsed.floors.length) throw new Error('No readable floors found. The plan may be damaged or use an unsupported version.');
  const activeFloors = nonEmptyFloors.length ? nonEmptyFloors : parsed.floors.slice(0, 1);
  if (activeFloors.reduce((n, f) => n + f.walls.length, 0) > 5000) {
    throw new Error('This plan exceeds the import limit of 5,000 walls.');
  }

  const plan: PlanData = emptyPlan();
  // A roof is imported or reconstructed once. Keep edits on later loads.
  plan.foundation = foundationOf(plan);
  plan.settings.autoRoof = false;
  const base = activeFloors.find(f => f.baseMolding)?.baseMolding;
  if (base) {
    plan.settings.moldings = {
      ...MOLDING_DEFAULTS, baseProfile: 'base-flat', baseHeight: base.height, baseWidth: base.width,
      chairRailIn: 'none', crownIn: 'none',
    };
    if (activeFloors.some(f => f.baseMolding && (f.baseMolding.width !== base.width || f.baseMolding.height !== base.height))) {
      warnings.push('Base molding sizes vary by floor. The first size is used as the plan default.');
    }
  }

  const wallTypes = defaultWallTypes();
  const customWallTypes = new Map<string, WallType>();

  // Shift coordinates only if extremely far from origin (same rule as IFC import)
  let shift: Vec2 = { x: 0, y: 0 };
  const allPts: Vec2[] = [];
  for (const fl of activeFloors) {
    for (const roof of fl.roofs) for (const pt of roof.outline) allPts.push(toPlanPt(pt.x, pt.y));
    for (const stair of fl.stairs) {
      const pt = stair.kind === 'landing' ? stair.center : stair.axis.start;
      allPts.push(toPlanPt(pt.x, pt.y));
    }
    for (const w of fl.walls) {
      allPts.push(toPlanPt(w.x1, w.y1), toPlanPt(w.x2, w.y2));
    }
  }
  if (allPts.length) {
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (const p of allPts) {
      if (p.x < minX) minX = p.x;
      if (p.x > maxX) maxX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.y > maxY) maxY = p.y;
    }
    const cx = (minX + maxX) / 2;
    const cy = (minY + maxY) / 2;
    if (Math.abs(cx) > 12000 || Math.abs(cy) > 12000) {
      shift = { x: Math.round(minX / 12) * 12, y: Math.round(minY / 12) * 12 };
      warnings.push('The plan was far from the origin and has been centered near (0, 0).');
    }
  }
  const sh = (p: Vec2): Vec2 => ({ x: p.x - shift.x, y: p.y - shift.y });
  const point = (p: Vec2): Vec2 => sh(toPlanPt(p.x, p.y));

  // Build levels
  const levels: Level[] = [];
  const floor0MostlyFoundation = activeFloors.length >= 2 && (
    ((activeFloors[0].elevation ?? 0) < 0 && activeFloors[1].elevation === 0) ||
    activeFloors[0].walls.length > 0 &&
    activeFloors[0].walls.filter((w) => /stem wall|foundation|concrete|cmu/i.test(w.wallTypeName ?? '')).length > activeFloors[0].walls.length * 0.5);

  activeFloors.forEach((fl, i) => {
    const isBasement = floor0MostlyFoundation && i === 0;
    const floorNum = floor0MostlyFoundation ? i : i + 1;
    const ceiling = fl.ceilingHeight ?? 108;
    const below = activeFloors[i - 1];
    const gap = fl.elevation !== undefined && below?.elevation !== undefined
      ? fl.elevation - below.elevation - levels[i - 1].height : 12;
    levels.push({
      id: `L${i + 1}`,
      name: isBasement ? 'Basement' : `Floor ${floorNum}`,
      height: ceiling,
      floorThickness: gap > 0 && gap <= 100 ? gap : 12,
      kind: isBasement ? 'basement' : 'floor',
      elevation: 0,
    });
  });
  restackLevels(levels);
  plan.levels = levels;
  const firstFloor = levels.find((l) => l.kind === 'floor');
  if (firstFloor) plan.settings.ceilingHeight = firstFloor.height;

  // Counters
  let wallCount = 0;
  let doorCount = 0;
  let windowCount = 0;
  let openingCount = 0;
  let cabinetCount = 0;
  let fixtureCount = 0;
  let electricalCount = 0;
  const typeCounts = new Map<string, number>();
  let missingTypes = 0;
  let openingTotal = 0;

  // Convert each floor
  activeFloors.forEach((fl, fi) => {
    const level = levels[fi];
    const levelId = level.id;

    // 1. Walls
    const prepared = fl.walls.map((w) => ({
      src: w,
      a: sh(toPlanPt(w.x1, w.y1)),
      b: sh(toPlanPt(w.x2, w.y2)),
      map: mapWallType(w.wallTypeName, w.thickness, w.layers, wallTypes, customWallTypes),
    }));
    healWallEndpoints(prepared);

    for (const pw of prepared) {
      openingTotal += pw.src.openings.length;
      if (dist(pw.a, pw.b) < 1) continue;
      if (!pw.src.wallTypeName) missingTypes++;
      if (pw.map.typeId) typeCounts.set(pw.map.typeId, (typeCounts.get(pw.map.typeId) ?? 0) + 1);

      const extra: Partial<Wall> = {};
      if (pw.map.kind) extra.kind = pw.map.kind;
      if (pw.map.typeId) extra.typeId = pw.map.typeId;

      const pieces = addWallPieces(plan, levelId, pw.a, pw.b, pw.map.thickness, level.height, extra, { merge: false });
      if (pieces.length) wallCount++;
    }

    // 2. A later crossing may have split an earlier wall. Locate its final
    // piece using the original centerline and Chief's unmodified offset.
    const candidates = plan.walls.filter(w => w.levelId === levelId && w.kind !== 'divider');
    for (const src of fl.walls) {
      const wallDir = toPlanPt(src.dx, src.dy);
      for (const op of src.openings) {
        const center = sh(toPlanPt(src.x1 + src.dx * op.offset, src.y1 + src.dy * op.offset));
        let best: { w: Wall; d: number; s: number } | null = null;
        for (const w of candidates) {
          const u = norm(sub(w.b, w.a));
          if (Math.abs(dot(wallDir, u)) < 0.9999) continue;
          const cs = closestOnSegment(center, w.a, w.b);
          if (cs.d > 0.01) continue;
          if (!best || cs.d < best.d) {
            best = { w, d: cs.d, s: dot(sub(cs.point, w.a), u) };
          }
        }
        if (!best) continue;

        const { kind, style } = classifyOpening(op);
        const sillRaw = op.top - op.height;
        const sill = kind === 'window' ? Math.max(0, round3(sillRaw)) : Math.abs(sillRaw) < 3 ? 0 : Math.max(0, round3(sillRaw));
        const opening: Opening = {
          id: `o${plan.openings.length + 1}`,
          wallId: best.w.id,
          kind,
          offset: round3(best.s),
          width: round3(op.width),
          height: round3(op.height),
          sill,
        };
        if (style) opening.style = style;
        if (kind === 'door' && op.hingeAtB !== undefined) {
          const reversed = dot(sub(best.w.b, best.w.a), wallDir) < 0;
          opening.hingeAtB = op.hingeAtB !== reversed;
          opening.swingRight = op.swingRight !== reversed;
          opening.openAngle = op.openAngle;
          opening.openPct = op.openPct;
        }
        plan.openings.push(opening);
        if (kind === 'door') doorCount++;
        else if (kind === 'window') windowCount++;
        else openingCount++;
      }
    }

    // 3. Cabinets
    for (const c of fl.cabinets) {
      const cx = c.x + c.dirX * (c.depth / 2);
      const cy = c.y + c.dirY * (c.depth / 2);
      const pos = sh(toPlanPt(cx, cy));
      const rot = round3(Math.atan2(-c.dirX, -c.dirY));
      const { catalogId, label } = classifyCabinet(c);
      const obj: PlacedObject = {
        id: `obj${plan.objects.length + 1}`,
        levelId,
        catalogId,
        x: pos.x,
        y: pos.y,
        rotation: rot,
        width: round3(c.width),
        depth: round3(c.depth),
        height: round3(c.height),
        elevation: round3(Math.max(0, c.top - c.height)),
      };
      if (label) obj.label = label;
      plan.objects.push(obj);
      cabinetCount++;
    }

    // 4. Fixtures, appliances, and furniture
    for (const f of fl.fixtures) {
      const cx = f.x + f.dirX * (f.depth / 2);
      const cy = f.y + f.dirY * (f.depth / 2);
      const pos = sh(toPlanPt(cx, cy));
      const rot = round3(Math.atan2(-f.dirX, -f.dirY));
      const { catalogId, label } = classifyFixture(f);
      const obj: PlacedObject = {
        id: `obj${plan.objects.length + 1}`,
        levelId,
        catalogId,
        x: pos.x,
        y: pos.y,
        rotation: rot,
        width: round3(f.width),
        depth: round3(f.depth),
        height: round3(f.height),
        elevation: round3(Math.max(0, f.top - f.height)),
      };
      if (label) obj.label = label;
      plan.objects.push(obj);
      fixtureCount++;
    }

    // 5. Electrical devices
    for (const e of fl.electrical) {
      const pos = sh(toPlanPt(e.x, e.y));
      const catalogId = classifyElectrical(e);
      const item = catalog.get(catalogId);
      const isCeiling = /fan|light|smoke/.test(catalogId);
      const obj: PlacedObject = {
        id: `obj${plan.objects.length + 1}`,
        levelId,
        catalogId,
        x: pos.x,
        y: pos.y,
        rotation: 0,
        width: item?.width ?? 12,
        depth: item?.depth ?? 12,
        height: item?.height ?? 6,
        elevation: isCeiling ? Math.max(0, level.height - (item?.height ?? 6)) : 16,
      };
      plan.objects.push(obj);
      electricalCount++;
    }

    // 6. Keep each measurement chain editable, including intermediate points.
    for (const dim of fl.dimensions) {
      const pts = dim.points.map(point);
      const dimensions = plan.dimensions ??= [];
      dimensions.push({
        id: `dim${dimensions.length + 1}`, levelId, kind: 'linear', tool: 'manual',
        dir: Math.atan2(-dim.direction.y, dim.direction.x), offset: dim.offset,
        a: pts[0], b: pts[pts.length - 1], mid: pts.slice(1, -1),
      });
    }
    for (const line of fl.lines) {
      const shapes = plan.cadShapes ??= [];
      const pts = line.points.map(point);
      let imageId: string | undefined;
      if (line.picture) {
        let content = '';
        for (let i = 0; i < line.picture.length; i += 8192) content += String.fromCharCode(...line.picture.subarray(i, i + 8192));
        imageId = `chief-image-${plan.textures.length + 1}`;
        plan.textures.push({ id: imageId, name: `Imported picture ${plan.textures.length + 1}`,
          dataUrl: 'data:image/jpeg;base64,' + btoa(content), width: dist(pts[0], pts[1]), height: dist(pts[0], pts[3]) });
      }
      shapes.push({
        id: `cad${shapes.length + 1}`, levelId, kind: pts.length === 1 ? 'point' : pts.length === 2 ? 'line' : 'polyline',
        pts, closed: line.closed, arrowEnd: line.arrow ? 'arrow' : undefined, imageId, box: imageId ? true : undefined,
      });
    }
  });

  // Set default wall thicknesses & library
  const common = (use: WallType['use']) => wallTypes.filter(t => t.use === use && typeCounts.has(t.id))
    .sort((a, b) => typeCounts.get(b.id)! - typeCounts.get(a.id)!)[0];
  const ext = common('exterior'), int = common('interior');
  if (ext) {
    plan.settings.exteriorWallType = ext.id;
    plan.settings.exteriorWallThickness = wallTypeTotal(ext);
  }
  if (int) {
    plan.settings.interiorWallType = int.id;
    plan.settings.interiorWallThickness = wallTypeTotal(int);
  }
  plan.wallTypes = wallTypes;

  // Detect rooms and attach RoomTags from Chief room names & room text labels
  const probe = new PlanStore();
  probe.load(plan);
  // The model fits openings to each wall and its junctions when loading.
  // Report those adjustments, including any caused by a lower ceiling.
  let fitted = 0;
  for (const o of plan.openings) {
    const fit = probe.opening(o.id);
    if (!fit) continue;
    if (Math.abs(fit.width - o.width) > 0.001 || Math.abs(fit.height - o.height) > 0.001 ||
        Math.abs(fit.offset - o.offset) > 0.001 || Math.abs(fit.sill - o.sill) > 0.001) {
      fitted++;
      Object.assign(o, { width: fit.width, height: fit.height, offset: fit.offset, sill: fit.sill });
    }
  }
  if (fitted) warnings.push(`${fitted} ${fitted === 1 ? 'opening was' : 'openings were'} adjusted to fit the imported walls. Check door and window sizes and positions.`);
  let roomCount = 0;
  activeFloors.forEach((fl, fi) => {
    const levelId = levels[fi].id;
    const detected = probe.rooms(levelId);
    const addNote = (text: string, at: Vec2, height?: number) => {
      const notes = plan.annotations ??= [];
      const rows = text.split('\n').length;
      const size = height ? Math.max(1, Math.min(48, height / (1.5 * rows))) : 8;
      notes.push({
        id: `note${notes.length + 1}`, levelId, kind: 'text', text, size, align: 'center',
        at: { x: at.x, y: at.y - (height ?? size * rows) / 2 },
      });
    };
    for (const note of fl.notes) addNote(note.text, point(note), note.height);

    // Collect candidate labels: explicit Chief rooms first, then room text labels (type 25)
    const candidates: { name: string; at: Vec2; type?: string; priority: number }[] = [];
    for (const r of fl.rooms) {
      if (r.name && Number.isFinite(r.x) && Number.isFinite(r.y)) {
        candidates.push({ name: r.name, at: sh(toPlanPt(r.x, r.y)), type: guessRoomType(r.name), priority: 2 });
      }
    }
    for (const lbl of fl.labels) {
      const type = guessRoomType(lbl.text);
      candidates.push({ name: lbl.text, at: point(lbl), type, priority: type ? 1 : 0 });
    }
    candidates.sort((a, b) => b.priority - a.priority);

    const assignedRoom = new Map<number, RoomTag>();
    for (const cand of candidates) {
      const idx = detected.findIndex(rm => pointInPolygon(cand.at, rm.inner));
      const existing = assignedRoom.get(idx);
      if (existing?.name === cand.name) {
        // Chief's visible room label may have been moved from the room center.
        if (cand.priority < 2) existing.at = cand.at;
        continue;
      }
      if (idx < 0 || existing || (!cand.priority && cand.name.length > 22)) {
        addNote(cand.name, cand.at);
        continue;
      }
      const tag: RoomTag = {
        id: `r${plan.roomTags.length + 1}`,
        levelId,
        at: cand.at,
        name: cand.name,
      };
      if (cand.type) tag.type = cand.type;
      assignedRoom.set(idx, tag);
      plan.roomTags.push(tag);
      roomCount++;
    }
  });

  // Apply room type finishes (same as IFC import)
  for (const tag of plan.roomTags) {
    if (!tag.type) continue;
    try {
      roomTypes.get(tag.type)?.apply?.(plan, tag.id);
    } catch (err) {
      console.error(err);
    }
  }

  const skipped: ChiefImportSkip[] = [];
  const lostWalls = activeFloors.reduce((n, f) => n + f.walls.length, 0) - wallCount;
  if (lostWalls) skipped.push({ type: 'Walls', count: lostWalls, reason: 'Short or overlapping walls.' });
  if (openingTotal > plan.openings.length) skipped.push({
    type: 'Openings', count: openingTotal - plan.openings.length, reason: 'No matching wall at the original position.',
  });
  if (missingTypes) warnings.push(`Used a default wall type for ${missingTypes} walls with unknown construction.`);
  let other = 0;
  for (const [typeStr, count] of Object.entries(parsed.unhandledCounts)) {
    const type = RECORD_NAMES[Number(typeStr)];
    if (type) skipped.push({ type, count, reason: 'Unsupported record format.' });
    else other += count;
  }
  if (other) skipped.push({ type: 'Other records', count: other, reason: 'Unrecognized drawing data or settings.' });
  const structures = importStructures(plan, probe, parsed, activeFloors, point, warnings);
  warnings.push('Check styles, materials, door swings and dimensions against the original. Terrain is not imported.');

  return {
    plan,
    summary: {
      ...structures,
      version: parsed.version,
      product: parsed.product ?? `Chief Architect (format v${parsed.version})`,
      build: parsed.build ?? '',
      levels: levels.length,
      walls: wallCount,
      wallTypes: customWallTypes.size,
      doors: doorCount,
      windows: windowCount,
      openings: openingCount,
      rooms: roomCount,
      cabinets: cabinetCount,
      fixtures: fixtureCount,
      electrical: electricalCount,
      dimensions: plan.dimensions?.length ?? 0,
      notes: plan.annotations?.length ?? 0,
      lines: plan.cadShapes?.length ?? 0,
      skipped,
      warnings,
    },
  };
}
