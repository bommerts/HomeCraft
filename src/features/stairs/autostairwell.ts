// Auto Stairwell [M p.800]: a room on the floor above the selected stair,
// enclosed by railings, typed Open Below and labelled "Stairwell". The
// railings sit on the floor with their inner face on the opening's edge;
// edges along an existing wall use that wall; the edge where the stair
// arrives gets an invisible room divider (Chief: place a doorway there).
// The stair's derived opening is turned off: the Open Below room is the
// hole now, and it can be edited like any room.

import type { App } from '../../core/app';
import { registerEditTool } from '../../core/edit-tools';
import * as Ic from '../../core/ui/icons/parts';
import { add, closestOnSegment, cross, detectRooms, dist, dot, labelPoint, norm, polygonArea, pointInPolygon, scale, sub, type Room as GeoRoom, type Vec2 } from '../../core/geometry';
import { addWallPieces, definesRooms, newId, type PlanData, type RoomTag } from '../../core/model';
import { findStair, stairInfo, stairsOn } from './heights';
import { toPlan } from './layout';
import { stairDefaults, type Stair } from './model';
import { stairwellFor } from './stairwell';
import { isGuardingWall } from './railsides';

const RAIL_T = 3.5;

/** The level above a stair's level, or null. */
function levelAbove(d: PlanData, s: Stair): PlanData['levels'][number] | null {
  const i = d.levels.findIndex((l) => l.id === s.levelId);
  return i >= 0 && i < d.levels.length - 1 ? d.levels[i + 1] : null;
}

/** The opening a stair alone (with the landings it uses) needs in the floor above, or null. */
export function stairOpening(d: PlanData, s: Stair): { poly: Vec2[]; arrivals: [Vec2, Vec2][] } | null {
  const upper = levelAbove(d, s);
  if (!upper || s.type === 'landing' || s.type === 'ramp' || s.down) return null;
  const info = stairInfo(d, s);
  const keep = new Set([s.id, info.h.baseLanding, info.h.topLanding].filter((x): x is string => !!x));
  const only: PlanData = { ...d, stairs: stairsOn(d, s.levelId).filter((x) => keep.has(x.id)).map((x) => ({ ...x, autoStairwell: true })) };
  const well = stairwellFor(only, upper);
  if (!well.outlines.length) return null;
  // The biggest opening (a stair makes one).
  const poly = [...well.outlines].sort((a, b) => Math.abs(polygonArea(b)) - Math.abs(polygonArea(a)))[0];
  const arrivals: [Vec2, Vec2][] = info.h.reachesAbove ? (info.L.exits ?? [info.L.top]).map(([a, b]): [Vec2, Vec2] => [toPlan(info.f, a), toPlan(info.f, b)]) : [];
  return { poly: polygonArea(poly) > 0 ? poly : [...poly].reverse(), arrivals };
}

/** Why Auto Stairwell can't run for a stair, or null when it can. */
export function autoStairwellProblem(d: PlanData, s: Stair): string | null {
  if (s.type === 'landing' || s.type === 'ramp') return 'Auto Stairwell works on stairs.';
  if (s.down) return 'Stairs drawn going down have no floor above.';
  if (!levelAbove(d, s)) return 'There is no floor above this stair.';
  if (!stairOpening(d, s)) return 'This stair does not need an opening in the floor above.';
  return null;
}

