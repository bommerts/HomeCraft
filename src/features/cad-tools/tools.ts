// CAD drawing tools (CAD menu, toolbar parent "CAD"), as in Chief X18:
//  Points       Place Point (temporary snap points), Input Point…, Delete
//               Temporary Points; Point Marker is in the Text tools.
//  Lines        Draw Line (click-and-drag; lines continue from the end),
//               Polyline, Input Line…, Construction Line.
//  Arcs         Draw Arc (arcs.ts) in the Arc Creation Mode of Edit > Arc
//               Creation Modes; Input Arc….
//  Boxes        Rectangular Polyline (drag corner to corner; a click makes
//               a 2' square), Box (keeps right angles).
//  Circles      Circle (drag across the diameter), Circle About Center,
//               Oval, Ellipse.
//  Spline       click points it passes through; double-click finishes.
// New linework uses Default Settings > CAD (layer, line and fill style,
// arrows).

import type { App } from '../../core/app';
import { add, dist, norm, scale, sub, type Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import { registerCommand, registerTool, type Tool } from '../../core/registry';
import { SELECT_COLOR } from '../../core/render2d';
import { formatLength, parseAngle, parseLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { annoSnap, drawSnapMarker, extraSnapSources, isRepeatPress, type AnnoSnap } from '../annotations/snapping';
import { ellipsePoints, ovalPoints, rectCorners, splinePoints } from './geom';
import { cadDefaultsOf, currentPoint, r3, tempPoints } from './data';
import { drawShape } from './draw';
import { DASHES, type CadShape } from './types';

const PREVIEW = SELECT_COLOR;

extraSnapSources.push((levelId) => tempPoints.filter((t) => t.levelId === levelId).map((t) => t.p));

/** A new shape in the CAD defaults' style. */
export function newShape(app: App, kind: CadShape['kind'], pts: Vec2[], extra: Partial<CadShape> = {}): CadShape {
  const def = cadDefaultsOf(app.store.data.settings);
  const s: CadShape = { id: newId('cad'), levelId: app.levelId, kind, pts: pts.map(r3), ...extra };
  if (!extra.construction) {
    if (def.color !== '#2b2a26') s.color = def.color;
    if (def.weight !== 1) s.weight = def.weight;
    if (def.dash !== 'solid') s.dash = def.dash;
    if (def.layer !== 'cad') s.layer = def.layer;
    const closed = kind === 'circle' || kind === 'ellipse' || ((kind === 'polyline' || kind === 'spline') && extra.closed);
    if (def.fill && closed) s.fill = def.fill;
    const open = kind === 'line' || kind === 'arc' || (kind === 'polyline' && !extra.closed) || (kind === 'spline' && !extra.closed);
    if (open && def.arrowStart !== 'none' && !extra.arrowStart) s.arrowStart = def.arrowStart;
    if (open && def.arrowEnd !== 'none' && !extra.arrowEnd) s.arrowEnd = def.arrowEnd;
  }
  return s;
}

export function addShape(app: App, s: CadShape): void {
  app.store.commit((d) => (d.cadShapes ??= []).push(s));
}

export function previewStroke(app: App): { color: string; width: number; dash?: number[] } {
  const def = cadDefaultsOf(app.store.data.settings);
  return { color: PREVIEW, width: Math.max(1, def.weight), dash: DASHES[def.dash] };
}

const ICONS = {
  line: '<svg viewBox="0 0 16 16"><path d="M2.5 13.5 13.5 2.5" stroke="currentColor" stroke-width="1.5"/><circle cx="2.5" cy="13.5" r="1.4" fill="currentColor"/><circle cx="13.5" cy="2.5" r="1.4" fill="currentColor"/></svg>',
  polyline: '<svg viewBox="0 0 16 16"><path d="M1.5 13 5 4l5 6 4.5-7" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/></svg>',
  rect: '<svg viewBox="0 0 16 16"><rect x="2" y="3.5" width="12" height="9" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>',
  box: '<svg viewBox="0 0 16 16"><rect x="2" y="3.5" width="12" height="9" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M2 6h2.5V3.5M14 10h-2.5v2.5" fill="none" stroke="currentColor" stroke-width="0.9"/></svg>',
  circle: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="5.8" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M2.2 8h11.6" stroke="currentColor" stroke-width="0.9"/></svg>',
  circleCenter: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="5.8" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="8" cy="8" r="1" fill="currentColor"/><path d="M8 8h5.8" stroke="currentColor" stroke-width="0.9"/></svg>',
  ellipse: '<svg viewBox="0 0 16 16"><ellipse cx="8" cy="8" rx="6.5" ry="4" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>',
  oval: '<svg viewBox="0 0 16 16"><rect x="1.5" y="4" width="13" height="8" rx="4" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>',
  arc: '<svg viewBox="0 0 16 16"><path d="M2 12.5A7 7 0 0 1 14 12.5" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="2" cy="12.5" r="1.3" fill="currentColor"/><circle cx="14" cy="12.5" r="1.3" fill="currentColor"/></svg>',
  spline: '<svg viewBox="0 0 16 16"><path d="M1.5 12C4 2 7 2 8 8s4 6 6.5-4" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>',
  construction: '<svg viewBox="0 0 16 16"><path d="M1 14 15 2" stroke="currentColor" stroke-width="1.2" stroke-dasharray="3 1.8"/><circle cx="5" cy="10.6" r="1.3" fill="currentColor"/><circle cx="11" cy="5.4" r="1.3" fill="currentColor"/></svg>',
  point: '<svg viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5"/></svg>',
};

// ---------------------------------------------------------------------------
// Typed lengths while drawing

/** Shared click-a-sequence state for the chain tools (line, polyline, spline). */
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

function chainTool(opts: { id: string; label: string; order: number; icon: string; mode: 'line' | 'polyline' | 'spline' | 'construction'; menu?: string; description: string; arrow?: boolean }): Tool {
  const st: Chain = { pts: [], hover: null, typed: '' };
  const multi = opts.mode === 'polyline' || opts.mode === 'spline';
  const finish = (app: App, close = false): void => {
    const pts = st.pts;
    st.pts = [];
    st.typed = '';
    app.editor.setLengthEntry(null);
    if (!multi || pts.length < 2) return;
    const clean = pts.filter((p, i) => i === 0 || dist(p, pts[i - 1]) > 0.05);
    if (clean.length < 2) return;
    const kind = opts.mode === 'spline' ? 'spline' : 'polyline';
    if (opts.mode === 'spline' && clean.length < 3) {
      addShape(app, newShape(app, 'line', clean.slice(0, 2)));
      return;
    }
    if (close && clean.length >= 3) addShape(app, newShape(app, kind, clean, { closed: true }));
    else addShape(app, newShape(app, kind, clean));
  };
  let linePress: { x: number; y: number } | null = null;
  const place = (app: App, p: Vec2): void => {
    const last = st.pts[st.pts.length - 1];
    if (last && dist(last, p) < 0.05) return;
    if (multi) {
      if (st.pts.length >= 3 && dist(p, st.pts[0]) < 0.5) {
        finish(app, true);
        return;
      }
      st.pts.push(p);
      return;
    }
    if (last) {
      if (opts.mode === 'construction') {
        const def = cadDefaultsOf(app.store.data.settings);
        addShape(app, newShape(app, 'line', [last, p], { construction: true, ...(def.constructionInfinite ? { infinite: true } : {}) }));
      } else addShape(app, newShape(app, 'line', [last, p], opts.arrow ? { arrowEnd: 'arrow' } : {}));
    }
    st.pts = [p];
  };
  const word = opts.mode === 'spline' ? 'spline' : opts.mode === 'polyline' ? 'polyline' : opts.mode === 'construction' ? 'construction line' : 'line';
  return {
    id: opts.id,
    label: opts.label,
    group: 'cad',
    menu: opts.menu ?? 'Annotate/CAD',
    order: 200 + opts.order,
    icon: opts.icon,
    description: opts.description,
    hint: () =>
      !st.pts.length
        ? `Click (or drag) to start the ${word}.`
        : multi
          ? `Click the next point (or type a length and Enter). ${opts.mode === 'polyline' ? 'Click the first point to close; ' : ''}double-click, right-click or Enter finishes. Shift: 45°/90° only; Ctrl: any angle.`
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
      linePress = multi ? null : { ...e.screen };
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
        const stroke = previewStroke(app);
        if (opts.mode === 'spline') d.poly(splinePoints(pts), { stroke });
        else if (multi) d.poly(pts, { stroke });
        else d.line(pts[pts.length - 2], pts[pts.length - 1], opts.mode === 'construction' ? { ...stroke, dash: [9, 5] } : stroke);
        lengthDimension(app, d, pts[pts.length - 2], pts[pts.length - 1], 0);
      }
      drawSnapMarker(app, d, h);
    },
  };
}

