// Test helper: parity fixtures for whole walls at T-junctions. Only for
// *.test.ts files (like ui/chief-test-env.ts).
//
// Chief Architect X18 keeps a wall whole where another wall's end meets its
// middle (a T-junction): only Add Break divides walls, and collinear walls of
// one specification merge (Auto Merge Collinear Walls). addWallPieces keeps
// walls whole there too, but plans drawn before it did have their hosts
// split at every T, so every feature must give the same results for both
// forms of a plan:
//
//   split  the plan as older plans have it (hosts split at every T: build it
//          with addSplitWall, which adds walls as addWall used to)
//   whole  wholeForm(split): each host split only because of a T merged back
//          into one wall, as Chief keeps it (never across a crossing, never
//          pieces whose specifications or tops differ); Auto Merge Collinear
//          Walls asked to merge at every joint (requestEveryJoint, in a
//          commit) turns split into the same walls
//   drawn  drawnForm(builder): the same plan drawn fresh with today's addWall
//          (addSplitWall adds walls as addWall does meanwhile). Also whole at
//          every T, and it makes shapes wholeForm never does: a wall with
//          others ending on it from both sides at one point, and a stem on a
//          joint where two collinear walls meet end to end
//
// Fixtures (FIXTURES, by name), all built with addSplitWall:
//   sample    samplePlan(addSplitWall)
//   ell       an L: the box's right wall is exterior above the wing that
//             tees into it and interior beside it; walls tee into it from
//             both sides, and a T lands on a T
//   garage    a house with a garage teeing into its right wall (exterior,
//             garage, exterior along that wall), a painted face, a wall
//             material region and a dimension anchored to that wall
//   deck      deck railings around a deck, one railing teeing into another
//             and into the house wall
//   twoFloor  two floors with different interior walls; an X crossing on
//             Floor 1 that stays split in both forms
//   raked     a raked wall with walls teeing into it from both sides, a
//             stepped wall (two heights) meeting a stem, openings near the T's
//   crossEnds a wall across a box with walls ending on its middle from both
//             sides in line (whole form drawn: wholeIsDrawn)
// Ids are stable (L1, w1, o1, r1...); the whole form keeps the id of the
// first piece of each wall and drops the others (drawn, walls are numbered
// as drawn; openings, room tags and levels keep their ids).
//
// bothForms(builder) loads the split and whole forms into PlanStores the way
// the app opens a plan (every registry loaded; migrations and normalizers
// run, so wall types, foundations, roofs... are derived for each form
// separately); its whole form is the drawn one with `drawn: true`, and by
// default for crossEnds. fixtureApp(store) gives estimators, drawers and
// the like an App to run in. bothForms checks that the split form has no
// T-junction left and the whole form has some, so every parity test
// compares a genuinely split plan.
//
// How a feature test compares the two forms: by geometry, never by wall id
// (a whole wall carries one piece's id and the other pieces are gone).
// Key outputs by where they are: ptKey, segKey (either direction), polyKey
// (any start vertex; `collinear: false` drops vertices where a straight
// side was cut at a T), and joinSegments (collinear touching pieces joined,
// so a run cut at a T compares equal to the whole run). Rooms keep their
// ids in both forms (tag ids, or "auto:" ids from their position). Compare
// totals and per-room quantities with toBeCloseTo, counts per kind. E.g.:
//
//   const { split, whole } = await bothForms(ellPlan);
//   const lines = (s: PlanStore) => sortedKeys(joinSegments(foundationLines(s)));
//   expect(lines(whole)).toEqual(lines(split));

/* eslint-disable @typescript-eslint/no-explicit-any */
import type { App } from './app';
import { setApp } from './app';
import { add, closestOnSegment, cross, dist, dot, norm, samePoint, scale, sub, teePoints, type Vec2 } from './geometry';
import { LocalPrefs } from './prefs';
import {
  addLevel,
  addWall,
  clone,
  emptyPlan,
  mergeCollinearWalls,
  newId,
  PlanStore,
  requestWallMerge,
  samplePlan,
  splitWall,
  type OpeningKind,
  type Opening,
  type PlanData,
  type Wall,
  type WallMerge,
} from './model';
import { buildAnchorWorld, resolveAnchor, type AnchorWorld } from '../features/annotations/anchors';
import type { DimAnchor } from '../features/annotations/types';

export type PlanBuilder = () => PlanData;

const P = (x: number, y: number): Vec2 => ({ x, y });
const EXT = 6;
const INT = 4.5;
const H = 96;

// ---------------------------------------------------------------------------
// Building fixtures

const round3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