/** Make the stairwell room (inside a commit). Returns the new room tag id, or null. */
export function makeStairwell(d: PlanData, stairId: string): string | null {
  const s = findStair(d, stairId);
  if (!s) return null;
  const upper = levelAbove(d, s);
  const open = stairOpening(d, s);
  if (!upper || !open) return null;
  const poly = open.poly;
  const n = poly.length;
  const walls = d.walls.filter((w) => w.levelId === upper.id && isGuardingWall(w));
  // The floor above as it is now: its room-bounding walls and rooms.
  const roomWalls = d.walls.filter((w) => w.levelId === upper.id && definesRooms(w));
  const roomsBefore = detectRooms(roomWalls);
  const H = s.railHeight ?? stairDefaults(d).railHeight;
  // Each edge's line: an existing wall's centre line when the wall runs along
  // the edge, else the edge moved out by half a railing.
  type Edge = { p: Vec2; u: Vec2; kind: 'wall' | 'rail' | 'divider' };
  const edges: Edge[] = [];
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % n];
    const len = dist(a, b);
    const u = norm(sub(b, a));
    const out = { x: u.y, y: -u.x };
    let kind: Edge['kind'] = 'rail';
    let p = add(a, scale(out, RAIL_T / 2));
    for (const w of walls) {
      const wu = norm(sub(w.b, w.a));
      if (Math.abs(cross(wu, u)) > 0.02) continue;
      const off = dot(sub(w.a, a), out);
      if (Math.abs(off - w.thickness / 2) > 2) continue;
      const s0 = dot(sub(w.a, a), u);
      const s1 = dot(sub(w.b, a), u);
      if (Math.min(len, Math.max(s0, s1)) - Math.max(0, Math.min(s0, s1)) < len * 0.9) continue;
      kind = 'wall';
      p = add(a, scale(out, off));
      break;
    }
    if (kind === 'rail') {
      for (const [q0, q1] of open.arrivals) {
        if (Math.abs(cross(u, sub(q0, a))) < 1 && Math.abs(cross(u, sub(q1, a))) < 1 && dist(q0, q1) > len * 0.5) kind = 'divider';
      }
    }
    edges.push({ p, u, kind });
  }
  // Corners where consecutive edge lines meet.
  const corner = (e0: Edge, e1: Edge): Vec2 => {
    const den = cross(e0.u, e1.u);
    if (Math.abs(den) < 1e-9) return e1.p;
    const t = cross(sub(e1.p, e0.p), e1.u) / den;
    return add(e0.p, scale(e0.u, t));
  };
  const pts = edges.map((_, i) => corner(edges[(i + n - 1) % n], edges[i]));
  // Room tags inside the opening (or on its railings). A tag whose room is
  // about the opening's size (a stairwell room drawn by hand) or that names no
  // room becomes the Stairwell; the tag of a bigger room around the opening
  // (a hall the stair rises into) keeps its room and moves out of the opening.
  const inOpening = (p: Vec2): boolean => pointInPolygon(p, poly) || pointInPolygon(p, pts);
  const openArea = Math.abs(polygonArea(poly));
  const roomOf = (p: Vec2): GeoRoom | undefined =>
    roomsBefore.filter((r) => pointInPolygon(p, r.center)).sort((a, b) => Math.abs(polygonArea(a.center)) - Math.abs(polygonArea(b.center)))[0];
  let tag: RoomTag | undefined;
  const moved: { tag: RoomTag; room: GeoRoom }[] = [];
  for (const t of d.roomTags) {
    if (t.levelId !== upper.id || !inOpening(t.at)) continue;
    const r = roomOf(t.at);
    if (!tag && (!r || r.area <= openArea * 1.5)) tag = t;
    else if (r) moved.push({ tag: t, room: r });
  }
  for (let i = 0; i < n; i++) {
    const e = edges[i];
    if (e.kind === 'wall') continue;
    const a = pts[i];
    const b = pts[(i + 1) % n];
    if (dist(a, b) < 1) continue;
    if (e.kind === 'divider') addWallPieces(d, upper.id, a, b, 2, upper.height, { kind: 'divider' });
    else addWallPieces(d, upper.id, a, b, RAIL_T, H, { kind: 'railing', ...(s.railStyle && s.railStyle !== 'balusters' ? { railStyle: s.railStyle } : {}) });
  }
  // Chief [M p.800]: an Open Below room in the middle of another room is
  // joined to a wall by an invisible wall, so the room around it is one room
  // that goes around the stairwell rather than a room drawn over it.
  const touches = roomWalls.some((w) => pts.some((p, i) => segmentDistance(p, pts[(i + 1) % n], w.a, w.b) < 0.5));
  if (!touches) {
    let best: { from: Vec2; to: Vec2; len: number } | null = null;
    for (const p of pts) {
      for (const w of roomWalls) {
        const q = closestOnSegment(p, w.a, w.b);
        if (q.d < 1 || (best && q.d >= best.len)) continue;
        // Leave the opening outward, not across it.
        if (pointInPolygon(add(p, scale(norm(sub(q.point, p)), 1)), pts)) continue;
        best = { from: p, to: q.point, len: q.d };
      }
    }
    if (best) addWallPieces(d, upper.id, best.from, best.to, 2, upper.height, { kind: 'divider' });
  }
  // Tags moved out of the opening go to the biggest part of their old room
  // outside the stairwell.
  if (moved.length) {
    const after = detectRooms(d.walls.filter((w) => w.levelId === upper.id && definesRooms(w)));
    for (const m of moved) {
      const parts = after
        .map((r) => ({ r, at: labelPoint(r.inner) }))
        .filter(({ at }) => pointInPolygon(at, m.room.center) && !inOpening(at))
        .sort((a, b) => b.r.area - a.r.area);
      if (parts.length) m.tag.at = { x: Math.round(parts[0].at.x * 100) / 100, y: Math.round(parts[0].at.y * 100) / 100 };
    }
  }
  // The room: Open Below, labelled Stairwell.
  if (!tag) {
    // First in the list, so it names the stairwell before any stray tag there.
    tag = { id: newId('r'), levelId: upper.id, at: interior(poly) };
    d.roomTags.unshift(tag);
  }
  tag.name = 'Stairwell';
  tag.type = 'open-below';
  // The room is the opening now (and the landings this stair uses keep theirs off too).
  s.autoStairwell = false;
  const info = stairInfo(d, s);
  for (const id of [info.h.baseLanding, info.h.topLanding]) {
    const l = id ? findStair(d, id) : undefined;
    if (l) l.autoStairwell = false;
  }
  return tag.id;
}

