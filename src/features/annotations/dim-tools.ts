// Dimension tools (CAD > Dimensions, toolbar parent "Dimension"), as in
// Chief X18 [M p.497–501]:
//  Manual          drag along where the line goes; on release it locates
//                  every wall, opening and object between its ends within
//                  Reach (LOCATE MANUAL).
//  End-to-End      drawn the same way; locates only the first and last
//                  objects (a click on a wall dimensions the whole wall).
//  Point to Point  from one point to another, then place the line.
//  Interior        drag inside a room (or click it for width and depth).
//  Baseline        a series of lines from one origin, stacked.
//  Running         one line with distances from its origin.
//  Centerline      locates centres, with centerline extensions.
//  Angular         click the first edge, drag an arc, release on the second.
//  Tape Measure    measures while the button is down; nothing is kept.
// Commands: Auto Exterior / Auto Room Dimensions (with Auto Refresh),
// Delete Dimensions, Temporary Dimensions, Dimension Defaults.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, closestOnSegment, dist, dot, labelPoint, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import { newId, registerNormalizer, type PlanData, type Wall } from '../../core/model';
import { registerCommand, registerTool, type Tool } from '../../core/registry';
import { registerEditTool } from '../../core/edit-tools';
import { SELECT_COLOR } from '../../core/render2d';
import { formatAngle } from '../../core/units';
import { lineLineX } from '../cad-tools/geom';
import { faceAnchor, faceLines, teeCorner, teeGaps, walkRun, wallU } from './anchors';
import { autoExteriorDims, autoRoomDims, exteriorInput, levelGeometry, roomLabelBox, roomSpan, type NewDimension } from './autodims';
import { anchorWorld, dimLayer, dimStyleOf, formatStep, dimFormatOf, layerShown, resolvedPoints } from './data';
import { formatDimNumber } from './dimgeom';
import { dimStyleFrom, emitDimension, layoutDim } from './draw';
import { dimFromLocated, dirOf, locateSettings, locateWith } from './dimlocate';
import { dedupeAlong, type Located } from './locate';
import { annoSnap, drawSnapMarker, isRepeatPress, type AnnoSnap } from './snapping';
import type { DimAnchor, Dimension, DimTool } from './types';

const PREVIEW = SELECT_COLOR;

function addDims(app: App, dims: NewDimension[]): string[] {
  const ids: string[] = [];
  if (!dims.length) return ids;
  app.store.commit((d) => {
    d.dimensions ??= [];
    for (const nd of dims) {
      const id = newId('dim');
      d.dimensions.push({ ...nd, id } as Dimension);
      ids.push(id);
    }
  });
  return ids;
}

/** Draw a dimension that is not in the plan yet (tool previews). */
function previewDim(app: App, d: DrawingBuilder, dim: Omit<Dimension, 'id'>): void {
  const world = anchorWorld(app, app.levelId);
  const pts = resolvedPoints(dim as Dimension, world);
  if (pts.length < 2) return;
  const s = dimStyleOf(app.store.data.settings);
  const style = dimStyleFrom(s, dim);
  const L = layoutDim(dim as Dimension, pts, style, formatStep(app, dimFormatOf(s, dim)), s);
  emitDimension(d, L, { ...style, fill: false }, { color: PREVIEW });
}

const ICONS = {
  manual:
    '<svg viewBox="0 0 16 16"><path d="M2 4v8M14 4v8M2 8h12" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M0.8 9.2 3.2 6.8M12.8 9.2l2.4-2.4" stroke="currentColor" stroke-width="1.6"/></svg>',
  p2p: '<svg viewBox="0 0 16 16"><path d="M2 8h12" stroke="currentColor" stroke-width="1.2"/><circle cx="2.5" cy="8" r="1.6" fill="currentColor"/><circle cx="13.5" cy="8" r="1.6" fill="currentColor"/></svg>',
  endToEnd:
    '<svg viewBox="0 0 16 16"><rect x="2" y="10" width="12" height="3" fill="currentColor"/><path d="M2 3v6M14 3v6M2 5h12" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  interior:
    '<svg viewBox="0 0 16 16"><path d="M1.5 1.5h13v13h-13z" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M3.5 8h9M8 3.5v9" stroke="currentColor" stroke-width="1"/></svg>',
  baseline:
    '<svg viewBox="0 0 16 16"><path d="M2 2v12M2 5h6M2 9h9M2 13h12M8 3.5v3M11 7.5v3M14 11.5v3" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  running:
    '<svg viewBox="0 0 16 16"><path d="M2 9h12M6 6v6M10 6v6M14 6v6" fill="none" stroke="currentColor" stroke-width="1.1"/><circle cx="2.5" cy="9" r="1.7" fill="none" stroke="currentColor"/></svg>',
  centerline:
    '<svg viewBox="0 0 16 16"><path d="M2 12h12M2 4v10M14 4v10" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M8 2v12" stroke="currentColor" stroke-dasharray="3 1.5 1 1.5"/><path d="M10.5 4.2a2.2 2.2 0 1 0 0 3.6" fill="none" stroke="currentColor"/></svg>',
  angular:
    '<svg viewBox="0 0 16 16"><path d="M2 14h12M2 14 11 3" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M8 14a6 6 0 0 0-1.6-4.2" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  tape: '<svg viewBox="0 0 16 16"><rect x="1.5" y="4" width="9" height="9" rx="2" fill="none" stroke="currentColor" stroke-width="1.3"/><circle cx="6" cy="8.5" r="1.8" fill="none" stroke="currentColor"/><path d="M10.5 11h4v2h-4" fill="currentColor"/></svg>',
};

