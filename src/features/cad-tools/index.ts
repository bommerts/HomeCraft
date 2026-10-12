// CAD drawing tools (toolbar group "CAD", menu Annotate > CAD): Line,
// Polyline, Rectangle, Circle and 3-point Arc on the 'cad' layer, with
// stroke colour, weight and line style and an optional fill for closed
// shapes. The 'cad' entity has vertex handles (and edge handles that move
// a side), snaps to other CAD points, and supports move/rotate/copy/delete.

import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import {
  registerDrawer,
  registerEntityType,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerSnapPoints,
  registerTool,
  registerToolGroup,
  type DragSession,
  type Field,
  type Handle,
  type PropSection,
  type Tool,
  type ToolPointer,
} from '../../core/registry';
import { SELECT_COLOR } from '../../core/render2d';
import { formatArea, formatLength, parseLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { annoSnap, drawSnapMarker, isRepeatPress, type AnnoSnap } from '../annotations/snapping';
import { arcThrough, rectCorners, rotateAbout, shapeArea, shapeLength, shapeSnapPoints } from './geom';
import { CAD_COLOR, DASHES, DASH_OPTIONS, WEIGHT_OPTIONS, type CadDash, type CadShape } from './types';

registerLayer({ id: 'cad', name: 'CAD Lines & Shapes', group: 'Annotation', order: 88 });
registerToolGroup({ id: 'cad', label: 'CAD', order: 87 });

const PREVIEW = SELECT_COLOR;
const PICK_CAD = 4;

const findShape = (d: PlanData, id: string): CadShape | undefined => d.cadShapes?.find((s) => s.id === id);
const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

registerMigration((d) => {
  if (!Array.isArray(d.cadShapes)) d.cadShapes = [];
});

registerNormalizer((d) => {
  if (!d.cadShapes?.length) return;
  const levels = new Set(d.levels.map((l) => l.id));
  d.cadShapes = d.cadShapes.filter((s) => {
    if (!levels.has(s.levelId)) return false;
    if (s.kind === 'circle') return (s.r ?? 0) > 0.05 && s.pts.length >= 1;
    if (s.kind === 'arc') return s.pts.length === 3;
    return s.pts.length >= 2 && s.pts.some((p) => dist(p, s.pts[0]) > 0.05);
  });
});

// ---------------------------------------------------------------------------
// Drawing

function strokeOf(s: Pick<CadShape, 'color' | 'weight' | 'dash'>, color?: string): Stroke {
  const st: Stroke = { color: color ?? s.color ?? CAD_COLOR, width: s.weight ?? 1 };
  const dash = DASHES[s.dash ?? 'solid'];
  if (dash) st.dash = dash;
  return st;
}

/** Draw a CAD shape (unfilled closed shapes only hit on their outline). */
export function drawShape(d: DrawingBuilder, s: CadShape, color?: string): void {
  const stroke = strokeOf(s, color);
  switch (s.kind) {
    case 'line':
      if (s.pts.length >= 2) d.line(s.pts[0], s.pts[1], stroke);
      break;
    case 'polyline':
      if (s.closed && s.fill) d.polygon(s.pts, { fill: s.fill, stroke });
      else if (s.closed) d.poly([...s.pts, s.pts[0]], { stroke });
      else d.poly(s.pts, { stroke });
      break;
    case 'circle':
      d.circle(s.pts[0], s.r ?? 0, s.fill ? { stroke, fill: s.fill } : { stroke });
      break;
    case 'arc': {
      const a = s.pts.length === 3 ? arcThrough(s.pts[0], s.pts[1], s.pts[2]) : null;
      if (a) d.arc(a.c, a.r, a.a0, a.a1, { stroke, ccw: a.ccw });
      else if (s.pts.length >= 2) d.line(s.pts[0], s.pts[s.pts.length - 1], stroke);
      break;
    }
  }
}

registerDrawer({
  id: 'cad',
  order: 75,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const s of app.store.data.cadShapes ?? []) {
      if (s.levelId !== level.id) continue;
      d.with({ layer: 'cad', ref: { type: 'cad', id: s.id }, pick: PICK_CAD }, () => drawShape(d, s));
    }
  },
});