/** Split each wall on the level whose middle p lands on, there (as addWall did at a T; only for addSplitWall). */
function splitAtPoint(d: PlanData, p: Vec2, levelId: string): void {
  for (const w of [...d.walls]) {
    if (w.levelId !== levelId || samePoint(w.a, p) || samePoint(w.b, p)) continue;
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d < 0.5) splitWall(d, w, c.point);
  }
}

/** While set (drawnForm), addSplitWall adds walls as addWall does. */
let drawing = false;

/**
 * Add a wall as addWall did before walls stayed whole at T-junctions, to
 * build plans in the split form older plans have: the walls the new one
 * starts or ends on the middle of are split there, and the new wall is
 * broken where other walls end on its middle (a raked top, `heightB`, is
 * cut at its height there). addWall does the rest (collinear walls, room
 * dividers, crossings), asking Auto Merge Collinear Walls for nothing (as no
 * merging was done then). Returns the first new piece, as addWall does.
 * Inside drawnForm it is addWall.
 */
export function addSplitWall(d: PlanData, levelId: string, a: Vec2, b: Vec2, thickness: number, height: number, extra: Partial<Wall> = {}): Wall {
  const L = dist(a, b);
  if (drawing || L < 1) return addWall(d, levelId, a, b, thickness, height, extra);
  splitAtPoint(d, a, levelId);
  splitAtPoint(d, b, levelId);
  const u = scale(sub(b, a), 1 / L);
  const on = (q: Vec2): boolean => Math.abs(cross(u, sub(q, a))) < 0.5;
  const cuts = d.walls
    .filter((w) => w.levelId === levelId && !(on(w.a) && on(w.b)))
    .flatMap((w) => [w.a, w.b].filter(on).map((q) => dot(sub(q, a), u)))
    .filter((t) => t > 0.5 && t < L - 0.5)
    .sort((m, n) => m - n);
  const ts = [0];
  for (const t of cuts) if (t - ts[ts.length - 1] > 0.5) ts.push(t);
  ts.push(L);
  const at = (t: number): Vec2 => (t <= 0 ? { ...a } : t >= L ? { ...b } : round3(add(a, scale(u, t))));
  const hb = (extra as { heightB?: number }).heightB;
  const raked = typeof hb === 'number' && Math.abs(hb - height) > 0.01;
  const top = (t: number): number => (t <= 0 ? height : t >= L ? hb! : Math.round((height + ((hb! - height) * t) / L) * 1000) / 1000);
  let first: Wall | null = null;
  for (let i = 0; i + 1 < ts.length; i++) {
    const own: Partial<Wall> & { heightB?: number } = { ...extra };
    if (raked) {
      delete own.heightB;
      if (Math.abs(top(ts[i + 1]) - top(ts[i])) > 0.01) own.heightB = top(ts[i + 1]);
    }
    const w = addWall(d, levelId, at(ts[i]), at(ts[i + 1]), thickness, raked ? top(ts[i]) : height, own, { merge: false });
    first ??= w;
  }
  return first!;
}

/** How many T-junctions (a wall end on another wall's middle) the walls of each level make. */
function teeCount(d: PlanData): number {
  let n = 0;
  for (const l of d.levels) for (const pts of teePoints(d.walls.filter((w) => w.levelId === l.id)).values()) n += pts.length;
  return n;
}

/** Put an opening centred at plan point `at` into the wall (piece) there. */
function place(d: PlanData, levelId: string, at: Vec2, kind: OpeningKind, extra: Partial<Opening> = {}): void {
  const w = d.walls.find((x) => x.levelId === levelId && closestOnSegment(at, x.a, x.b).d < 0.5 && dist(at, x.a) > 1 && dist(at, x.b) > 1);
  if (!w) throw new Error(`No wall at ${at.x},${at.y}`);
  const size = kind === 'door' ? { width: 32, height: 80, sill: 0 } : kind === 'window' ? { width: 36, height: 48, sill: 32 } : { width: 36, height: 80, sill: 0 };
  d.openings.push({ id: newId('o'), wallId: w.id, kind, offset: dist(w.a, at), ...size, ...extra });
}

/** Walls of a closed polygon through `pts`, in order. */
function loop(d: PlanData, levelId: string, pts: Vec2[], thickness = EXT, height = H): void {
  for (let i = 0; i < pts.length; i++) addSplitWall(d, levelId, pts[i], pts[(i + 1) % pts.length], thickness, height);
}

function tag(d: PlanData, levelId: string, at: Vec2, name: string, type: string): void {
  d.roomTags.push({ id: newId('r'), levelId, at, name, type });
}

