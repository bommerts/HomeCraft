// Pure deck layout (no DOM, no three.js): decking boards clipped to the
// outline, joists, rims and ledgers, beams, posts and footings, railing
// runs and posts, steps down to grade, skirt and fascia runs. Both the plan
// drawer and the 3D builder use it, and the estimator counts it.

import { add, dist, dot, lineIntersect, norm, perp, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { BOARD_THICKNESS, MAX_RISE, RUN, type ResolvedDeck } from './model';

export interface Seg {
  a: Vec2;
  b: Vec2;
}

export interface StepsLayout {
  /** Number of risers from the deck down to grade. */
  risers: number;
  rise: number;
  /** Tread boards (plan quads) and the height of each tread's top. */
  treads: { poly: Vec2[]; top: number }[];
  /** Stringer positions at the deck edge and the outward direction. */
  stringers: Vec2[];
  out: Vec2;
  /** Horizontal length of the flight. */
  run: number;
  /** The landing pad at the bottom. */
  landing: Vec2[];
  /** The gap in the edge (plan points on the deck edge). */
  a: Vec2;
  b: Vec2;
  width: number;
}

export interface DeckLayout {
  /** Absolute height of the walking surface. */
  top: number;
  grade: number;
  /** Outline (counter-clockwise). */
  outline: Vec2[];
  /** Per edge: lies against a wall of the house. */
  attached: boolean[];
  /** Board direction and the joist direction across it. */
  u: Vec2;
  v: Vec2;
  /** Decking boards (plan quads), top at `top`: the field, split at butt joints. */
  boards: Vec2[][];
  /** Border planks along the edges (plan quads, mitred at the corners). */
  borders: Vec2[][];
  /** Butt joints across the field boards (plan segments). */
  joints: Seg[];
  /** Total length of the boards (field and border). */
  boardLength: number;
  /** Outline of the framing (decking overhang removed on the open edges). */
  framing: Vec2[];
  joistTop: number;
  joistBottom: number;
  joists: Seg[];
  rims: Seg[];
  ledgers: Seg[];
  beamTop: number;
  beamBottom: number;
  /** Beam width (plies) and post size. */
  beamWidth: number;
  postSize: number;
  beams: Seg[];
  posts: Vec2[];
  /** Post footings (also under beams that sit on blocks). */
  footings: Vec2[];
  postBottom: number;
  railRuns: Seg[];
  railPosts: Vec2[];
  steps: StepsLayout | null;
  /** Open edges (not against the house, not the step opening), at the framing line. */
  skirtRuns: Seg[];
  /** Open edges of the outline (for walk-through blockers), minus the step opening. */
  openRuns: Seg[];
}

/** Default beam (2-ply 2x10) and post (6x6) sizes; a deck's own come from its settings. */
export const BEAM_PLY = 1.5;
export const BEAM_PLIES = 2;
export const BEAM_DEPTH = 9.25;
export const POST_SIZE = 5.5;
export const RAIL_POST = 3.5;
/** Railing centerline inset from the decking edge. */
export const RAIL_INSET = 2.25;
export const FOOTING_DIAMETER = 16;

/** Intervals of the line {p : dot(p, v) = t} inside a polygon, as positions along u. */
export function scanIntervals(poly: Vec2[], u: Vec2, v: Vec2, t: number): [number, number][] {
  const xs: number[] = [];
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % n];
    const tp = dot(p, v);
    const tq = dot(q, v);
    if (tp > t === tq > t) continue;
    const k = (t - tp) / (tq - tp);
    xs.push(dot(p, u) + (dot(q, u) - dot(p, u)) * k);
  }
  xs.sort((a, b) => a - b);
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < xs.length; i += 2) if (xs[i + 1] - xs[i] > 1e-6) out.push([xs[i], xs[i + 1]]);
  return out;
}

/** Move each edge i of a counter-clockwise polygon inward by insets[i]. */
export function insetPolygon(poly: Vec2[], insets: number[]): Vec2[] {
  const n = poly.length;
  const lines = poly.map((p, i) => {
    const d = norm(sub(poly[(i + 1) % n], p));
    return { p: add(p, scale(perp(d), insets[i] ?? 0)), d };
  });
  return lines.map((cur, i) => {
    const prev = lines[(i - 1 + n) % n];
    return lineIntersect(prev.p, prev.d, cur.p, cur.d) ?? cur.p;
  });
}