// ---------------------------------------------------------------------------
// Drawn dimension tools: drag (or click, click) along where the line goes.

/** The dimensions a drawn line from S to E makes with a tool (none when nothing is located). */
export function drawnDims(app: App, tool: DimTool, S: AnnoSnap, E: AnnoSnap): NewDimension[] {
  const s = dimStyleOf(app.store.data.settings);
  const u = dirOf(S.point, E.point);
  const loc = locateSettings(s, tool);
  let found: Located[] = locateWith(app, tool, S.point, E.point);
  // A start or end snapped onto something is located too.
  const ends: Located[] = [];
  for (const sn of [S, E]) if (sn.anchor) ends.push({ p: sn.point, anchor: sn.anchor });
  found = dedupeAlong([...ends, ...found], u);
  if (tool === 'end' && found.length > 2) found = [found[0], found[found.length - 1]];
  if (found.length < 2) {
    // Nothing (or one thing) located: dimension between the two points.
    found = dedupeAlong([{ p: S.point, anchor: S.anchor ?? null }, { p: E.point, anchor: E.anchor ?? null }], u);
    if (found.length < 2) return [];
  }
  const level = app.levelId;
  if (tool === 'baseline') {
    const out: NewDimension[] = [];
    // Stack away from the located objects.
    const n = perp(u);
    const side = found.reduce((acc, l) => acc + dot(sub(l.p, S.point), n), 0) > 0 ? -1 : 1;
    for (let k = 1; k < found.length; k++) {
      const lineAt = add(S.point, scale(n, side * (k - 1) * s.baselineSep));
      const dd = dimFromLocated(level, [found[0], found[k]], u, lineAt, 'baseline', { wallWidths: loc.wallWidths });
      if (dd) out.push(dd);
    }
    return out;
  }
  const dd = dimFromLocated(level, found, u, S.point, tool, {
    centers: tool === 'centerline' && s.autoCenter,
    wallWidths: loc.wallWidths,
    running: tool === 'running',
  });
  return dd ? [dd] : [];
}

interface DrawState {
  start: AnnoSnap | null;
  press: Vec2 | null;
  hover: AnnoSnap | null;
}

function drawnTool(opts: { id: string; label: string; order: number; icon: string; tool: DimTool; description: string; hint: string; click?: (app: App, p: Vec2) => boolean }): Tool {
  const st: DrawState = { start: null, press: null, hover: null };
  const finish = (app: App, end: AnnoSnap): void => {
    const start = st.start;
    st.start = null;
    st.press = null;
    if (!start || dist(start.point, end.point) < 0.5) return;
    const dims = drawnDims(app, opts.tool, start, end);
    if (dims.length) addDims(app, dims);
  };
  return {
    id: opts.id,
    label: opts.label,
    group: 'dimensions',
    menu: 'Annotate/Dimensions',
    order: opts.order,
    icon: opts.icon,
    description: opts.description,
    hint: () => (st.start ? 'Release (or click) where the dimension line ends. Shift: 45°/90° only; Ctrl: any angle. Esc cancels.' : opts.hint),
    deactivate() {
      st.start = null;
      st.press = null;
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        st.start = null;
        return;
      }
      if (isRepeatPress(e)) return;
      if (st.start) {
        finish(app, annoSnap(app, e.p, { from: st.start.point, free: e.shift }));
        return;
      }
      st.start = annoSnap(app, e.p);
      st.press = { ...e.screen };
    },
    pointerMove(app, e) {
      st.hover = annoSnap(app, e.p, { from: st.start?.point ?? null, free: e.shift });
    },
    // Chief: click and drag along the dimension line; releasing creates it.
    pointerUp(app, e) {
      const press = st.press;
      st.press = null;
      if (!press || !st.start || e.button !== 0) return;
      if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) {
        // A click: some tools act on what was clicked; otherwise click again for the end.
        if (opts.click?.(app, st.start.point)) st.start = null;
        return;
      }
      finish(app, annoSnap(app, e.p, { from: st.start.point, free: e.shift }));
    },
    keyDown(_app, e) {
      if (e.key === 'Escape' && st.start) {
        st.start = null;
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const h = st.hover;
      if (st.start && h && dist(st.start.point, h.point) > 0.5) {
        for (const dim of drawnDims(app, opts.tool, st.start, h)) previewDim(app, d, dim);
        d.line(st.start.point, h.point, { color: PREVIEW, width: 1, dash: [5, 3] });
      }
      drawSnapMarker(app, d, h);
      if (st.start) drawSnapMarker(app, d, st.start);
    },
  };
}

registerTool(
  drawnTool({
    id: 'dim-manual',
    label: 'Manual Dimension',
    order: 0,
    icon: ICONS.manual,
    tool: 'manual',
    description: 'Drag along where the dimension line goes: it locates every wall, opening and object between its ends.',
    hint: 'Drag along where the dimension line goes; it locates every wall, opening and object it crosses or passes within Reach.',
  }),
);

// ---------------------------------------------------------------------------
// End-to-End: drawn like Manual; locates the first and last objects. A click on a wall dimensions its whole run.

