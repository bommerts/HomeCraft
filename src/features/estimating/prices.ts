// The built-in price list (2026 US national averages, material and labor per
// unit) and price resolution for materials-list codes: the plan's own prices
// (plan.costs, by exact code or code prefix) win, then the price an estimator
// supplied with its line, then the built-in list (exact code, longest code
// prefix, then the most specific keyword match on the code and description,
// always in the line's unit). Pure functions, no DOM.

import type { EstimateUnit } from '../../core/registry';
import type { CostEntry } from './types';

export interface PriceEntry {
  /** Exact code or code prefix (a prefix matches up to a separator: / - _ : .). */
  code: string;
  description: string;
  unit: EstimateUnit;
  /** Material cost per unit, dollars. */
  unitCost: number;
  /** Labor cost per unit, dollars. */
  labor: number;
  /** Default waste percent added as Extra. */
  waste?: number;
  /** Matches any code/description whose words include all of these. */
  keywords?: string[];
}

const P = (
  code: string,
  description: string,
  unit: EstimateUnit,
  unitCost: number,
  labor: number,
  extra: { waste?: number; keywords?: string[] } = {},
): PriceEntry => ({ code, description, unit, unitCost, labor, ...extra });

/**
 * Built-in prices. Codes in the first block are the ones this feature's own
 * estimators produce; the rest are keyword fallbacks for common items other
 * estimators report without a price.
 */
