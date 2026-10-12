// Draw Arc in Chief X18's five Arc Creation Modes (Edit > Arc Creation
// Modes [M p.335–336]; the mode is a preference, remembered between sessions):
//  Free Form          press at the start, drag along the curve, release at
//                     the end. A click instead starts Start/End/On.
//  Center/Radius/End  press at the centre and drag the radius out to the
//                     start, release, then click where the arc ends.
//  Start/End/On       drag from the start to the end, release, then click a
//                     point the arc passes through.
//  Start/Tangent/End  drag from the start along the arc's tangent, release,
//                     then click where the arc ends.
//  Arc About Center   click the centre, then drag from the start to the end.
// Every mode also works click by click. Esc steps back, right-click cancels.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { registerCommand, registerTool } from '../../core/registry';
import { SELECT_COLOR } from '../../core/render2d';
import { formatLength } from '../../core/units';
import { annoSnap, drawSnapMarker, isRepeatPress, type AnnoSnap } from '../annotations/snapping';
import { arcThrough, circumcenter } from './geom';
import { r3 } from './data';
import { addShape, newShape, previewStroke } from './tools';

export type ArcMode = 'free' | 'center' | 'startEndOn' | 'tangent' | 'about';
export const ARC_MODE_PREF = 'arcCreationMode';
const MODES: ArcMode[] = ['free', 'center', 'startEndOn', 'tangent', 'about'];
const MODE_LABEL: Record<ArcMode, string> = {
  free: 'Free Form Arc',
  center: 'Center/Radius/End',
  startEndOn: 'Start/End/On Arc',
  tangent: 'Start/Tangent/End',
  about: 'Arc About Center',
};

export function arcMode(app: App): ArcMode {
  const v = app.prefs.get(ARC_MODE_PREF) as ArcMode | undefined;
  return v && MODES.includes(v) ? v : 'free';
}

// ---------------------------------------------------------------------------
// Pure geometry

/** The arc a free-form drag describes: from the start through the path point farthest from the chord to the end. */
export function freeFormArc(start: Vec2, path: Vec2[], end: Vec2): [Vec2, Vec2, Vec2] | null {
  const chord = sub(end, start);
  const L = Math.hypot(chord.x, chord.y);
  if (L < 0.5) return null;
  const n = { x: -chord.y / L, y: chord.x / L };
  let best: Vec2 | null = null;
  let bestD = 0;
  for (const p of path) {
    const d = Math.abs(dot(sub(p, start), n));
    if (d > bestD) {
      bestD = d;
      best = p;
    }
  }
  if (!best || bestD < Math.max(0.5, L * 0.02)) return null;
  if (!circumcenter(start, best, end)) return null;
  return [start, r3(best), end];
}

/** Wrap into (-π, π]. */
function wrapPi(a: number): number {
  let t = Math.atan2(Math.sin(a), Math.cos(a));
  if (t <= -Math.PI) t += 2 * Math.PI;
  return t;
}

/** The arc about centre c from `start`, sweeping `sweep` radians (x/y algebra; positive = clockwise on screen). */
export function arcAbout(c: Vec2, start: Vec2, sweep: number): [Vec2, Vec2, Vec2] | null {
  const r = dist(c, start);
  if (r < 0.25 || Math.abs(sweep) < 0.01) return null;
  const s = Math.max(-Math.PI * 2 + 0.002, Math.min(Math.PI * 2 - 0.002, sweep));
  const a0 = Math.atan2(start.y - c.y, start.x - c.x);
  const at = (t: number): Vec2 => r3({ x: c.x + Math.cos(t) * r, y: c.y + Math.sin(t) * r });
  return [r3(start), at(a0 + s / 2), at(a0 + s)];
}

/** The arc that leaves `start` along direction `toward` and ends at `end` (null when they are in line). */
export function tangentArc(start: Vec2, toward: Vec2, end: Vec2): [Vec2, Vec2, Vec2] | null {
  const t0 = sub(toward, start);
  const L = Math.hypot(t0.x, t0.y);
  if (L < 1e-6) return null;
  const t = scale(t0, 1 / L);
  const n = perp(t);
  const d = sub(end, start);
  const den = 2 * dot(d, n);
  if (Math.abs(den) < 1e-6 || dist(start, end) < 0.25) return null;
  const k = dot(d, d) / den;
  const c = add(start, scale(n, k));
  const r = Math.abs(k);
  const as = Math.atan2(start.y - c.y, start.x - c.x);
  const ae = Math.atan2(end.y - c.y, end.x - c.x);
  // Increasing angle runs along (-sin, cos); pick the direction that leaves along t.
  const inc = dot({ x: -Math.sin(as), y: Math.cos(as) }, t) > 0;
  const tau = Math.PI * 2;
  const sweep = inc ? ((ae - as) % tau + tau) % tau : -(((as - ae) % tau + tau) % tau);
  const mid = r3({ x: c.x + Math.cos(as + sweep / 2) * r, y: c.y + Math.sin(as + sweep / 2) * r });
  return [r3(start), mid, r3(end)];
}