/** The nearest wall to p within reach and the side of it p is on. */
function wallAt(app: App, p: Vec2): { wall: Wall; side: 1 | -1 } | null {
  const tol = 10 / Math.max(app.editor.zoom, 0.05);
  let best: { wall: Wall; side: 1 | -1; d: number } | null = null;
  for (const w of app.store.wallsOn(app.levelId)) {
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d > w.thickness / 2 + tol) continue;
    if (!best || c.d < best.d) best = { wall: w, side: dot(sub(p, w.a), perp(wallU(w))) >= 0 ? 1 : -1, d: c.d };
  }
  return best;
}

/**
 * The dimension for a wall's whole run on its outside face (or the clicked
 * face of an interior wall), clicked at `at` (default: its middle). Chief
 * keeps a wall whole where others tee into it: the wall is exterior or not
 * where it was clicked, and a wall teeing into the face ends the run there.
 */
export function endToEndDim(app: App, w: Wall, clickedSide: 1 | -1, at?: Vec2): Omit<Dimension, 'id'> | null {
  const world = anchorWorld(app, app.levelId);
  const u = wallU(w);
  const n = perp(u);
  const sOf = (p: Vec2): number => dot(sub(p, w.a), u);
  const s = at ? Math.max(0, Math.min(dist(w.a, w.b), sOf(at))) : dist(w.a, w.b) / 2;
  // Exterior walls (a room on one side only, where clicked) are dimensioned on the outside.
  const st = app.store.wallStretches(app.levelId).get(w.id)?.find((x) => s >= x.s0 && s <= x.s1);
  const side: 1 | -1 = st && !st.left !== !st.right ? (st.left ? -1 : 1) : clickedSide;
  let A: { p: Vec2; anchor: DimAnchor } = { p: walkRun(world.ix, w, 'a', side).point, anchor: { k: 'wend', w: w.id, end: 'a', side } };
  let B: { p: Vec2; anchor: DimAnchor } = { p: walkRun(world.ix, w, 'b', side).point, anchor: { k: 'wend', w: w.id, end: 'b', side } };
  // A wall teeing into the face ends the run there, on either side of the click.
  const face = (g: number): Vec2 => add(add(w.a, scale(u, g)), scale(n, (side * w.thickness) / 2));
  for (const [g0, g1] of teeGaps(world.ix, w, side)) {
    const an0 = g1 <= s && g1 > sOf(A.p) ? teeCorner(world.ix, w, face(g1)) : null;
    if (an0) A = { p: face(g1), anchor: an0 };
    const an1 = g0 >= s && g0 < sOf(B.p) ? teeCorner(world.ix, w, face(g0)) : null;
    if (an1) B = { p: face(g0), anchor: an1 };
  }
  if (dist(A.p, B.p) < 1) return null;
  const du = norm(sub(B.p, A.p));
  const off = 30 * dot(scale(n, side), perp(du));
  return { levelId: app.levelId, kind: 'aligned', a: A.p, b: B.p, offset: Math.round(off), anchors: [A.anchor, B.anchor], tool: 'end' };
}

registerTool(
  drawnTool({
    id: 'dim-end-to-end',
    label: 'End-to-End Dimension',
    order: 1,
    icon: ICONS.endToEnd,
    tool: 'end',
    description: 'Drag a dimension line that locates only the first and last objects along it; click a wall for its whole length.',
    hint: 'Drag along where the dimension line goes (it locates the first and last objects), or click a wall for its whole length.',
    click(app, p) {
      const hit = wallAt(app, p);
      const dim = hit && endToEndDim(app, hit.wall, hit.side, p);
      if (dim) addDims(app, [dim]);
      return !!dim;
    },
  }),
);

// ---------------------------------------------------------------------------
// Point to Point: from one point to another, then place the line.

type Orientation = 'auto' | 'aligned' | 'horizontal' | 'vertical';
const p2pSettings: { orientation: Orientation } = { orientation: 'auto' };

const p2p = {
  a: null as AnnoSnap | null,
  b: null as AnnoSnap | null,
  hover: null as AnnoSnap | null,
  mouse: null as Vec2 | null,
};

function resetP2p(): void {
  p2p.a = null;
  p2p.b = null;
  p2p.hover = null;
}

/** The kind a point-to-point dimension takes with the mouse at m (Auto: horizontal/vertical by where the line is pulled). */
function p2pKind(a: Vec2, b: Vec2, m: Vec2): 'aligned' | 'horizontal' | 'vertical' {
  const o = p2pSettings.orientation;
  if (o !== 'auto') return o;
  const dx = Math.abs(b.x - a.x);
  const dy = Math.abs(b.y - a.y);
  // Nearly level or plumb points: measure exactly horizontally / vertically.
  if (dy < 0.5) return 'horizontal';
  if (dx < 0.5) return 'vertical';
  const inX = m.x > Math.min(a.x, b.x) && m.x < Math.max(a.x, b.x);
  const inY = m.y > Math.min(a.y, b.y) && m.y < Math.max(a.y, b.y);
  if (inX && !inY) return 'horizontal';
  if (inY && !inX) return 'vertical';
  return 'aligned';
}