/** The walls on a level lying along segment ab (the pieces of one wall line), from a to b. */
function piecesAlong(d: PlanData, levelId: string, a: Vec2, b: Vec2): Wall[] {
  const u = norm(sub(b, a));
  return d.walls
    .filter((w) => w.levelId === levelId && closestOnSegment(w.a, a, b).d < 0.5 && closestOnSegment(w.b, a, b).d < 0.5)
    .sort((m, n) => dot(sub(m.a, a), u) + dot(sub(m.b, a), u) - dot(sub(n.a, a), u) - dot(sub(n.b, a), u));
}

/** Give levels, walls, openings and room tags stable ids (L1, w1, o1, r1...), in array order. */
function stableIds(d: PlanData): PlanData {
  const ids = new Map<string, string>();
  d.levels.forEach((l, i) => ids.set(l.id, `L${i + 1}`));
  d.walls.forEach((w, i) => ids.set(w.id, `w${i + 1}`));
  d.openings.forEach((o, i) => ids.set(o.id, `o${i + 1}`));
  d.roomTags.forEach((t, i) => ids.set(t.id, `r${i + 1}`));
  const id = (x: string): string => ids.get(x) ?? x;
  for (const l of d.levels) l.id = id(l.id);
  for (const w of d.walls) Object.assign(w, { id: id(w.id), levelId: id(w.levelId) });
  for (const o of d.openings) Object.assign(o, { id: id(o.id), wallId: id(o.wallId) });
  for (const t of d.roomTags) Object.assign(t, { id: id(t.id), levelId: id(t.levelId) });
  for (const o of d.objects) o.levelId = id(o.levelId);
  const materials: Record<string, string> = {};
  for (const [k, m] of Object.entries(d.materials)) {
    const i = k.indexOf(':');
    materials[i > 0 ? `${id(k.slice(0, i))}${k.slice(i)}` : k] = m;
  }
  d.materials = materials;
  const extra = d as PlanData & { wallRegions?: { wallId: string }[]; dimensions?: { levelId: string; anchors?: (DimAnchor | null)[] }[] };
  for (const r of extra.wallRegions ?? []) r.wallId = id(r.wallId);
  for (const dim of extra.dimensions ?? []) {
    dim.levelId = id(dim.levelId);
    for (const an of dim.anchors ?? []) if (an && (an.k === 'wend' || an.k === 'wpt')) an.w = id(an.w);
  }
  return d;
}

/** The sample house (model.ts samplePlan): 21 walls, 10 once whole. */
export function samplePlanFixture(): PlanData {
  return stableIds(samplePlan(addSplitWall));
}

/**
 * An L: a 240" x 180" box (a wall at x = 120 and one from it to the right
 * wall at y = 90) with a wing on the right from y = 60 down. The box's right
 * wall is exterior above the wing and interior beside it; the wing's top
 * tees into it from outside and the y = 90 wall from inside; its foot lands
 * on the bottom wall, which runs on under the wing (a T on a T).
 */
export function ellPlan(): PlanData {
  const d = emptyPlan();
  const L = 'L1';
  loop(d, L, [P(0, 0), P(240, 0), P(240, 180), P(0, 180)]);
  addSplitWall(d, L, P(240, 60), P(360, 60), EXT, H);
  addSplitWall(d, L, P(360, 60), P(360, 180), EXT, H);
  addSplitWall(d, L, P(360, 180), P(240, 180), EXT, H);
  addSplitWall(d, L, P(120, 0), P(120, 180), INT, H);
  addSplitWall(d, L, P(120, 90), P(240, 90), INT, H);
  place(d, L, P(240, 30), 'window', { width: 30 });
  place(d, L, P(240, 135), 'door');
  place(d, L, P(96, 0), 'window', { width: 24 });
  place(d, L, P(180, 0), 'window');
  place(d, L, P(360, 120), 'window');
  place(d, L, P(180, 90), 'door', { width: 30 });
  place(d, L, P(120, 45), 'door', { width: 30, swingRight: true });
  place(d, L, P(60, 180), 'door', { width: 36 });
  tag(d, L, P(60, 90), 'Living', 'living');
  tag(d, L, P(180, 45), 'Kitchen', 'kitchen');
  tag(d, L, P(180, 135), 'Bedroom 2', 'bedroom');
  tag(d, L, P(300, 120), 'Bedroom 1', 'bedroom');
  return stableIds(d);
}

/**
 * A 40' x 30' house (a wall at x = 240) with a 20' x 20' garage teeing into
 * its right wall from y = 72 to y = 312: that wall is exterior, then the
 * garage's, then exterior again. Its pieces are painted alike inside, the
 * lowest has a wall material region outside, and a dimension measures along
 * its outside face.
 */