// ---------------------------------------------------------------------------
// The tool

/**
 * stage 0: nothing yet; 1: first press held; 2: waiting for the second click;
 * 3: waiting for the final click; 4: Arc About Center, dragging from the start.
 */
const st = {
  stage: 0,
  a: null as Vec2 | null,
  b: null as Vec2 | null,
  path: [] as Vec2[],
  press: null as Vec2 | null,
  hover: null as AnnoSnap | null,
  sweep: 0,
  lastAng: null as number | null,
};

function reset(): void {
  st.stage = 0;
  st.a = null;
  st.b = null;
  st.path = [];
  st.press = null;
  st.sweep = 0;
  st.lastAng = null;
}

/** Start tracking the sweep about the centre from point b. */
function beginSweep(): void {
  st.sweep = 0;
  st.lastAng = st.a && st.b ? Math.atan2(st.b.y - st.a.y, st.b.x - st.a.x) : null;
}

function trackSweep(p: Vec2): void {
  if (!st.a || st.lastAng === null) return;
  const ang = Math.atan2(p.y - st.a.y, p.x - st.a.x);
  st.sweep += wrapPi(ang - st.lastAng);
  st.lastAng = ang;
}

const isCenterMode = (m: ArcMode): boolean => m === 'center' || m === 'about';

/** The arc the tool would make now, with the pointer at m. */
function currentArc(mode: ArcMode, m: Vec2): [Vec2, Vec2, Vec2] | null {
  const { a, b } = st;
  if (!a) return null;
  if (st.stage === 1 && mode === 'free') return freeFormArc(a, st.path, m);
  if (st.stage === 3 || st.stage === 4) {
    if (!b) return null;
    if (isCenterMode(mode)) return arcAbout(a, b, st.sweep);
    if (mode === 'tangent') return tangentArc(a, b, m);
    return arcThrough(a, m, b) ? [a, m, b] : null;
  }
  return null;
}

function make(app: App, arc: [Vec2, Vec2, Vec2] | null): void {
  reset();
  if (!arc || !arcThrough(arc[0], arc[1], arc[2])) {
    app.ui.toast('That makes no arc: the points are in a line.');
    return;
  }
  addShape(app, newShape(app, 'arc', arc));
}

function hint(app: App): string {
  const mode = arcMode(app);
  const label = MODE_LABEL[mode];
  switch (st.stage) {
    case 0:
      switch (mode) {
        case 'free':
          return `${label}: press at the start of the arc and drag along it (or click the start, the end, then a point on it).`;
        case 'center':
          return `${label}: press at the centre and drag the radius out to where the arc starts.`;
        case 'startEndOn':
          return `${label}: drag from the start of the arc to its end.`;
        case 'tangent':
          return `${label}: drag from the start of the arc along its tangent.`;
        default:
          return `${label}: click the centre of the arc.`;
      }
    case 1:
      return mode === 'free' ? 'Drag along the curve and release at the end of the arc.' : 'Release to set the point.';
    case 2:
      if (mode === 'about') return 'Drag from the start of the arc to its end (or click the start).';
      return isCenterMode(mode) ? 'Click where the arc starts (the radius).' : mode === 'tangent' ? 'Click a point along the tangent.' : 'Click where the arc ends.';
    case 3:
      return isCenterMode(mode) || mode === 'tangent' ? 'Move to where the arc ends and click. Esc steps back.' : 'Click a point the arc passes through. Esc steps back.';
    default:
      return 'Drag to the end of the arc and release.';
  }
}