function p2pDim(app: App, m: Vec2): Omit<Dimension, 'id'> | null {
  const a = p2p.a;
  const b = p2p.b;
  if (!a || !b) return null;
  const kind = p2pKind(a.point, b.point, m);
  const u = kind === 'horizontal' ? { x: 1, y: 0 } : kind === 'vertical' ? { x: 0, y: 1 } : norm(sub(b.point, a.point));
  const offset = Math.round(dot(sub(m, a.point), perp(u)));
  const dim: Omit<Dimension, 'id'> = { levelId: app.levelId, kind, a: { ...a.point }, b: { ...b.point }, offset, tool: 'p2p' };
  if (a.anchor || b.anchor) dim.anchors = [a.anchor ?? null, b.anchor ?? null];
  return dim;
}

let p2pPress: { x: number; y: number } | null = null;

registerTool({
  id: 'dim-point-to-point',
  label: 'Point to Point Dimension',
  group: 'dimensions',
  menu: 'Annotate/Dimensions',
  order: 2,
  icon: ICONS.p2p,
  description: 'Dimension between two points (drag from one to the other), then place the line.',
  hint: () =>
    !p2p.a
      ? 'Drag (or click) from the first point to the second (snaps to wall corners and surfaces, door/window sides and centres, object and CAD points).'
      : !p2p.b
        ? 'Release or click the second point. Shift: 45°/90° only; Ctrl: any angle. Esc goes back.'
        : 'Move to place the dimension line, then click. Esc goes back.',
  deactivate: () => resetP2p(),
  pointerDown(app, e) {
    if (e.button !== 0) {
      resetP2p();
      return;
    }
    if (isRepeatPress(e)) return;
    if (!p2p.a) {
      p2p.a = annoSnap(app, e.p);
      p2pPress = { ...e.screen };
      return;
    }
    if (!p2p.b) {
      const s = annoSnap(app, e.p, { from: p2p.a.point, free: e.shift });
      if (dist(s.point, p2p.a.point) < 0.5) return;
      p2p.b = s;
      p2p.hover = null;
      return;
    }
    const dim = p2pDim(app, e.p);
    if (dim) addDims(app, [dim]);
    resetP2p();
  },
  pointerMove(app, e) {
    p2p.mouse = e.p;
    if (!p2p.b) p2p.hover = annoSnap(app, e.p, { from: p2p.a?.point ?? null, free: e.shift });
  },
  pointerUp(app, e) {
    const press = p2pPress;
    p2pPress = null;
    if (!press || !p2p.a || p2p.b || e.button !== 0) return;
    if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) return;
    const s = annoSnap(app, e.p, { from: p2p.a.point, free: e.shift });
    if (dist(s.point, p2p.a.point) < 0.5) return;
    p2p.b = s;
    p2p.hover = null;
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && (p2p.a || p2p.b)) {
      if (p2p.b) p2p.b = null;
      else p2p.a = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    if (p2p.b && p2p.mouse) {
      const dim = p2pDim(app, p2p.mouse);
      if (dim) previewDim(app, d, dim);
      return;
    }
    const h = p2p.hover;
    if (p2p.a && h && dist(p2p.a.point, h.point) > 0.5) previewDim(app, d, { levelId: app.levelId, kind: 'aligned', a: p2p.a.point, b: h.point, offset: 0 });
    drawSnapMarker(app, d, h);
    if (p2p.a) drawSnapMarker(app, d, p2p.a);
  },
  idleProps: () => [
    {
      title: 'Point to Point Dimensions',
      fields: [
        {
          kind: 'select',
          label: 'Orientation',
          value: p2pSettings.orientation,
          options: [
            { value: 'auto', label: 'Automatic (by where you pull the line)' },
            { value: 'aligned', label: 'Aligned with the two points' },
            { value: 'horizontal', label: 'Horizontal' },
            { value: 'vertical', label: 'Vertical' },
          ],
          set: (v) => (p2pSettings.orientation = v as Orientation),
        },
      ],
    },
  ],
});

// ---------------------------------------------------------------------------
// Interior: drag inside a room (LOCATE INTERIOR), or click for its clear width and depth.

function interiorDims(app: App, p: Vec2): NewDimension[] {
  const room = app.store.roomAt(app.levelId, p);
  if (!room || !pointInPolygon(p, room.inner)) return [];
  const world = anchorWorld(app, app.levelId);
  const out: NewDimension[] = [];
  for (const axis of ['h', 'v'] as const) {
    const dd = roomSpan(room, world.ix, p, axis);
    if (dd) out.push(dd);
  }
  return out;
}

registerTool(
  drawnTool({
    id: 'dim-interior',
    label: 'Interior Dimension',
    order: 3,
    icon: ICONS.interior,
    tool: 'interior',
    description: 'Drag inside a room to dimension its interior surfaces, or click in a room for its clear width and depth.',
    hint: 'Drag inside a room along where the line goes, or click in a room for its clear width and depth.',
    click(app, p) {
      const dims = interiorDims(app, p);
      if (dims.length) addDims(app, dims);
      return true;
    },
  }),
);

registerTool(
  drawnTool({
    id: 'dim-baseline',
    label: 'Baseline Dimension',
    order: 4,
    icon: ICONS.baseline,
    tool: 'baseline',
    description: 'Drag along the objects to dimension: a series of dimension lines, all from the first object.',
    hint: 'Drag from the origin along the objects to dimension: each gets its own line from the origin.',
  }),
);

registerTool(
  drawnTool({
    id: 'dim-running',
    label: 'Running Dimension',
    order: 5,
    icon: ICONS.running,
    tool: 'running',
    description: 'Drag along the objects to dimension: one line giving each distance from the origin.',
    hint: 'Drag from the origin along the objects to dimension: one line with the distance of each from the origin (marked with a circle).',
  }),
);