registerTool(chainTool({ id: 'cad-line', label: 'Draw Line', order: 0, icon: ICONS.line, mode: 'line', description: 'Click and drag to draw a line; click again to continue from its end.' }));
registerTool(
  chainTool({
    id: 'cad-line-arrow',
    label: 'Line With Arrow',
    order: 0.5,
    icon: '<svg viewBox="0 0 16 16"><path d="M2.5 13.5 12 4" stroke="currentColor" stroke-width="1.5"/><path d="M14 2 12.9 7.2 8.8 3.1z" fill="currentColor"/></svg>',
    mode: 'line',
    arrow: true,
    description: 'Draw a CAD line with an arrowhead at its end.',
  }),
);
registerTool(chainTool({ id: 'cad-polyline', label: 'Polyline', order: 1, icon: ICONS.polyline, mode: 'polyline', description: 'Click points of a polyline; click the first point to close it.' }));
registerTool(chainTool({ id: 'cad-construction', label: 'Construction Line', order: 2, icon: ICONS.construction, mode: 'construction', description: 'Draw a construction line (Construction Lines layer; can be made infinite).' }));
registerTool(chainTool({ id: 'cad-spline', label: 'Spline', order: 9, icon: ICONS.spline, mode: 'spline', description: 'Click the points a smooth curve passes through; double-click to finish.' }));

