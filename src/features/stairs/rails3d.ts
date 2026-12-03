// Railings in 3D: newel posts, balusters, handrail and bottom rail; Open
// (newels only) and Open with Middle Rail; or panels: a solid half-wall with
// a cap, glass panels or cable infill. Shared by stair railings, stairwell
// guards and railing walls. A run is a list of straight segments with
// reference heights at their ends (the nosing line on stairs, the floor for
// level railings); the rail top sits `height` above it.

import { add, dist, scale, sub, type Vec2 } from '../../core/geometry';
import { MeshAcc } from './mesh';
import { BALUSTER_WIDTH, HANDRAIL_HEIGHT, HANDRAIL_WIDTH, type RailStyle } from './model';

export interface RailSeg3 {
  a: Vec2;
  b: Vec2;
  /** Absolute reference heights at a and b (rail top = reference + height). */
  ya: number;
  yb: number;
  /** Absolute height of the surface under the point at fraction t of the segment (baluster bottoms). */
  floorAt(t: number): number;
  /** Baluster spacing along the segment. */
  spacing: number;
  /** Infill bottom follows the slope (stairs) rather than a level bottom rail. */
  sloped?: boolean;
  /** Lowest point anything may reach (the floor the segment starts from). */
  bottom?: number;
}

export interface RailPost {
  p: Vec2;
  /** Absolute bottom of the post and the reference height of the rail at it. */
  y0: number;
  ref: number;
}

export interface RailSpec {
  style: RailStyle;
  /** Rail top above the reference. */
  height: number;
  postSize: number;
  /** Add a bottom rail (level railings). */
  bottomRail: boolean;
  /** Maximum distance between posts (intermediate posts are added); 0 = only the given posts. */
  maxPostSpacing: number;
  /** Solid style: half the thickness of the half-wall. Default 2.25". */
  wallHalf?: number;
  /** Newel posts (Chief: Has Newel Posts). Default true. */
  newels?: boolean;
  /** Baluster width. Default 1 1/4". */
  balusterSize?: number;
  /** Handrail width and height. Defaults 2 1/2" x 1 3/4". */
  railW?: number;
  railH?: number;
}

export interface RailAccs {
  rail: MeshAcc;
  baluster: MeshAcc;
  newel: MeshAcc;
  panel: MeshAcc;
}

export const newRailAccs = (): RailAccs => ({ rail: new MeshAcc(), baluster: new MeshAcc(), newel: new MeshAcc(), panel: new MeshAcc() });

const POST_CAP = 2;
/** Open styles keep newels at most this far apart when no spacing is given. */
const OPEN_POST_SPACING = 48;

/** Positions (fractions) of intermediate posts on a segment so posts are at most `max` apart. */
function intermediate(len: number, max: number): number[] {
  if (!(max > 0) || len <= max) return [];
  const k = Math.ceil(len / max);
  const out: number[] = [];
  for (let i = 1; i < k; i++) out.push(i / k);
  return out;
}

/** Styles whose posts carry the railing (they need posts at least every few feet). */
const postBorne = (style: RailStyle): boolean => style === 'glass' || style === 'cable' || style === 'open' || style === 'middle';