registerTool(
  drawnTool({
    id: 'dim-centerline',
    label: 'Centerline Dimension',
    order: 6,
    icon: ICONS.centerline,
    tool: 'centerline',
    description: 'Drag along the objects to dimension their centres, with centerline extension lines.',
    hint: 'Drag along the objects whose centres to dimension (LOCATE CENTERLINE).',
  }),
);

// ---------------------------------------------------------------------------
// Angular: click the first edge, drag an arc, release on the second edge.

interface Edge {
  a: Vec2;
  b: Vec2;
  anchor?: (p: Vec2) => DimAnchor | undefined;
}

/** The straight edge (wall surface or CAD line) under p. */
function edgeAt(app: App, p: Vec2): Edge | null {
  const tol = 8 / Math.max(app.editor.zoom, 0.05);
  let best: Edge | null = null;
  let bestD = tol;
  const world = anchorWorld(app, app.levelId);
  for (const f of faceLines(world)) {
    const c = closestOnSegment(p, f.a, f.b);
    if (c.d < bestD) {
      bestD = c.d;
      best = { a: f.a, b: f.b, anchor: (q) => faceAnchor(f.wall, f.side, q) };
    }
  }
  for (const s of world.cad.values()) {
    if (s.kind !== 'line' && s.kind !== 'polyline') continue;
    const m = s.kind === 'polyline' && s.closed ? s.pts.length : s.pts.length - 1;
    for (let i = 0; i < m; i++) {
      const a = s.pts[i];
      const b = s.pts[(i + 1) % s.pts.length];
      const c = closestOnSegment(p, a, b);
      if (c.d < bestD) {
        bestD = c.d;
        best = { a, b };
      }
    }
  }
  return best;
}

const ang = {
  edge: null as { e: Edge; p: Vec2 } | null,
  press: null as Vec2 | null,
  c: null as AnnoSnap | null,
  a: null as AnnoSnap | null,
  hover: null as AnnoSnap | null,
  mouse: null as Vec2 | null,
};

function edgeAngular(app: App, e1: Edge, p1: Vec2, e2: Edge, p2: Vec2): NewDimension | null {
  const X = lineLineX(e1.a, e1.b, e2.a, e2.b);
  if (!X) return null;
  const proj = (e: Edge, p: Vec2): Vec2 => {
    const u = norm(sub(e.b, e.a));
    return add(e.a, scale(u, dot(sub(p, e.a), u)));
  };
  const a = proj(e1, p1);
  const b = proj(e2, p2);
  if (dist(a, X) < 0.5 || dist(b, X) < 0.5) return null;
  const dim: NewDimension = { levelId: app.levelId, kind: 'angular', a, b, c: X, offset: Math.round(Math.max(6, dist(p2, X))), tool: 'angular' };
  return dim;
}

registerTool({
  id: 'dim-angular',
  label: 'Angular Dimension',
  group: 'dimensions',
  menu: 'Annotate/Dimensions',
  order: 7,
  icon: ICONS.angular,
  description: 'Click the first edge, drag an arc and release on the second edge to measure the angle between them.',
  hint: () =>
    ang.edge ? 'Drag the arc and release on the second edge.' : ang.c ? (!ang.a ? 'Click a point on the first side.' : 'Click a point on the second side; the arc passes through it.') : 'Click the first edge (a wall surface or CAD line) and drag to the second; or click the vertex, then a point on each side.',
  deactivate() {
    ang.edge = null;
    ang.c = null;
    ang.a = null;
    ang.hover = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      ang.c = null;
      ang.a = null;
      ang.edge = null;
      return;
    }
    if (isRepeatPress(e)) return;
    if (ang.c) {
      // Vertex mode (fallback): the vertex, then a point on each side.
      const s = annoSnap(app, e.p, { from: ang.c.point, free: e.shift });
      if (dist(s.point, ang.c.point) < 1) return;
      if (!ang.a) {
        ang.a = s;
        return;
      }
      const dim: NewDimension = { levelId: app.levelId, kind: 'angular', a: { ...ang.a.point }, b: { ...s.point }, c: { ...ang.c.point }, offset: Math.round(dist(s.point, ang.c.point)), tool: 'angular' };
      if (ang.a.anchor || s.anchor || ang.c.anchor) dim.anchors = [ang.a.anchor ?? null, s.anchor ?? null, ang.c.anchor ?? null];
      addDims(app, [dim]);
      ang.c = null;
      ang.a = null;
      return;
    }
    const edge = edgeAt(app, e.p);
    if (edge) {
      ang.edge = { e: edge, p: e.p };
      ang.press = { ...e.screen };
      return;
    }
    ang.c = annoSnap(app, e.p, { objects: true });
  },
  pointerMove(app, e) {
    ang.mouse = e.p;
    ang.hover = annoSnap(app, e.p, { from: ang.c?.point ?? null, free: e.shift });
  },
  pointerUp(app, e) {
    const first = ang.edge;
    const press = ang.press;
    ang.press = null;
    if (!first || !press || e.button !== 0) return;
    if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) return; // keep waiting: click the second edge
    ang.edge = null;
    const second = edgeAt(app, e.p);
    if (!second) {
      app.ui.toast('Release on a second straight edge (a wall surface or CAD line).');
      return;
    }
    const dim = edgeAngular(app, first.e, first.p, second, e.p);
    if (dim) addDims(app, [dim]);
    else app.ui.toast('Those edges are parallel; there is no angle between them.');
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && (ang.c || ang.edge)) {
      if (ang.edge) ang.edge = null;
      else if (ang.a) ang.a = null;
      else ang.c = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const h = ang.hover;
    if (ang.edge && ang.mouse) {
      d.line(ang.edge.e.a, ang.edge.e.b, { color: PREVIEW, width: 2 });
      const second = edgeAt(app, ang.mouse);
      if (second) {
        d.line(second.a, second.b, { color: PREVIEW, width: 2 });
        const dim = edgeAngular(app, ang.edge.e, ang.edge.p, second, ang.mouse);
        if (dim) previewDim(app, d, dim);
      }
      return;
    }
    if (ang.c && ang.a && h && dist(h.point, ang.c.point) > 1) {
      previewDim(app, d, { levelId: app.levelId, kind: 'angular', a: ang.a.point, b: h.point, c: ang.c.point, offset: dist(h.point, ang.c.point) });
    } else if (ang.c && h) d.line(ang.c.point, h.point, { color: PREVIEW, width: 1, dash: [4, 3] });
    else if (ang.mouse) {
      const edge = edgeAt(app, ang.mouse);
      if (edge) d.line(edge.a, edge.b, { color: PREVIEW, width: 2 });
    }
    drawSnapMarker(app, d, h);
    if (ang.c) drawSnapMarker(app, d, ang.c);
  },
});

