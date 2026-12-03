// Pure routing logic for Connect Fixtures and Connect Registers: what each
// fixture needs (hot, cold, drain, gas and their rough-in heights), where a
// trunk should run (beside a wall, interior walls first, crossing as few
// walls as it can), and an orthogonal trunk-and-branch ("comb") layout from
// a source to many targets.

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
  /** Needs its own vent (dishwashers drain through the sink and don't). */
  vented: boolean;
}

const P = (p: Partial<FixtureProfile>): FixtureProfile => ({
  hot: true,
  cold: true,
  drain: true,
  vented: true,
  supplyHeight: 20,
  drainHeight: 17,
  drainFromBack: 3,
  supplySize: 0.5,
  drainSize: 1.5,
  ...p,
});

/** A kitchen sink (sink base, island sink, Plumbing/Kitchen sinks): 2" drain arm. */
export const KITCHEN_SINK: FixtureProfile = P({ supplyHeight: 18, drainHeight: 16, drainSize: 2 });
/** A lavatory (vanity bowl, bath sink). */
export const LAVATORY: FixtureProfile = P({ supplyHeight: 21, drainHeight: 18 });

/** Profiles of the feature's own catalog items (keyed by catalog id). */
export const OWN_PROFILES: Record<string, FixtureProfile> = {
  'mep-washer-box': P({ supplyHeight: 42, drainHeight: 36, drainSize: 2, drainFromBack: 1 }),
  'mep-hose-bib': P({ hot: false, drain: false, supplyHeight: 18 }),
  'mep-floor-drain': P({ hot: false, cold: false, drainHeight: 0, drainSize: 2, drainFromBack: 3 }),
};

interface ItemLike {
  id: string;
  name: string;
  category: string;
  keywords?: string[];
}

const hayOf = (item: ItemLike): string => ` ${item.id} ${item.name} ${(item.keywords ?? []).join(' ')} `.toLowerCase();

/**
 * What a library item needs, from its name, keywords and category (items in
 * Plumbing/* and Appliances/*, and Cabinets/* sinks and vanities). Null when
 * it has no water connections.
 */
export function fixtureProfile(item: ItemLike): FixtureProfile | null {
  const own = OWN_PROFILES[item.id];
  if (own) return own;
  const cat = item.category.toLowerCase();
  const plumbing = cat.startsWith('plumbing');
  const appliance = cat.startsWith('appliances');
  const cabinet = cat.startsWith('cabinets');
  if (!plumbing && !appliance && !cabinet) return null;
  const hay = hayOf(item);
  const has = (...words: string[]): boolean => words.some((w) => hay.includes(w));
  if (cabinet) {
    // Cabinets carry water only when they hold a sink (sink bases, vanities).
    if (!has('sink', 'vanity', 'lavatory')) return null;
    return has('kitchen', 'sink base') && !has('vanity', 'lavatory') ? KITCHEN_SINK : LAVATORY;
  }
  if (has('water heater')) return null;
  if (has('toilet', 'water closet', ' wc ')) return P({ hot: false, supplyHeight: 8, drainHeight: 0, drainFromBack: 12, drainSize: 3 });
  if (has('urinal')) return P({ hot: false, supplyHeight: 44, drainHeight: 20, drainSize: 2 });
  if (has('bidet')) return P({ supplyHeight: 8, drainHeight: 0, drainFromBack: 10 });
  if (has('dishwasher')) return P({ cold: false, supplyHeight: 6, drainHeight: 6, vented: false });
  if (has('washer', 'washing machine', 'laundry pair')) return P({ supplyHeight: 42, drainHeight: 36, drainSize: 2 });
  if (has('refrigerator', 'fridge', 'ice maker', 'icemaker', 'pot filler', 'beverage', 'wine')) {
    if (has('wine', 'beverage') && !has('ice')) return null;
    return P({ hot: false, drain: false, supplyHeight: 6 });
  }
  // Sinks before tubs: "bathroom sink", "laundry tub" and "utility tub" are sinks.
  const utility = has('utility', 'laundry', 'mop');
  if (has('kitchen sink', 'farmhouse sink', 'apron sink') || (has('sink') && !utility && (has('kitchen', 'bar sink') || cat.includes('kitchen')))) return KITCHEN_SINK;
  if (has('sink', 'lavatory', 'basin', 'vanity', 'laundry tub', 'utility tub', 'mop')) return LAVATORY;
  if (has('bathtub', 'tub ', 'soaking', 'whirlpool')) return P({ supplyHeight: 28, drainHeight: 0, drainFromBack: 6 });
  if (has('shower')) return P({ supplyHeight: 48, drainHeight: 0, drainFromBack: 18, drainSize: 2 });
  if (has('floor drain')) return P({ hot: false, cold: false, drainHeight: 0, drainSize: 2 });
  if (has('hose', 'spigot', 'sillcock')) return P({ hot: false, drain: false, supplyHeight: 18 });
  // Unknown plumbing fixtures get hot, cold and a drain; unknown appliances nothing.
  return plumbing ? P({}) : null;
}