// ---------------------------------------------------------------------------
// Drag-a-box tools: Rectangular Polyline, Box, Circle (diameter), Oval, Ellipse.

type BoxKind = 'rect' | 'box' | 'circle' | 'oval' | 'ellipse';

function boxShape(app: App, kind: BoxKind, a: Vec2, b: Vec2): CadShape | null {
  if (kind === 'circle') {
    const r = dist(a, b) / 2;
    if (r < 0.25) return null;
    return newShape(app, 'circle', [scale(add(a, b), 0.5)], { r: Math.round(r * 1000) / 1000 });
  }
  const w = Math.abs(b.x - a.x);
  const h = Math.abs(b.y - a.y);
  if (w < 1 || h < 1) return null;
  if (kind === 'oval' || kind === 'ellipse') return newShape(app, 'ellipse', [scale(add(a, b), 0.5)], { rx: w / 2, ry: h / 2, ...(kind === 'oval' ? { oval: true } : {}) });
  return newShape(app, 'polyline', rectCorners(a, b), { closed: true, ...(kind === 'box' ? { box: true } : { rect: true }) });
}

function boxTool(opts: { id: string; label: string; order: number; icon: string; kind: BoxKind; description: string; clickSize?: number }): Tool {
  const st = { start: null as Vec2 | null, press: null as Vec2 | null, hover: null as AnnoSnap | null };
  const make = (app: App, a: Vec2, b: Vec2): void => {
    st.start = null;
    const s = boxShape(app, opts.kind, a, b);
    if (s) addShape(app, s);
  };
  return {
    id: opts.id,
    label: opts.label,
    group: 'cad',
    menu: 'Annotate/CAD',
    order: 200 + opts.order,
    icon: opts.icon,
    description: opts.description,
    hint: () => (st.start ? 'Release (or click) at the opposite corner. Esc cancels.' : opts.kind === 'circle' ? 'Drag across the diameter of the circle.' : 'Drag from corner to corner.'),
    deactivate: () => {
      st.start = null;
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        st.start = null;
        return;
      }
      const p = annoSnap(app, e.p, { from: st.start, free: true }).point;
      if (st.start) {
        make(app, st.start, p);
        return;
      }
      st.start = p;
      st.press = { ...e.screen };
    },
    pointerMove(app, e) {
      st.hover = annoSnap(app, e.p, { from: st.start, free: true });
    },
    pointerUp(app, e) {
      const press = st.press;
      st.press = null;
      if (!st.start || !press || e.button !== 0) return;
      if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) {
        // A click: Rectangular Polyline makes a 2' x 2' square (Chief); others wait for the second click.
        if (opts.clickSize) make(app, st.start, add(st.start, { x: opts.clickSize, y: opts.clickSize }));
        return;
      }
      make(app, st.start, annoSnap(app, e.p, { from: st.start, free: true }).point);
    },
    keyDown(_app, e) {
      if (e.key === 'Escape' && st.start) {
        st.start = null;
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const a = st.start;
      const b = st.hover?.point;
      if (a && b) {
        const s = boxShape(app, opts.kind, a, b);
        if (s) drawShape(d, s, PREVIEW);
        if (opts.kind === 'circle') {
          d.line(a, b, { color: PREVIEW, width: 0.75, dash: [4, 3] });
          d.text(scale(add(a, b), 0.5), `⌀ ${formatLength(dist(a, b))}`, { px: 12, bold: true, color: PREVIEW, bg: 'rgba(255,255,255,0.92)' });
        } else {
          const pts = rectCorners(a, b);
          if (Math.abs(b.x - a.x) >= 1) lengthDimension(app, d, b.y > a.y ? pts[1] : pts[0], b.y > a.y ? pts[0] : pts[1], 0);
          if (Math.abs(b.y - a.y) >= 1) lengthDimension(app, d, b.x > a.x ? pts[2] : pts[1], b.x > a.x ? pts[1] : pts[2], 0);
        }
      }
      drawSnapMarker(app, d, st.hover);
    },
  };
}