/** Points along a-b: both ends (inset) and evenly between, at most `spacing` apart. */
export function spaced(a: Vec2, b: Vec2, spacing: number, inset = 0): Vec2[] {
  const L = dist(a, b);
  if (L < 1e-6) return [{ ...a }];
  const u = scale(sub(b, a), 1 / L);
  const s0 = Math.min(inset, L / 2);
  const span = Math.max(0, L - 2 * s0);
  if (span < 1e-6) return [add(a, scale(u, L / 2))];
  const count = Math.max(1, Math.ceil(span / Math.max(spacing, 1) - 1e-9));
  const out: Vec2[] = [];
  for (let k = 0; k <= count; k++) out.push(add(a, scale(u, s0 + (span * k) / count)));
  return out;
}

const P = (u: Vec2, v: Vec2, s: number, t: number): Vec2 => add(scale(u, s), scale(v, t));

/** Board direction: the given angle, else along the longest edge against the house, else the longest edge. */
export function boardDirection(outline: Vec2[], attached: boolean[], angleDeg: number | null): Vec2 {
  if (angleDeg !== null && Number.isFinite(angleDeg)) {
    const a = (angleDeg * Math.PI) / 180;
    return { x: Math.cos(a), y: Math.sin(a) };
  }
  let best = -1;
  let dir: Vec2 = { x: 1, y: 0 };
  const anyAttached = attached.some(Boolean);
  outline.forEach((p, i) => {
    if (anyAttached && !attached[i]) return;
    const q = outline[(i + 1) % outline.length];
    const L = dist(p, q);
    if (L > best + 1e-6) {
      best = L;
      dir = norm(sub(q, p));
    }
  });
  // Prefer a direction pointing right / down so board lines are stable.
  if (dir.x < -1e-9 || (Math.abs(dir.x) < 1e-9 && dir.y < 0)) dir = scale(dir, -1);
  return dir;
}

/** Decking boards across a polygon: plan quads following the outline at the board ends. */
export function layBoards(outline: Vec2[], u: Vec2, width: number, gap: number): { boards: Vec2[][]; length: number } {
  const v = perp(u);
  const ts = outline.map((p) => dot(p, v));
  const tmin = Math.min(...ts);
  const tmax = Math.max(...ts);
  const boards: Vec2[][] = [];
  let length = 0;
  const pitch = width + gap;
  for (let t0 = tmin; t0 < tmax - 1e-6; t0 += pitch) {
    const t1 = Math.min(t0 + width, tmax);
    // A sliver under 1" is left out (the gap closes up).
    if (t1 - t0 < 1) break;
    const e = Math.min(0.01, (t1 - t0) / 4);
    const A = scanIntervals(outline, u, v, t0 + e);
    const B = scanIntervals(outline, u, v, t1 - e);
    const M = scanIntervals(outline, u, v, (t0 + t1) / 2);
    if (A.length === B.length && A.length === M.length) {
      for (let i = 0; i < A.length; i++) {
        boards.push([P(u, v, A[i][0], t0), P(u, v, A[i][1], t0), P(u, v, B[i][1], t1), P(u, v, B[i][0], t1)]);
        length += (A[i][1] - A[i][0] + B[i][1] - B[i][0]) / 2;
      }
    } else {
      for (const [s0, s1] of M) {
        boards.push([P(u, v, s0, t0), P(u, v, s1, t0), P(u, v, s1, t1), P(u, v, s0, t1)]);
        length += s1 - s0;
      }
    }
  }
  return { boards, length };
}

/**
 * Border planks (Chief: Number of Border Planks): rings of planks following
 * the outline's edges, mitred at the corners, one plank width and gap each;
 * none along the house with No Border Against Walls. Returns the planks, their
 * length, and the field left inside them for the ordinary planks ([] when the
 * border fills the deck).
 */