registerSnapPoints({
  id: 'cad',
  points(app, levelId) {
    const out: Vec2[] = [];
    for (const s of app.store.data.cadShapes ?? []) if (s.levelId === levelId) out.push(...shapeSnapPoints(s));
    return out;
  },
});

// ---------------------------------------------------------------------------
// Entity

export function shapeTitle(s: CadShape | undefined): string {
  if (!s) return 'CAD Shape';
  switch (s.kind) {
    case 'line':
      return 'Line';
    case 'circle':
      return 'Circle';
    case 'arc':
      return 'Arc';
    default:
      return s.rect ? 'Rectangle' : s.closed ? 'Closed Polyline' : 'Polyline';
  }
}

function pointDrag(app: App, id: string, i: number, start: Vec2): DragSession {
  let current = { ...start };
  return {
    move(_p: Vec2, e: ToolPointer) {
      const s = findShape(app.store.data, id);
      if (!s) return;
      const target = e.snap({ free: e.shift, ignore: [current] }).point;
      s.pts[i] = r3(target);
      if (s.rect) delete s.rect; // no longer a true rectangle
      current = target;
    },
  };
}

registerEntityType({
  id: 'cad',
  title: (app, id) => shapeTitle(findShape(app.store.data, id)),
  exists: (app, id) => !!findShape(app.store.data, id),
  levelOf: (app, id) => findShape(app.store.data, id)?.levelId,
  remove(d, id) {
    if (d.cadShapes) d.cadShapes = d.cadShapes.filter((s) => s.id !== id);
  },
  translate(d, id, delta) {
    const s = findShape(d, id);
    if (s) s.pts = s.pts.map((p) => r3(add(p, delta)));
  },
  rotate(d, id, angle, about) {
    const s = findShape(d, id);
    if (!s) return;
    s.pts = s.pts.map((p) => rotateAbout(p, about, angle));
    if (s.rect && Math.abs(Math.sin(angle * 2)) > 1e-6) delete s.rect;
  },
  copy: (app, id) => {
    const s = findShape(app.store.data, id);
    return s ? clone(s) : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as CadShape;
    if (!src || !Array.isArray(src.pts) || !src.kind) return null;
    const s: CadShape = { ...clone(src), id: newId('cad'), levelId, pts: src.pts.map((p) => r3(add(p, delta))) };
    (d.cadShapes ??= []).push(s);
    return s.id;
  },
  handles(app, id): Handle[] {
    const s = findShape(app.store.data, id);
    if (!s) return [];
    if (s.kind === 'circle') {
      const c = s.pts[0];
      const r = s.r ?? 0;
      return [
        {
          p: { x: c.x + r, y: c.y },
          kind: 'edge',
          cursor: 'ew-resize',
          drag: (a: App) => ({
            move(_p: Vec2, e: ToolPointer) {
              const x = findShape(a.store.data, id);
              if (!x) return;
              const q = e.snap({ free: e.shift }).point;
              x.r = Math.max(0.5, Math.round(dist(q, x.pts[0]) * 1000) / 1000);
            },
          }),
        },
      ];
    }
    const hs: Handle[] = s.pts.map((p, i) => ({ p, kind: 'corner' as const, cursor: 'crosshair', drag: (a: App, start: Vec2) => pointDrag(a, id, i, start ?? p) }));
    if (s.kind === 'polyline') {
      // Edge handles slide a side along its normal (keeps rectangles rectangular).
      const n = s.closed ? s.pts.length : s.pts.length - 1;
      for (let i = 0; i < n; i++) {
        const j = (i + 1) % s.pts.length;
        const a = s.pts[i];
        const b = s.pts[j];
        if (dist(a, b) < 1) continue;
        hs.push({
          p: scale(add(a, b), 0.5),
          kind: 'edge',
          cursor: 'move',
          drag: (ap: App, start: Vec2) => {
            const a0 = { ...a };
            const b0 = { ...b };
            const nrm = perp(norm(sub(b, a)));
            return {
              move(p: Vec2) {
                const x = findShape(ap.store.data, id);
                if (!x) return;
                const k = Math.round(dot(sub(p, start), nrm));
                x.pts[i] = r3(add(a0, scale(nrm, k)));
                x.pts[j] = r3(add(b0, scale(nrm, k)));
              },
            };
          },
        });
      }
    }
    return hs;
  },
  overlay(app, id, d) {
    const s = findShape(app.store.data, id);
    if (!s) return;
    if (s.kind === 'line') lengthDimension(app, d, s.pts[0], s.pts[1], 0);
  },
});

