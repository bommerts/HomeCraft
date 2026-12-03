// Deck Railing (Chief: Build > Railing and Deck > Straight Deck Railing):
// the 'deck-railing' wall kind. It encloses rooms like a wall; a room it
// bounds becomes a Deck room (rooms.ts) whose platform it stands on. Each
// segment is a railing, an open deck edge, a gate or steps down to grade,
// and around a porch its posts run up to a beam under the roof (Post to
// Beam). Plan symbol, 3D model, Rail Style panel and the drawing tool.

import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, dist, norm, perp, scale, sub, type Vec2, type WallOutline } from '../../core/geometry';
import type { PlanData, Wall } from '../../core/model';
import { registerProps, registerTool, registerWallKind, type Build3DContext, type DrawOptions, type Field } from '../../core/registry';
import { formatLength } from '../../core/units';
import { chainWallTool } from '../foundations/chain';
import { MeshBatch } from '../foundations/mesh';
import { addRailBatches, adder, gateLeaf, newRailBatches, railRun, stairRails } from './build3d';
import { DECK_RAILING, EDGE_LABEL, RAILING_LABEL, type DeckEdge, type DeckRail, type RailingStyle } from './model';
import { PORCH_BEAM_DEPTH, PORCH_POST_SIZE, RAIL_POST_SIZE, isDeckRailing, railContext, railPosts, type RailContext } from './rooms';

const RAIL: Stroke = { color: '#3b3a36', width: 0.75 };
const EDGE: Stroke = { color: '#3f382f', width: 1.25 };
const STEP: Stroke = { color: '#3f382f', width: 0.75 };
const GHOST: Stroke = { color: '#b9b5ab', width: 0.75 };
const LABEL = '#4f4536';

/** Default railing material for a style (painted wood, or black metal). */
export function railMaterialFor(style: RailingStyle): string {
  return style === 'metal' || style === 'cable' || style === 'glass' ? 'metal-black' : 'trim-white';
}

function square(c: Vec2, size: number, axis: Vec2): Vec2[] {
  const u = scale(axis, size / 2);
  const v = scale(perp(axis), size / 2);
  return [add(add(c, u), v), add(sub(c, u), v), sub(sub(c, u), v), sub(add(c, u), v)];
}

// ---------------------------------------------------------------------------
// Plan symbol

function drawDeckRailing(app: App, d: DrawingBuilder, w: Wall, o: WallOutline, opts: DrawOptions): void {
  if (opts.ghost) {
    d.line(o.aLeft, o.bLeft, GHOST);
    d.line(o.aRight, o.bRight, GHOST);
    return;
  }
  const c = railContext(app.store, w);
  const axis = norm(sub(w.b, w.a));
  // An invisible band so the whole segment can be clicked.
  d.polygon([o.aLeft, o.bLeft, o.bRight, o.aRight], { fill: 'rgba(255,255,255,0.001)' });
  d.with({ layer: 'railings' }, () => {
    const posts = railPosts(app.store, w, c);
    const { own } = posts;
    const edge = c.rail.edge;
    // Which face is the deck's outer edge (away from the platform).
    const nrm = perp(axis);
    const outerLeft = c.out ? c.out.x * nrm.x + c.out.y * nrm.y > 0 : true;
    const outer: [Vec2, Vec2] = outerLeft ? [o.aLeft, o.bLeft] : [o.aRight, o.bRight];
    const inner: [Vec2, Vec2] = outerLeft ? [o.aRight, o.bRight] : [o.aLeft, o.bLeft];
    if (edge === 'railing') {
      d.line(o.aLeft, o.bLeft, RAIL);
      d.line(o.aRight, o.bRight, RAIL);
    } else if (edge === 'gate') {
      drawGate(d, c, posts.all);
      d.line(outer[0], outer[1], { ...RAIL, dash: [2, 2] });
    } else {
      // An open edge or the top of the steps: the edge of the deck, the railing line faint.
      d.line(outer[0], outer[1], EDGE);
      d.line(inner[0], inner[1], { color: '#8e877b', width: 0.5, dash: [4, 3] });
      if (edge === 'steps' && c.steps) drawSteps(d, c);
    }
    for (const p of own) {
      if (p.toBeam) {
        const sq = square(p.p, p.size, axis);
        d.polygon(sq, { fill: '#f4f1ea', stroke: { color: '#3b3a36', width: 0.75 } });
        d.line(sq[0], sq[2], { color: '#3b3a36', width: 0.5 });
        d.line(sq[1], sq[3], { color: '#3b3a36', width: 0.5 });
      } else d.polygon(square(p.p, p.size, axis), { fill: '#3b3a36' });
    }
    // The beam overhead on porch posts (dashed: it is above the cut plane).
    if (c.rail.postToBeam) {
      const n = scale(perp(axis), PORCH_POST_SIZE / 2);
      const dash: Stroke = { color: '#6b655b', width: 0.5, dash: [8, 4] };
      d.line(add(c.run.a, n), add(c.run.b, n), dash);
      d.line(sub(c.run.a, n), sub(c.run.b, n), dash);
    }
  });
}