registerTool({
  id: 'cad-arc',
  label: 'Draw Arc',
  group: 'cad',
  menu: 'Annotate/CAD',
  order: 210,
  icon: '<svg viewBox="0 0 16 16"><path d="M2 12.5A7 7 0 0 1 14 12.5" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="2" cy="12.5" r="1.3" fill="currentColor"/><circle cx="14" cy="12.5" r="1.3" fill="currentColor"/></svg>',
  description: 'Draw an arc in the current Arc Creation Mode (Edit > Arc Creation Modes): Free Form by default, dragging along the curve.',
  hint,
  deactivate: () => reset(),
  pointerDown(app, e) {
    if (e.button !== 0) {
      reset();
      return;
    }
    if (isRepeatPress(e)) return;
    const mode = arcMode(app);
    const from = st.stage === 2 && !isCenterMode(mode) ? st.a : null;
    const p = annoSnap(app, e.p, { from, free: e.shift || st.stage === 3 }).point;
    switch (st.stage) {
      case 0:
        st.a = p;
        st.path = [p];
        st.press = { ...e.screen };
        st.stage = 1;
        return;
      case 2:
        if (dist(p, st.a!) < 0.25) return;
        st.b = p;
        if (mode === 'about') {
          // The start: drag to the end (or click, then click the end).
          st.press = { ...e.screen };
          st.stage = 4;
        } else st.stage = 3;
        beginSweep();
        return;
      case 3:
        if (isCenterMode(mode)) trackSweep(e.p);
        make(app, currentArc(mode, p));
        return;
    }
  },
  pointerMove(app, e) {
    const mode = arcMode(app);
    if (st.stage === 1 && mode === 'free') st.path.push(e.p);
    if ((st.stage === 3 || st.stage === 4) && isCenterMode(mode)) trackSweep(e.p);
    const from = (st.stage === 1 || st.stage === 2) && st.a && mode !== 'free' ? st.a : null;
    st.hover = annoSnap(app, e.p, { from, free: e.shift || st.stage === 3 || st.stage === 4 || (st.stage === 1 && mode === 'free') });
  },
  pointerUp(app, e) {
    const press = st.press;
    st.press = null;
    if (!press || e.button !== 0) return;
    const mode = arcMode(app);
    const dragged = Math.hypot(e.screen.x - press.x, e.screen.y - press.y) > 6;
    if (st.stage === 1) {
      if (!dragged) {
        st.stage = 2;
        return;
      }
      const end = annoSnap(app, e.p, { from: mode === 'free' ? null : st.a, free: e.shift || mode === 'free' }).point;
      if (mode === 'free') {
        const start = st.a!;
        const arc = freeFormArc(start, st.path, end);
        reset();
        if (arc) addShape(app, newShape(app, 'arc', arc));
        else if (dist(start, end) > 0.5) app.ui.toast('Drag along a curve to draw an arc (a straight drag makes no arc).');
        return;
      }
      if (dist(end, st.a!) < 0.25) {
        st.stage = 2;
        return;
      }
      st.b = end;
      st.stage = 3;
      beginSweep();
      return;
    }
    if (st.stage === 4) {
      if (!dragged) {
        st.stage = 3;
        return;
      }
      trackSweep(e.p);
      make(app, arcAbout(st.a!, st.b!, st.sweep));
    }
  },
  keyDown(_app, e) {
    if (e.key !== 'Escape' || st.stage === 0) return false;
    if (st.stage === 3 || st.stage === 4) {
      st.b = null;
      st.stage = 2;
    } else reset();
    return true;
  },
  overlay(app, d) {
    const mode = arcMode(app);
    const h = st.hover;
    const stroke = previewStroke(app);
    const m = h?.point;
    if (st.a && m) {
      const arc = currentArc(mode, m);
      const a = arc && arcThrough(arc[0], arc[1], arc[2]);
      if (a) {
        d.arc(a.c, a.r, a.a0, a.a1, { stroke, ccw: a.ccw });
        if (st.stage >= 3) radiusLabel(d, m, a.r);
      }
      if (st.stage === 1 || st.stage === 2) {
        if (!(st.stage === 1 && mode === 'free' && a)) d.line(st.a, m, { ...stroke, dash: [4, 3] });
        if (isCenterMode(mode) && (st.stage === 1 || mode !== 'about')) {
          d.circle(st.a, dist(st.a, m), { stroke: { color: SELECT_COLOR, width: 0.6, dash: [3, 4] } });
          radiusLabel(d, m, dist(st.a, m));
        }
      }
      if (st.stage >= 3 && st.b) {
        if (isCenterMode(mode)) d.line(st.a, st.b, { color: SELECT_COLOR, width: 0.6, dash: [3, 4] });
        if (mode === 'tangent') d.line(st.a, st.b, { color: SELECT_COLOR, width: 0.6, dash: [5, 3] });
        if (!a && !isCenterMode(mode)) d.line(st.a, st.b, stroke);
      }
    }
    drawSnapMarker(app, d, h);
  },
});

function radiusLabel(d: DrawingBuilder, at: Vec2, r: number): void {
  d.text(at, `R ${formatLength(r)}`, { px: 12, bold: true, color: SELECT_COLOR, bg: 'rgba(255,255,255,0.92)', baseline: 'bottom' });
}

// Edit > Arc Creation Modes
for (const mode of MODES) {
  registerCommand({
    id: `cad.arcMode.${mode}`,
    label: MODE_LABEL[mode],
    menu: 'Edit/Arc Creation Modes',
    order: 600 + MODES.indexOf(mode),
    description: `Draw arcs ${mode === 'free' ? 'by dragging along the curve' : mode === 'center' ? 'from their centre and radius, then their end' : mode === 'startEndOn' ? 'from their start and end, then a point on them' : mode === 'tangent' ? 'from their start and tangent, then their end' : 'about a centre, from their start to their end'} (CAD > Arcs > Draw Arc).`,
    checked: (app) => arcMode(app) === mode,
    run(app) {
      app.prefs.set(ARC_MODE_PREF, mode);
      reset();
    },
  });
}