// ---------------------------------------------------------------------------
// Tape measure: a temporary measurement while the button is down; nothing is kept.

const tape = { a: null as AnnoSnap | null, b: null as AnnoSnap | null, press: null as Vec2 | null, clicked: false, last: '' };

function tapeText(app: App, a: Vec2, b: Vec2): string {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const deg = (Math.atan2(-dy, dx) * 180) / Math.PI;
  const f = dimFormatOf(dimStyleOf(app.store.data.settings));
  return `Distance ${formatDimNumber(dist(a, b), f)}   ΔX ${formatDimNumber(Math.abs(dx), f)}   ΔY ${formatDimNumber(Math.abs(dy), f)}   Angle ${formatAngle(Math.round(((deg + 360) % 360) * 10) / 10)}`;
}

function endTape(app: App): void {
  if (tape.a && tape.b && dist(tape.a.point, tape.b.point) > 0.5) tape.last = tapeText(app, tape.a.point, tape.b.point);
  tape.a = null;
  tape.b = null;
  tape.clicked = false;
  app.editor.setLengthEntry(null);
}

registerTool({
  id: 'dim-tape',
  label: 'Tape Measure',
  group: 'dimensions',
  menu: 'Annotate/Dimensions',
  order: 8,
  icon: ICONS.tape,
  description: 'Drag between two points to measure; the tape disappears when you release. Nothing is added to the plan.',
  hint: (app) =>
    tape.a && tape.b ? tapeText(app, tape.a.point, tape.b.point) : app.tool === 'dim-tape' ? (tape.last ? `Last: ${tape.last}` : 'Drag to measure between two points (or click twice). Nothing is added to the plan.') : 'Tape Measure',
  deactivate(app) {
    tape.last = '';
    endTape(app);
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    if (tape.a && tape.clicked) {
      tape.b = annoSnap(app, e.p, { from: tape.a.point, free: e.shift });
      endTape(app);
      return;
    }
    tape.a = annoSnap(app, e.p);
    tape.b = null;
    tape.press = { ...e.screen };
  },
  pointerMove(app, e) {
    if (!tape.a) return;
    tape.b = annoSnap(app, e.p, { from: tape.a.point, free: e.shift });
    app.editor.setLengthEntry(formatDimNumber(dist(tape.a.point, tape.b.point), dimFormatOf(dimStyleOf(app.store.data.settings))));
  },
  pointerUp(app, e) {
    const press = tape.press;
    tape.press = null;
    if (!press || !tape.a) return;
    if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) {
      // A click: measure to the next click.
      tape.clicked = true;
      return;
    }
    // Chief: the tape and its markers disappear on release.
    tape.b = annoSnap(app, e.p, { from: tape.a.point, free: e.shift });
    endTape(app);
  },
  keyDown(app, e) {
    if (e.key === 'Escape' && tape.a) {
      tape.b = null;
      endTape(app);
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const a = tape.a;
    const b = tape.b;
    if (a) drawSnapMarker(app, d, a);
    if (!a || !b || dist(a.point, b.point) < 0.5) return;
    const px = 1 / Math.max(app.editor.zoom, 0.05);
    d.line(a.point, b.point, { color: '#d97706', width: 1.5, dash: [6, 3] });
    for (const p of [a.point, b.point]) d.circle(p, 3 * px, { fill: '#d97706' });
    d.text(scale(add(a.point, b.point), 0.5), formatDimNumber(dist(a.point, b.point), dimFormatOf(dimStyleOf(app.store.data.settings))), {
      px: 13,
      bold: true,
      color: '#9a4f06',
      bg: 'rgba(255,255,255,0.94)',
    });
    drawSnapMarker(app, d, b);
  },
});

// ---------------------------------------------------------------------------
// Automatic dimensions