/** Gates wider than this are a pair of leaves. */
const GATE_MAX = 60;

function drawGate(d: DrawingBuilder, c: RailContext, posts: Vec2[]): void {
  const { a, b } = c.run;
  const L = dist(a, b);
  if (L < 6) return;
  const u = scale(sub(b, a), 1 / L);
  const start = add(posts[0] && dist(posts[0], a) < 6 ? posts[0] : a, scale(u, RAIL_POST_SIZE / 2));
  const end = add(posts.length > 1 && dist(posts[posts.length - 1], b) < 6 ? posts[posts.length - 1] : b, scale(u, -RAIL_POST_SIZE / 2));
  // The gate swings onto the deck.
  const into = c.out ? scale(c.out, -1) : perp(u);
  const leaf = (hinge: Vec2, free: Vec2): void => {
    const width = dist(hinge, free);
    const open = add(hinge, scale(into, width));
    d.line(hinge, open, { color: '#3b3a36', width: 1.25 });
    const a0 = Math.atan2(open.y - hinge.y, open.x - hinge.x);
    const a1 = Math.atan2(free.y - hinge.y, free.x - hinge.x);
    let delta = a1 - a0;
    while (delta > Math.PI) delta -= Math.PI * 2;
    while (delta < -Math.PI) delta += Math.PI * 2;
    d.arc(hinge, width, a0, a0 + delta, { stroke: { color: '#3b3a36', width: 0.5, dash: [4, 3] }, ccw: delta > 0 });
  };
  if (dist(start, end) > GATE_MAX) {
    const mid = scale(add(start, end), 0.5);
    leaf(start, mid);
    leaf(end, mid);
  } else leaf(start, end);
}

function drawSteps(d: DrawingBuilder, c: RailContext): void {
  const st = c.steps!;
  const len = st.run;
  const at = (s: Vec2, k: number): Vec2 => add(s, scale(st.out, k));
  if (len < 1) return;
  d.polygon([st.a, st.b, at(st.b, len), at(st.a, len)], { stroke: STEP });
  for (let k = 1; k < st.risers - 1; k++) d.line(at(st.a, (k * len) / (st.risers - 1)), at(st.b, (k * len) / (st.risers - 1)), STEP);
  d.polygon(st.landing, { stroke: { color: '#7d776c', width: 0.5 } });
  const mid = scale(add(st.a, st.b), 0.5);
  const along = norm(sub(st.b, st.a));
  const from = at(mid, 3);
  const to = at(mid, Math.max(6, len - 3));
  d.line(from, to, STEP);
  d.poly([add(at(to, -4), scale(along, 2.5)), to, add(at(to, -4), scale(along, -2.5))], { stroke: STEP });
  if (len > 14) d.text(at(add(mid, scale(along, Math.min(st.width / 2 - 6, 9))), len / 2), 'DN', { size: 5, color: LABEL, bold: true });
}

// ---------------------------------------------------------------------------
// 3D