export function garagePlan(): PlanData {
  const d = emptyPlan();
  const L = 'L1';
  loop(d, L, [P(0, 0), P(480, 0), P(480, 360), P(0, 360)]);
  addSplitWall(d, L, P(240, 0), P(240, 360), INT, H);
  addSplitWall(d, L, P(480, 72), P(720, 72), EXT, H);
  addSplitWall(d, L, P(720, 72), P(720, 312), EXT, H);
  addSplitWall(d, L, P(720, 312), P(480, 312), EXT, H);
  place(d, L, P(120, 360), 'door', { width: 36 });
  place(d, L, P(360, 360), 'window', { width: 48 });
  place(d, L, P(120, 0), 'window', { width: 48 });
  place(d, L, P(480, 36), 'window', { width: 24 });
  place(d, L, P(480, 192), 'door');
  place(d, L, P(480, 336), 'window', { width: 24 });
  place(d, L, P(720, 192), 'door', { width: 192, height: 84 });
  place(d, L, P(600, 72), 'window');
  place(d, L, P(240, 180), 'door', { width: 30 });
  tag(d, L, P(120, 180), 'Living', 'living');
  tag(d, L, P(360, 180), 'Kitchen', 'kitchen');
  tag(d, L, P(600, 192), 'Garage', 'garage');
  // The house's right wall (x = 480, running +y: its left side faces the house, its right side +x).
  const right = piecesAlong(d, L, P(480, 0), P(480, 360));
  for (const w of right) d.materials[`${w.id}:left`] = 'paint-white';
  // The piece (or the whole wall, drawn fresh) at y along it, and how far along it that is.
  const at = (y: number): { w: Wall; s: number } => {
    const w = right.find((p) => p.a.y < y && y < p.b.y)!;
    return { w, s: y - w.a.y };
  };
  const x = d as PlanData & { wallRegions?: unknown[]; dimensions?: unknown[] };
  const low = at(318);
  x.wallRegions = [{ id: 'reg1', wallId: low.w.id, side: 'right', s0: low.s, s1: low.s + 24, y0: 0, y1: 36 }];
  const anchors: DimAnchor[] = [36, 336].map((y) => ({ k: 'wpt', w: at(y).w.id, s: at(y).s, side: -1 }));
  x.dimensions = [{ id: 'dim1', levelId: L, a: P(483, 36), b: P(483, 336), offset: 24, kind: 'aligned', anchors }];
  return stableIds(d);
}

/**
 * A 30' x 20' house (a wall at x = 120) with a 12' deep deck below it inside
 * deck railings; a railing from the bottom railing up to the house wall
 * divides the deck, teeing into both.
 */
export function deckPlan(): PlanData {
  const d = emptyPlan();
  const L = 'L1';
  loop(d, L, [P(0, 0), P(360, 0), P(360, 240), P(0, 240)]);
  addSplitWall(d, L, P(120, 0), P(120, 240), INT, H);
  const rail = { kind: 'deck-railing' };
  addSplitWall(d, L, P(360, 240), P(360, 384), 3.5, 36, rail);
  addSplitWall(d, L, P(360, 384), P(0, 384), 3.5, 36, rail);
  addSplitWall(d, L, P(0, 384), P(0, 240), 3.5, 36, rail);
  addSplitWall(d, L, P(180, 384), P(180, 240), 3.5, 36, rail);
  place(d, L, P(60, 240), 'door');
  place(d, L, P(270, 240), 'door', { width: 60 });
  place(d, L, P(60, 0), 'window');
  place(d, L, P(240, 0), 'window', { width: 48 });
  place(d, L, P(120, 120), 'door', { width: 30 });
  tag(d, L, P(60, 120), 'Living', 'living');
  tag(d, L, P(240, 120), 'Kitchen', 'kitchen');
  return stableIds(d);
}

/**
 * Two floors on a 40' x 30' footprint. Floor 1: walls at x = 240 and y = 180
 * cross (an X: both stay split) and tee into the outside walls. Floor 2: a
 * wall across at y = 144 and one from it down to the bottom wall at x = 300.
 */
