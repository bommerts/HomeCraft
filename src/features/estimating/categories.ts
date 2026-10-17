// Chief Architect's fixed Materials List categories [M p.1371] and the
// mapping from the categories other features' estimators report ("Drywall",
// "Concrete", "Paint", "Stairs"...) onto them. The estimator's own category
// is kept as the line's subcategory. Pure, no DOM.

/** The categories in the order Chief lists them (the ID column and the Categories panel). */
export const ESTIMATE_CATEGORIES = [
  'Subfloor',
  'Framing',
  'Roofing',
  'Siding',
  'Insulation',
  'Wallboard',
  'Flooring',
  'Foundation',
  'Doors',
  'Windows',
  'Cabinets',
  'Appliance',
  'Fixtures',
  'Furniture',
  'Electrical',
  'Hardware',
  'Interior Trim',
  'Exterior Trim',
  'Decks-Walks',
  'Landscaping',
  'General',
] as const;

export type EstimateCategory = (typeof ESTIMATE_CATEGORIES)[number];

const CANONICAL = new Map<string, EstimateCategory>(ESTIMATE_CATEGORIES.map((c) => [c.toLowerCase(), c]));

/** Estimator categories that are not Chief's, by lower-case name. */
const ALIASES: Record<string, EstimateCategory> = {
  appliances: 'Appliance',
  // Ceiling materials are Wallboard in Chief [M p.838]; wall coverings (paint) are Interior Trim [M p.393].
  drywall: 'Wallboard',
  'wall board': 'Wallboard',
  gypsum: 'Wallboard',
  ceilings: 'Wallboard',
  ceiling: 'Wallboard',
  paint: 'Interior Trim',
  primer: 'Interior Trim',
  'wall coverings': 'Interior Trim',
  trim: 'Interior Trim',
  moldings: 'Interior Trim',
  molding: 'Interior Trim',
  mouldings: 'Interior Trim',
  moulding: 'Interior Trim',
  millwork: 'Interior Trim',
  concrete: 'Foundation',
  excavation: 'Foundation',
  footings: 'Foundation',
  slab: 'Foundation',
  slabs: 'Foundation',
  masonry: 'Siding',
  sheathing: 'Siding',
  'house wrap': 'Siding',
  structure: 'Framing',
  structural: 'Framing',
  lumber: 'Framing',
  beams: 'Framing',
  posts: 'Framing',
  columns: 'Framing',
  stairs: 'Framing',
  stair: 'Framing',
  railings: 'Framing',
  railing: 'Framing',
  gutters: 'Roofing',
  skylights: 'Roofing',
  roof: 'Roofing',
  decks: 'Decks-Walks',
  deck: 'Decks-Walks',
  decking: 'Decks-Walks',
  'decks/walks': 'Decks-Walks',
  plumbing: 'Fixtures',
  'plumbing fixtures': 'Fixtures',
  mechanical: 'Fixtures',
  hvac: 'Fixtures',
  fireplaces: 'Fixtures',
  fireplace: 'Fixtures',
  lighting: 'Electrical',
  'low voltage': 'Electrical',
  countertops: 'Cabinets',
  countertop: 'Cabinets',
  decor: 'Furniture',
  furnishings: 'Furniture',
  outdoor: 'Landscaping',
  'site work': 'Landscaping',
  sitework: 'Landscaping',
  site: 'Landscaping',
  grading: 'Landscaping',
  paving: 'Landscaping',
  plants: 'Landscaping',
  fences: 'Landscaping',
  fencing: 'Landscaping',
  irrigation: 'Landscaping',
  permits: 'General',
  other: 'General',
  misc: 'General',
  miscellaneous: 'General',
};

/** Estimators whose lines all belong to the site (Chief lists terrain, paving, fences and plants under Landscaping). */
const SITE_SOURCES = new Set(['site', 'plants', 'terrain']);

export interface CategoryContext {
  /** Estimator id that produced the line. */
  source?: string;
  code?: string;
  item?: string;
}

export interface MappedCategory {
  category: EstimateCategory;
  /** The estimator's own category when it is not Chief's (shown in the Sub Category column). */
  subcategory?: string;
}

/** Is this one of Chief's categories (any case)? */
export function isEstimateCategory(category: string): boolean {
  return CANONICAL.has(category.trim().toLowerCase());
}

/**
 * Chief's category for an estimator line. Framing lines follow Chief's
 * automatic categories [M p.905]: floor and ceiling joists, rim boards and
 * blocking are Subfloor, rafters, ridges and trusses are Roofing.
 */
export function estimateCategory(category: string, ctx: CategoryContext = {}): MappedCategory {
  const raw = (category ?? '').trim();
  const lower = raw.toLowerCase();
  const sub = (c: EstimateCategory): MappedCategory => (raw && raw.toLowerCase() !== c.toLowerCase() ? { category: c, subcategory: raw } : { category: c });
  if (ctx.source && SITE_SOURCES.has(ctx.source)) return sub('Landscaping');
  const code = (ctx.code ?? '').toLowerCase();
  const item = (ctx.item ?? '').toLowerCase();
  if (lower === 'framing') {
    if (/\b(floor joist|ceiling joist|rim board|rim joist|blocking|floor header|trimmer joist)\b/.test(item)) return { category: 'Subfloor', subcategory: raw };
    if (/\b(rafter|ridge board|collar tie|subfascia|truss|valley|hip)\b/.test(item) || /^truss-/.test(code)) return { category: 'Roofing', subcategory: raw };
  }
  if (lower === 'paint' && /exterior/.test(code)) return sub('Siding');
  if (lower === 'masonry' && /concrete|footing|block-foundation/.test(code)) return sub('Foundation');
  if (lower === 'sheathing' && /roof/.test(`${code} ${item}`)) return sub('Roofing');
  const canonical = CANONICAL.get(lower);
  if (canonical) return { category: canonical };
  const alias = ALIASES[lower];
  if (alias) return sub(alias);
  return sub('General');
}

/** Sort position of a category (Chief's order; anything else after them, General last). */
export function categoryRank(category: string): number {
  const c = CANONICAL.get(category.trim().toLowerCase());
  if (c === 'General') return 1000;
  if (c) return ESTIMATE_CATEGORIES.indexOf(c);
  return 500;
}

/** The categories a room's list takes from other features (Chief: floor and ceiling finishes, wall surfaces facing the room, moldings and subflooring). */
export const ROOM_FINISH_CATEGORIES = new Set<string>(['Wallboard', 'Flooring', 'Interior Trim', 'Subfloor']);

/** Estimator categories that are structure, never a room's finish (floor joists remapped to Subfloor stay out). */
export const STRUCTURAL_SOURCE_CATEGORIES = new Set<string>(['framing', 'structure', 'structural', 'lumber', 'insulation', 'foundation', 'concrete']);