function buildDeckRailing(ctx: Build3DContext, w: Wall): void {
  const c = railContext(ctx.store, w);
  const meta = { layer: 'railings', ref: { type: 'wall', id: w.id }, levelId: w.levelId };
  const add3 = adder(ctx, w.id, meta);
  const { own, all } = railPosts(ctx.store, w, c);
  const base = c.base;
  const h = w.height;
  const capY = base + h;
  const style = c.rail.style;
  const axis = norm(sub(c.run.b, c.run.a));
  const rb = newRailBatches();
  const latch = new MeshBatch();
  const columns = new MeshBatch();
  const beam = new MeshBatch();
  const beamBottom = c.plate - PORCH_BEAM_DEPTH;
  switch (c.rail.edge) {
    case 'railing':
      railRun(rb, c.run.a, c.run.b, all, base, h, style, c.rail.postToBeam ? PORCH_POST_SIZE : RAIL_POST_SIZE);
      break;
    case 'gate':
      if (all.length >= 2) {
        const s = all[0];
        const e = all[all.length - 1];
        const u = norm(sub(e, s));
        const a = add(s, scale(u, RAIL_POST_SIZE / 2));
        const b = add(e, scale(u, -RAIL_POST_SIZE / 2));
        // Wider than 5': a pair of gates meeting in the middle.
        if (dist(a, b) > GATE_MAX) {
          const mid = scale(add(a, b), 0.5);
          gateLeaf(rb, a, mid, base, h, style, latch);
          gateLeaf(rb, b, mid, base, h, style, latch);
        } else gateLeaf(rb, a, b, base, h, style, latch);
      }
      break;
    case 'steps':
      if (c.steps && c.platform) stairRails(rb, c.steps, base, c.platform.grade, h, style);
      break;
    case 'open':
      break;
  }
  for (const p of own) {
    if (p.toBeam && beamBottom - base > 12) columns.post(p.p, p.size, base - 0.5, beamBottom, axis);
    else rb.rail.post(p.p, p.size, base - 0.5, capY + 1, axis);
  }
  if (c.rail.postToBeam && beamBottom - base > 12) {
    // The beam runs over the posts; at a corner with another porch beam it reaches the outside corner.
    const ext = (p: Vec2): number =>
      ctx.store.wallsOn(w.levelId).some((o) => o.id !== w.id && isDeckRailing(o) && (dist(o.a, p) < 0.5 || dist(o.b, p) < 0.5) && railContext(ctx.store, o).rail.postToBeam)
        ? PORCH_POST_SIZE / 2
        : 0;
    const a = add(c.run.a, scale(axis, -ext(w.a)));
    const b = add(c.run.b, scale(axis, ext(w.b)));
    beam.bar(a, b, PORCH_POST_SIZE, beamBottom, c.plate);
  }
  addRailBatches(rb, add3, style, railMaterialFor(style));
  add3(columns, 'posts', 'trim-white');
  add3(beam, 'beam', 'trim-white');
  add3(latch, null, 'metal-black');
  if (c.rail.edge === 'railing' || c.rail.edge === 'gate') ctx.addBlocker({ a: c.run.a, b: c.run.b, thickness: Math.max(w.thickness, 3), y0: base, y1: capY });
  for (const p of own) if (p.toBeam) ctx.addBlocker({ a: sub(p.p, scale(axis, p.size / 2)), b: add(p.p, scale(axis, p.size / 2)), thickness: p.size, y0: base, y1: beamBottom });
}

registerWallKind({
  id: DECK_RAILING,
  label: 'Deck Railing',
  boundsRooms: true,
  hostsOpenings: false,
  snapsObjects: false,
  exterior: false,
  defaults: { thickness: 3.5, height: 36 },
  draw2d: drawDeckRailing,
  build3d: (ctx, w) => buildDeckRailing(ctx, w),
});

// ---------------------------------------------------------------------------
// Rail Style panel

const EDGES: DeckEdge[] = ['railing', 'open', 'gate', 'steps'];
const STYLES = Object.keys(RAILING_LABEL) as RailingStyle[];

function editRail(app: App, id: string, fn: (r: DeckRail, w: Wall, d: PlanData) => void): void {
  app.store.commit((d) => {
    const w = d.walls.find((x) => x.id === id);
    if (!w) return;
    const r: DeckRail = { ...(w.deckRail ?? {}) };
    fn(r, w, d);
    for (const k of Object.keys(r) as (keyof DeckRail)[]) if (r[k] === undefined) delete r[k];
    if (Object.keys(r).length) w.deckRail = r;
    else delete w.deckRail;
  });
}