/** A signature of what auto dimensions on a level depend on (Auto Refresh). */
export function autoSignature(d: PlanData, levelId: string): string {
  const walls = d.walls
    .filter((w) => w.levelId === levelId)
    .map((w) => `${w.id}:${w.a.x},${w.a.y},${w.b.x},${w.b.y},${w.thickness},${w.kind ?? ''}`)
    .sort();
  const ids = new Set(d.walls.filter((w) => w.levelId === levelId).map((w) => w.id));
  const ops = d.openings
    .filter((o) => ids.has(o.wallId))
    .map((o) => `${o.id}:${o.wallId},${o.offset},${o.width}`)
    .sort();
  const decks = ((d as unknown as { decks?: { levelId?: string; pts?: Vec2[] }[] }).decks ?? []).filter((k) => k.levelId === levelId).map((k) => JSON.stringify(k.pts));
  const s = dimStyleOf(d.settings);
  const opts = JSON.stringify([s.firstOffset, s.separation, s.extReach, s.overall, s.inner, s.minArea, s.locate.autoExterior, s.locate.autoRoom, s.roomOffset, s.roomLinePos]);
  let h = 2166136261;
  for (const str of [...walls, '|', ...ops, '|', ...decks, '|', opts]) {
    for (let i = 0; i < str.length; i++) {
      h ^= str.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
  }
  return (h >>> 0).toString(16);
}

/** Auto Exterior Dimensions of a level computed from plan data. */
export function exteriorDimsFor(d: PlanData, levelId: string): NewDimension[] {
  const s = dimStyleOf(d.settings);
  return autoExteriorDims(exteriorInput(d, levelId, s.minArea), {
    firstOffset: s.firstOffset,
    separation: s.separation,
    extReach: s.extReach,
    overall: s.overall,
    inner: s.inner,
    locate: s.locate.autoExterior,
  });
}

/** Auto Room Dimensions for the rooms containing the given points (all rooms when `at` is null). */
export function roomDimsFor(d: PlanData, levelId: string, at: Vec2[] | null): NewDimension[] {
  const s = dimStyleOf(d.settings);
  const g = levelGeometry(d, levelId);
  const ids = new Set(g.walls.map((w) => w.id));
  const openings = d.openings.filter((o) => ids.has(o.wallId));
  const out: NewDimension[] = [];
  for (const r of g.rooms) {
    if (at && !at.some((p) => pointInPolygon(p, r.inner))) continue;
    if (!at && Math.abs(r.area) < s.roomMinArea) continue;
    const tag = d.roomTags.find((t) => t.levelId === levelId && pointInPolygon(t.at, r.center));
    const lp = labelPoint(r.inner);
    const id = tag ? tag.id : `auto:${levelId}:${Math.round(lp.x)},${Math.round(lp.y)}`;
    out.push(
      ...autoRoomDims({ ...r, id, levelId }, g.ix, openings, {
        offset: s.roomOffset,
        locate: s.locate.autoRoom,
        outside: s.roomLinePos === 'outside',
        label: roomLabelBox(lp, tag?.name ?? ''),
        textSize: s.textSize,
        textPos: s.textPos,
      }),
    );
  }
  return out;
}

function storeSig(d: PlanData, key: string, sig: string): void {
  d.settings.autoDimSig = { ...(d.settings.autoDimSig ?? {}), [key]: sig };
}

export function runAutoExterior(app: App, levelId = app.levelId): number {
  let n = 0;
  app.store.commit((d) => {
    const dims = exteriorDimsFor(d, levelId);
    n = dims.length;
    d.dimensions = (d.dimensions ?? []).filter((x) => !(x.levelId === levelId && x.auto && x.autoKind === 'exterior'));
    for (const nd of dims) d.dimensions.push({ ...nd, id: newId('dim') } as Dimension);
    storeSig(d, `${levelId}:ext`, autoSignature(d, levelId));
  });
  return n;
}

/** Auto Room Dimensions for rooms (the rooms containing `at`, else every room on the level). */
export function runAutoRoom(app: App, levelId = app.levelId, at: Vec2[] | null = null): number {
  let n = 0;
  app.store.commit((d) => {
    const dims = roomDimsFor(d, levelId, at);
    n = dims.length;
    const redo = new Set(dims.map((x) => x.autoRoom));
    d.dimensions = (d.dimensions ?? []).filter(
      (x) => !(x.levelId === levelId && x.auto && (x.autoKind === 'room' || x.autoKind === 'interior') && (at === null || redo.has(x.autoRoom) || (x.autoAt && at.some((p) => dist(p, x.autoAt!) < 1)))),
    );
    for (const nd of dims) d.dimensions.push({ ...nd, id: newId('dim') } as Dimension);
    storeSig(d, `${levelId}:room`, autoSignature(d, levelId));
  });
  return n;
}

// Auto Refresh: regenerate automatic dimensions in the same edit that changed the model.
registerNormalizer((d) => {
  if (!d.dimensions?.length) return;
  const s = dimStyleOf(d.settings);
  if (!s.autoRefresh && !s.roomAutoRefresh) return;
  const levels = new Set(d.dimensions.filter((x) => x.auto).map((x) => x.levelId));
  for (const levelId of levels) {
    const sig = autoSignature(d, levelId);
    const hasExt = d.dimensions.some((x) => x.levelId === levelId && x.auto && x.autoKind === 'exterior');
    if (s.autoRefresh && hasExt && d.settings.autoDimSig?.[`${levelId}:ext`] !== sig) {
      const dims = exteriorDimsFor(d, levelId);
      d.dimensions = d.dimensions.filter((x) => !(x.levelId === levelId && x.auto && x.autoKind === 'exterior'));
      for (const nd of dims) d.dimensions.push({ ...nd, id: newId('dim') } as Dimension);
      storeSig(d, `${levelId}:ext`, sig);
    }
    const roomDims = d.dimensions.filter((x) => x.levelId === levelId && x.auto && x.autoKind === 'room' && x.autoAt);
    if (s.roomAutoRefresh && roomDims.length && d.settings.autoDimSig?.[`${levelId}:room`] !== sig) {
      const at: Vec2[] = [];
      for (const x of roomDims) if (!at.some((p) => dist(p, x.autoAt!) < 1)) at.push(x.autoAt!);
      const dims = roomDimsFor(d, levelId, at);
      d.dimensions = d.dimensions.filter((x) => !(x.levelId === levelId && x.auto && x.autoKind === 'room'));
      for (const nd of dims) d.dimensions.push({ ...nd, id: newId('dim') } as Dimension);
      storeSig(d, `${levelId}:room`, sig);
    }
  }
});

registerCommand({
  id: 'annotate.autoExterior',
  label: 'Auto Exterior Dimensions',
  menu: 'Annotate/Dimensions',
  order: 20,
  separator: true,
  description: 'Dimension the outside of the building on this floor: openings, walls and the overall size.',
  run(app) {
    if (!app.store.rooms(app.levelId).length) {
      app.ui.toast('Auto Exterior Dimensions need at least one room enclosed by walls on this floor.', 'error');
      return;
    }
    const n = runAutoExterior(app);
    app.ui.toast(n ? `Added ${n} exterior dimension lines on ${app.level().name}.` : 'No exterior walls to dimension on this floor.', n ? 'success' : 'info');
  },
});

registerCommand({
  id: 'annotate.autoInterior',
  label: 'Auto Interior Dimensions',
  menu: 'Annotate/Dimensions',
  order: 21,
  description: 'Auto Room Dimensions for every room on this floor: each wall dimensioned inside the room, with its openings.',
  run(app) {
    const n = runAutoRoom(app);
    app.ui.toast(n ? `Added ${n} room dimension lines on ${app.level().name}.` : 'No rooms to dimension on this floor.', n ? 'success' : 'info');
  },
});

registerEditTool({
  id: 'annotate.autoRoomDims',
  label: 'Auto Room Dimensions',
  order: 236,
  types: ['room'],
  views: ['plan'],
  description: 'Dimension each wall of the selected rooms inside the room, locating its openings.',
  run(app, refs) {
    const at: Vec2[] = [];
    let levelId = app.levelId;
    for (const r of refs) {
      const room = app.store.room(r.id);
      if (!room) continue;
      levelId = room.levelId;
      at.push(labelPoint(room.inner));
    }
    if (!at.length) return;
    const n = runAutoRoom(app, levelId, at);
    if (!n) app.ui.toast('These rooms are too small for room dimensions.', 'info');
  },
});

registerCommand({
  id: 'annotate.deleteAutoDims',
  label: 'Delete Auto Dimensions',
  menu: 'Annotate/Dimensions',
  order: 22,
  enabled: (app) => !!app.store.data.dimensions?.some((x) => x.levelId === app.levelId && x.auto),
  run(app) {
    app.store.commit((d) => {
      d.dimensions = (d.dimensions ?? []).filter((x) => !(x.levelId === app.levelId && x.auto));
    });
  },
});

/** Dimensions on this floor that are displayed (their layer is on in the active layer set). */
function shownDims(app: App): Dimension[] {
  const d = app.store.data;
  const s = dimStyleOf(d.settings);
  return (d.dimensions ?? []).filter((x) => x.levelId === app.levelId && layerShown(d, dimLayer(x, s)));
}

registerCommand({
  id: 'annotate.deleteAllDims',
  label: 'Delete Dimensions…',
  menu: 'Annotate/Dimensions',
  order: 23,
  description: 'Delete every dimension shown on this floor; dimensions on layers that are turned off are kept.',
  enabled: (app) => shownDims(app).length > 0,
  async run(app) {
    const dims = shownDims(app);
    const hidden = (app.store.data.dimensions ?? []).filter((x) => x.levelId === app.levelId).length - dims.length;
    const msg = `Delete the ${dims.length} dimension${dims.length === 1 ? '' : 's'} shown on ${app.level().name}?${hidden ? ` ${hidden} on hidden layers will be kept.` : ''}`;
    if (!(await app.ui.confirm(msg, 'Delete'))) return;
    const ids = new Set(dims.map((x) => x.id));
    app.store.commit((d) => {
      d.dimensions = (d.dimensions ?? []).filter((x) => !ids.has(x.id));
    });
  },
});

export const TEMP_DIMS_PREF = 'temporaryDimensions';

export function tempDimsOn(app: App): boolean {
  return app.prefs.get(TEMP_DIMS_PREF) !== false;
}

registerCommand({
  id: 'annotate.tempDims',
  label: 'Temporary Dimensions',
  menu: 'Annotate/Dimensions',
  order: 30,
  separator: true,
  checked: (app) => tempDimsOn(app),
  run: (app) => app.prefs.set(TEMP_DIMS_PREF, !tempDimsOn(app)),
});

export { dimLayer };