registerTool(boxTool({ id: 'cad-rect', label: 'Rectangular Polyline', order: 3, icon: ICONS.rect, kind: 'rect', description: 'Drag from corner to corner to draw a rectangle (a click makes a 2\' square).', clickSize: 24 }));
registerTool(boxTool({ id: 'cad-box', label: 'Box', order: 4, icon: ICONS.box, kind: 'box', description: 'Drag from corner to corner to draw a box: its corners stay square when you edit it.' }));
registerTool(boxTool({ id: 'cad-circle', label: 'Circle', order: 5, icon: ICONS.circle, kind: 'circle', description: 'Drag across the diameter to draw a circle.' }));
registerTool(boxTool({ id: 'cad-oval', label: 'Oval', order: 7, icon: ICONS.oval, kind: 'oval', description: 'Drag to define the oval\'s length and width.' }));
registerTool(boxTool({ id: 'cad-ellipse', label: 'Ellipse', order: 8, icon: ICONS.ellipse, kind: 'ellipse', description: 'Drag to define the ellipse\'s length and width.' }));

// Circle About Center: click the centre, drag (or click) the radius; or type it.
const circleState: Chain & { press: Vec2 | null } = { pts: [], hover: null, typed: '', press: null };

function makeCircle(app: App, c: Vec2, r: number): void {
  circleState.pts = [];
  if (r < 0.25) return;
  addShape(app, newShape(app, 'circle', [c], { r: Math.round(r * 1000) / 1000 }));
}

registerTool({
  id: 'cad-circle-center',
  label: 'Circle About Center',
  group: 'cad',
  menu: 'Annotate/CAD',
  order: 206,
  icon: ICONS.circleCenter,
  description: 'Click the centre and drag the radius out (or type it).',
  hint: () => (circleState.pts.length ? 'Release or click on the circle, or type the radius and press Enter.' : 'Click (or press) the centre of the circle.'),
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
    if (!circleState.pts.length) {
      circleState.pts = [s.point];
      circleState.press = { ...e.screen };
    } else makeCircle(app, circleState.pts[0], dist(circleState.pts[0], s.point));
  },
  pointerMove(app, e) {
    circleState.hover = annoSnap(app, e.p, { from: circleState.pts[0] ?? null, free: true });
  },
  pointerUp(app, e) {
    const press = circleState.press;
    circleState.press = null;
    if (!press || !circleState.pts.length || Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) return;
    makeCircle(app, circleState.pts[0], dist(circleState.pts[0], annoSnap(app, e.p, { free: true }).point));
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
      d.circle(c, r, { stroke: previewStroke(app) });
      d.line(c, h.point, { color: PREVIEW, width: 0.75, dash: [4, 3] });
      d.text(scale(add(c, h.point), 0.5), `R ${formatLength(r)}`, { px: 12, bold: true, color: PREVIEW, bg: 'rgba(255,255,255,0.92)' });
    }
    drawSnapMarker(app, d, h);
  },
});