export function twoFloorPlan(): PlanData {
  const d = emptyPlan();
  const L1 = 'L1';
  const box = [P(0, 0), P(480, 0), P(480, 360), P(0, 360)];
  loop(d, L1, box);
  addSplitWall(d, L1, P(240, 0), P(240, 360), INT, H);
  addSplitWall(d, L1, P(0, 180), P(480, 180), INT, H);
  place(d, L1, P(120, 360), 'door', { width: 36 });
  place(d, L1, P(120, 0), 'window');
  place(d, L1, P(360, 0), 'window');
  place(d, L1, P(0, 90), 'window');
  place(d, L1, P(480, 270), 'window');
  place(d, L1, P(240, 90), 'door', { width: 30 });
  place(d, L1, P(120, 180), 'door', { width: 30 });
  place(d, L1, P(360, 180), 'door', { width: 30 });
  place(d, L1, P(240, 270), 'door', { width: 30 });
  tag(d, L1, P(120, 90), 'Living', 'living');
  tag(d, L1, P(360, 90), 'Kitchen', 'kitchen');
  tag(d, L1, P(120, 270), 'Dining', 'dining');
  tag(d, L1, P(360, 270), 'Family', 'family');
  const L2 = addLevel(d, 'above').id;
  loop(d, L2, box);
  addSplitWall(d, L2, P(0, 144), P(480, 144), INT, H);
  addSplitWall(d, L2, P(300, 144), P(300, 360), INT, H);
  place(d, L2, P(120, 0), 'window');
  place(d, L2, P(360, 0), 'window');
  place(d, L2, P(0, 252), 'window');
  place(d, L2, P(480, 252), 'window');
  place(d, L2, P(150, 144), 'door', { width: 30 });
  place(d, L2, P(390, 144), 'door', { width: 30 });
  place(d, L2, P(300, 252), 'door', { width: 30 });
  tag(d, L2, P(240, 72), 'Bedroom 1', 'bedroom');
  tag(d, L2, P(150, 252), 'Bedroom 2', 'bedroom');
  tag(d, L2, P(390, 252), 'Bath', 'bath');
  return stableIds(d);
}

/**
 * A 240" x 180" box whose top wall is raked (96" at x = 0 up to 144" at
 * x = 240), drawn first, so the walls teeing into it at x = 120 (from below)
 * and x = 180 (a garden wall from above) split it with interpolated tops.
 * The bottom wall steps: 120" high west of x = 120, 96" east, meeting the
 * x = 120 wall's foot; those two pieces stay apart in both forms. Doors and
 * windows sit close to the T's.
 */
export function rakedPlan(): PlanData {
  const d = emptyPlan();
  const L = 'L1';
  addSplitWall(d, L, P(0, 0), P(240, 0), EXT, H, { heightB: 144 } as Partial<Wall>);
  addSplitWall(d, L, P(240, 0), P(240, 180), EXT, H);
  addSplitWall(d, L, P(240, 180), P(120, 180), EXT, H);
  addSplitWall(d, L, P(120, 180), P(0, 180), EXT, 120);
  addSplitWall(d, L, P(0, 180), P(0, 0), EXT, H);
  addSplitWall(d, L, P(120, 0), P(120, 180), INT, H);
  addSplitWall(d, L, P(180, 0), P(180, -60), INT, 48);
  place(d, L, P(96, 0), 'window', { width: 24 });
  place(d, L, P(150, 0), 'door', { width: 30 });
  place(d, L, P(204, 0), 'window', { width: 24 });
  place(d, L, P(100, 180), 'window', { width: 24 });
  place(d, L, P(140, 180), 'window', { width: 24 });
  place(d, L, P(120, 24), 'door', { width: 30 });
  tag(d, L, P(60, 90), 'West', 'living');
  tag(d, L, P(180, 90), 'East', 'bedroom');
  return stableIds(d);
}

/**
 * A 40' x 30' house divided by a wall across at y = 180, with walls from
 * the middle of the top and bottom walls ending on its middle at x = 240,
 * from both sides in line. Its whole form is drawn (drawnForm): the wall
 * across stays whole there, which mergeAtTees never makes (it never merges
 * where walls meet from both sides); split, that is a four-way joint.
 */
export function crossEndsPlan(): PlanData {
  const d = emptyPlan();
  const L = 'L1';
  loop(d, L, [P(0, 0), P(480, 0), P(480, 360), P(0, 360)]);
  addSplitWall(d, L, P(0, 180), P(480, 180), INT, H);
  addSplitWall(d, L, P(240, 0), P(240, 180), INT, H);
  addSplitWall(d, L, P(240, 360), P(240, 180), INT, H);
  place(d, L, P(120, 360), 'door', { width: 36 });
  place(d, L, P(120, 0), 'window');
  place(d, L, P(360, 0), 'window');
  place(d, L, P(0, 90), 'window');
  place(d, L, P(480, 270), 'window');
  place(d, L, P(200, 180), 'door', { width: 30 });
  place(d, L, P(300, 180), 'door', { width: 30 });
  place(d, L, P(240, 90), 'door', { width: 30 });
  place(d, L, P(240, 270), 'door', { width: 30 });
  tag(d, L, P(120, 90), 'Living', 'living');
  tag(d, L, P(360, 90), 'Kitchen', 'kitchen');
  tag(d, L, P(120, 270), 'Dining', 'dining');
  tag(d, L, P(360, 270), 'Family', 'family');
  return stableIds(d);
}

export const FIXTURES: Record<string, PlanBuilder> = {
  sample: samplePlanFixture,
  ell: ellPlan,
  garage: garagePlan,
  deck: deckPlan,
  twoFloor: twoFloorPlan,
  raked: rakedPlan,
  crossEnds: crossEndsPlan,
};