registerProps({
  id: 'deck-railing',
  type: 'wall',
  order: 5,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    if (!w || !isDeckRailing(w)) return null;
    const c = railContext(app.store, w);
    const r = c.rail;
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Segment',
        value: r.edge,
        options: EDGES.map((e) => ({ value: e, label: EDGE_LABEL[e] })),
        set: (v) => editRail(app, w.id, (x) => (x.edge = v === 'railing' ? undefined : (v as DeckEdge))),
      },
    ];
    if (r.edge === 'railing' || r.edge === 'gate' || r.edge === 'steps') {
      fields.push({
        kind: 'select',
        label: 'Style',
        value: r.style,
        options: STYLES.map((s) => ({ value: s, label: RAILING_LABEL[s] })),
        set: (v) => editRail(app, w.id, (x) => (x.style = v === 'balusters' ? undefined : (v as RailingStyle))),
      });
    }
    fields.push(
      { kind: 'length', label: 'Max post spacing', value: r.postSpacing, min: 24, max: 240, set: (v) => editRail(app, w.id, (x) => (x.postSpacing = v)) },
      {
        kind: 'checkbox',
        label: 'Post to beam (posts carry a beam under the roof)',
        value: r.postToBeam,
        set: (v) => editRail(app, w.id, (x) => (x.postToBeam = v === c.porch ? undefined : v)),
      },
    );
    for (const [slot, label, def] of [
      ['railing', 'Railing material', railMaterialFor(r.style)],
      ['balusters', 'Baluster material', r.style === 'metal' ? 'metal-black' : railMaterialFor(r.style)],
      ...(r.postToBeam ? [['posts', 'Post material', 'trim-white'], ['beam', 'Beam material', 'trim-white']] : []),
    ] as [string, string, string][]) {
      const key = `${w.id}:${slot}`;
      fields.push({
        kind: 'material',
        label,
        value: app.store.data.materials[key] ?? def,
        set: (m) =>
          app.store.commit((d) => {
            if (m && m !== def) d.materials[key] = m;
            else delete d.materials[key];
          }),
      });
    }
    if (c.platform) {
      const above = c.base - c.platform.grade;
      fields.push({ kind: 'info', label: 'Stands on', value: `${c.platform.kind === 'porch' ? 'Porch' : 'Deck'}, ${formatLength(above)} above grade` });
      if (r.edge === 'steps') fields.push({ kind: 'info', label: 'Steps', value: c.steps ? `${c.steps.risers} risers × ${formatLength(c.steps.rise)}, ${formatLength(c.steps.width)} wide` : 'None: the deck is at grade or the segment is narrower than 18"' });
      if (r.edge === 'open' && above > 30) fields.push({ kind: 'info', label: 'Note', value: 'Decks more than 30" above grade need a guard railing.' });
    } else fields.push({ kind: 'info', label: 'Room', value: 'Enclose an area with Deck Railing (and the house walls) to make a Deck room.' });
    return { title: 'Deck Railing', order: 5, panel: 'Rail Style', fields };
  },
});

// ---------------------------------------------------------------------------
// The Deck Railing tool

const newRail = { style: 'balusters' as RailingStyle, height: 36, edge: 'railing' as DeckEdge };

const ICON =
  '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor"><path d="M1 13.5h14" stroke-width="1.8"/><path d="M1 4.5h14" stroke-width="1.1"/><path d="M3 4.5v9M6 4.5v9M9 4.5v9M12 4.5v9" stroke-width="0.8"/><rect x="1" y="4" width="2.2" height="9.5" fill="currentColor" stroke="none"/><rect x="12.8" y="4" width="2.2" height="9.5" fill="currentColor" stroke="none"/></svg>';

registerTool(
  chainWallTool({
    id: 'deck-railing',
    label: 'Deck Railing',
    group: 'foundation',
    menu: 'Build/Decks',
    order: 9,
    icon: ICON,
    description: 'Draw deck railings; the area they enclose (with the house walls) becomes a Deck room with planking, framing and supports.',
    noun: 'a deck railing',
    thickness: () => 3.5,
    height: () => newRail.height,
    extra: () => {
      const r: DeckRail = {};
      if (newRail.style !== 'balusters') r.style = newRail.style;
      if (newRail.edge !== 'railing') r.edge = newRail.edge;
      return Object.keys(r).length ? { kind: DECK_RAILING, deckRail: r } : { kind: DECK_RAILING };
    },
    preview(_app, d, a, b, t) {
      const n = scale(perp(norm(sub(b, a))), t / 2);
      const blue: Stroke = { color: '#2f7de1', width: 1 };
      d.line(add(a, n), add(b, n), blue);
      d.line(sub(a, n), sub(b, n), blue);
      const L = dist(a, b);
      const u = norm(sub(b, a));
      const count = Math.max(1, Math.ceil(L / 72 - 1e-9));
      for (let k = 0; k <= count; k++) d.polygon(square(add(a, scale(u, (L * k) / count)), RAIL_POST_SIZE, u), { fill: '#2f7de1' });
    },
    idleProps: () => [
      {
        title: 'New deck railings',
        fields: [
          {
            kind: 'select',
            label: 'Segment',
            value: newRail.edge,
            options: EDGES.map((e) => ({ value: e, label: EDGE_LABEL[e] })),
            set: (v) => (newRail.edge = v as DeckEdge),
          },
          {
            kind: 'select',
            label: 'Style',
            value: newRail.style,
            options: STYLES.map((s) => ({ value: s, label: RAILING_LABEL[s] })),
            set: (v) => (newRail.style = v as RailingStyle),
          },
          { kind: 'length', label: 'Height', value: newRail.height, min: 12, max: 72, set: (v) => (newRail.height = v) },
          { kind: 'info', label: 'Tip', value: 'Start and end on the house walls: the enclosed area becomes a Deck room (Room Specification > Deck, Deck Support).' },
        ],
      },
    ],
  }),
);
