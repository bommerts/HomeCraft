// Railings as walls: the 'railing' wall kind (bounds rooms, so a railing can
// enclose a deck or a loft; never an exterior wall; hosts no openings, but
// stairs that start or arrive at one open it automatically), its plan symbol
// and 3D model (newels, balusters, rails / half-wall / glass / cable), the
// Railing tool (walls toolbar group, Build > Railings) and the "Railing"
// section in a railing wall's properties.

import type { App } from '../../core/app';
import { add, closestOnSegment, dist, dot, norm, perp, POINT_EPS, samePoint, scale, sub, v, type Vec2 } from '../../core/geometry';
import { addWallPieces, type PlanData, type PlanStore, type Wall } from '../../core/model';
import { registerProps, registerTool, registerWallKind, type Build3DContext, type Field } from '../../core/registry';
import { formatLength, parseLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { drawRailingSymbol, railingPosts } from './draw2d';
import { railingMaterial, railingSlots, SLOT_LABELS, type StairSlot } from './materials';
import { RAIL_STYLE_LABELS, stairDefaults, type RailStyle } from './model';
import { railingGaps, stairDoorsCached } from './railgaps';
import { buildRailRun, newRailAccs, type RailPost, type RailSeg3 } from './rails3d';
import { followStretches, railedEdges, subtractIntervals, type RailedEdge } from './stairwell';

export const RAILING = 'railing';
const DEFAULT_NEWEL_SPACING = 72;
const DEFAULT_BALUSTER_SPACING = 4;

const styleOf = (w: Wall): RailStyle => w.railStyle ?? 'balusters';
const newelSpacingOf = (w: Wall): number => w.newelSpacing ?? DEFAULT_NEWEL_SPACING;
const postSizeOf = (w: Wall): number => Math.max(2.5, Math.min(5.5, w.thickness));

let edgesCache: { data: PlanData | null; rev: number; byLevel: Map<string, RailedEdge[]> } = { data: null, rev: -1, byLevel: new Map() };

/** Railed stair edges on the level below a railing wall that run along its face, on either side. */
function stairsBeside(d: PlanData, rev: number, wall: Wall, elev: number): { s0: number; s1: number; at: (s: number) => number }[] {
  const i = d.levels.findIndex((l) => l.id === wall.levelId);
  const below = i > 0 ? d.levels[i - 1] : null;
  if (!below || !(elev > below.elevation) || !d.stairs?.length) return [];
  if (edgesCache.data !== d || edgesCache.rev !== rev) edgesCache = { data: d, rev, byLevel: new Map() };
  let edges = edgesCache.byLevel.get(below.id);
  if (!edges) edgesCache.byLevel.set(below.id, (edges = railedEdges(d, below.id)));
  if (!edges.length) return [];
  const len = dist(wall.a, wall.b);
  const u = scale(sub(wall.b, wall.a), 1 / len);
  const n = perp(u);
  return [...followStretches(wall.a, u, len, n, edges, wall.thickness / 2), ...followStretches(wall.a, u, len, scale(n, -1), edges, wall.thickness / 2)];
}

/**
 * The railing wall with the lowest id among those meeting at p (ending
 * there, or running on through it at a T) builds the shared post.
 */
function ownsPost(walls: Wall[], w: Wall, p: Vec2): boolean {
  const meets = (o: Wall): boolean => samePoint(o.a, p) || samePoint(o.b, p) || closestOnSegment(p, o.a, o.b).d < POINT_EPS;
  return !walls.some((o) => o.id !== w.id && o.kind === RAILING && o.id < w.id && meets(o));
}

/**
 * Where walls end on a railing's middle (T-junctions; Chief keeps the
 * railing whole), along it from its end a: it has a newel there and its
 * newels are spaced bay by bay between them, as if it were split there.
 */
function teeCuts(store: PlanStore, wall: Wall): number[] {
  const out: number[] = [];
  for (const t of store.teeStems(wall.levelId).get(wall.id) ?? []) if (!out.some((s) => Math.abs(s - t.s) < 0.01)) out.push(t.s);
  return out;
}

/** [s0, s1] cut at the T points inside it. */
function cutAt(s0: number, s1: number, tees: number[]): [number, number][] {
  const stops = [s0, ...tees.filter((s) => s > s0 + 0.01 && s < s1 - 0.01), s1];
  return stops.slice(1).map((s, i): [number, number] => [stops[i], s]);
}

registerWallKind({
  id: RAILING,
  label: 'Railing',
  boundsRooms: true,
  hostsOpenings: false,
  snapsObjects: false,
  exterior: false,
  defaults: { thickness: 3.5, height: 36 },
  draw2d(app, d, wall, outline, opts) {
    const len = dist(wall.a, wall.b);
    const u = len > 1e-9 ? scale(sub(wall.b, wall.a), 1 / len) : { x: 1, y: 0 };
    const tees = len > 1 ? teeCuts(app.store, wall) : [];
    /** Newels from p to q (s0 to s1 along the wall), bay by bay between the T points. */
    const postsAlong = (p: Vec2, q: Vec2, s0: number, s1: number): Vec2[] => {
      if (!tees.length) return railingPosts(p, q, newelSpacingOf(wall));
      const pt = (s: number): Vec2 => (s === s0 ? p : s === s1 ? q : add(wall.a, scale(u, s)));
      return cutAt(s0, s1, tees).flatMap(([m, n], i) => railingPosts(pt(m), pt(n), newelSpacingOf(wall), [i === 0, true]));
    };
    const sym = {
      left: [outline.aLeft, outline.bLeft] as [Vec2, Vec2],
      right: [outline.aRight, outline.bRight] as [Vec2, Vec2],
      a: wall.a,
      b: wall.b,
      posts: postsAlong(wall.a, wall.b, 0, len),
      postSize: postSizeOf(wall),
      solid: styleOf(wall) === 'solid',
    };
    if (opts.ghost) {
      drawRailingSymbol(d, sym, { ghost: true });
      return;
    }
    // Automatic Railing Openings: the railing is drawn in pieces around the stairs' openings.
    const data = app.store.data;
    const gaps = railingGaps(data, wall, stairDoorsCached(data, app.store.revision));
    const pieces = gaps.length ? subtractIntervals(len, gaps).filter(([s0, s1]) => s1 - s0 > 0.5) : [];
    d.with({ layer: 'railings' }, () => {
      if (!gaps.length) {
        drawRailingSymbol(d, sym);
        return;
      }
      // Wholly open: a faint outline keeps the railing findable.
      if (!pieces.length) {
        drawRailingSymbol(d, sym, { ghost: true });
        return;
      }
      // The point of an outline line (p0-p1, along the wall) across from distance s on the centre line.
      const across = (p0: Vec2, p1: Vec2, s: number, end: Vec2 | null): Vec2 => {
        if (end) return end;
        const k = dot(sub(p1, p0), u);
        const t = Math.abs(k) < 1e-9 ? 0 : (s - dot(sub(p0, wall.a), u)) / k;
        return add(p0, scale(sub(p1, p0), t));
      };
      for (const [s0, s1] of pieces) {
        const atA = s0 < 0.01;
        const atB = s1 > len - 0.01;
        const a = add(wall.a, scale(u, s0));
        const b = add(wall.a, scale(u, s1));
        drawRailingSymbol(d, {
          ...sym,
          left: [across(outline.aLeft, outline.bLeft, s0, atA ? outline.aLeft : null), across(outline.aLeft, outline.bLeft, s1, atB ? outline.bLeft : null)],
          right: [across(outline.aRight, outline.bRight, s0, atA ? outline.aRight : null), across(outline.aRight, outline.bRight, s1, atB ? outline.bRight : null)],
          a,
          b,
          posts: postsAlong(a, b, s0, s1),
        });
      }
    });
  },
  build3d(ctx: Build3DContext, wall: Wall) {
    const elev = ctx.elevation(wall.levelId);
    const walls = ctx.store.wallsOn(wall.levelId);
    const style = styleOf(wall);
    const accs = newRailAccs();
    const spec = { style, height: wall.height, postSize: postSizeOf(wall), bottomRail: true, maxPostSpacing: newelSpacingOf(wall), wallHalf: wall.thickness / 2 };
    const spacing = wall.balusterSpacing ?? DEFAULT_BALUSTER_SPACING;
    const owns = [wall.a, wall.b].map((p) => ownsPost(walls, wall, p));
    const len = dist(wall.a, wall.b);
    // A railing around a stairwell, beside the railing of the stair below: where
    // the stair's handrail rises above this floor, the infill sits on it.
    const follows = len > 1 ? stairsBeside(ctx.plan, ctx.store.revision, wall, elev) : [];
    // Automatic Railing Openings: no railing where a stair starts or arrives.
    const gaps = len > 1 ? railingGaps(ctx.plan, wall, stairDoorsCached(ctx.plan, ctx.store.revision)) : [];
    const u = len > 1e-9 ? scale(sub(wall.b, wall.a), 1 / len) : { x: 1, y: 0 };
    const at = (s: number): Vec2 => add(wall.a, scale(u, s));
    const atGap = (s: number): boolean => gaps.some(([g0, g1]) => Math.abs(s - g0) < 0.01 || Math.abs(s - g1) < 0.01);
    // Newels where other walls tee into this railing (one per joint, among the railings meeting there).
    const tees = len > 1 ? teeCuts(ctx.store, wall) : [];
    const teePosts = new Set(tees.filter((s) => ownsPost(walls, wall, at(s))));
    const atTee = (s: number): boolean => [...teePosts].some((t) => Math.abs(s - t) < 0.01);
    if (!follows.length && !gaps.length) {
      const posts: RailPost[] = [];
      [wall.a, wall.b].forEach((p, i) => owns[i] && posts.push({ p, y0: elev, ref: elev }));
      for (const s of teePosts) posts.push({ p: at(s), y0: elev, ref: elev });
      const pt = (s: number): Vec2 => (s <= 0 ? wall.a : s >= len ? wall.b : at(s));
      const segs = cutAt(0, len, tees).map(([s0, s1]): RailSeg3 => ({ a: pt(s0), b: pt(s1), ya: elev, yb: elev, floorAt: () => elev, spacing }));
      buildRailRun(accs, segs, posts, spec);
    } else {
      // Where the stair's handrail top is above the floor: [s0, s1] with the top at s.
      const over: { s0: number; s1: number; top: (s: number) => number }[] = [];
      for (const f of follows) {
        const ya = f.at(f.s0);
        const yb = f.at(f.s1);
        let c0 = f.s0;
        let c1 = f.s1;
        if (Math.abs(yb - ya) > 1e-6) {
          const sc = f.s0 + ((elev - ya) / (yb - ya)) * (f.s1 - f.s0);
          if (yb > ya) c0 = Math.max(f.s0, sc);
          else c1 = Math.min(f.s1, sc);
        } else if (ya <= elev) continue;
        if (c1 - c0 > 0.5) over.push({ s0: c0, s1: c1, top: f.at });
      }
      const cuts = [...over.map((o): [number, number] => [o.s0, o.s1]), ...gaps];
      const level: RailSeg3[] = [];
      const posts: RailPost[] = [];
      for (const [g0, g1] of subtractIntervals(len, cuts)) {
        for (const [s0, s1] of cutAt(g0, g1, tees)) {
          if (s1 - s0 < 0.5) continue;
          level.push({ a: at(s0), b: at(s1), ya: elev, yb: elev, floorAt: () => elev, spacing });
          // Newels at the railing's ends, beside openings and at T's (once); none
          // where the stair's handrail passes up through the railing.
          if ((s0 < 0.01 && owns[0]) || atGap(s0) || (s0 === g0 && atTee(s0))) posts.push({ p: at(s0), y0: elev, ref: elev });
          if ((s1 > len - 0.01 && owns[1]) || atGap(s1) || atTee(s1)) posts.push({ p: at(s1), y0: elev, ref: elev });
        }
      }
      if (level.length) buildRailRun(accs, level, posts, spec);
      for (const o of over) {
        for (const [p0, p1] of subtractIntervals(len, gaps)) {
          const s0 = Math.max(p0, o.s0);
          const s1 = Math.min(p1, o.s1);
          if (s1 - s0 < 0.5) continue;
          buildRailRun(accs, [{ a: at(s0), b: at(s1), ya: elev, yb: elev, floorAt: (t) => o.top(s0 + (s1 - s0) * t), spacing }], [], { ...spec, bottomRail: false, maxPostSpacing: 0 });
        }
      }
    }
    const meta = { layer: 'railings', ref: { type: 'wall', id: wall.id }, levelId: wall.levelId };
    for (const [slot, acc] of Object.entries(accs) as [StairSlot, (typeof accs)[keyof typeof accs]][]) {
      if (acc.empty) continue;
      const surface = `${wall.id}:${slot}`;
      const mesh = acc.mesh(ctx.mat(surface, railingMaterial(style, slot)));
      if (mesh) ctx.add(mesh, { ...meta, surface, shadows: !(slot === 'panel' && style === 'glass') });
    }
    // Walk-through: the openings let people pass.
    for (const [s0, s1] of gaps.length ? subtractIntervals(len, gaps) : [[0, len] as [number, number]]) {
      if (s1 - s0 < 0.5 && gaps.length) continue;
      ctx.addBlocker({ a: at(s0), b: at(s1), thickness: Math.max(wall.thickness, 3), y0: elev, y1: elev + wall.height });
    }
  },
});

// ---------------------------------------------------------------------------
// Properties

registerProps({
  id: 'railing',
  type: 'wall',
  order: 5,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    if (!w || w.kind !== RAILING) return null;
    const edit = (fn: (x: Wall, d: PlanData) => void): void =>
      app.store.commit((d) => {
        const x = d.walls.find((q) => q.id === w.id);
        if (x) fn(x, d);
      });
    const style = styleOf(w);
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Style',
        value: style,
        options: Object.entries(RAIL_STYLE_LABELS).map(([value, label]) => ({ value, label })),
        set: (val) => edit((x) => (val === 'balusters' ? delete x.railStyle : (x.railStyle = val as RailStyle))),
      },
    ];
    if (style === 'balusters') {
      fields.push({
        kind: 'length',
        label: 'Baluster spacing',
        value: w.balusterSpacing ?? DEFAULT_BALUSTER_SPACING,
        min: 2,
        max: 12,
        set: (val) => edit((x) => (x.balusterSpacing = val)),
      });
    }
    fields.push(
      {
        kind: 'checkbox',
        label: 'Intermediate newel posts',
        value: newelSpacingOf(w) > 0,
        set: (on) => edit((x) => (on ? delete x.newelSpacing : (x.newelSpacing = 0))),
      },
      {
        kind: 'length',
        label: 'Max. newel spacing',
        value: newelSpacingOf(w) || DEFAULT_NEWEL_SPACING,
        min: 12,
        set: (val) => edit((x) => (x.newelSpacing = val)),
      },
    );
    const gaps = railingGaps(app.store.data, w, stairDoorsCached(app.store.data, app.store.revision));
    if (gaps.length) {
      fields.push({
        kind: 'info',
        label: 'Stair openings',
        value: `${gaps.map(([s0, s1]) => formatLength(s1 - s0)).join(', ')} (Automatic Railing Openings)`,
      });
    }
    for (const slot of railingSlots(style)) {
      const key = `${w.id}:${slot}`;
      fields.push({
        kind: 'material',
        label: slot === 'baluster' && style === 'cable' ? 'Cables' : SLOT_LABELS[slot],
        value: app.store.data.materials[key] ?? null,
        set: (m) =>
          app.store.commit((d) => {
            if (m) d.materials[key] = m;
            else delete d.materials[key];
          }),
      });
    }
    return { title: 'Railing Style', order: 5, fields };
  },
});