export const DEFAULT_PRICES: PriceEntry[] = [
  // Flooring (installed over a prepared subfloor)
  P('flooring/floor-oak', 'Oak hardwood flooring', 'sf', 6.75, 4.75),
  P('flooring/floor-maple', 'Maple hardwood flooring', 'sf', 7.25, 4.75),
  P('flooring/floor-walnut', 'Walnut hardwood flooring', 'sf', 11.5, 5.25),
  P('flooring/floor-hickory', 'Hickory hardwood flooring', 'sf', 7.5, 4.75),
  P('flooring/floor-gray-wash', 'Gray-wash engineered wood flooring', 'sf', 6.25, 4.75),
  P('flooring/floor-herringbone', 'Herringbone wood flooring', 'sf', 10.5, 8.5),
  P('flooring/floor-', 'Hardwood flooring', 'sf', 7, 4.75),
  P('flooring/wood-', 'Wood flooring', 'sf', 7, 4.75),
  P('flooring/tile-marble', 'Marble tile flooring', 'sf', 15, 10),
  P('flooring/tile-slate', 'Slate tile flooring', 'sf', 8.5, 9),
  P('flooring/tile-terracotta', 'Terracotta tile flooring', 'sf', 6, 8.5),
  P('flooring/tile-', 'Porcelain / ceramic tile flooring (with setting materials)', 'sf', 4.75, 8),
  P('flooring/stone-', 'Natural stone flooring', 'sf', 13, 10),
  P('flooring/carpet-', 'Carpet with pad', 'sf', 3.5, 1.25),
  P('flooring/vinyl-', 'Luxury vinyl plank flooring', 'sf', 3.75, 2.25),
  P('flooring/laminate-', 'Laminate flooring', 'sf', 2.85, 2.25),
  P('flooring/decking-', 'Decking surface', 'sf', 6.5, 5),
  P('flooring/', 'Floor finish', 'sf', 5, 3.5),
  // Paint (labor per gallon ≈ $0.95/sf of wall for two coats)
  P('paint/interior/', 'Interior latex paint, eggshell', 'gal', 52, 165),
  P('paint/ceiling/', 'Interior flat ceiling paint', 'gal', 40, 190),
  P('paint/exterior/', 'Exterior acrylic paint, satin', 'gal', 68, 215),
  P('primer/interior', 'PVA drywall primer', 'gal', 24, 95),
  P('primer/', 'Primer', 'gal', 30, 110),
  // Ceilings
  P('drywall/ceiling', '1/2" ceiling drywall, hung, taped and finished', 'sf', 0.65, 2.15, { waste: 10 }),
  P('ceiling-finish/wood-', 'Wood plank ceiling', 'sf', 6.5, 4.75, { waste: 10 }),
  P('ceiling-finish/', 'Ceiling finish', 'sf', 4.5, 3.5, { waste: 10 }),

  // ---- Keyword fallbacks for other estimators' lines -----------------------
  // Framing lumber
  P('stud-2x4', '2x4 stud, 8\'', 'ea', 4.35, 3.5, { keywords: ['2x4'] }),
  P('stud-2x6', '2x6 stud, 8\'', 'ea', 6.95, 4, { keywords: ['2x6'] }),
  P('lumber-2x4', '2x4 lumber', 'lf', 0.62, 0.55, { keywords: ['2x4'] }),
  P('lumber-2x6', '2x6 lumber', 'lf', 0.95, 0.6, { keywords: ['2x6'] }),
  P('lumber-2x8', '2x8 lumber', 'lf', 1.25, 0.7, { keywords: ['2x8'] }),
  P('lumber-2x10', '2x10 lumber', 'lf', 1.65, 0.8, { keywords: ['2x10'] }),
  P('lumber-2x12', '2x12 lumber', 'lf', 2.15, 0.9, { keywords: ['2x12'] }),
  P('lumber-2x8-ea', '2x8 lumber, 12\'', 'ea', 15, 8.5, { keywords: ['2x8'] }),
  P('lumber-2x10-ea', '2x10 lumber, 12\'', 'ea', 19.8, 9.5, { keywords: ['2x10'] }),
  P('lumber-2x12-ea', '2x12 lumber, 12\'', 'ea', 25.8, 10.5, { keywords: ['2x12'] }),
  P('lumber-bf', 'Framing lumber', 'bf', 1.05, 0.95, { keywords: ['lumber'] }),
  P('framing-bf', 'Framing lumber', 'bf', 1.05, 0.95, { keywords: ['framing'] }),
  P('lvl', 'LVL beam', 'lf', 9.5, 3, { keywords: ['lvl'] }),
  P('i-joist', 'I-joist', 'lf', 4.25, 1.75, { keywords: ['joist'] }),
  P('truss', 'Roof truss', 'ea', 195, 65, { keywords: ['truss'] }),
  P('treated-post', 'Pressure-treated post', 'ea', 28, 35, { keywords: ['post'] }),
  // Sheathing, wrap, insulation
  P('osb-sheet', '7/16" OSB sheet, 4x8', 'ea', 18.5, 14, { keywords: ['osb'] }),
  P('osb', 'OSB sheathing', 'sf', 0.58, 0.45, { keywords: ['osb'] }),
  P('plywood-sheet', '3/4" plywood sheet, 4x8', 'ea', 42, 15, { keywords: ['plywood'] }),
  P('plywood', 'Plywood sheathing', 'sf', 1.3, 0.47, { keywords: ['plywood'] }),
  P('subfloor', '3/4" T&G subfloor', 'sf', 1.2, 0.55, { keywords: ['subfloor'] }),
  P('subfloor-sheet', '3/4" T&G subfloor sheet, 4x8', 'ea', 38, 17, { keywords: ['subfloor'] }),
  P('sheathing', 'Wall sheathing', 'sf', 0.65, 0.45, { keywords: ['sheathing'] }),
  P('house-wrap', 'House wrap', 'sf', 0.22, 0.18, { keywords: ['wrap'] }),
  P('insulation-spray', 'Spray foam insulation', 'sf', 2.5, 1.2, { keywords: ['spray', 'foam'] }),
  P('insulation-blown', 'Blown insulation', 'sf', 0.85, 0.45, { keywords: ['blown'] }),
  P('insulation', 'Batt insulation', 'sf', 0.95, 0.55, { keywords: ['insulation'] }),
  P('vapor-barrier', 'Vapor barrier', 'sf', 0.12, 0.1, { keywords: ['vapor'] }),
  // Drywall
  P('drywall-sheet', '1/2" drywall sheet, 4x8', 'ea', 16.5, 52, { keywords: ['drywall'] }),
  P('drywall', '1/2" drywall, hung and finished', 'sf', 0.55, 1.95, { keywords: ['drywall'] }),
  P('gypsum', 'Gypsum board, hung and finished', 'sf', 0.55, 1.95, { keywords: ['gypsum'] }),
  // Roofing
  P('shingle', 'Architectural asphalt shingles', 'sq', 145, 225, { keywords: ['shingle'] }),
  P('shingle-sf', 'Architectural asphalt shingles', 'sf', 1.45, 2.25, { keywords: ['shingle'] }),
  P('underlayment', 'Synthetic roof underlayment', 'sq', 32, 18, { keywords: ['underlayment'] }),
  P('underlayment-sf', 'Synthetic roof underlayment', 'sf', 0.32, 0.18, { keywords: ['underlayment'] }),
  P('ice-water', 'Ice and water shield', 'sq', 120, 35, { keywords: ['ice', 'water'] }),
  P('drip-edge', 'Drip edge', 'lf', 1.35, 1.2, { keywords: ['drip'] }),
  P('ridge-cap', 'Ridge cap', 'lf', 3.25, 2.5, { keywords: ['ridge'] }),
  P('roof-metal', 'Standing-seam metal roofing', 'sf', 4.25, 3.75, { keywords: ['metal', 'roof'] }),
  P('roof-metal-sq', 'Standing-seam metal roofing', 'sq', 425, 375, { keywords: ['metal', 'roof'] }),
  P('roofing', 'Roofing', 'sq', 160, 240, { keywords: ['roofing'] }),
  P('gutter', 'Aluminum seamless gutter', 'lf', 6.5, 5.5, { keywords: ['gutter'] }),
  P('downspout', 'Downspout', 'lf', 5.25, 4.5, { keywords: ['downspout'] }),
  P('flashing', 'Flashing', 'lf', 2.75, 3, { keywords: ['flashing'] }),
  P('roof-vent', 'Roof vent', 'ea', 25, 45, { keywords: ['vent'] }),
  P('skylight', 'Skylight', 'ea', 650, 450, { keywords: ['skylight'] }),
  // Siding and exterior trim
  P('siding-vinyl', 'Vinyl siding', 'sf', 3.25, 3, { keywords: ['vinyl', 'siding'] }),
  P('siding-fiber-cement', 'Fiber cement siding', 'sf', 4.4, 4.5, { keywords: ['fiber', 'cement'] }),
  P('siding-shake', 'Cedar shake siding', 'sf', 7.5, 5.5, { keywords: ['shake'] }),
  P('siding', 'Lap siding', 'sf', 4, 4, { keywords: ['siding'] }),
  P('brick-veneer', 'Brick veneer', 'sf', 10.5, 12, { keywords: ['brick'] }),
  P('stone-veneer', 'Stone veneer', 'sf', 16, 16, { keywords: ['stone', 'veneer'] }),
  P('stucco', 'Stucco, 3-coat', 'sf', 4.5, 6.5, { keywords: ['stucco'] }),
  P('soffit', 'Vented soffit', 'lf', 7, 6, { keywords: ['soffit'] }),
  P('fascia', 'Fascia', 'lf', 4.5, 4, { keywords: ['fascia'] }),
  // Concrete and masonry
  P('concrete', 'Ready-mix concrete, 3000 psi', 'cy', 185, 95, { keywords: ['concrete'] }),
  P('slab', 'Concrete slab, 4"', 'sf', 3.25, 3.25, { keywords: ['slab'] }),
  P('footing', 'Concrete footing', 'cy', 185, 110, { keywords: ['footing'] }),
  P('rebar', '#4 rebar', 'lf', 0.95, 0.6, { keywords: ['rebar'] }),
  P('rebar-lb', 'Rebar', 'lb', 0.85, 0.55, { keywords: ['rebar'] }),
  P('gravel', 'Crushed gravel base', 'cy', 55, 35, { keywords: ['gravel'] }),
  P('anchor-bolt', 'Anchor bolt', 'ea', 2.75, 3, { keywords: ['anchor'] }),
  P('block', 'Concrete block (CMU)', 'ea', 2.85, 4.5, { keywords: ['block'] }),
  // Doors and windows
  P('door-garage', 'Garage door', 'ea', 1650, 550, { keywords: ['garage', 'door'] }),
  P('door-sliding', 'Sliding patio door', 'ea', 1850, 450, { keywords: ['sliding', 'door'] }),
  P('door-patio', 'Patio door', 'ea', 1850, 450, { keywords: ['patio', 'door'] }),
  P('door-french', 'French door', 'ea', 1650, 450, { keywords: ['french', 'door'] }),
  P('door-pocket', 'Pocket door', 'ea', 380, 280, { keywords: ['pocket', 'door'] }),
  P('door-bifold', 'Bifold door', 'ea', 190, 140, { keywords: ['bifold'] }),
  P('door-exterior', 'Exterior door, prehung', 'ea', 1150, 375, { keywords: ['exterior', 'door'] }),
  P('door-entry', 'Entry door, prehung', 'ea', 1150, 375, { keywords: ['entry', 'door'] }),
  P('door-interior', 'Interior door, prehung', 'ea', 210, 165, { keywords: ['interior', 'door'] }),
  P('door', 'Door, prehung', 'ea', 350, 180, { keywords: ['door'] }),
  P('lockset', 'Lockset', 'ea', 45, 30, { keywords: ['lockset'] }),
  P('window', 'Window, vinyl double-hung', 'ea', 650, 275, { keywords: ['window'] }),
  // Interior trim
  P('baseboard', 'Baseboard', 'lf', 1.85, 2.25, { keywords: ['baseboard'] }),
  P('base-molding', 'Base molding', 'lf', 1.85, 2.25, { keywords: ['base', 'molding'] }),
  P('crown', 'Crown molding', 'lf', 3.4, 3.75, { keywords: ['crown'] }),
  P('casing', 'Door/window casing', 'lf', 1.55, 2, { keywords: ['casing'] }),
  P('chair-rail', 'Chair rail', 'lf', 2.25, 2.5, { keywords: ['chair', 'rail'] }),
  P('shoe', 'Shoe molding', 'lf', 0.85, 1.1, { keywords: ['shoe'] }),
  P('molding', 'Molding', 'lf', 2, 2.25, { keywords: ['molding'] }),
  P('moulding', 'Moulding', 'lf', 2, 2.25, { keywords: ['moulding'] }),
  P('trim', 'Trim', 'lf', 1.75, 2.25, { keywords: ['trim'] }),
  // Cabinets and countertops
  P('cabinet-base', 'Base cabinet', 'ea', 425, 120, { keywords: ['base', 'cabinet'] }),
  P('cabinet-wall', 'Wall cabinet', 'ea', 320, 110, { keywords: ['wall', 'cabinet'] }),
  P('cabinet-tall', 'Tall / pantry cabinet', 'ea', 950, 180, { keywords: ['tall', 'cabinet'] }),
  P('cabinet', 'Cabinet', 'ea', 400, 120, { keywords: ['cabinet'] }),
  P('cabinet-base-lf', 'Base cabinets', 'lf', 290, 85, { keywords: ['base', 'cabinet'] }),
  P('cabinet-wall-lf', 'Wall cabinets', 'lf', 230, 75, { keywords: ['wall', 'cabinet'] }),
  P('cabinet-lf', 'Cabinets', 'lf', 270, 80, { keywords: ['cabinet'] }),
  P('countertop-quartz', 'Quartz countertop', 'sf', 78, 22, { keywords: ['quartz'] }),
  P('countertop-granite', 'Granite countertop', 'sf', 65, 22, { keywords: ['granite'] }),
  P('countertop-marble', 'Marble countertop', 'sf', 95, 25, { keywords: ['marble'] }),
  P('countertop-butcher', 'Butcher block countertop', 'sf', 55, 15, { keywords: ['butcher'] }),
  P('countertop-laminate', 'Laminate countertop', 'sf', 28, 12, { keywords: ['laminate', 'countertop'] }),
  P('countertop', 'Countertop', 'sf', 60, 20, { keywords: ['countertop'] }),
  P('countertop-lf', 'Countertop', 'lf', 120, 40, { keywords: ['countertop'] }),
  P('backsplash', 'Tile backsplash', 'sf', 18, 14, { keywords: ['backsplash'] }),
  // Electrical
  P('outlet-gfci', 'GFCI receptacle', 'ea', 22, 85, { keywords: ['gfci'] }),
  P('outlet', 'Duplex receptacle', 'ea', 4.5, 75, { keywords: ['outlet'] }),
  P('receptacle', 'Duplex receptacle', 'ea', 4.5, 75, { keywords: ['receptacle'] }),
  P('switch-dimmer', 'Dimmer switch', 'ea', 28, 75, { keywords: ['dimmer'] }),
  P('switch', 'Light switch', 'ea', 4, 70, { keywords: ['switch'] }),
  P('light-recessed', 'Recessed LED light', 'ea', 38, 90, { keywords: ['recessed'] }),
  P('light-pendant', 'Pendant light', 'ea', 160, 120, { keywords: ['pendant'] }),
  P('fan-ceiling', 'Ceiling fan', 'ea', 220, 160, { keywords: ['ceiling', 'fan'] }),
  P('fan-exhaust', 'Exhaust fan', 'ea', 140, 180, { keywords: ['exhaust'] }),
  P('light', 'Light fixture', 'ea', 120, 110, { keywords: ['light'] }),
  P('smoke-detector', 'Smoke detector', 'ea', 38, 70, { keywords: ['smoke'] }),
  P('co-detector', 'Carbon monoxide detector', 'ea', 42, 70, { keywords: ['carbon'] }),
  P('panel', 'Electrical panel, 200 A', 'ea', 1400, 1200, { keywords: ['panel'] }),
  P('breaker', 'Circuit breaker', 'ea', 12, 25, { keywords: ['breaker'] }),
  P('circuit', 'Branch circuit', 'ea', 120, 220, { keywords: ['circuit'] }),
  P('wire', 'NM cable 12/2', 'lf', 0.95, 0.8, { keywords: ['wire'] }),
  P('cable', 'Cable', 'lf', 0.95, 0.8, { keywords: ['cable'] }),
  P('data', 'Data / low-voltage outlet', 'ea', 18, 60, { keywords: ['data'] }),
  P('doorbell', 'Doorbell', 'ea', 45, 60, { keywords: ['doorbell'] }),
  // Plumbing
  P('pex', 'PEX supply pipe', 'lf', 0.95, 2.75, { keywords: ['pex'] }),
  P('copper', 'Copper pipe', 'lf', 4.5, 4, { keywords: ['copper'] }),
  P('pvc', 'PVC drain pipe', 'lf', 2.6, 3.5, { keywords: ['pvc'] }),
  P('dwv', 'DWV pipe', 'lf', 2.6, 3.5, { keywords: ['dwv'] }),
  P('drain', 'Drain pipe', 'lf', 2.6, 3.5, { keywords: ['drain'] }),
  P('pipe', 'Pipe', 'lf', 2.5, 3.25, { keywords: ['pipe'] }),
  P('water-heater', 'Water heater, 50 gal', 'ea', 1350, 650, { keywords: ['water', 'heater'] }),
  P('toilet', 'Toilet', 'ea', 360, 300, { keywords: ['toilet'] }),
  P('sink', 'Sink', 'ea', 260, 280, { keywords: ['sink'] }),
  P('faucet', 'Faucet', 'ea', 180, 150, { keywords: ['faucet'] }),
  P('tub', 'Bathtub', 'ea', 950, 650, { keywords: ['tub'] }),
  P('shower', 'Shower', 'ea', 1200, 900, { keywords: ['shower'] }),
  P('hose-bib', 'Hose bib', 'ea', 35, 120, { keywords: ['hose'] }),
  // HVAC
  P('duct', 'Duct', 'lf', 9.5, 8.5, { keywords: ['duct'] }),
  P('register', 'Supply register', 'ea', 18, 45, { keywords: ['register'] }),
  P('grille', 'Return grille', 'ea', 25, 40, { keywords: ['grille'] }),
  P('furnace', 'Gas furnace', 'ea', 3200, 1800, { keywords: ['furnace'] }),
  P('heat-pump', 'Heat pump', 'ea', 5200, 2800, { keywords: ['heat', 'pump'] }),
  P('air-handler', 'Air handler', 'ea', 2800, 1500, { keywords: ['air', 'handler'] }),
  P('condenser', 'AC condenser', 'ea', 3800, 2200, { keywords: ['condenser'] }),
  P('mini-split', 'Ductless mini-split', 'ea', 2100, 1400, { keywords: ['mini', 'split'] }),
  P('thermostat', 'Thermostat', 'ea', 180, 90, { keywords: ['thermostat'] }),
  // Stairs and railings
  P('stair', 'Stair flight', 'ea', 2400, 1800, { keywords: ['stair'] }),
  P('tread', 'Stair tread', 'ea', 48, 35, { keywords: ['tread'] }),
  P('riser', 'Stair riser', 'ea', 18, 20, { keywords: ['riser'] }),
  P('stringer', 'Stair stringer', 'ea', 65, 45, { keywords: ['stringer'] }),
  P('handrail', 'Handrail', 'lf', 22, 18, { keywords: ['handrail'] }),
  P('baluster', 'Baluster', 'ea', 9, 12, { keywords: ['baluster'] }),
  P('newel', 'Newel post', 'ea', 145, 85, { keywords: ['newel'] }),
  P('railing', 'Railing', 'lf', 55, 35, { keywords: ['railing'] }),
  // Decks
  P('decking-composite', 'Composite decking', 'sf', 8.5, 4.5, { keywords: ['composite'] }),
  P('decking', 'Wood decking', 'sf', 5.75, 4.5, { keywords: ['decking'] }),
  P('ledger', 'Deck ledger', 'lf', 2.2, 3, { keywords: ['ledger'] }),
  P('pier', 'Footing pier', 'ea', 85, 90, { keywords: ['pier'] }),
  P('joist-hanger', 'Joist hanger', 'ea', 1.85, 2.5, { keywords: ['hanger'] }),
  // Landscaping and site
  P('mulch', 'Mulch', 'cy', 48, 45, { keywords: ['mulch'] }),
  P('topsoil', 'Topsoil', 'cy', 42, 35, { keywords: ['topsoil'] }),
  P('sod', 'Sod', 'sf', 0.65, 0.45, { keywords: ['sod'] }),
  P('seed', 'Grass seed', 'sf', 0.12, 0.1, { keywords: ['seed'] }),
  P('tree', 'Tree, 2" caliper', 'ea', 280, 180, { keywords: ['tree'] }),
  P('shrub', 'Shrub, 3 gal', 'ea', 48, 35, { keywords: ['shrub'] }),
  P('perennial', 'Perennial, 1 gal', 'ea', 16, 10, { keywords: ['perennial'] }),
  P('plant', 'Plant', 'ea', 35, 25, { keywords: ['plant'] }),
  P('edging', 'Landscape edging', 'lf', 3.5, 2.5, { keywords: ['edging'] }),
  P('paver', 'Concrete pavers', 'sf', 6.5, 9.5, { keywords: ['paver'] }),
  P('flagstone', 'Flagstone', 'sf', 9, 12, { keywords: ['flagstone'] }),
  P('retaining-wall', 'Retaining wall block', 'sf', 28, 22, { keywords: ['retaining'] }),
  P('fence', 'Wood privacy fence', 'lf', 28, 18, { keywords: ['fence'] }),
  P('asphalt', 'Asphalt paving', 'sf', 4.25, 2.75, { keywords: ['asphalt'] }),
  P('sprinkler', 'Irrigation head', 'ea', 18, 35, { keywords: ['sprinkler'] }),
  // Hardware and general
  P('nails', 'Nails', 'lb', 2.2, 0, { keywords: ['nail'] }),
  P('screws', 'Screws', 'lb', 6.5, 0, { keywords: ['screw'] }),
  P('dumpster', 'Dumpster rental', 'ea', 650, 0, { keywords: ['dumpster'] }),
];