export function borderPlanks(outline: Vec2[], attached: boolean[], r: Pick<ResolvedDeck, 'borderPlanks' | 'noBorderAgainstWalls' | 'boardWidth' | 'boardGap'>): { borders: Vec2[][]; field: Vec2[]; length: number } {
  const n = outline.length;
  const bordered = outline.map((_, i) => !(attached[i] && r.noBorderAgainstWalls));
  if (r.borderPlanks <= 0 || n < 3 || !bordered.some(Boolean)) return { borders: [], field: outline, length: 0 };
  const pitch = r.boardWidth + r.boardGap;
  const dirs = outline.map((p, i) => norm(sub(outline[(i + 1) % n], p)));
  /** An inset edge that kept its direction (did not turn round on a short edge). */
  const along = (a: Vec2, b: Vec2, i: number): boolean => dot(sub(b, a), dirs[i]) > 0.25;
  const borders: Vec2[][] = [];
  let length = 0;
  for (let k = 0; k < r.borderPlanks; k++) {
    const o0 = insetPolygon(outline, bordered.map((b) => (b ? k * pitch : 0)));
    const o1 = insetPolygon(outline, bordered.map((b) => (b ? k * pitch + r.boardWidth : 0)));
    for (let i = 0; i < n; i++) {
      if (!bordered[i]) continue;
      const j = (i + 1) % n;
      const q = [o0[i], o0[j], o1[j], o1[i]];
      if (!along(q[0], q[1], i) || !along(q[3], q[2], i)) continue;
      borders.push(q);
      length += (dist(q[0], q[1]) + dist(q[3], q[2])) / 2;
    }
  }
  const field = insetPolygon(outline, bordered.map((b) => (b ? r.borderPlanks * pitch : 0)));
  const ok = field.every((p, i) => along(p, field[(i + 1) % n], i)) && polygonArea(field) > 1;
  return { borders, field: ok ? field : [], length };
}

/** Positions (along the planks) of the joist lines under them. */
export function joistLines(smin: number, smax: number, spacing: number): number[] {
  const out: number[] = [];
  for (let s = smin + spacing; s < smax - 3; s += spacing) out.push(s);
  return out;
}

/**
 * Split planks longer than `maxLen` with butt joints over joist lines (Chief:
 * Max Plank Length), staggered from row to row: the first piece of a row is
 * a full, two-thirds or one-third length in turn. Each joint leaves a 1/8"
 * gap. Planks keep their angled ends at the deck's edge.
 */
export function splitBoards(boards: Vec2[][], u: Vec2, maxLen: number, joists: number[], pitch: number): { boards: Vec2[][]; joints: Seg[]; length: number } {
  const v = perp(u);
  const out: Vec2[][] = [];
  const joints: Seg[] = [];
  let length = 0;
  const tmin = boards.length ? Math.min(...boards.map((q) => dot(q[0], v))) : 0;
  for (const q of boards) {
    const s = q.map((p) => dot(p, u));
    const t0 = dot(q[0], v);
    const t1 = dot(q[3], v);
    const start = Math.min(s[0], s[3]);
    const end = Math.max(s[1], s[2]);
    // Cuts must cross the plank where both long edges run (not in its angled ends).
    const lo = Math.max(s[0], s[3]);
    const hi = Math.min(s[1], s[2]);
    const row = Math.round((t0 - tmin) / Math.max(pitch, 1e-6));
    const cuts: number[] = [];
    if (end - start > maxLen + 1e-6) {
      let cur = start;
      let limit = maxLen * (1 - (((row % 3) + 3) % 3) / 3);
      while (end - cur > limit + 1e-6) {
        const target = cur + limit;
        const onJoist = joists.filter((j) => j > cur + 12 && j <= target + 1e-6);
        const cut = onJoist.length ? onJoist[onJoist.length - 1] : target;
        if (cut <= lo + 1 || cut >= hi - 1 || cut >= end - 12) break;
        cuts.push(cut);
        cur = cut;
        limit = maxLen;
      }
    }
    length += (s[1] - s[0] + s[2] - s[3]) / 2;
    if (!cuts.length) {
      out.push(q);
      continue;
    }
    const at = (sv: number, t: number): Vec2 => add(scale(u, sv), scale(v, t));
    const g = 1 / 16;
    let a0 = q[0];
    let b0 = q[3];
    for (const c of cuts) {
      out.push([a0, at(c - g, t0), at(c - g, t1), b0]);
      joints.push({ a: at(c, t0), b: at(c, t1) });
      a0 = at(c + g, t0);
      b0 = at(c + g, t1);
    }
    out.push([a0, q[1], q[2], b0]);
  }
  return { boards: out, joints, length };
}

/**
 * Steps from a deck edge a-b (the opening; `out` points away from the deck)
 * down to grade: equal risers no taller than 7 3/4", 11" runs, two boards per
 * tread, stringers and a concrete landing. Null when the deck is less than 3"
 * above grade or the opening is narrower than 18".
 */