// ---------------------------------------------------------------------------
// Railing tool (chain drawing like the wall tools)

const railSettings = { thickness: 3.5, height: null as number | null, style: null as RailStyle | null };

function railHeight(app: App): number {
  return railSettings.height ?? stairDefaults(app.store.data).railHeight;
}

const chain = {
  start: null as Vec2 | null,
  last: null as Vec2 | null,
  snap: null as Vec2 | null,
  typed: '',
  drawn: 0,
};
let subscribed = false;

function finish(app: App): void {
  chain.start = null;
  chain.last = null;
  chain.typed = '';
  chain.drawn = 0;
  app.editor.setLengthEntry(null);
}

function place(app: App, pt: Vec2): void {
  if (!chain.last) {
    chain.start = pt;
    chain.last = pt;
    chain.drawn = 0;
    return;
  }
  if (dist(pt, chain.last) < 1) return;
  const from = chain.last;
  const extra: Partial<Wall> = { kind: RAILING };
  const style = railSettings.style ?? stairDefaults(app.store.data).railStyle;
  if (style !== 'balusters') extra.railStyle = style;
  app.store.commit((d) => addWallPieces(d, app.levelId, from, pt, railSettings.thickness, railHeight(app), extra));
  chain.drawn += 1;
  chain.typed = '';
  app.editor.setLengthEntry(null);
  if (chain.start && samePoint(pt, chain.start)) finish(app);
  else chain.last = pt;
}