// ---------------------------------------------------------------------------
// Matching

const SEP = /[/\-_:.\s]/;

/** Does `code` start with `prefix` at a word boundary (or equal it)? Case-insensitive. */
export function prefixMatches(code: string, prefix: string): boolean {
  const c = code.toLowerCase();
  const p = prefix.toLowerCase();
  if (!p) return false;
  if (c === p) return true;
  if (!c.startsWith(p)) return false;
  return SEP.test(p[p.length - 1]) || SEP.test(c[p.length]);
}

/** Lower-case words of a code or description ("2x6", "stud", "92"...). */
export function tokens(text: string): Set<string> {
  return new Set(
    text
      .toLowerCase()
      .split(/[^a-z0-9]+/)
      .filter(Boolean),
  );
}

function hasWord(words: Set<string>, kw: string): boolean {
  return words.has(kw) || words.has(`${kw}s`) || words.has(`${kw}es`);
}

/**
 * The built-in price for a line: exact code, then the longest code prefix,
 * then the entry whose keywords (all present in the code or description) are
 * most specific (most keywords, then longest words). Only entries in the line's unit are considered when a unit
 * is given.
 */
export function lookupDefaultPrice(code: string, unit?: EstimateUnit, item = '', list: PriceEntry[] = DEFAULT_PRICES): PriceEntry | undefined {
  const ok = (e: PriceEntry): boolean => !unit || e.unit === unit;
  const c = code.toLowerCase();
  const exact = list.find((e) => e.code.toLowerCase() === c && ok(e));
  if (exact) return exact;
  let best: PriceEntry | undefined;
  for (const e of list) {
    if (!ok(e) || !prefixMatches(c, e.code)) continue;
    if (!best || e.code.length > best.code.length) best = e;
  }
  if (best) return best;
  const words = tokens(`${code} ${item}`);
  // Most keywords wins; ties go to the longer (more specific) words, then list order.
  let bestKw: PriceEntry | undefined;
  let bestScore = -1;
  for (const e of list) {
    if (!ok(e) || !e.keywords?.length) continue;
    if (!e.keywords.every((k) => hasWord(words, k))) continue;
    const score = e.keywords.length * 1000 + e.keywords.reduce((s, k) => s + k.length, 0);
    if (score > bestScore) {
      bestKw = e;
      bestScore = score;
    }
  }
  return bestKw;
}

