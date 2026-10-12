// The printing layer sets Chief's templates ship for construction drawings
// (Floor Plan, Foundation Plan, Roof Plan), which Create Default Pages assigns
// to its plan views. A view sent to layout keeps the layer set it was sent
// with [M p.1404]: switching layer sets in the plan never changes a page.
// Layer sets are saved in the plan but kept out of undo (core NON_HISTORY_KEYS).
// Pure: no DOM.

import type { LayerSet } from '../../core/model';

export const FLOOR_PLAN_SET = 'floor-plan';
export const FOUNDATION_PLAN_SET = 'foundation-plan';
export const ROOF_PLAN_SET = 'roof-plan';

/** Layers no construction plan prints: working aids and other trades' plans. */
const NOT_PRINTED: Record<string, boolean> = {
  cameras: false,
  'walk-paths': false,
  framing: false,
  'framing-labels': false,
  plumbing: false,
  hvac: false,
  'electrical-wiring': false,
};

/** Furnishings and finishes a foundation or roof plan leaves out. */
const INTERIOR_OFF: Record<string, boolean> = {
  rooms: false,
  objects: false,
  furniture: false,
  fixtures: false,
  fireplaces: false,
  cabinets: false,
  'cabinet-labels': false,
  moldings: false,
  electrical: false,
  'ceiling-lines': false,
};

export const PRINT_LAYER_SETS: LayerSet[] = [
  {
    id: FLOOR_PLAN_SET,
    name: 'Floor Plan',
    // The architectural floor plan: no roof planes or pitch labels across the rooms, no electrical.
    overrides: { ...NOT_PRINTED, roof: false, 'roof-trim': false, electrical: false },
  },
  {
    id: FOUNDATION_PLAN_SET,
    name: 'Foundation Plan',
    overrides: { ...NOT_PRINTED, ...INTERIOR_OFF, roof: false, 'roof-trim': false, foundation: true, footings: true, stairs: false },
  },
  {
    id: ROOF_PLAN_SET,
    name: 'Roof Plan',
    overrides: { ...NOT_PRINTED, ...INTERIOR_OFF, 'room-labels': false, 'room-dims': false, stairs: false, decks: true, roof: true, 'roof-trim': true },
  },
];

/** Other features' trade plan sets: printed floor plans that leave roof planes out too (unless a set says otherwise). */
const TRADE_SETS = ['electrical-plan', 'plumbing-plan', 'hvac-plan'];

/**
 * Add the printing layer sets a plan is missing (by id), and keep roof
 * planes off the trade plan sets that do not choose for themselves.
 * Returns true when something changed.
 */
export function addPrintLayerSets(sets: LayerSet[]): boolean {
  let added = false;
  for (const s of PRINT_LAYER_SETS) {
    if (sets.some((x) => x.id === s.id)) continue;
    sets.push({ id: s.id, name: s.name, overrides: { ...s.overrides } });
    added = true;
  }
  for (const s of sets) {
    if (!TRADE_SETS.includes(s.id) || !s.overrides || 'roof' in s.overrides) continue;
    s.overrides.roof = false;
    s.overrides['roof-trim'] = false;
    added = true;
  }
  return added;
}

/** A layer set id that exists in the plan: `want` if present, else the active set, else the first. */
export function existingSet(sets: LayerSet[], active: string, want: string | undefined): string {
  if (want && sets.some((s) => s.id === want)) return want;
  if (sets.some((s) => s.id === active)) return active;
  return sets[0]?.id ?? active;
}