// ---------------------------------------------------------------------------
// Properties

function editShape(app: App, id: string, fn: (s: CadShape) => void): void {
  app.store.commit((d) => {
    const s = findShape(d, id);
    if (s) fn(s);
  });
}

function styleFields(cur: { color?: string; weight?: number; dash?: CadDash; fill?: string }, closed: boolean, set: (fn: (s: { color?: string; weight?: number; dash?: CadDash; fill?: string }) => void) => void): Field[] {
  const fields: Field[] = [
    { kind: 'color', label: 'Line colour', value: cur.color ?? CAD_COLOR, set: (v) => set((s) => (s.color = v)) },
    {
      kind: 'select',
      label: 'Line weight',
      value: String(cur.weight ?? 1),
      options: WEIGHT_OPTIONS.some((o) => o.value === String(cur.weight ?? 1)) ? WEIGHT_OPTIONS : [...WEIGHT_OPTIONS, { value: String(cur.weight), label: String(cur.weight) }],
      set: (v) => set((s) => (s.weight = Number(v))),
    },
    { kind: 'select', label: 'Line style', value: cur.dash ?? 'solid', options: DASH_OPTIONS, set: (v) => set((s) => (v === 'solid' ? delete s.dash : (s.dash = v as CadDash))) },
  ];
  if (closed) {
    fields.push({ kind: 'checkbox', label: 'Filled', value: !!cur.fill, set: (v) => set((s) => (v ? (s.fill = s.fill ?? '#e8e4da') : delete s.fill)) });
    if (cur.fill) fields.push({ kind: 'color', label: 'Fill colour', value: cur.fill, set: (v) => set((s) => (s.fill = v)) });
  }
  return fields;
}