/** The fixtures whose whole form bothForms draws (drawnForm) rather than merges (wholeForm). */
const DRAWN_WHOLE = new Set<PlanBuilder>([crossEndsPlan]);

/** Does bothForms draw this fixture's whole form (drawnForm) unless told otherwise, rather than merge it (wholeForm)? */
export function wholeIsDrawn(builder: PlanBuilder): boolean {
  return DRAWN_WHOLE.has(builder);
}

// ---------------------------------------------------------------------------
// The whole form

/** Where each wall-located dimension point is now, to re-anchor the points of merged walls. */
function wallAnchorPoints(d: PlanData): Map<DimAnchor, Vec2> {
  const out = new Map<DimAnchor, Vec2>();
  const worlds = new Map<string, AnchorWorld>();
  for (const dim of d.dimensions ?? []) {
    let world = worlds.get(dim.levelId);
    if (!world) worlds.set(dim.levelId, (world = buildAnchorWorld(d, dim.levelId)));
    for (const an of dim.anchors ?? []) {
      if (!an || (an.k !== 'wend' && an.k !== 'wpt')) continue;
      const p = resolveAnchor(world, an);
      if (p) out.set(an, p);
    }
  }
  return out;
}

/**
 * Re-home what features keep by wall id after `merges`, as their merge hooks
 * do when the features are loaded (bothForms loads them; then this finds
 * nothing left to do): wall material regions, dimension points (re-anchored
 * where they were), labels, corner trims, stored framing, roof plane wall
 * references and object layers.
 */
function rehome(d: PlanData, merges: WallMerge[], before: Map<DimAnchor, Vec2>): void {
  if (!merges.length) return;
  const into = new Map(merges.map((m) => [m.droppedId, m.kept.id]));
  const final = (id: string): string => {
    while (into.has(id)) id = into.get(id)!;
    return id;
  };
  const involved = new Set(merges.flatMap((m) => [m.droppedId, m.kept.id]));
  // Regions: in merge order, each shifted along the wall it moves into.
  for (const m of merges) {
    for (const r of d.wallRegions ?? []) {
      if (r.wallId !== m.droppedId) continue;
      r.wallId = m.kept.id;
      r.s0 += m.shift;
      r.s1 += m.shift;
    }
  }
  // Dimension points on merged walls: keep them where they were (a run end if one is there, else a point along the wall).
  const worlds = new Map<string, AnchorWorld>();
  for (const dim of d.dimensions ?? []) {
    const anchors = dim.anchors;
    if (!anchors) continue;
    let world = worlds.get(dim.levelId);
    if (!world) worlds.set(dim.levelId, (world = buildAnchorWorld(d, dim.levelId)));
    for (let i = 0; i < anchors.length; i++) {
      const an = anchors[i];
      if (!an || (an.k !== 'wend' && an.k !== 'wpt') || !involved.has(an.w)) continue;
      const old = before.get(an);
      const w = world.ix.walls.get(final(an.w));
      if (!old || !w) continue;
      const near = (x: DimAnchor): boolean => {
        const p = resolveAnchor(world!, x);
        return !!p && dist(p, old) < 0.01;
      };
      if (an.w === w.id && near(an)) continue;
      const off = an.k === 'wend' && an.off ? { off: an.off } : {};
      const end = (['a', 'b'] as const).map((e): DimAnchor => ({ k: 'wend', w: w.id, end: e, side: an.side, ...off })).find(near);
      anchors[i] = end ?? { k: 'wpt', w: w.id, s: Math.round(dot(sub(old, w.a), norm(sub(w.b, w.a))) * 1000) / 1000, side: an.side };
    }
  }
  for (const a of d.annotations ?? []) {
    if (a.kind === 'label' && a.target.type === 'wall') a.target = { ...a.target, id: final(a.target.id) };
  }
  // Corner trims: one whose wall end has left its corner (a merged joint) moves to a wall still ending there.
  for (const t of d.cornerTrims ?? []) {
    if (!t.wallId || !t.end) continue;
    const id = final(t.wallId);
    const w = d.walls.find((x) => x.id === id);
    if (!w) continue;
    t.wallId = id;
    if (dist(w[t.end], t.at) <= w.thickness) continue;
    // A wall teeing in on the trim's side of the merged wall makes its corner now.
    const u = norm(sub(w.b, w.a));
    const side = Math.sign(cross(u, sub(t.at, w.a)));
    const stem = d.walls.find((x) => {
      if (x.levelId !== w.levelId || x.id === w.id) return false;
      const [near, far] = dist(x.a, t.at) <= dist(x.b, t.at) ? [x.a, x.b] : [x.b, x.a];
      return dist(near, t.at) <= x.thickness && Math.sign(cross(u, sub(far, w.a))) === side;
    });
    if (!stem) continue;
    t.end = dist(stem.a, t.at) <= dist(stem.b, t.at) ? 'a' : 'b';
    const J = stem[t.end];
    t.wallId = stem.id;
    t.side = cross(norm(sub(stem.b, stem.a)), sub(t.at, J)) > 0 ? 'left' : 'right';
  }
  for (const m of d.framingMembers ?? []) {
    if (m.owner?.startsWith('wall:')) m.owner = `wall:${final(m.owner.slice(5))}`;
  }
  for (const r of d.roofPlanes ?? []) {
    if (r.clipWalls) r.clipWalls = [...new Set(r.clipWalls.map(final))];
    if (r.returnOf) r.returnOf = final(r.returnOf);
  }
  const layers = (d as PlanData & { objectLayers?: Record<string, string> }).objectLayers;
  if (layers) for (const id of into.keys()) delete layers[`wall:${id}`];
}