/** The plan's own price for a code: an exact entry, else the longest matching prefix entry. */
export function lookupOverride(costs: Record<string, CostEntry> | undefined, code: string): { key: string; entry: CostEntry } | undefined {
  if (!costs) return undefined;
  if (costs[code]) return { key: code, entry: costs[code] };
  let best: string | undefined;
  for (const key of Object.keys(costs)) {
    if (key !== code && prefixMatches(code, key) && (!best || key.length > best.length)) best = key;
  }
  return best ? { key: best, entry: costs[best] } : undefined;
}

export type PriceSource = 'plan' | 'master' | 'item' | 'list' | 'none';

export interface ResolvedPrice {
  unitCost: number;
  /** Percent. */
  markup: number;
  labor: number;
  equipment: number;
  /** Waste percent to apply, if the price list or the user sets one. */
  waste?: number;
  /** Where the unit cost came from. */
  source: PriceSource;
  /** The plan entry key that applies (exact code or prefix). */
  overrideKey?: string;
  /** The Master List entry key that applies (exact code or prefix). */
  masterKey?: string;
  description?: string;
  notes?: string;
}

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/**
 * Price a line. Each value falls back separately: the plan's entry (what
 * was typed in this plan's Materials List), then the Master List shared by
 * every plan, then the line's own default (unit cost / labor from its
 * estimator), then the built-in list; markup falls back to the plan's
 * default markup and equipment to zero.
 */
