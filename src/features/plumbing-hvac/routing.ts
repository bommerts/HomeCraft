// Pure routing logic for Build > Plumbing > Connect Fixtures: what each
// fixture needs (hot, cold, drain and their rough-in heights), and a simple
// orthogonal trunk-and-branch ("comb") layout from a source to many targets.

import type { Vec2 } from '../../core/geometry';
import { cleanPoints } from './model';

/** Water connections of a fixture, with rough-in heights above the floor. */
export interface FixtureProfile {
  hot: boolean;
  cold: boolean;
  drain: boolean;
  /** Supply stub-out height above the floor. */
  supplyHeight: number;
  /** Drain height above the floor (0 = through the floor, e.g. toilets, tubs, showers). */
  drainHeight: number;
  /** Distance of the drain from the fixture's back (toilets: 12"). */
  drainFromBack: number;
  supplySize: number;
  drainSize: number;
}

const P = (p: Partial<FixtureProfile>): FixtureProfile => ({
  hot: true,
  cold: true,
  drain: true,
  supplyHeight: 20,
  drainHeight: 17,
  drainFromBack: 3,
  supplySize: 0.5,
  drainSize: 1.5,
  ...p,
});

/** Profiles of the feature's own catalog items (keyed by catalog id). */
export const OWN_PROFILES: Record<string, FixtureProfile> = {
  'mep-washer-box': P({ supplyHeight: 42, drainHeight: 36, drainSize: 2, drainFromBack: 1 }),
  'mep-hose-bib': P({ hot: false, drain: false, supplyHeight: 18 }),
  'mep-floor-drain': P({ hot: false, cold: false, drainHeight: 0, drainSize: 2, drainFromBack: 3 }),
};

/**
 * What a library item needs, from its name, keywords and category (items in
 * Plumbing/* and Appliances/*). Null when it has no water connections.
 */
export function fixtureProfile(item: { id: string; name: string; category: string; keywords?: string[] }): FixtureProfile | null {
  const own = OWN_PROFILES[item.id];
  if (own) return own;
  const cat = item.category.toLowerCase();
  const plumbing = cat.startsWith('plumbing');
  const appliance = cat.startsWith('appliances');
  if (!plumbing && !appliance) return null;
  const hay = `${item.id} ${item.name} ${(item.keywords ?? []).join(' ')}`.toLowerCase();
  const has = (...words: string[]): boolean => words.some((w) => hay.includes(w));
  if (has('water heater')) return null;
  if (has('toilet', 'water closet', ' wc')) return P({ hot: false, supplyHeight: 8, drainHeight: 0, drainFromBack: 12, drainSize: 3 });
  if (has('urinal')) return P({ hot: false, supplyHeight: 44, drainHeight: 20, drainSize: 2 });
  if (has('bidet')) return P({ supplyHeight: 8, drainHeight: 0, drainFromBack: 10 });
  if (has('shower')) return P({ supplyHeight: 48, drainHeight: 0, drainFromBack: 18, drainSize: 2 });
  if (has('tub', 'bath')) return P({ supplyHeight: 28, drainHeight: 0, drainFromBack: 6 });
  if (has('dishwasher')) return P({ cold: false, supplyHeight: 6, drainHeight: 6 });
  if (has('washer', 'washing machine', 'laundry pair')) return P({ supplyHeight: 42, drainHeight: 36, drainSize: 2 });
  if (has('refrigerator', 'fridge', 'ice maker', 'icemaker', 'pot filler', 'beverage', 'wine')) {
    if (has('wine', 'beverage') && !has('ice')) return null;
    return P({ hot: false, drain: false, supplyHeight: 6 });
  }
  if (has('kitchen sink', 'farmhouse sink', 'apron sink')) return P({ supplyHeight: 18, drainHeight: 16, drainSize: 2 });
  if (has('sink', 'lavatory', 'basin', 'vanity', 'laundry tub', 'utility tub', 'mop')) return P({ supplyHeight: 21, drainHeight: 18 });
  if (has('floor drain')) return P({ hot: false, cold: false, drainHeight: 0, drainSize: 2 });
  if (has('hose', 'spigot', 'sillcock')) return P({ hot: false, drain: false, supplyHeight: 18 });
  // Unknown plumbing fixtures get hot, cold and a drain; unknown appliances nothing.
  return plumbing ? P({}) : null;
}