export function stepsLayout(a: Vec2, b: Vec2, out: Vec2, top: number, grade: number, boardGap: number): StepsLayout | null {
  const W = dist(a, b);
  const H = top - grade;
  if (W < 18 || H <= 3) return null;
  const along = norm(sub(b, a));
  const risers = Math.max(1, Math.ceil(H / MAX_RISE - 1e-9));
  const rise = H / risers;
  const treads: StepsLayout['treads'] = [];
  const boardW = (RUN - boardGap) / 2;
  for (let k = 1; k < risers; k++) {
    const y = top - k * rise;
    for (let j = 0; j < 2; j++) {
      const d0 = (k - 1) * RUN + j * (boardW + boardGap);
      const d1 = d0 + boardW + (j === 1 ? 1 : 0);
      treads.push({ poly: [add(a, scale(out, d0)), add(b, scale(out, d0)), add(b, scale(out, d1)), add(a, scale(out, d1))], top: y });
    }
  }
  const runLen = (risers - 1) * RUN;
  const stringers = [add(a, scale(along, 1.5)), add(b, scale(along, -1.5))];
  if (W > 40) stringers.push(add(a, scale(along, W / 2)));
  const pad = 6;
  const l0 = runLen;
  const l1 = runLen + 36;
  const landing = [add(add(a, scale(along, -pad)), scale(out, l0)), add(add(b, scale(along, pad)), scale(out, l0)), add(add(b, scale(along, pad)), scale(out, l1)), add(add(a, scale(along, -pad)), scale(out, l1))];
  return { risers, rise, treads, stringers, out, run: runLen, landing, a, b, width: W };
}

/** Parts of runs outside the given openings (each opening a segment lying on a run). */
export function cutRuns(runs: Seg[], openings: Seg[]): Seg[] {
  const out: Seg[] = [];
  for (const s of runs) {
    const L = dist(s.a, s.b);
    if (L < 1e-6) continue;
    const u = scale(sub(s.b, s.a), 1 / L);
    const nrm = perp(u);
    const cuts: [number, number][] = [];
    for (const o of openings) {
      // Only openings along this run (parallel, within a few inches of its line).
      if (Math.abs(dot(sub(o.a, s.a), nrm)) > 4 || Math.abs(dot(sub(o.b, s.a), nrm)) > 4) continue;
      const t0 = dot(sub(o.a, s.a), u);
      const t1 = dot(sub(o.b, s.a), u);
      const lo = Math.max(0, Math.min(t0, t1));
      const hi = Math.min(L, Math.max(t0, t1));
      if (hi - lo > 0.5) cuts.push([lo, hi]);
    }
    cuts.sort((x, y) => x[0] - y[0]);
    let cur = 0;
    for (const [lo, hi] of cuts) {
      if (lo - cur > 1) out.push({ a: add(s.a, scale(u, cur)), b: add(s.a, scale(u, lo)) });
      cur = Math.max(cur, hi);
    }
    if (L - cur > 1) out.push({ a: add(s.a, scale(u, cur)), b: s.b });
  }
  return out;
}

export interface LayoutInput {
  outline: Vec2[];
  attached: boolean[];
  /** Absolute floor height of the deck's level. */
  levelElevation: number;
  grade: number;
  deck: ResolvedDeck;
  /** Board angle in degrees, or null for automatic. */
  boardAngle: number | null;
}

