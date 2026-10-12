// Auto Stairwell [M p.800]: a room on the floor above the selected stair,
// enclosed by railings, typed Open Below and labelled "Stairwell". The
// railings sit on the floor with their inner face on the opening's edge;
// edges along an existing wall use that wall; the edge where the stair
// arrives gets an invisible room divider (Chief: place a doorway there).
// The stair's derived opening is turned off: the Open Below room is the
// hole now, and it can be edited like any room.

import type { App } from '../../core/app';
import { registerEditTool } from '../../core/edit-tools';
import { cross, dist, dot, norm, polygonArea, pointInPolygon, scale, sub, add, type Vec2 } from '../../core/geometry';
import { addWallPieces, newId, type PlanData } from '../../core/model';
import { findStair, stairInfo, stairsOn } from './heights';
import { toPlan } from './layout';
import { stairDefaults, type Stair } from './model';
import { stairwellFor } from './stairwell';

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
  const walls = d.walls.filter((w) => w.levelId === upper.id && w.thickness >= 2.5);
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
  for (let i = 0; i < n; i++) {
    const e = edges[i];
    if (e.kind === 'wall') continue;
    const a = pts[i];
    const b = pts[(i + 1) % n];
    if (dist(a, b) < 1) continue;
    if (e.kind === 'divider') addWallPieces(d, upper.id, a, b, 2, upper.height, { kind: 'divider' });
    else addWallPieces(d, upper.id, a, b, RAIL_T, H, { kind: 'railing', ...(s.railStyle && s.railStyle !== 'balusters' ? { railStyle: s.railStyle } : {}) });
  }
  // The room: Open Below, labelled Stairwell.
  const inside = interior(poly);
  let tag = d.roomTags.find((t) => t.levelId === upper.id && pointInPolygon(t.at, poly));
  if (!tag) {
    tag = { id: newId('r'), levelId: upper.id, at: inside };
    d.roomTags.push(tag);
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
  });
  app.ui.toast(tagId ? 'Stairwell room created on the floor above (Open Below, enclosed by railings).' : 'No stairwell was needed.', tagId ? 'success' : 'info');
}

registerEditTool({
  id: 'stairs.autoStairwell',
  label: 'Auto Stairwell',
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