/**
 * Merge back, in place, each wall split only because of a T: two collinear
 * pieces running the same way, of one specification and painted alike, a
 * top that carries on (a raked wall), meeting where other walls end from
 * one side only (never a crossing, a plain joint or a wall running through).
 * Openings, painted faces and the wall-keyed data of the features move to
 * the kept (first) piece. Returns the merges made.
 */
export function mergeAtTees(d: PlanData): WallMerge[] {
  const before = wallAnchorPoints(d);
  const merges = mergeCollinearWalls(d, { joint: (_p, _levelId, others) => others.length > 0 });
  rehome(d, merges, before);
  return merges;
}

/**
 * Ask Auto Merge Collinear Walls to merge at every wall end of the plan, as
 * if each joint had just been drawn (requestWallMerge); call inside a
 * commit. A fixture split at its T's then becomes its whole form.
 */
export function requestEveryJoint(d: PlanData): void {
  for (const w of d.walls) {
    requestWallMerge(d, w.levelId, w.a);
    requestWallMerge(d, w.levelId, w.b);
  }
}

/** The Chief-style form of a plan built with addSplitWall: a copy with every wall split only at a T whole again. */
export function wholeForm(plan: PlanData): PlanData {
  const d = clone(plan);
  mergeAtTees(d);
  return d;
}

/**
 * The plan `builder` makes, drawn fresh: addSplitWall adds its walls as
 * addWall does, so they stay whole at T's as drawing keeps them. That makes
 * shapes wholeForm never does: a wall with others ending on it from both
 * sides at one point, and a stem on a joint where two collinear walls meet
 * end to end (wholeForm merges those two into one wall).
 */
export function drawnForm(builder: PlanBuilder): PlanData {
  drawing = true;
  try {
    return builder();
  } finally {
    drawing = false;
  }
}

/**
 * Both forms of a fixture, each loaded into a store as the app opens a plan
 * (`registries: false`: core only). The whole form is wholeForm of the
 * split one, or with `drawn` (by default for the fixtures wholeIsDrawn
 * names) the plan drawn fresh (drawnForm). Throws unless the builder's plan
 * is genuinely split (no T-junction left: build it with addSplitWall) and
 * its whole form has T's.
 */
export async function bothForms(builder: PlanBuilder, opts: { registries?: boolean; drawn?: boolean } = {}): Promise<{ split: PlanStore; whole: PlanStore }> {
  if (opts.registries !== false) {
    const { loadAllRegistries } = await import('./ui/chief-test-env');
    await loadAllRegistries();
  }
  const plan = builder();
  const merged = (opts.drawn ?? wholeIsDrawn(builder)) ? drawnForm(builder) : wholeForm(plan);
  const [inSplit, inWhole] = [teeCount(plan), teeCount(merged)];
  if (inSplit || !inWhole) throw new Error(`bothForms: want a split form without T-junctions and a whole form with some, got ${inSplit} and ${inWhole}`);
  const split = new PlanStore();
  split.load(plan);
  const whole = new PlanStore();
  whole.load(merged);
  return { split, whole };
}

/** A do-nothing object whose own `props` are real (anything else is another stub; numbers read as 0). */
function stub(props: Record<string, unknown> = {}): any {
  const fn = function () {};
  return new Proxy(fn, {
    get: (_t, k) => (k in props ? props[k as string] : k === Symbol.toPrimitive ? () => 0 : k === 'then' ? undefined : stub()),
    set: (_t, k, v) => {
      props[k as string] = v;
      return true;
    },
    apply: () => stub(),
  });
}