registerTool({
  id: 'railing',
  label: 'Railing',
  group: 'walls',
  menu: 'Build/Railings',
  order: 15,
  icon: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor"><path d="M1 5.5h14M1 10.5h14" stroke-width="1.1"/><path d="M1 8h14" stroke-width="0.7" stroke-dasharray="2 1.5"/><rect x="1" y="5.5" width="3" height="5" fill="currentColor" stroke="none"/><rect x="12" y="5.5" width="3" height="5" fill="currentColor" stroke="none"/></svg>',
  hint: () =>
    chain.last
      ? 'Click the next point, or type a length and press Enter. Double-click, right-click or Esc finishes. Shift: 45°/90° only; Ctrl: any angle.'
      : 'Click to start a railing (a 36" guard that encloses rooms like a wall).',
  activate(app) {
    if (subscribed) return;
    subscribed = true;
    app.store.onChange(() => {
      const last = chain.last;
      if (app.tool !== 'railing' || !last || chain.drawn === 0) return;
      // The chain goes on while a railing still reaches its last point: at an end, or on the middle of a railing
      // the last one merged into (Auto Merge Collinear Walls), as walls/chain.ts does.
      if (!app.store.wallsOn(app.levelId).some((w) => closestOnSegment(last, w.a, w.b).d < POINT_EPS)) finish(app);
    });
  },
  deactivate: (app) => finish(app),
  pointerDown(app, e) {
    if (e.button === 2) {
      finish(app);
      return;
    }
    const s = e.snap({ from: chain.last, free: e.shift });
    place(app, s.point);
    chain.snap = s.point;
  },
  pointerMove(_app, e) {
    chain.snap = e.snap({ from: chain.last, free: e.shift }).point;
  },
  doubleClick: (app) => finish(app),
  keyDown(app, e) {
    if (!chain.last) return false;
    if (e.ctrlKey || e.metaKey || e.altKey) return false;
    if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && chain.typed === '') && !(/[mcMC]/.test(e.key) && chain.typed === '')) {
      chain.typed += e.key;
      app.editor.setLengthEntry(`Length: ${chain.typed}`);
      return true;
    }
    if (e.key === 'Backspace' || e.key === 'Delete') {
      chain.typed = chain.typed.slice(0, -1);
      app.editor.setLengthEntry(chain.typed ? `Length: ${chain.typed}` : null);
      return true;
    }
    if (e.key === 'Enter') {
      const L = parseLength(chain.typed);
      chain.typed = '';
      app.editor.setLengthEntry(null);
      if (L === null || L <= 0) return true;
      let dir = norm(sub(chain.snap ?? app.editor.mouse, chain.last));
      if (dir.x === 0 && dir.y === 0) dir = v(1, 0);
      place(app, add(chain.last, scale(dir, L)));
      return true;
    }
    if (e.key === 'Escape') {
      finish(app);
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const a = chain.last;
    const b = chain.snap;
    if (!a || !b || dist(a, b) < 0.5) return;
    const t = railSettings.thickness;
    const n = perp(norm(sub(b, a)));
    const h = t / 2;
    drawRailingSymbol(
      d,
      {
        left: [add(a, scale(n, h)), add(b, scale(n, h))],
        right: [sub(a, scale(n, h)), sub(b, scale(n, h))],
        a,
        b,
        posts: railingPosts(a, b, DEFAULT_NEWEL_SPACING),
        postSize: Math.max(2.5, Math.min(5.5, t)),
        solid: railSettings.style === 'solid',
      },
      { color: '#2f7de1' },
    );
    lengthDimension(app, d, a, b, t);
  },
  idleProps: (app) => [
    {
      title: 'New railings',
      fields: [
        {
          kind: 'select',
          label: 'Style',
          value: railSettings.style ?? stairDefaults(app.store.data).railStyle,
          options: Object.entries(RAIL_STYLE_LABELS).map(([value, label]) => ({ value, label })),
          set: (val) => {
            railSettings.style = val as RailStyle;
          },
        },
        {
          kind: 'length',
          label: 'Height',
          value: railHeight(app),
          min: 24,
          max: 72,
          set: (val) => {
            railSettings.height = val;
          },
        },
        {
          kind: 'length',
          label: 'Thickness',
          value: railSettings.thickness,
          min: 1.5,
          max: 8,
          set: (val) => {
            railSettings.thickness = val;
          },
        },
        { kind: 'info', label: 'Tip', value: `Railings enclose rooms; draw one around a loft or deck. Height ${formatLength(railHeight(app))}.` },
      ],
    },
  ],
});