// ---------------------------------------------------------------------------
// Points: Place Point, Input Point…, Delete Temporary Points

let pointHover: AnnoSnap | null = null;

registerTool({
  id: 'cad-point',
  label: 'Place Point',
  group: 'cad',
  menu: 'Annotate/CAD',
  order: 190,
  icon: ICONS.point,
  description: 'Click to place a temporary CAD point to snap to (it becomes the Current Point).',
  hint: () => 'Click to place a temporary point (a snap target, not printed). CAD > Points > Delete Temporary Points removes them.',
  pointerDown(app, e) {
    if (e.button !== 0) return;
    tempPoints.push({ levelId: app.levelId, p: r3(annoSnap(app, e.p).point) });
    app.editor.requestDraw();
  },
  pointerMove(app, e) {
    pointHover = annoSnap(app, e.p);
  },
  overlay(app, d) {
    drawSnapMarker(app, d, pointHover);
  },
});

registerCommand({
  id: 'cad.deleteTempPoints',
  label: 'Delete Temporary Points',
  menu: 'Annotate/CAD',
  order: 191,
  enabled: () => tempPoints.length > 0,
  run(app) {
    tempPoints.length = 0;
    app.editor.requestDraw();
  },
});

/** Point from a dialog's fields: absolute X/Y, relative to the Current Point, or polar. */
function pointFromInput(base: Vec2, mode: string, a: number, b: number): Vec2 {
  if (mode === 'absolute') return { x: a, y: b };
  if (mode === 'relative') return { x: base.x + a, y: base.y + b };
  const t = (-b * Math.PI) / 180;
  return { x: base.x + Math.cos(t) * a, y: base.y + Math.sin(t) * a };
}