export function resolvePrice(
  line: { code: string; unit: EstimateUnit; item?: string; unitCost?: number; labor?: number },
  costs: Record<string, CostEntry> | undefined,
  defaultMarkup = 0,
  master?: Record<string, CostEntry>,
): ResolvedPrice {
  const ov = lookupOverride(costs, line.code);
  const o = ov?.entry;
  const mv = lookupOverride(master, line.code);
  const m = mv?.entry;
  const list = lookupDefaultPrice(line.code, line.unit, line.item ?? '');
  let unitCost = 0;
  let source: PriceSource = 'none';
  if (finite(o?.unitCost)) {
    unitCost = o!.unitCost!;
    source = 'plan';
  } else if (finite(m?.unitCost)) {
    unitCost = m!.unitCost!;
    source = 'master';
  } else if (finite(line.unitCost)) {
    unitCost = line.unitCost;
    source = 'item';
  } else if (list) {
    unitCost = list.unitCost;
    source = 'list';
  }
  const labor = finite(o?.labor) ? o!.labor! : finite(m?.labor) ? m!.labor! : finite(line.labor) ? line.labor : list ? list.labor : 0;
  const markup = finite(o?.markup) ? o!.markup! : finite(m?.markup) ? m!.markup! : defaultMarkup;
  const equipment = finite(o?.equipment) ? o!.equipment! : finite(m?.equipment) ? m!.equipment! : 0;
  const waste = finite(o?.waste) ? o!.waste : finite(m?.waste) ? m!.waste : list?.waste;
  return {
    unitCost,
    markup,
    labor,
    equipment,
    waste,
    source,
    overrideKey: ov?.key,
    masterKey: mv?.key,
    description: o?.description ?? m?.description ?? list?.description,
    notes: o?.notes ?? m?.notes,
  };
}