/** Run Auto Stairwell on a stair as one undoable step, telling the user how it went. */
export function runAutoStairwell(app: App, stairId: string): void {
  const s = findStair(app.store.data, stairId);
  if (!s) return;
  const problem = autoStairwellProblem(app.store.data, s);
  if (problem) {
    app.ui.toast(problem, 'error');
    return;
  }
  let tagId: string | null = null;
  app.store.commit((d) => {
    tagId = makeStairwell(d, stairId);
  }, 'Auto Stairwell');
  app.ui.toast(tagId ? 'Stairwell room created on the floor above (Open Below, enclosed by railings).' : 'No stairwell was needed.', tagId ? 'success' : 'info');
}

// Edit Toolbar icons in the central (Chief-coloured) style: a wooden stair in plan.
const { C } = Ic;
const stairPlan = (): string => Ic.r(6, 2, 8, 16, C.wood, C.line, 0.9) + Ic.p('M6 5.2h8M6 8.4h8M6 11.6h8M6 14.8h8', 'none', C.woodD, 0.7);
const breakZig = (stroke: string, dash = ''): string =>
  `<path d="M3 12.5l5-2.6 1.2 2.4 2.4-3.6 5.4-2.7" fill="none" stroke="${stroke}" stroke-width="1.3"${dash ? ` stroke-dasharray="${dash}"` : ''}/>`;

registerEditTool({
  id: 'stairs.autoStairwell',
  label: 'Auto Stairwell',
  // A stair seen from above inside a railed opening.
  icon: Ic.svg(Ic.r(1.5, 1.5, 17, 17, C.greyL, C.line, 0.8) + stairPlan() + Ic.l(4.6, 2, 4.6, 18, C.blue, 1.2, '1.8 1.1') + Ic.l(15.4, 2, 15.4, 18, C.blue, 1.2, '1.8 1.1')),
  order: 220,
  types: ['stair'],
  multi: false,
  description: 'Make a Stairwell room on the floor above: Open Below, enclosed by railings.',
  enabled: (app, refs) => {
    const s = findStair(app.store.data, refs[0]?.id ?? '');
    return !!s && !autoStairwellProblem(app.store.data, s);
  },
  run: (app, refs) => runAutoStairwell(app, refs[0].id),
});

// Add Breakline / Remove Breakline [M p.782]: the plan break line on the
// selected stairs (the Has Breakline box in Plan Display).
const breakable = (app: App, refs: { id: string }[]): Stair[] =>
  refs.map((r) => findStair(app.store.data, r.id)).filter((s): s is Stair => !!s && s.type !== 'landing' && s.type !== 'ramp');

function setBreakline(app: App, refs: { id: string }[], on: boolean): void {
  const ids = new Set(breakable(app, refs).map((s) => s.id));
  app.store.commit((d) => {
    for (const s of d.stairs ?? []) {
      if (!ids.has(s.id)) continue;
      if (on) delete s.breakline;
      else s.breakline = false;
    }
  });
}

registerEditTool({
  id: 'stairs.addBreakline',
  label: 'Add Breakline',
  icon: Ic.svg(stairPlan() + breakZig(C.line) + Ic.plus(15.5, 15.5)),
  order: 221,
  types: ['stair'],
  description: 'Show a break line across the selected stairs in plan.',
  appliesTo: (app, refs) => breakable(app, refs).length === refs.length && refs.some((r) => findStair(app.store.data, r.id)?.breakline === false),
  run: (app, refs) => setBreakline(app, refs, true),
});

registerEditTool({
  id: 'stairs.removeBreakline',
  label: 'Remove Breakline',
  icon: Ic.svg(stairPlan() + breakZig(C.soft, '1.6 1.1') + Ic.cross(15.5, 15.5)),
  order: 222,
  types: ['stair'],
  description: 'Draw the selected stairs in plan without a break line.',
  appliesTo: (app, refs) => breakable(app, refs).length === refs.length && refs.some((r) => findStair(app.store.data, r.id)?.breakline !== false),
  run: (app, refs) => setBreakline(app, refs, false),
});

/** Shortest distance between segments ab and cd (0 when they cross). */
function segmentDistance(a: Vec2, b: Vec2, c: Vec2, e: Vec2): number {
  const d1 = cross(sub(b, a), sub(c, a));
  const d2 = cross(sub(b, a), sub(e, a));
  const d3 = cross(sub(e, c), sub(a, c));
  const d4 = cross(sub(e, c), sub(b, c));
  if (((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0))) return 0;
  return Math.min(closestOnSegment(a, c, e).d, closestOnSegment(b, c, e).d, closestOnSegment(c, a, b).d, closestOnSegment(e, a, b).d);
}

function interior(poly: Vec2[]): Vec2 {
  const c = { x: poly.reduce((m, p) => m + p.x, 0) / poly.length, y: poly.reduce((m, p) => m + p.y, 0) / poly.length };
  if (pointInPolygon(c, poly)) return c;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[(i + poly.length - 1) % poly.length];
    const b = poly[i];
    const q = poly[(i + 1) % poly.length];
    const t = { x: (a.x + b.x + q.x) / 3, y: (a.y + b.y + q.y) / 3 };
    if (pointInPolygon(t, poly)) return t;
  }
  return c;
}