/** A routed layout: mains (trunk legs starting at the source end) and one branch per target. */
export interface CombRoute {
  mains: Vec2[][];
  /** Branch polylines from the trunk to target i (empty when the target sits on the trunk). */
  branches: { target: number; pts: Vec2[] }[];
  /** 'h' = the trunk runs along x, 'v' = along y. */
  axis: 'h' | 'v';
  /** The trunk's fixed coordinate (y for 'h', x for 'v'). */
  at: number;
}

function median(xs: number[]): number {
  const s = [...xs].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

/**
 * Orthogonal trunk-and-branch routing: a straight trunk (horizontal or
 * vertical, whichever is shorter overall) at the median of the targets'
 * cross coordinates, a leg from the source to the trunk, and a straight
 * branch from the trunk to every target. `shift` moves the trunk across
 * (e.g. to keep hot and cold apart). Coordinates are rounded to `round`.
 */
export function combRoute(
  source: Vec2,
  targets: Vec2[],
  opts: { shift?: number; round?: number; axis?: 'h' | 'v'; minBranch?: number } = {},
): CombRoute {
  const shift = opts.shift ?? 0;
  const rnd = opts.round ?? 1;
  const minBranch = opts.minBranch ?? 1;
  const R = (n: number): number => Math.round(n / rnd) * rnd;
  if (!targets.length) return { mains: [], branches: [], axis: 'h', at: source.y };
  const evaluate = (axis: 'h' | 'v'): { at: number; cost: number } => {
    const along = (p: Vec2): number => (axis === 'h' ? p.x : p.y);
    const across = (p: Vec2): number => (axis === 'h' ? p.y : p.x);
    let at = R(median([...targets.map(across), across(source)])) + shift;
    // Keep the trunk off every target so each one gets its own branch (and riser).
    const clear = (a: number): boolean => minBranch <= 0 || targets.every((t) => Math.abs(across(t) - a) >= minBranch);
    for (let k = 1; !clear(at) && k < 400; k++) {
      const cand = at + (k % 2 ? 1 : -1) * Math.ceil(k / 2) * rnd;
      if (clear(cand)) at = cand;
    }
    const xs = [...targets.map(along), along(source)];
    const cost = Math.max(...xs) - Math.min(...xs) + targets.reduce((s, t) => s + Math.abs(across(t) - at), 0) + Math.abs(across(source) - at);
    return { at, cost };
  };
  const h = evaluate('h');
  const v = evaluate('v');
  const axis: 'h' | 'v' = opts.axis ?? (h.cost <= v.cost ? 'h' : 'v');
  const at = axis === 'h' ? h.at : v.at;
  const onTrunk = (s: number): Vec2 => (axis === 'h' ? { x: s, y: at } : { x: at, y: s });
  const along = (p: Vec2): number => (axis === 'h' ? p.x : p.y);
  const across = (p: Vec2): number => (axis === 'h' ? p.y : p.x);
  const s0 = along(source);
  const ss = targets.map(along);
  const hi = Math.max(s0, ...ss);
  const lo = Math.min(s0, ...ss);
  const entry = onTrunk(s0);
  const lead = cleanPoints([source, entry]);
  const mains: Vec2[][] = [];
  // The side with the farther reach continues the source leg; the other side tees off at the entry.
  const upLen = hi - s0;
  const downLen = s0 - lo;
  const first = upLen >= downLen ? hi : lo;
  const second = upLen >= downLen ? lo : hi;
  const main = cleanPoints([...lead, onTrunk(first)]);
  if (main.length >= 2) mains.push(main);
  if (Math.abs(second - s0) > 0.5) mains.push([entry, onTrunk(second)]);
  const branches = targets.map((t, i) => {
    if (Math.abs(across(t) - at) < 0.5) return { target: i, pts: [] as Vec2[] };
    return { target: i, pts: cleanPoints([onTrunk(along(t)), t]) };
  });
  return { mains, branches, axis, at };
}