/**
 * An App around a fixture store, made the running app (setApp), for
 * estimators, drawers, schedules and other derived outputs. The editor, UI,
 * 3D view and view tabs are stubs; `levelId` is the first floor's.
 */
export function fixtureApp(store: PlanStore, levelId?: string): App {
  let level = levelId ?? store.data.levels.find((l) => l.kind === 'floor')?.id ?? store.data.levels[0].id;
  const app = {
    store,
    prefs: new LocalPrefs('tee-fixtures-prefs'),
    get levelId() {
      return level;
    },
    level: () => store.level(level) ?? store.data.levels[0],
    setLevel: (id: string) => {
      if (store.level(id)) level = id;
    },
    selection: [],
    select: () => {},
    tool: 'select',
    setTool: () => {},
    layout: 'plan',
    setLayout: () => {},
    isLayerVisible: () => true,
    isLayerVisible3d: () => true,
    runCommand: () => {},
    filePath: null,
    dirty: false,
    loadPlan: async () => false,
    editor: stub({ zoom: 1, selection: [], prims: [], reference: { show: false, levelId: null } }),
    ui: stub(),
    view3d: stub(),
    views: stub({ active: { kind: 'plan' } }),
    files: stub(),
  };
  setApp(app as unknown as App);
  return app as unknown as App;
}

// ---------------------------------------------------------------------------
// Comparing by geometry

const r2 = (x: number): string => (Math.round(x * 100) / 100 + 0).toFixed(2);

/** A point to 0.01". */
export function ptKey(p: Vec2): string {
  return `${r2(p.x)},${r2(p.y)}`;
}

/** A segment, the same either way round. */
export function segKey(a: Vec2, b: Vec2): string {
  const [m, n] = [ptKey(a), ptKey(b)].sort();
  return `${m}|${n}`;
}

/**
 * A polygon from any start vertex (same direction). With `collinear: false`
 * vertices in the middle of a straight side (where a T cut it) are dropped.
 */
export function polyKey(poly: Vec2[], opts: { collinear?: boolean } = {}): string {
  let pts = poly;
  if (opts.collinear === false && pts.length > 3) {
    pts = pts.filter((p, i) => {
      const prev = pts[(i - 1 + pts.length) % pts.length];
      const next = pts[(i + 1) % pts.length];
      return Math.abs(cross(sub(p, prev), sub(next, p))) > 1e-6 * dist(prev, p) * dist(p, next) + 1e-9;
    });
  }
  const keys = pts.map(ptKey);
  let start = 0;
  for (let i = 1; i < keys.length; i++) if (keys[i] < keys[start]) start = i;
  return [...keys.slice(start), ...keys.slice(0, start)].join(' ');
}

/** Join collinear segments that touch or overlap into the runs they make (either way round). */
export function joinSegments(segs: { a: Vec2; b: Vec2 }[]): { a: Vec2; b: Vec2 }[] {
  const lines = new Map<string, { u: Vec2; base: Vec2; spans: [number, number][] }>();
  for (const s of segs) {
    const L = dist(s.a, s.b);
    if (L < 1e-6) continue;
    let u = norm(sub(s.b, s.a));
    if (u.x < -1e-9 || (Math.abs(u.x) <= 1e-9 && u.y < 0)) u = { x: -u.x, y: -u.y };
    // The line: its direction and its offset from the origin, to 0.01".
    const c = cross(u, s.a);
    const key = `${r2(u.x * 1000)},${r2(u.y * 1000)},${r2(c)}`;
    let line = lines.get(key);
    if (!line) lines.set(key, (line = { u, base: { x: -u.y * c, y: u.x * c }, spans: [] }));
    const t0 = dot(sub(s.a, line.base), u);
    const t1 = dot(sub(s.b, line.base), u);
    line.spans.push([Math.min(t0, t1), Math.max(t0, t1)]);
  }
  const out: { a: Vec2; b: Vec2 }[] = [];
  for (const line of lines.values()) {
    line.spans.sort((m, n) => m[0] - n[0]);
    let cur: [number, number] | null = null;
    const flush = (): void => {
      if (cur) out.push({ a: { x: line.base.x + line.u.x * cur[0], y: line.base.y + line.u.y * cur[0] }, b: { x: line.base.x + line.u.x * cur[1], y: line.base.y + line.u.y * cur[1] } });
    };
    for (const sp of line.spans) {
      if (cur && sp[0] <= cur[1] + 0.01) cur[1] = Math.max(cur[1], sp[1]);
      else {
        flush();
        cur = [sp[0], sp[1]];
      }
    }
    flush();
  }
  return out;
}

/** Segment keys sorted, for toEqual between the forms. */
export function sortedKeys(segs: { a: Vec2; b: Vec2 }[]): string[] {
  return segs.map((s) => segKey(s.a, s.b)).sort();
}