// ---------------------------------------------------------------------------
// Gas

/** A gas connection: connector size and the stub-out height above the floor. */
export interface GasProfile {
  size: number;
  height: number;
}

/**
 * The gas connection of a library item (null when it burns no gas). `fuel`
 * is the object's own fuel option when it has one (water heaters).
 */
export function gasProfile(item: ItemLike, fuel?: unknown): GasProfile | null {
  const hay = hayOf(item);
  const has = (...words: string[]): boolean => words.some((w) => hay.includes(w));
  const cat = item.category.toLowerCase();
  if (typeof fuel === 'string') {
    if (!/gas|propane|lp/i.test(fuel)) return null;
    return { size: 0.5, height: has('tankless') ? 0 : 12 };
  }
  if (item.id === 'mep-gas-furnace') return { size: 0.5, height: 30 };
  if (item.id === 'mep-boiler') return { size: 0.5, height: 24 };
  if (!cat.startsWith('appliances') && !cat.startsWith('fireplaces') && !cat.startsWith('outdoor')) return null;
  if (!has(' gas', 'propane') || has('electric')) return null;
  if (has('cooktop', 'hob', 'stovetop')) return { size: 0.5, height: 24 };
  if (has('range', 'stove')) return { size: 0.5, height: 4 };
  if (has('grill')) return { size: 0.5, height: 12 };
  return { size: 0.5, height: 6 };
}

// ---------------------------------------------------------------------------
// Trunk lines

/** A wall as a straight line for routing. */
export interface RouteWall {
  /** Centerline. */
  a: Vec2;
  b: Vec2;
  /** Half the wall's thickness. */
  half: number;
  /** Separates a room from the outside. */
  exterior: boolean;
  /** Exterior walls: unit normal pointing outside (the trunk never runs out there). */
  outside?: Vec2;
}

/** Where a trunk runs: beside a wall (side ±1) or on open floor at the median (side 0). */
export interface TrunkLine {
  /** 'h' = the trunk runs along x, 'v' = along y. */
  axis: 'h' | 'v';
  /** The wall centerline's fixed coordinate (y for 'h', x for 'v'), or the median. */
  base: number;
  /** +1 / -1: beside the wall on its larger / smaller coordinate side; 0: no wall. */
  side: number;
  half: number;
  exterior: boolean;
}

/**
 * The trunk coordinate of one system on a line: `gap` clear of the wall face,
 * or `shift` off the median when the line follows no wall.
 */
export function trunkAt(line: TrunkLine, gap: number, shift = 0): number {
  return line.side ? line.base + line.side * (line.half + Math.abs(gap)) : line.base + shift;
}

/** Costs, in inches of pipe: open floor (per inch of trunk not beside a wall), exterior walls (per inch beside one), each wall crossed. */
const OPEN_RATE = 0.6;
const EXTERIOR_RATE = 0.15;
const CROSSING = 24;