registerCommand({
  id: 'cad.inputPoint',
  label: 'Input Point…',
  menu: 'Annotate/CAD',
  order: 192,
  description: 'Place a temporary CAD point at typed coordinates (absolute, relative or polar).',
  async run(app) {
    const base = currentPoint(app.levelId) ?? { x: 0, y: 0 };
    const st = { mode: 'absolute', a: base.x, b: base.y };
    const r = await app.ui.dialog({
      title: 'New CAD Point',
      width: '420px',
      sections: [
        {
          title: 'New Point',
          fields: [
            { kind: 'info', label: 'Current Point', value: `${formatLength(base.x)}, ${formatLength(base.y)}` },
            {
              kind: 'select',
              label: 'Location',
              value: st.mode,
              options: [
                { value: 'absolute', label: 'Absolute Location (X, Y)' },
                { value: 'relative', label: 'Relative to Current Point (X, Y)' },
                { value: 'polar', label: 'Relative to Current Point: Polar (Distance, Angle)' },
              ],
              set: (v) => (st.mode = v),
            },
            { kind: 'text', label: 'X / Distance', value: formatLength(st.a), set: (v) => (st.a = parseLength(v) ?? st.a) },
            { kind: 'text', label: 'Y / Angle (°)', value: formatLength(st.b), set: (v) => (st.b = st.mode === 'polar' ? parseAngle(v) ?? 0 : parseLength(v) ?? st.b) },
          ],
        },
      ],
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (r !== 'ok') return;
    tempPoints.push({ levelId: app.levelId, p: r3(pointFromInput(base, st.mode, st.a, st.b)) });
    app.editor.requestDraw();
  },
});

// Input Line…: a CAD line from a start point by length and angle, or to an end point.
registerCommand({
  id: 'cad.inputLine',
  label: 'Input Line…',
  menu: 'Annotate/CAD',
  order: 205,
  description: 'Draw a CAD line from typed coordinates: a start point and a length and angle, or an end point.',
  async run(app) {
    const base = currentPoint(app.levelId) ?? { x: 0, y: 0 };
    const st = { sx: base.x, sy: base.y, mode: 'polar', len: 120, angle: 0, ex: base.x + 120, ey: base.y };
    const r = await app.ui.dialog({
      title: 'New CAD Line',
      width: '440px',
      sections: [
        {
          title: 'Start Point',
          fields: [
            { kind: 'length', label: 'Start X', value: st.sx, set: (v) => (st.sx = v) },
            { kind: 'length', label: 'Start Y', value: st.sy, set: (v) => (st.sy = v) },
          ],
        },
        {
          title: 'End Point',
          fields: [
            {
              kind: 'select',
              label: 'Define By',
              value: st.mode,
              options: [
                { value: 'polar', label: 'Length and Angle' },
                { value: 'end', label: 'End Point (X, Y)' },
              ],
              set: (v) => (st.mode = v),
            },
            { kind: 'length', label: 'Length', value: st.len, min: 0.1, set: (v) => (st.len = v) },
            { kind: 'angle', label: 'Angle', value: st.angle, set: (v) => (st.angle = v) },
            { kind: 'length', label: 'End X', value: st.ex, set: (v) => (st.ex = v) },
            { kind: 'length', label: 'End Y', value: st.ey, set: (v) => (st.ey = v) },
          ],
        },
      ],
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (r !== 'ok') return;
    const a = { x: st.sx, y: st.sy };
    const b = st.mode === 'end' ? { x: st.ex, y: st.ey } : pointFromInput(a, 'polar', st.len, st.angle);
    if (dist(a, b) < 0.1) {
      app.ui.toast('The line needs a length.', 'error');
      return;
    }
    addShape(app, newShape(app, 'line', [a, b]));
    tempPoints.push({ levelId: app.levelId, p: r3(b) });
  },
});

/**
 * The three points (start, middle, end) of an arc given by its centre, radius and
 * start/end angles in degrees, counter-clockwise on screen from east (Chief's angles).
 */
export function arcFromAngles(c: Vec2, r: number, startDeg: number, endDeg: number): [Vec2, Vec2, Vec2] | null {
  if (!(r > 0)) return null;
  let sweep = (((endDeg - startDeg) % 360) + 360) % 360;
  if (sweep < 1e-6) return null;
  const at = (deg: number): Vec2 => {
    const t = (-deg * Math.PI) / 180;
    return r3({ x: c.x + Math.cos(t) * r, y: c.y + Math.sin(t) * r });
  };
  sweep = Math.min(sweep, 359.9);
  return [at(startDeg), at(startDeg + sweep / 2), at(startDeg + sweep)];
}

// Input Arc…: a CAD arc from its centre, radius and start/end angles.
registerCommand({
  id: 'cad.inputArc',
  label: 'Input Arc…',
  menu: 'Annotate/CAD',
  order: 206,
  description: 'Draw a CAD arc from typed values: its centre, radius, and start and end angles (counter-clockwise).',
  async run(app) {
    const base = currentPoint(app.levelId) ?? { x: 0, y: 0 };
    const st = { cx: base.x, cy: base.y, r: 36, a0: 0, a1: 90 };
    const res = await app.ui.dialog({
      title: 'New CAD Arc',
      width: '440px',
      sections: [
        {
          title: 'Center',
          fields: [
            { kind: 'length', label: 'Center X', value: st.cx, set: (v) => (st.cx = v) },
            { kind: 'length', label: 'Center Y', value: st.cy, set: (v) => (st.cy = v) },
          ],
        },
        {
          title: 'Arc',
          fields: [
            { kind: 'length', label: 'Radius', value: st.r, min: 0.1, set: (v) => (st.r = v) },
            { kind: 'angle', label: 'Start Angle', value: st.a0, set: (v) => (st.a0 = v) },
            { kind: 'angle', label: 'End Angle', value: st.a1, set: (v) => (st.a1 = v) },
          ],
        },
      ],
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (res !== 'ok') return;
    const pts = arcFromAngles({ x: st.cx, y: st.cy }, st.r, st.a0, st.a1);
    if (!pts) {
      app.ui.toast('The arc needs a radius and different start and end angles.', 'error');
      return;
    }
    addShape(app, newShape(app, 'arc', pts));
    tempPoints.push({ levelId: app.levelId, p: pts[2] });
  },
});

export { ellipsePoints, ovalPoints };