/** Build one railing run into the accumulators. */
export function buildRailRun(acc: RailAccs, segs: RailSeg3[], posts: RailPost[], spec: RailSpec): void {
  const H = spec.height;
  const RAIL_W = spec.railW ?? HANDRAIL_WIDTH;
  const RAIL_H = spec.railH ?? HANDRAIL_HEIGHT;
  const BAL = spec.balusterSize ?? BALUSTER_WIDTH;
  const allPosts: RailPost[] = [...posts];
  for (const s of segs) {
    const len = dist(s.a, s.b);
    if (len < 0.5) continue;
    const u = scale(sub(s.b, s.a), 1 / len);
    const at = (t: number): Vec2 => add(s.a, scale(sub(s.b, s.a), t));
    const refAt = (t: number): number => s.ya + (s.yb - s.ya) * t;
    // Breaks along the segment: its ends and intermediate posts.
    const spacing = spec.maxPostSpacing || (postBorne(spec.style) ? (spec.style === 'open' || spec.style === 'middle' ? OPEN_POST_SPACING : 48) : 0);
    const mids = postBorne(spec.style) || spec.maxPostSpacing > 0 ? intermediate(len, spacing) : [];
    for (const t of mids) allPosts.push({ p: at(t), y0: s.floorAt(t), ref: refAt(t) });
    const stops = [0, ...mids, 1];
    if (spec.style === 'solid') {
      // A half-wall up to the cap; on stairs it starts below the nosing line to hide the stringer.
      const yb0 = (t: number): number => (s.sloped ? Math.max(refAt(t) - 10, s.bottom ?? -Infinity) : s.floorAt(t));
      const half = spec.wallHalf ?? 2.25;
      acc.panel.slab(s.a, s.b, half, yb0(0), s.ya + H - 1.5, yb0(1), s.yb + H - 1.5);
      acc.rail.slab(s.a, s.b, half + 0.75, s.ya + H - 1.5, s.ya + H, s.yb + H - 1.5, s.yb + H);
      continue;
    }
    // Handrail (and bottom rail on level railings).
    acc.rail.slab(s.a, s.b, RAIL_W / 2, s.ya + H - RAIL_H, s.ya + H, s.yb + H - RAIL_H, s.yb + H);
    const bottom = spec.bottomRail && !s.sloped ? 3.5 : 0;
    if (bottom) acc.rail.slab(s.a, s.b, 1.5 / 2 + 0.5, s.floorAt(0) + 2, s.floorAt(0) + bottom, s.floorAt(1) + 2, s.floorAt(1) + bottom);
    const lowAt = (t: number): number => (s.sloped ? refAt(t) + 2 : s.floorAt(t) + Math.max(bottom, 2));
    const highAt = (t: number): number => refAt(t) + H - RAIL_H;
    if (spec.style === 'open') continue;
    if (spec.style === 'middle') {
      const mid = (t: number): number => (lowAt(t) + highAt(t)) / 2;
      acc.rail.slab(s.a, s.b, Math.max(0.25, RAIL_W / 2 - 0.5), mid(0) - 0.75, mid(0) + 0.75, mid(1) - 0.75, mid(1) + 0.75);
      continue;
    }
    if (spec.style === 'glass') {
      for (let i = 0; i + 1 < stops.length; i++) {
        const t0 = stops[i] + spec.postSize / 2 / len + 0.25 / len;
        const t1 = stops[i + 1] - spec.postSize / 2 / len - 0.25 / len;
        if (t1 <= t0) continue;
        acc.panel.slab(at(t0), at(t1), 0.25, lowAt(t0) + 1, highAt(t0) - 1, lowAt(t1) + 1, highAt(t1) - 1);
      }
      continue;
    }
    if (spec.style === 'cable') {
      const span = highAt(0) - lowAt(0);
      const k = Math.max(2, Math.floor(span / 3));
      for (let c = 1; c <= k; c++) {
        const f = c / (k + 1);
        const ya = lowAt(0) + (highAt(0) - lowAt(0)) * f;
        const yb = lowAt(1) + (highAt(1) - lowAt(1)) * f;
        acc.baluster.slab(s.a, s.b, 0.125, ya - 0.125, ya + 0.125, yb - 0.125, yb + 0.125);
      }
      continue;
    }
    // Balusters, evenly spaced, clear of the posts.
    const n = Math.max(1, Math.round(len / Math.max(2, s.spacing)));
    for (let k = 0; k < n; k++) {
      const t = (k + 0.5) / n;
      const d = t * len;
      if (spec.newels !== false && stops.some((st) => Math.abs(st * len - d) < spec.postSize / 2 + BAL)) continue;
      const p = at(t);
      const y0 = s.sloped ? s.floorAt(t) : s.floorAt(t) + bottom;
      const y1 = highAt(t);
      if (y1 - y0 > 1) acc.baluster.post(p, u, BAL, y0, y1);
    }
  }
  if (spec.newels === false) return;
  // Posts (deduplicated by position).
  const seen: RailPost[] = [];
  for (const p of allPosts) {
    if (seen.some((q) => dist(q.p, p.p) < 1)) continue;
    seen.push(p);
    const dirAt = segs.find((s) => dist(s.a, p.p) < 1 || dist(s.b, p.p) < 1) ?? segs[0];
    const u = dirAt ? sub(dirAt.b, dirAt.a) : { x: 1, y: 0 };
    const top = p.ref + H + (spec.style === 'solid' ? 1 : POST_CAP);
    acc.newel.post(p.p, u, spec.postSize, p.y0, top);
  }
}