function median(xs: number[]): number {
  const s = [...xs].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

/** Length of the union of intervals inside [lo, hi]. */
function coverage(ivs: [number, number][], lo: number, hi: number): number {
  const xs = ivs
    .map(([a, b]) => [Math.max(lo, a), Math.min(hi, b)] as [number, number])
    .filter(([a, b]) => b > a)
    .sort((p, q) => p[0] - q[0]);
  let total = 0;
  let cur: [number, number] | null = null;
  for (const iv of xs) {
    if (cur && iv[0] <= cur[1]) cur[1] = Math.max(cur[1], iv[1]);
    else {
      if (cur) total += cur[1] - cur[0];
      cur = [iv[0], iv[1]];
    }
  }
  if (cur) total += cur[1] - cur[0];
  return total;
}

/** Do segments pq and ab cross away from their ends? */
function crosses(p: Vec2, q: Vec2, a: Vec2, b: Vec2): boolean {
  const r = { x: q.x - p.x, y: q.y - p.y };
  const s = { x: b.x - a.x, y: b.y - a.y };
  const den = r.x * s.y - r.y * s.x;
  if (Math.abs(den) < 1e-9) return false;
  const t = ((a.x - p.x) * s.y - (a.y - p.y) * s.x) / den;
  const u = ((a.x - p.x) * r.y - (a.y - p.y) * r.x) / den;
  const lr = Math.hypot(r.x, r.y);
  const ls = Math.hypot(s.x, s.y);
  const et = 0.5 / Math.max(lr, 1e-9);
  const eu = 0.5 / Math.max(ls, 1e-9);
  return t > et && t < 1 - et && u > -eu && u < 1 + eu;
}

/**
 * Choose the trunk line for a source and its targets: beside a wall that
 * runs along the group (interior walls before exterior ones, never outside),
 * else straight across open floor at the median, whichever needs the least
 * pipe once open floor, exterior walls and wall crossings are charged for.
 * `gap` is the clearance from the wall face used to compare candidates.
 */
export function chooseTrunk(source: Vec2, targets: Vec2[], walls: RouteWall[], opts: { gap?: number; axis?: 'h' | 'v' } = {}): TrunkLine {
  const gap = opts.gap ?? 6;
  const pts = [source, ...targets];
  let best: { line: TrunkLine; cost: number } | null = null;
  for (const axis of opts.axis ? [opts.axis] : (['h', 'v'] as const)) {
    const along = (p: Vec2): number => (axis === 'h' ? p.x : p.y);
    const across = (p: Vec2): number => (axis === 'h' ? p.y : p.x);
    const at2 = (s: number, c: number): Vec2 => (axis === 'h' ? { x: s, y: c } : { x: c, y: s });
    const lo = Math.min(...pts.map(along));
    const hi = Math.max(...pts.map(along));
    const span = hi - lo;
    const crossings = (c: number): number => {
      const segs: [Vec2, Vec2][] = [[at2(lo, c), at2(hi, c)], [source, at2(along(source), c)], ...targets.map((t) => [at2(along(t), c), t] as [Vec2, Vec2])];
      let n = 0;
      for (const [p, q] of segs) {
        if (Math.hypot(q.x - p.x, q.y - p.y) < 0.5) continue;
        for (const w of walls) if (crosses(p, q, w.a, w.b)) n++;
      }
      return n;
    };
    const consider = (line: TrunkLine, covered: number): void => {
      const c = trunkAt(line, gap);
      let cost = span + targets.reduce((s, t) => s + Math.abs(across(t) - c), 0) + Math.abs(across(source) - c);
      cost += OPEN_RATE * Math.max(0, span - covered) + (line.exterior ? EXTERIOR_RATE * covered : 0) + CROSSING * crossings(c);
      if (!best || cost < best.cost - 1e-6) best = { line, cost };
    };
    consider({ axis, base: median(pts.map(across)), side: 0, half: 0, exterior: false }, 0);
    for (const g of wallLines(walls, axis)) {
      const covered = coverage(g.ivs, lo, hi);
      // A wall that barely overlaps the group isn't one to follow.
      if (covered < Math.min(span * 0.3, 36)) continue;
      for (const side of [-1, 1]) {
        if (g.exterior && side === g.outside) continue;
        consider({ axis, base: g.base, side, half: g.half, exterior: g.exterior }, covered);
      }
    }
  }
  return best!.line;
}

/** Walls along an axis ('h' = along x), grouped by line: centerline coordinate, half thickness, extents, which side is outside. */
interface WallLineGroup {
  base: number;
  half: number;
  ivs: [number, number][];
  exterior: boolean;
  /** -1 / +1: the outside is toward smaller / larger coordinates; 0: unknown or interior. */
  outside: number;
}

function wallLines(walls: RouteWall[], axis: 'h' | 'v'): WallLineGroup[] {
  const along = (p: Vec2): number => (axis === 'h' ? p.x : p.y);
  const across = (p: Vec2): number => (axis === 'h' ? p.y : p.x);
  const groups = new Map<number, WallLineGroup & { ext: number; int: number }>();
  for (const w of walls) {
    const dx = w.b.x - w.a.x;
    const dy = w.b.y - w.a.y;
    const L = Math.hypot(dx, dy);
    if (L < 12 || (axis === 'h' ? Math.abs(dy) : Math.abs(dx)) / L > 0.02) continue;
    const base = Math.round(((across(w.a) + across(w.b)) / 2) * 2) / 2;
    let g = groups.get(base);
    if (!g) groups.set(base, (g = { base, half: 0, ivs: [], exterior: false, outside: 0, ext: 0, int: 0 }));
    g.half = Math.max(g.half, w.half);
    g.ivs.push([Math.min(along(w.a), along(w.b)), Math.max(along(w.a), along(w.b))]);
    if (w.exterior) {
      g.ext += L;
      const n = w.outside ? (axis === 'h' ? w.outside.y : w.outside.x) : 0;
      if (Math.abs(n) > 0.5) g.outside = Math.sign(n);
    } else g.int += L;
  }
  return [...groups.values()].map((g) => ({ ...g, exterior: g.ext > g.int }));
}

/**
 * A long square leg from `a` to `b` (they share x or y) across open floor
 * is better run beside a parallel wall, with a jog at each end. Returns the
 * leg's new fixed coordinate (x for a leg along y), or null to keep it.
 * Lines within 2.5" of `avoid` (other legs of the system) step further out.
 */
export function hugLeg(a: Vec2, b: Vec2, walls: RouteWall[], gap: number, avoid: number[] = []): number | null {
  const alongY = Math.abs(a.x - b.x) < 1e-6;
  if (!alongY && Math.abs(a.y - b.y) > 1e-6) return null;
  const along = (p: Vec2): number => (alongY ? p.y : p.x);
  const c0 = alongY ? a.x : a.y;
  const lo = Math.min(along(a), along(b));
  const hi = Math.max(along(a), along(b));
  const span = hi - lo;
  if (span < 96) return null;
  const at = (s: number, c: number): Vec2 => (alongY ? { x: c, y: s } : { x: s, y: c });
  const crossings = (pts: Vec2[]): number => {
    let n = 0;
    for (let i = 1; i < pts.length; i++) for (const w of walls) if (crosses(pts[i - 1], pts[i], w.a, w.b)) n++;
    return n;
  };
  let best: { c: number | null; cost: number } = { c: null, cost: OPEN_RATE * span + CROSSING * crossings([a, b]) };
  for (const g of wallLines(walls, alongY ? 'v' : 'h')) {
    const covered = coverage(g.ivs, lo, hi);
    if (covered < span * 0.5) continue;
    for (const side of [-1, 1]) {
      if (g.exterior && side === g.outside) continue;
      let c = Math.round((g.base + side * (g.half + Math.abs(gap))) * 4) / 4;
      for (let k = 0; k < 3 && avoid.some((v) => Math.abs(v - c) < 2.5); k++) c += side * 3;
      if (avoid.some((v) => Math.abs(v - c) < 2.5)) continue;
      const jog = Math.abs(c - c0);
      if (jog < 0.5 || jog > Math.max(48, span * 0.25)) continue;
      const pts = [a, at(along(a), c), at(along(b), c), b];
      const cost = 2 * jog + OPEN_RATE * (span - covered) + (g.exterior ? EXTERIOR_RATE * covered : 0) + CROSSING * crossings(pts);
      if (cost < best.cost - 1e-6) best = { c, cost };
    }
  }
  return best.c;
}

// ---------------------------------------------------------------------------
// Comb layout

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

/**
 * Orthogonal trunk-and-branch routing: a straight trunk (horizontal or
 * vertical, whichever is shorter overall) at the median of the targets'
 * cross coordinates, a leg from the source to the trunk, and a straight
 * branch from the trunk to every target. `shift` moves the trunk across
 * (e.g. to keep hot and cold apart). `axis` and `at` fix the trunk (e.g. a
 * line from chooseTrunk); `away` is the direction it moves to clear a
 * target that sits on it. Coordinates are rounded to `round`.
 */
export function combRoute(
  source: Vec2,
  targets: Vec2[],
  opts: { shift?: number; round?: number; axis?: 'h' | 'v'; at?: number; away?: number; minBranch?: number; leadAt?: number } = {},
): CombRoute {
  const shift = opts.shift ?? 0;
  const rnd = opts.round ?? 1;
  const minBranch = opts.minBranch ?? 1;
  const R = (n: number): number => Math.round(n / rnd) * rnd;
  if (!targets.length) return { mains: [], branches: [], axis: 'h', at: source.y };
  const evaluate = (axis: 'h' | 'v'): { at: number; cost: number } => {
    const along = (p: Vec2): number => (axis === 'h' ? p.x : p.y);
    const across = (p: Vec2): number => (axis === 'h' ? p.y : p.x);
    let at = opts.at !== undefined && opts.axis === axis ? Math.round(opts.at * 4) / 4 : R(median([...targets.map(across), across(source)])) + shift;
    // Keep the trunk off every target so each one gets its own branch (and riser).
    const clear = (a: number): boolean => minBranch <= 0 || targets.every((t) => Math.abs(across(t) - a) >= minBranch);
    const away = Math.sign(opts.away ?? 0);
    for (let k = 1; !clear(at) && k < 400; k++) {
      const cand = away ? at + away * k * rnd : at + (k % 2 ? 1 : -1) * Math.ceil(k / 2) * rnd;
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
  const pt = (s: number, c: number): Vec2 => (axis === 'h' ? { x: s, y: c } : { x: c, y: s });
  // The lead from the source meets the trunk at `leadAt` (beside a wall), else straight across.
  const s0 = opts.leadAt ?? along(source);
  const ss = targets.map(along);
  const hi = Math.max(s0, ...ss);
  const lo = Math.min(s0, ...ss);
  const entry = onTrunk(s0);
  const lead = cleanPoints([source, pt(s0, across(source)), entry]);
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

/**
 * Route along a chosen trunk line (see chooseTrunk / trunkAt). With `walls`,
 * a long lead from the source and long branches across open floor run
 * beside a parallel wall instead (`gap` clear of its face). `avoid` lists
 * where another system's branches leave the same line (legCoords): a branch
 * that would lie on top of one steps 3" aside and jogs into its target.
 */
export function lineRoute(source: Vec2, targets: Vec2[], line: TrunkLine, gap: number, shift: number, walls: RouteWall[] = [], avoid: number[] = []): CombRoute {
  const opts = { axis: line.axis, at: trunkAt(line, gap, shift), away: line.side || Math.sign(shift) || 1 };
  let comb = combRoute(source, targets, opts);
  if (!targets.length || (!walls.length && !avoid.length)) return comb;
  const h = comb.axis === 'h';
  const along = (p: Vec2): number => (h ? p.x : p.y);
  const across = (p: Vec2): number => (h ? p.y : p.x);
  const pt = (s: number, c: number): Vec2 => (h ? { x: s, y: c } : { x: c, y: s });
  const at = comb.at;
  // The lead: source -> trunk.
  const leadAt = hugLeg(source, pt(along(source), at), walls, gap);
  if (leadAt !== null) comb = combRoute(source, targets, { ...opts, leadAt });
  // Branches: trunk -> target.
  const trunk = comb.mains.flat().filter((p) => Math.abs(across(p) - at) < 0.01).map(along);
  const srcAlong = along(source);
  const tlo = trunk.length ? Math.min(...trunk) : srcAlong;
  const thi = trunk.length ? Math.max(...trunk) : srcAlong;
  // Where each branch leg runs (along the trunk), so moved legs don't land on another one.
  const legAt = comb.branches.map((b) => along(targets[b.target]));
  const branchTo = (i: number, t: Vec2, c: number): Vec2[] => {
    legAt[i] = c;
    const start = Math.max(tlo, Math.min(thi, c));
    return cleanPoints([pt(start, at), pt(c, at), pt(c, across(t)), t]);
  };
  comb.branches = comb.branches.map((b, i) => {
    if (b.pts.length !== 2) return b;
    const t = targets[b.target];
    const others = [...legAt.filter((_, j) => j !== i), ...avoid];
    const c = walls.length ? hugLeg(b.pts[0], t, walls, gap, others) : null;
    if (c !== null) return { target: b.target, pts: branchTo(i, t, c) };
    const s = along(t);
    if (!avoid.some((v) => Math.abs(v - s) < 1)) return b;
    // Another system's branch runs here: step aside and jog in at the end.
    for (const d of [3, -3, 6, -6]) if (!others.some((v) => Math.abs(v - (s + d)) < 1.5)) return { target: b.target, pts: branchTo(i, t, s + d) };
    return b;
  });
  return comb;
}

/** Where a route's branch legs leave its trunk (coordinates along the trunk), for lineRoute's `avoid`. */
export function legCoords(comb: CombRoute): number[] {
  const along = (p: Vec2): number => (comb.axis === 'h' ? p.x : p.y);
  return comb.branches.filter((b) => b.pts.length >= 2).map((b) => along(b.pts[b.pts.length >= 3 ? 1 : 0]));
}
