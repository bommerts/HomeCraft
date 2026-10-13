// Geometry of corner trim (Chief Architect's Corner Boards and Quoins
// [M p.964–968]): the corners of wall surfaces where trim can go, the
// L-shaped plan section of a board or quoin wrapped around a corner, and the
// courses of a quoin stack. Pure, unit-tested, no DOM.

import { add, dist, lineIntersect, norm, scale, sub, teePoints, type Vec2 } from '../../core/geometry';

/** A corner of wall surfaces: two faces meeting at `p`, with the air on one side. */
export interface TrimCorner {
  p: Vec2;
  /** Unit direction along the first face, running into the corner. */
  u1: Vec2;
  /** Unit direction along the second face, running out of the corner. */
  u2: Vec2;
  /** Unit normals of the two faces, pointing away from the wall (into the air). */
  o1: Vec2;
  o2: Vec2;
  /** An outside corner: the walls wrap around it (the air side is more than 180°). */
  outside: boolean;
}

/** Gaps within this many degrees of straight are not corners (collinear wall joints). */
export const MIN_TURN_DEG = 10;

/** The wall data corner finding needs. */
export interface CornerWall {
  id: string;
  a: Vec2;
  b: Vec2;
  thickness: number;
}

/** A corner between two walls meeting at a joint, on one side of the joint. */
export interface WallCorner extends TrimCorner {
  /** The joint (wall centrelines). */
  node: Vec2;
  /** The wall of the first face and of the second. */
  wall1: string;
  wall2: string;
}

/** Endpoints this close are one joint. */
const JOINT_EPS = 0.5;

/**
 * Every corner of wall surfaces: at each joint of two or more walls, the
 * faces either side of each gap between neighbouring walls meet at a corner
 * (an outside corner where the gap is more than 180°, an inside corner where
 * it is less). Straight joints and free wall ends have none. A wall that
 * others end on the middle of (a T: Chief keeps it whole) counts as two
 * ends there, as if it were split. This needs no rooms, so trim keeps its
 * corner while walls are being edited.
 */
export function wallCorners(walls: CornerWall[], minTurnDeg = MIN_TURN_DEG): WallCorner[] {
  interface End {
    w: CornerWall;
    d: Vec2;
    ang: number;
  }
  const nodes: { p: Vec2; ends: End[] }[] = [];
  const nodeAt = (p: Vec2): { p: Vec2; ends: End[] } => {
    let n = nodes.find((x) => dist(x.p, p) < JOINT_EPS);
    if (!n) nodes.push((n = { p, ends: [] }));
    return n;
  };
  const real = walls.filter((w) => dist(w.a, w.b) >= 1);
  for (const w of real) {
    const d = norm(sub(w.b, w.a));
    nodeAt(w.a).ends.push({ w, d, ang: Math.atan2(d.y, d.x) });
    const back = scale(d, -1);
    nodeAt(w.b).ends.push({ w, d: back, ang: Math.atan2(back.y, back.x) });
  }
  // A wall running on through a T: both ways out of the joint.
  for (const [id, pts] of teePoints(real)) {
    const w = real.find((x) => x.id === id)!;
    const d = norm(sub(w.b, w.a));
    const back = scale(d, -1);
    for (const p of pts) {
      const node = nodeAt(p);
      if (node.ends.some((e) => e.w === w)) continue;
      node.ends.push({ w, d, ang: Math.atan2(d.y, d.x) }, { w, d: back, ang: Math.atan2(back.y, back.x) });
    }
  }
  const tol = (minTurnDeg * Math.PI) / 180;
  const out: WallCorner[] = [];
  for (const node of nodes) {
    const m = node.ends.length;
    if (m < 2) continue;
    const ends = [...node.ends].sort((x, y) => x.ang - y.ang);
    for (let i = 0; i < m; i++) {
      // The gap turning counter-clockwise (in x/y algebra) from wall A to wall B.
      const A = ends[i];
      const B = ends[(i + 1) % m];
      if (A.w === B.w) continue;
      let gap = B.ang - A.ang;
      if (gap <= 1e-9) gap += Math.PI * 2;
      if (gap < tol || Math.abs(gap - Math.PI) < tol) continue;
      // A's face on its counter-clockwise side and B's on its clockwise side bound the gap.
      const o1 = { x: -A.d.y, y: A.d.x };
      const o2 = { x: B.d.y, y: -B.d.x };
      const p = lineIntersect(add(node.p, scale(o1, A.w.thickness / 2)), A.d, add(node.p, scale(o2, B.w.thickness / 2)), B.d);
      if (!p || dist(p, node.p) > Math.max(A.w.thickness, B.w.thickness) * 4 + 1) continue;
      out.push({ p, node: node.p, u1: scale(A.d, -1), u2: B.d, o1, o2, outside: gap > Math.PI, wall1: A.w.id, wall2: B.w.id });
    }
  }
  return out;
}

/**
 * The plan section of trim wrapped around a corner: `a` along the first
 * face, `b` along the second, `t` thick, mitred where the two legs meet
 * (an L for outside and inside corners alike). Null for a degenerate corner.
 */
export function cornerSection(c: TrimCorner, a: number, b: number, t: number): Vec2[] | null {
  if (!(a > 0) || !(b > 0) || !(t > 0)) return null;
  const miter = lineIntersect(add(c.p, scale(c.o1, t)), c.u1, add(c.p, scale(c.o2, t)), c.u2);
  if (!miter || dist(miter, c.p) > t * 20) return null;
  const a0 = sub(c.p, scale(c.u1, a));
  const b0 = add(c.p, scale(c.u2, b));
  return [a0, c.p, b0, add(b0, scale(c.o2, t)), miter, add(a0, scale(c.o1, t))];
}

/** Chief's quoin styles. */
export type QuoinStyle = 'uniform' | 'staggered' | 'mirrored';

export interface QuoinCourse {
  /** Bottom and top of the block, from the bottom of the stack. */
  y0: number;
  y1: number;
  /** Length along the first and second faces. */
  a: number;
  b: number;
}

/**
 * The blocks of a quoin stack `height` tall: courses `blockHeight` high with
 * `gap` between them, from the bottom up (whole blocks only). Uniform blocks
 * are `width` on both faces; Staggered alternate long and short (half the
 * width) legs; Mirrored alternate two long and two short legs; `swap`
 * changes which comes first.
 */
export function quoinCourses(height: number, blockHeight: number, gap: number, width: number, style: QuoinStyle, swap = false): QuoinCourse[] {
  const out: QuoinCourse[] = [];
  if (!(height > 0) || !(blockHeight > 0) || !(width > 0)) return out;
  const g = Math.max(0, gap || 0);
  const count = Math.floor((height + g + 1e-6) / (blockHeight + g));
  const short = width / 2;
  for (let k = 0; k < count && k < 500; k++) {
    const y0 = k * (blockHeight + g);
    const odd = (k % 2 === 1) !== swap;
    let a = width;
    let b = width;
    if (style === 'staggered') {
      a = odd ? short : width;
      b = odd ? width : short;
    } else if (style === 'mirrored') {
      a = b = odd ? short : width;
    }
    out.push({ y0, y1: y0 + blockHeight, a, b });
  }
  return out;
}