export function deckLayout(input: LayoutInput): DeckLayout {
  const { grade, deck: r } = input;
  let outline = input.outline;
  let attached = input.attached;
  if (polygonArea(outline) < 0) {
    outline = [...outline].reverse();
    attached = [...attached].reverse();
    attached.push(attached.shift()!);
  }
  const n = outline.length;
  const top = input.levelElevation + r.rel;
  const empty: DeckLayout = {
    top,
    grade,
    outline,
    attached,
    u: { x: 1, y: 0 },
    v: { x: 0, y: 1 },
    boards: [],
    borders: [],
    joints: [],
    boardLength: 0,
    framing: outline,
    joistTop: top,
    joistBottom: top,
    joists: [],
    rims: [],
    ledgers: [],
    beamTop: top,
    beamBottom: top,
    beamWidth: r.beamWidth,
    postSize: r.postWidth,
    beams: [],
    posts: [],
    footings: [],
    postBottom: grade,
    railRuns: [],
    railPosts: [],
    steps: null,
    skirtRuns: [],
    openRuns: [],
  };
  if (n < 3 || Math.abs(polygonArea(outline)) < 1) return empty;
  const edge = (i: number): Seg => ({ a: outline[i], b: outline[(i + 1) % n] });

  // Steps first: they open a gap in the railing, skirt and blockers of their edge.
  let steps: StepsLayout | null = null;
  if (r.kind !== 'patio' && r.steps && top - grade > 3) {
    const e = edge(r.steps.edge);
    const L = dist(e.a, e.b);
    const along = norm(sub(e.b, e.a));
    const out = { x: along.y, y: -along.x };
    const W = Math.min(r.steps.width, L - 2);
    if (W >= 18) {
      const c = Math.min(L - W / 2, Math.max(W / 2, r.steps.at * L));
      steps = stepsLayout(add(e.a, scale(along, c - W / 2)), add(e.a, scale(along, c + W / 2)), out, top, grade, r.boardGap);
    }
  }
  /** Split a run along edge i around the step opening (projected onto the run). */
  const minusSteps = (s: Seg, i: number): Seg[] => {
    if (!steps || !r.steps || r.steps.edge !== i) return [s];
    const L = dist(s.a, s.b);
    if (L < 1e-6) return [];
    const d = scale(sub(s.b, s.a), 1 / L);
    const t0 = dot(sub(steps.a, s.a), d);
    const t1 = dot(sub(steps.b, s.a), d);
    const out: Seg[] = [];
    if (t0 > 1) out.push({ a: s.a, b: add(s.a, scale(d, t0)) });
    if (t1 < L - 1) out.push({ a: add(s.a, scale(d, t1)), b: s.b });
    return out;
  };

  const openRuns: Seg[] = [];
  for (let i = 0; i < n; i++) if (!attached[i]) openRuns.push(...minusSteps(edge(i), i));

  if (r.kind === 'patio') return { ...empty, steps: null, openRuns: [] };

  // Decking: border planks along the edges, the field inside them (split at butt joints below).
  const u = boardDirection(outline, attached, input.boardAngle);
  const v = perp(u);
  const deckingParts = borderPlanks(outline, attached, r);
  const field = deckingParts.field.length >= 3 ? layBoards(deckingParts.field, u, r.boardWidth, r.boardGap) : { boards: [], length: 0 };

  // Framing: the decking overhangs the rims on the open edges.
  const framing = insetPolygon(
    outline,
    attached.map((x) => (x ? 0 : r.overhang)),
  );
  const joistTop = top - BOARD_THICKNESS;
  const joistBottom = joistTop - r.joistDepth;
  const rims: Seg[] = [];
  const ledgers: Seg[] = [];
  const fn = framing.length;
  for (let i = 0; i < fn; i++) {
    const a = framing[i];
    const b = framing[(i + 1) % fn];
    if (dist(a, b) < 1) continue;
    (attached[i] ? ledgers : rims).push({ a, b });
  }
  // Joists run across the boards, between the rims.
  const joists: Seg[] = [];
  const ss = framing.map((p) => dot(p, u));
  const smin = Math.min(...ss);
  const smax = Math.max(...ss);
  for (let s = smin + r.joistSpacing; s < smax - 3; s += r.joistSpacing) {
    for (const [t0, t1] of scanIntervals(framing, v, u, s)) {
      if (t1 - t0 < 4) continue;
      joists.push({ a: P(u, v, s, t0 + 1.5), b: P(u, v, s, t1 - 1.5) });
    }
  }

  // Field planks longer than the maximum are butt-jointed over joists, staggered row to row.
  const { boards, joints, length: fieldLength } = r.maxPlankLength
    ? splitBoards(field.boards, u, r.maxPlankLength, joistLines(smin, smax, r.joistSpacing), r.boardWidth + r.boardGap)
    : { boards: field.boards, joints: [] as Seg[], length: field.length };
  const length = fieldLength + deckingParts.length;

  // Beams parallel to the boards, under the joists (or with them, tops level; also when a low deck has no room below).
  const beamDepth = r.beamDepth;
  let beamTop = r.beamPosition === 'with' ? joistTop : joistBottom;
  let beamBottom = beamTop - beamDepth;
  const beams: Seg[] = [];
  const posts: Vec2[] = [];
  const footings: Vec2[] = [];
  const postBottom = grade + 2;
  if (beamBottom < grade + 4) {
    beamTop = joistTop;
    beamBottom = beamTop - beamDepth;
  }
  if (r.beams && beamBottom > grade - 6) {
    const tsF = framing.map((p) => dot(p, v));
    const tmin = Math.min(...tsF);
    const tmax = Math.max(...tsF);
    const span = tmax - tmin;
    const setback = Math.min(r.beamEdgeOffset, span / 4);
    const houseTs: number[] = [];
    for (let i = 0; i < fn; i++) if (attached[i]) houseTs.push((dot(framing[i], v) + dot(framing[(i + 1) % fn], v)) / 2);
    const positions: number[] = [];
    if (houseTs.length) {
      const houseLow = houseTs.reduce((s, t) => s + t, 0) / houseTs.length < (tmin + tmax) / 2;
      const near = houseLow ? tmin : tmax;
      const far = houseLow ? tmax - setback : tmin + setback;
      const D = Math.abs(far - near);
      const nb = Math.max(1, Math.ceil(D / r.beamSpacing - 1e-9));
      for (let k = 1; k <= nb; k++) positions.push(near + ((far - near) * k) / nb);
    } else {
      const D = span - 2 * setback;
      const nb = Math.max(1, Math.ceil(D / r.beamSpacing - 1e-9));
      for (let k = 0; k <= nb; k++) positions.push(tmin + setback + (D * k) / nb);
    }
    for (const t of positions) {
      for (const [s0, s1] of scanIntervals(framing, u, v, t)) {
        if (s1 - s0 < 12) continue;
        beams.push({ a: P(u, v, s0 + 0.75, t), b: P(u, v, s1 - 0.75, t) });
      }
    }
    for (const b of beams) {
      for (const p of spaced(b.a, b.b, r.postSpacing, r.postWidth / 2 + 3)) {
        if (footings.some((q) => dist(p, q) < 6) || posts.some((q) => dist(p, q) < 6)) continue;
        if (r.footings) footings.push(p);
        if (r.posts && beamBottom - postBottom > 1) posts.push(p);
      }
    }
  }

  // Railings on the open edges, inset from the decking edge.
  const railRuns: Seg[] = [];
  const railPosts: Vec2[] = [];
  if (r.railing) {
    const line = insetPolygon(
      outline,
      outline.map(() => RAIL_INSET),
    );
    for (let i = 0; i < n; i++) {
      if (attached[i]) continue;
      const run = { a: line[i], b: line[(i + 1) % n] };
      // Very short edges can flip when inset: no railing there.
      if (dist(run.a, run.b) < 6 || dot(sub(run.b, run.a), sub(outline[(i + 1) % n], outline[i])) <= 0) continue;
      for (const s of minusSteps(run, i)) {
        if (dist(s.a, s.b) < 4) continue;
        railRuns.push(s);
        for (const p of spaced(s.a, s.b, 72)) if (!railPosts.some((q) => dist(p, q) < 3)) railPosts.push(p);
      }
    }
  }

  // Skirt along the open framing edges.
  const skirtRuns: Seg[] = [];
  for (let i = 0; i < fn; i++) {
    if (attached[i]) continue;
    const a = framing[i];
    const b = framing[(i + 1) % fn];
    if (dist(a, b) < 1) continue;
    skirtRuns.push(...minusSteps({ a, b }, i));
  }

  return {
    top,
    grade,
    outline,
    attached,
    u,
    v,
    boards,
    borders: deckingParts.borders,
    joints,
    boardLength: length,
    framing,
    joistTop,
    joistBottom,
    joists,
    rims,
    ledgers,
    beamTop,
    beamBottom,
    beamWidth: r.beamWidth,
    postSize: r.postWidth,
    beams,
    posts,
    footings,
    postBottom,
    railRuns,
    railPosts,
    steps,
    skirtRuns,
    openRuns,
  };
}

/** Is a plan segment lying along (within tol of) one of the given face segments? */
export function alongFaces(a: Vec2, b: Vec2, faces: Seg[], tol = 2): boolean {
  const L = dist(a, b);
  if (L < 1e-6) return false;
  const samples = [0.2, 0.5, 0.8].map((t) => add(a, scale(sub(b, a), t)));
  return samples.every((p) =>
    faces.some((f) => {
      const d = sub(f.b, f.a);
      const l2 = dot(d, d);
      if (l2 < 1e-9) return false;
      const t = dot(sub(p, f.a), d) / l2;
      if (t < -0.01 || t > 1.01) return false;
      const q = add(f.a, scale(d, t));
      return dist(p, q) <= tol;
    }),
  );
}