registerProps({
  id: 'cad',
  type: 'cad',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const s = findShape(app.store.data, ref.id);
    if (!s) return null;
    const closed = s.kind === 'circle' || (s.kind === 'polyline' && !!s.closed);
    const geo: Field[] = [];
    if (s.kind === 'line') {
      geo.push({
        kind: 'length',
        label: 'Length',
        value: dist(s.pts[0], s.pts[1]),
        min: 0.1,
        set: (v) =>
          editShape(app, s.id, (x) => {
            const u = norm(sub(x.pts[1], x.pts[0]));
            x.pts[1] = r3(add(x.pts[0], scale(u.x === 0 && u.y === 0 ? { x: 1, y: 0 } : u, v)));
          }),
      });
      const ang = (Math.atan2(-(s.pts[1].y - s.pts[0].y), s.pts[1].x - s.pts[0].x) * 180) / Math.PI;
      geo.push({
        kind: 'angle',
        label: 'Angle',
        value: Math.round(((ang + 360) % 360) * 100) / 100,
        set: (v) =>
          editShape(app, s.id, (x) => {
            const L = dist(x.pts[0], x.pts[1]);
            const t = (-v * Math.PI) / 180;
            x.pts[1] = r3(add(x.pts[0], { x: Math.cos(t) * L, y: Math.sin(t) * L }));
          }),
      });
    } else if (s.kind === 'circle') {
      geo.push({ kind: 'length', label: 'Radius', value: s.r ?? 0, min: 0.1, set: (v) => editShape(app, s.id, (x) => (x.r = v)) });
      geo.push({ kind: 'length', label: 'Diameter', value: (s.r ?? 0) * 2, min: 0.2, set: (v) => editShape(app, s.id, (x) => (x.r = v / 2)) });
    } else if (s.kind === 'arc') {
      const a = arcThrough(s.pts[0], s.pts[1], s.pts[2]);
      if (a) geo.push({ kind: 'info', label: 'Radius', value: formatLength(a.r) }, { kind: 'info', label: 'Sweep', value: `${Math.round((Math.abs(a.a1 - a.a0) * 180) / Math.PI * 10) / 10}°` });
      geo.push({ kind: 'info', label: 'Arc length', value: formatLength(shapeLength(s)) });
    } else {
      geo.push({ kind: 'info', label: s.closed ? 'Perimeter' : 'Length', value: formatLength(shapeLength(s)) });
      geo.push({ kind: 'info', label: 'Vertices', value: String(s.pts.length) });
      geo.push({ kind: 'checkbox', label: 'Closed', value: !!s.closed, set: (v) => editShape(app, s.id, (x) => (v ? (x.closed = true) : (delete x.closed, delete x.fill, delete x.rect))) });
    }
    if (closed) geo.push({ kind: 'info', label: 'Area', value: formatArea(shapeArea(s)) });
    const style = styleFields(s, closed, (fn) => editShape(app, s.id, fn));
    style.push({ kind: 'button', label: `Delete ${shapeTitle(s).toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() });
    return [
      { title: shapeTitle(s), order: 0, fields: geo },
      { title: 'Line Style', order: 1, fields: style },
    ];
  },
});

// ---------------------------------------------------------------------------
// Tools

const toolStyle: { color: string; weight: number; dash: CadDash; fill: string | null } = { color: CAD_COLOR, weight: 1, dash: 'solid', fill: null };

function newShape(app: App, kind: CadShape['kind'], pts: Vec2[], extra: Partial<CadShape> = {}): CadShape {
  const s: CadShape = { id: newId('cad'), levelId: app.levelId, kind, pts: pts.map(r3), ...extra };
  if (toolStyle.color !== CAD_COLOR) s.color = toolStyle.color;
  if (toolStyle.weight !== 1) s.weight = toolStyle.weight;
  if (toolStyle.dash !== 'solid') s.dash = toolStyle.dash;
  if (toolStyle.fill && (kind === 'circle' || (kind === 'polyline' && extra.closed))) s.fill = toolStyle.fill;
  return s;
}

function addShape(app: App, s: CadShape): void {
  app.store.commit((d) => (d.cadShapes ??= []).push(s));
}

function styleProps(title: string, closedShapes: boolean): () => PropSection[] {
  return () => {
    const cur = { color: toolStyle.color, weight: toolStyle.weight, dash: toolStyle.dash, fill: toolStyle.fill ?? undefined };
    const fields = styleFields(cur, closedShapes, (fn) => {
      fn(cur);
      toolStyle.color = cur.color ?? CAD_COLOR;
      toolStyle.weight = cur.weight ?? 1;
      toolStyle.dash = cur.dash ?? 'solid';
      toolStyle.fill = cur.fill ?? null;
    });
    return [{ title, fields }];
  };
}

const ICONS = {
  line: '<svg viewBox="0 0 16 16"><path d="M2.5 13.5 13.5 2.5" stroke="currentColor" stroke-width="1.5"/><circle cx="2.5" cy="13.5" r="1.4" fill="currentColor"/><circle cx="13.5" cy="2.5" r="1.4" fill="currentColor"/></svg>',
  polyline: '<svg viewBox="0 0 16 16"><path d="M1.5 13 5 4l5 6 4.5-7" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/></svg>',
  rect: '<svg viewBox="0 0 16 16"><rect x="2" y="3.5" width="12" height="9" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>',
  circle: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="5.8" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="8" cy="8" r="1" fill="currentColor"/></svg>',
  arc: '<svg viewBox="0 0 16 16"><path d="M2 12.5A7 7 0 0 1 14 12.5" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="2" cy="12.5" r="1.3" fill="currentColor"/><circle cx="14" cy="12.5" r="1.3" fill="currentColor"/></svg>',
};

/** Shared click-a-sequence state for the chain tools (line, polyline). */
interface Chain {
  pts: Vec2[];
  hover: AnnoSnap | null;
  typed: string;
}

function typedKeys(app: App, st: Chain, e: KeyboardEvent, place: (p: Vec2) => void): boolean {
  if (!st.pts.length || e.ctrlKey || e.metaKey || e.altKey) return false;
  if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && st.typed === '') && !(/[mcMC]/.test(e.key) && st.typed === '')) {
    st.typed += e.key;
    app.editor.setLengthEntry(`Length: ${st.typed}`);
    return true;
  }
  if (e.key === 'Backspace' && st.typed) {
    st.typed = st.typed.slice(0, -1);
    app.editor.setLengthEntry(st.typed ? `Length: ${st.typed}` : null);
    return true;
  }
  if (e.key === 'Enter' && st.typed) {
    const L = parseLength(st.typed);
    st.typed = '';
    app.editor.setLengthEntry(null);
    if (L === null || L <= 0) return true;
    const last = st.pts[st.pts.length - 1];
    const target = st.hover?.point ?? app.editor.mouse;
    let dir = norm(sub(target, last));
    if (dir.x === 0 && dir.y === 0) dir = { x: 1, y: 0 };
    place(add(last, scale(dir, L)));
    return true;
  }
  return false;
}

function chainTool(opts: { id: string; label: string; order: number; icon: string; polyline: boolean }): Tool {
  const st: Chain = { pts: [], hover: null, typed: '' };
  const finish = (app: App, close = false): void => {
    const pts = st.pts;
    st.pts = [];
    st.typed = '';
    app.editor.setLengthEntry(null);
    if (!opts.polyline || pts.length < 2) return;
    const clean = pts.filter((p, i) => i === 0 || dist(p, pts[i - 1]) > 0.05);
    if (clean.length < 2) return;
    if (close && clean.length >= 3) addShape(app, newShape(app, 'polyline', clean, { closed: true }));
    else addShape(app, newShape(app, 'polyline', clean));
  };
  let linePress: { x: number; y: number } | null = null;
  const place = (app: App, p: Vec2): void => {
    const last = st.pts[st.pts.length - 1];
    if (last && dist(last, p) < 0.05) return;
    if (opts.polyline) {
      if (st.pts.length >= 3 && dist(p, st.pts[0]) < 0.5) {
        finish(app, true);
        return;
      }
      st.pts.push(p);
      return;
    }
    if (last) addShape(app, newShape(app, 'line', [last, p]));
    st.pts = [p];
  };
  return {
    id: opts.id,
    label: opts.label,
    group: 'cad',
    menu: 'Annotate/CAD',
    order: 200 + opts.order,
    icon: opts.icon,
    hint: () =>
      !st.pts.length
        ? `Click to start the ${opts.polyline ? 'polyline' : 'line'}.`
        : opts.polyline
          ? 'Click the next point (or type a length and Enter). Click the first point to close; double-click, right-click or Enter finishes. Shift: 45°/90° only; Ctrl: any angle.'
          : 'Click the end point (or type a length and Enter); lines continue from there. Right-click, double-click or Esc stops. Shift: 45°/90° only; Ctrl: any angle.',
    deactivate: (app) => finish(app),
    pointerDown(app, e) {
      if (e.button === 2) {
        finish(app);
        return;
      }
      if (e.button !== 0 || isRepeatPress(e)) return;
      const last = st.pts[st.pts.length - 1];
      const s = annoSnap(app, e.p, { from: last ?? null, free: e.shift });
      place(app, s.point);
      linePress = opts.polyline ? null : { ...e.screen };
    },
    pointerMove(app, e) {
      const last = st.pts[st.pts.length - 1];
      st.hover = annoSnap(app, e.p, { from: last ?? null, free: e.shift });
    },
    // Chief: Draw Line is click-and-drag; releasing ends the line (clicking each end still works).
    pointerUp(app, e) {
      const press = linePress;
      linePress = null;
      if (!press || e.button !== 0 || !st.pts.length) return;
      if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) return;
      const last = st.pts[st.pts.length - 1];
      place(app, annoSnap(app, e.p, { from: last ?? null, free: e.shift }).point);
      finish(app);
    },
    doubleClick: (app) => finish(app),
    keyDown(app, e) {
      if (typedKeys(app, st, e, (p) => place(app, p))) return true;
      if (e.key === 'Enter' && st.pts.length) {
        finish(app);
        return true;
      }
      if (e.key === 'Escape' && st.pts.length) {
        finish(app);
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const h = st.hover;
      const pts = h ? [...st.pts, h.point] : st.pts;
      if (pts.length >= 2) {
        const stroke = { color: PREVIEW, width: Math.max(1, toolStyle.weight), dash: DASHES[toolStyle.dash] };
        if (opts.polyline) d.poly(pts, { stroke });
        else d.line(pts[pts.length - 2], pts[pts.length - 1], stroke);
        lengthDimension(app, d, pts[pts.length - 2], pts[pts.length - 1], 0);
      }
      drawSnapMarker(app, d, h);
    },
    idleProps: styleProps(opts.polyline ? 'New polylines' : 'New lines', opts.polyline),
  };
}

registerTool(chainTool({ id: 'cad-line', label: 'Line', order: 0, icon: ICONS.line, polyline: false }));
registerTool(chainTool({ id: 'cad-polyline', label: 'Polyline', order: 1, icon: ICONS.polyline, polyline: true }));

// Rectangle: drag, or click two corners.
const rectState = { start: null as Vec2 | null, dragging: false, hover: null as AnnoSnap | null };

registerTool({
  id: 'cad-rect',
  label: 'Rectangle',
  group: 'cad',
  menu: 'Annotate/CAD',
  order: 202,
  icon: ICONS.rect,
  hint: () => (rectState.start ? 'Release or click at the opposite corner. Esc cancels.' : 'Drag (or click twice) to draw a rectangle.'),
  deactivate: () => {
    rectState.start = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      rectState.start = null;
      return;
    }
    const p = annoSnap(app, e.p).point;
    if (rectState.start && !rectState.dragging) {
      makeRect(app, rectState.start, p);
      return;
    }
    rectState.start = p;
    rectState.dragging = true;
  },
  pointerMove(app, e) {
    rectState.hover = annoSnap(app, e.p);
  },
  pointerUp(app, e) {
    if (!rectState.start || !rectState.dragging) return;
    rectState.dragging = false;
    const p = annoSnap(app, e.p).point;
    if (Math.abs(p.x - rectState.start.x) >= 1 && Math.abs(p.y - rectState.start.y) >= 1) makeRect(app, rectState.start, p);
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && rectState.start) {
      rectState.start = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const a = rectState.start;
    const b = rectState.hover?.point;
    if (a && b) {
      const pts = rectCorners(a, b);
      d.polygon(pts, { fill: toolStyle.fill ? 'rgba(47,125,225,0.10)' : undefined, stroke: { color: PREVIEW, width: Math.max(1, toolStyle.weight), dash: DASHES[toolStyle.dash] } });
      if (Math.abs(b.x - a.x) >= 1) lengthDimension(app, d, b.y > a.y ? pts[1] : pts[0], b.y > a.y ? pts[0] : pts[1], 0);
      if (Math.abs(b.y - a.y) >= 1) lengthDimension(app, d, b.x > a.x ? pts[2] : pts[1], b.x > a.x ? pts[1] : pts[2], 0);
    }
    drawSnapMarker(app, d, rectState.hover);
  },
  idleProps: styleProps('New rectangles', true),
});

function makeRect(app: App, a: Vec2, b: Vec2): void {
  rectState.start = null;
  rectState.dragging = false;
  if (Math.abs(b.x - a.x) < 1 || Math.abs(b.y - a.y) < 1) return;
  addShape(app, newShape(app, 'polyline', rectCorners(a, b), { closed: true, rect: true }));
}

// Circle: centre, then a point on the circle (or type the radius).
const circleState: Chain = { pts: [], hover: null, typed: '' };

function makeCircle(app: App, c: Vec2, r: number): void {
  circleState.pts = [];
  if (r < 0.25) return;
  addShape(app, newShape(app, 'circle', [c], { r: Math.round(r * 1000) / 1000 }));
}

registerTool({
  id: 'cad-circle',
  label: 'Circle',
  group: 'cad',
  menu: 'Annotate/CAD',
  order: 203,
  icon: ICONS.circle,
  hint: () => (circleState.pts.length ? 'Click a point on the circle, or type the radius and press Enter.' : 'Click the centre of the circle.'),
  deactivate(app) {
    circleState.pts = [];
    circleState.typed = '';
    app.editor.setLengthEntry(null);
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      circleState.pts = [];
      return;
    }
    const s = annoSnap(app, e.p, { from: circleState.pts[0] ?? null, free: true });
    if (!circleState.pts.length) circleState.pts = [s.point];
    else makeCircle(app, circleState.pts[0], dist(circleState.pts[0], s.point));
  },
  pointerMove(app, e) {
    circleState.hover = annoSnap(app, e.p);
  },
  keyDown(app, e) {
    if (typedKeys(app, circleState, e, (p) => makeCircle(app, circleState.pts[0], dist(circleState.pts[0], p)))) return true;
    if (e.key === 'Escape' && circleState.pts.length) {
      circleState.pts = [];
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const c = circleState.pts[0];
    const h = circleState.hover;
    if (c && h) {
      const r = dist(c, h.point);
      d.circle(c, r, { stroke: { color: PREVIEW, width: Math.max(1, toolStyle.weight), dash: DASHES[toolStyle.dash] } });
      d.line(c, h.point, { color: PREVIEW, width: 0.75, dash: [4, 3] });
      d.text(scale(add(c, h.point), 0.5), `R ${formatLength(r)}`, { px: 12, bold: true, color: PREVIEW, bg: 'rgba(255,255,255,0.92)' });
    }
    drawSnapMarker(app, d, h);
  },
  idleProps: styleProps('New circles', true),
});

// Arc: start point, a point on the arc, end point.
const arcState = { pts: [] as Vec2[], hover: null as AnnoSnap | null };

registerTool({
  id: 'cad-arc',
  label: 'Arc (3 points)',
  group: 'cad',
  menu: 'Annotate/CAD',
  order: 204,
  icon: ICONS.arc,
  hint: () =>
    arcState.pts.length === 0 ? 'Click where the arc starts.' : arcState.pts.length === 1 ? 'Click where the arc ends.' : 'Click a point the arc passes through.',
  deactivate: () => {
    arcState.pts = [];
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      arcState.pts = [];
      return;
    }
    if (isRepeatPress(e)) return;
    const last = arcState.pts[arcState.pts.length - 1];
    const p = annoSnap(app, e.p, { from: arcState.pts.length === 1 ? last : null, free: e.shift || arcState.pts.length === 2 }).point;
    if (last && dist(last, p) < 0.25) return;
    arcState.pts.push(p);
    if (arcState.pts.length === 3) {
      const [a, b, via] = arcState.pts;
      arcState.pts = [];
      if (arcThrough(a, via, b)) addShape(app, newShape(app, 'arc', [a, via, b]));
      else app.ui.toast('Those three points are in a line; pick a point off the line for the arc.');
    }
  },
  pointerMove(app, e) {
    const last = arcState.pts[arcState.pts.length - 1];
    arcState.hover = annoSnap(app, e.p, { from: arcState.pts.length === 1 ? last : null, free: e.shift || arcState.pts.length === 2 });
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && arcState.pts.length) {
      arcState.pts = [];
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const h = arcState.hover;
    const stroke = { color: PREVIEW, width: Math.max(1, toolStyle.weight), dash: DASHES[toolStyle.dash] };
    if (arcState.pts.length === 1 && h) d.line(arcState.pts[0], h.point, { ...stroke, dash: [4, 3] });
    if (arcState.pts.length === 2 && h) {
      const a = arcThrough(arcState.pts[0], h.point, arcState.pts[1]);
      if (a) {
        d.arc(a.c, a.r, a.a0, a.a1, { stroke, ccw: a.ccw });
        d.text(h.point, `R ${formatLength(a.r)}`, { px: 12, bold: true, color: PREVIEW, bg: 'rgba(255,255,255,0.92)', baseline: 'bottom' });
      } else d.line(arcState.pts[0], arcState.pts[1], stroke);
    }
    drawSnapMarker(app, d, h);
  },
  idleProps: styleProps('New arcs', false),
});