// ---------------------------------------------------------------------------
// Library objects

interface ObjectRule {
  words: string[];
  unitCost: number;
  labor: number;
}

const R = (words: string, unitCost: number, labor: number): ObjectRule => ({ words: words.split('|'), unitCost, labor });

/** Typical prices of library objects by top-level library category, most specific first. */
const OBJECT_RULES: Record<string, { rules: ObjectRule[]; fallback: [number, number] }> = {
  Furniture: {
    rules: [
      R('sofa table|console', 450, 20),
      R('sectional', 2400, 75),
      R('sleeper', 1700, 60),
      R('sofa|couch', 1450, 60),
      R('loveseat', 950, 50),
      R('recliner', 850, 40),
      R('ottoman', 280, 0),
      R('dining table|kitchen table', 1100, 40),
      R('coffee table|cocktail table', 450, 20),
      R('end table|side table|nightstand|night stand', 280, 10),
      R('office chair|desk chair', 320, 20),
      R('desk', 650, 60),
      R('bookcase|bookshelf|shelving|shelf', 420, 60),
      R('dresser|chest', 950, 40),
      R('wardrobe|armoire', 1100, 80),
      R('king', 1800, 120),
      R('queen', 1400, 100),
      R('crib', 450, 60),
      R('bunk|twin|daybed', 750, 80),
      R('bed', 1200, 100),
      R('tv|media|entertainment', 600, 50),
      R('piano', 6500, 350),
      R('pool table|billiard', 3500, 400),
      R('bench', 350, 20),
      R('barstool|bar stool|stool', 160, 10),
      R('armchair|accent chair|club chair|lounge chair|wingback', 650, 30),
      R('chair', 220, 10),
      R('table', 600, 30),
    ],
    fallback: [600, 30],
  },
  Decor: {
    rules: [
      R('rug|carpet', 450, 0),
      R('lamp', 140, 0),
      R('mirror', 220, 40),
      R('curtain|drape', 160, 45),
      R('blind|shade|shutter', 110, 45),
      R('art|painting|picture|frame|print', 180, 20),
      R('sculpture|statue', 300, 0),
      R('vase|bowl|pot', 60, 0),
      R('clock', 80, 0),
      R('pillow|throw|blanket', 40, 0),
      R('plant|flower', 60, 0),
      R('book', 30, 0),
    ],
    fallback: [150, 0],
  },
  Appliances: {
    rules: [
      R('refrigerator|fridge', 2100, 150),
      R('freezer', 900, 100),
      R('wine|beverage', 750, 150),
      R('wall oven|double oven', 2200, 300),
      R('cooktop', 1100, 250),
      R('range hood|hood|vent', 650, 250),
      R('range|stove|oven', 1350, 180),
      R('microwave', 380, 120),
      R('dishwasher', 850, 250),
      R('disposal', 180, 180),
      R('compactor', 1200, 200),
      R('washer', 950, 150),
      R('dryer', 900, 180),
      R('water heater', 1400, 700),
    ],
    fallback: [900, 150],
  },
  Plumbing: {
    rules: [
      R('toilet|water closet|wc', 380, 300),
      R('bidet', 650, 350),
      R('urinal', 450, 350),
      R('freestanding|clawfoot|soaking', 2200, 900),
      R('whirlpool|jetted|jacuzzi', 2600, 1100),
      R('tub|bath', 1100, 750),
      R('shower', 1400, 1100),
      R('kitchen sink|farmhouse|apron', 420, 350),
      R('laundry|utility', 280, 300),
      R('pedestal', 320, 300),
      R('vessel', 280, 300),
      R('bar sink|prep sink', 250, 300),
      R('sink|lavatory|basin', 300, 300),
      R('faucet', 220, 150),
      R('water heater', 1400, 700),
    ],
    fallback: [400, 350],
  },
  Fireplaces: {
    rules: [
      R('wood stove|woodstove|stove', 2800, 900),
      R('insert', 3200, 1200),
      R('electric', 900, 150),
      R('fire pit|firepit', 1200, 600),
      R('outdoor', 6500, 2500),
      R('masonry|brick|stone', 6500, 4500),
      R('chimney', 4500, 3500),
      R('gas', 3800, 1500),
      R('mantel|mantle', 750, 350),
    ],
    fallback: [4200, 1800],
  },
  Outdoor: {
    rules: [
      R('hot tub|spa|jacuzzi', 8500, 1200),
      R('grill|bbq|barbecue', 900, 50),
      R('pergola', 6500, 3500),
      R('gazebo', 9500, 4500),
      R('shed', 4200, 1200),
      R('swing|playset|play set|playground', 2200, 600),
      R('trampoline', 900, 150),
      R('fountain', 1200, 300),
      R('mailbox', 120, 120),
      R('umbrella', 350, 0),
      R('lounge|chaise', 450, 0),
      R('table', 650, 30),
      R('chair', 220, 0),
      R('bench', 450, 50),
      R('planter', 180, 30),
      R('bird', 150, 0),
    ],
    fallback: [450, 80],
  },
  Structure: {
    rules: [R('soffit', 350, 250), R('beam', 600, 400), R('pilaster', 300, 250), R('column|post|pillar|pier', 450, 250)],
    fallback: [400, 250],
  },
};

/** Typical installed price of a library object (unit cost and labor per item). */
export function objectPrice(topCategory: string, name: string, keywords: string[] = []): { unitCost: number; labor: number } {
  const table = OBJECT_RULES[topCategory];
  if (!table) return { unitCost: 0, labor: 0 };
  const hay = ` ${[name, ...keywords].join(' ').toLowerCase().replace(/[^a-z0-9]+/g, ' ')} `;
  for (const r of table.rules) {
    if (r.words.some((w) => hay.includes(` ${w} `) || hay.includes(` ${w}s `))) return { unitCost: r.unitCost, labor: r.labor };
  }
  return { unitCost: table.fallback[0], labor: table.fallback[1] };
}
