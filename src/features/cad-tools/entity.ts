// The 'cad' entity: select, move, rotate, reflect, copy/paste, delete;
// handles (vertices, polyline sides, circle radius, ellipse axes, box
// corners and sides that keep right angles); Open Object = Chief's CAD
// specification dialogs (GENERAL, LINE STYLE, FILL STYLE, ARROW, LAYER).

import type { App } from '../../core/app';
import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId } from '../../core/model';
import { layers, registerEntityType, registerProps, type DragSession, type Field, type Handle, type PropSection, type ToolPointer } from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { annoSnap } from '../annotations/snapping';
import { arcThrough, reflectPoint, rotateAbout, shapeArea, shapeClosed, shapeLength } from './geom';
import { findShape, r3, shapeLayer } from './data';
import { ARROW_HEADS, CAD_COLOR, DASH_OPTIONS, WEIGHT_OPTIONS, type CadArrow, type CadDash, type CadShape } from './types';

export function shapeTitle(s: CadShape | undefined): string {
  if (!s) return 'CAD Shape';
  if (s.construction) return 'Construction Line';
  switch (s.kind) {
    case 'line':
      return s.arrowEnd && s.arrowEnd !== 'none' ? 'Line With Arrow' : 'Line';
    case 'circle':
      return 'Circle';
    case 'arc':
      return 'Arc';
    case 'ellipse':
      return s.oval ? 'Oval' : 'Ellipse';
    case 'spline':
      return 'Spline';
    case 'point':
      return 'Point';
    default:
      return s.box ? 'Box' : s.rect ? 'Rectangle' : s.closed ? 'Closed Polyline' : 'Polyline';
  }
}

function pointDrag(app: App, id: string, i: number): DragSession {
  const init = findShape(app.store.data, id);
  const boxFrame =
    init?.box && init.pts.length === 4
      ? (() => {
          const o = { ...init.pts[(i + 2) % 4] };
          const d1 = sub(init.pts[(i + 1) % 4], init.pts[i]);
          const d2 = sub(init.pts[(i + 3) % 4], init.pts[i]);
          const ux = Math.hypot(d1.x, d1.y) > 1e-6 ? norm(d1) : Math.hypot(d2.x, d2.y) > 1e-6 ? perp(norm(d2)) : { x: 1, y: 0 };
          return { o, ux, uy: perp(ux) };
        })()
      : null;
  return {
    move(_p: Vec2, e: ToolPointer) {
      const s = findShape(app.store.data, id);
      if (!s) return;
      const prev = s.pts[(i - 1 + s.pts.length) % s.pts.length];
      const target = annoSnap(app, e.p, { free: e.shift, from: s.kind === 'polyline' || s.kind === 'line' ? prev : null, ignore: id }).point;
      if (boxFrame && s.box && s.pts.length === 4) {
        // A box keeps right angles: the opposite corner stays, the neighbours follow.
        const { o, ux, uy } = boxFrame;
        const d = sub(target, o);
        const along = (u: Vec2): Vec2 => scale(u, dot(d, u));
        s.pts[i] = r3(target);
        s.pts[(i + 1) % 4] = r3(add(o, along(uy)));
        s.pts[(i + 3) % 4] = r3(add(o, along(ux)));
      } else s.pts[i] = r3(target);
      if (s.rect) delete s.rect; // no longer drawn as a true rectangle
    },
  };
}

registerEntityType({
  id: 'cad',
  title: (app, id) => shapeTitle(findShape(app.store.data, id)),
  exists: (app, id) => !!findShape(app.store.data, id),
  levelOf: (app, id) => findShape(app.store.data, id)?.levelId,
  layerOf: (app, id) => {
    const s = findShape(app.store.data, id);
    return s ? shapeLayer(s) : 'cad';
  },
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
    if (s.kind === 'ellipse') s.rot = Math.round(((s.rot ?? 0) + angle) * 1e6) / 1e6;
    if (s.rect && Math.abs(Math.sin(angle * 2)) > 1e-6) delete s.rect;
  },
  reflect(d, id, a, b) {
    const s = findShape(d, id);
    if (!s) return;
    s.pts = s.pts.map((p) => reflectPoint(p, a, b));
    if (s.kind === 'ellipse') {
      const m = Math.atan2(b.y - a.y, b.x - a.x);
      s.rot = Math.round((2 * m - (s.rot ?? 0)) * 1e6) / 1e6;
    }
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
              const q = annoSnap(a, e.p, { free: e.shift, ignore: id }).point;
              x.r = Math.max(0.5, Math.round(dist(q, x.pts[0]) * 1000) / 1000);
            },
          }),
        },
      ];
    }
    if (s.kind === 'ellipse') {
      const c = s.pts[0];
      const rot = s.rot ?? 0;
      const ux = { x: Math.cos(rot), y: Math.sin(rot) };
      const uy = perp(ux);
      const axis = (key: 'rx' | 'ry', u: Vec2): Handle => ({
        p: add(c, scale(u, (key === 'rx' ? s.rx : s.ry) ?? 1)),
        kind: 'edge',
        cursor: 'ew-resize',
        drag: (a: App) => ({
          move(_p: Vec2, e: ToolPointer) {
            const x = findShape(a.store.data, id);
            if (!x) return;
            x[key] = Math.max(0.5, Math.round(Math.abs(dot(sub(e.p, x.pts[0]), u)) * 1000) / 1000);
          },
        }),
      });
      return [axis('rx', ux), axis('ry', uy)];
    }
    const hs: Handle[] = s.pts.map((p, i) => ({ p, kind: 'corner' as const, cursor: 'crosshair', drag: (a: App) => pointDrag(a, id, i) }));
    if (s.kind === 'polyline') {
      // Edge handles slide a side along its normal (keeps rectangles and boxes rectangular).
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
  open(app) {
    app.ui.showPanel('properties');
  },
});

// ---------------------------------------------------------------------------
// Specification panels

function editShape(app: App, id: string, fn: (s: CadShape) => void): void {
  app.store.commit((d) => {
    const s = findShape(d, id);
    if (s) fn(s);
  });
}

type StyleTarget = { color?: string; weight?: number; dash?: CadDash; fill?: string; arrowStart?: CadArrow; arrowEnd?: CadArrow; layer?: string };

/** LINE STYLE fields (colour, weight, line style). */
export function lineStyleFields(cur: StyleTarget, set: (fn: (s: StyleTarget) => void) => void, defaults: { color: string; weight: number; dash: CadDash } = { color: CAD_COLOR, weight: 1, dash: 'solid' }): Field[] {
  const w = cur.weight ?? defaults.weight;
  return [
    { kind: 'color', label: 'Line Color', value: cur.color ?? defaults.color, set: (v) => set((s) => (s.color = v)) },
    {
      kind: 'select',
      label: 'Line Weight',
      value: String(w),
      options: WEIGHT_OPTIONS.some((o) => o.value === String(w)) ? WEIGHT_OPTIONS : [...WEIGHT_OPTIONS, { value: String(w), label: String(w) }],
      set: (v) => set((s) => (s.weight = Number(v))),
    },
    { kind: 'select', label: 'Line Style', value: cur.dash ?? defaults.dash, options: DASH_OPTIONS, set: (v) => set((s) => (v === 'solid' ? delete s.dash : (s.dash = v as CadDash))) },
  ];
}

/** FILL STYLE fields of closed shapes. */
export function fillFields(cur: StyleTarget, set: (fn: (s: StyleTarget) => void) => void): Field[] {
  const fields: Field[] = [{ kind: 'checkbox', label: 'Filled', value: !!cur.fill, set: (v) => set((s) => (v ? (s.fill = s.fill || '#e8e4da') : delete s.fill)) }];
  if (cur.fill) fields.push({ kind: 'color', label: 'Fill Color', value: cur.fill, set: (v) => set((s) => (s.fill = v)) });
  return fields;
}

/** ARROW fields of open shapes. */
export function arrowFields(cur: StyleTarget, set: (fn: (s: StyleTarget) => void) => void): Field[] {
  return [
    { kind: 'select', label: 'Start Arrowhead', value: cur.arrowStart ?? 'none', options: ARROW_HEADS, set: (v) => set((s) => (v === 'none' ? delete s.arrowStart : (s.arrowStart = v as CadArrow))) },
    { kind: 'select', label: 'End Arrowhead', value: cur.arrowEnd ?? 'none', options: ARROW_HEADS, set: (v) => set((s) => (v === 'none' ? delete s.arrowEnd : (s.arrowEnd = v as CadArrow))) },
  ];
}

export function cadLayerField(current: string, set: (v: string) => void): Field {
  const opts = layers
    .sorted()
    .filter((l) => l.group === 'Annotation' || l.id === current || l.id.startsWith('cad'))
    .map((l) => ({ value: l.id, label: l.name }));
  return { kind: 'select', label: 'Layer', value: current, options: opts, set };
}

registerProps({
  id: 'cad',
  type: 'cad',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const s = findShape(app.store.data, ref.id);
    if (!s) return null;
    const closed = shapeClosed(s);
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
      geo.push(
        { kind: 'length', label: 'Start X', value: s.pts[0].x, set: (v) => editShape(app, s.id, (x) => (x.pts[0] = { x: v, y: x.pts[0].y })) },
        { kind: 'length', label: 'Start Y', value: s.pts[0].y, set: (v) => editShape(app, s.id, (x) => (x.pts[0] = { x: x.pts[0].x, y: v })) },
        { kind: 'length', label: 'End X', value: s.pts[1].x, set: (v) => editShape(app, s.id, (x) => (x.pts[1] = { x: v, y: x.pts[1].y })) },
        { kind: 'length', label: 'End Y', value: s.pts[1].y, set: (v) => editShape(app, s.id, (x) => (x.pts[1] = { x: x.pts[1].x, y: v })) },
      );
      if (s.construction) geo.push({ kind: 'checkbox', label: 'Infinite Length', value: !!s.infinite, set: (v) => editShape(app, s.id, (x) => (v ? (x.infinite = true) : delete x.infinite)) });
    } else if (s.kind === 'circle') {
      geo.push(
        { kind: 'length', label: 'Center X', value: s.pts[0].x, set: (v) => editShape(app, s.id, (x) => (x.pts[0] = { x: v, y: x.pts[0].y })) },
        { kind: 'length', label: 'Center Y', value: s.pts[0].y, set: (v) => editShape(app, s.id, (x) => (x.pts[0] = { x: x.pts[0].x, y: v })) },
        { kind: 'length', label: 'Radius', value: s.r ?? 0, min: 0.1, set: (v) => editShape(app, s.id, (x) => (x.r = v)) },
        { kind: 'length', label: 'Diameter', value: (s.r ?? 0) * 2, min: 0.2, set: (v) => editShape(app, s.id, (x) => (x.r = v / 2)) },
        { kind: 'info', label: 'Circumference', value: formatLength(shapeLength(s)) },
      );
    } else if (s.kind === 'ellipse') {
      geo.push(
        { kind: 'length', label: 'Center X', value: s.pts[0].x, set: (v) => editShape(app, s.id, (x) => (x.pts[0] = { x: v, y: x.pts[0].y })) },
        { kind: 'length', label: 'Center Y', value: s.pts[0].y, set: (v) => editShape(app, s.id, (x) => (x.pts[0] = { x: x.pts[0].x, y: v })) },
        { kind: 'length', label: 'Length', value: (s.rx ?? 0) * 2, min: 0.2, set: (v) => editShape(app, s.id, (x) => (x.rx = v / 2)) },
        { kind: 'length', label: 'Width', value: (s.ry ?? 0) * 2, min: 0.2, set: (v) => editShape(app, s.id, (x) => (x.ry = v / 2)) },
        { kind: 'angle', label: 'Angle', value: Math.round(((-(s.rot ?? 0) * 180) / Math.PI) * 100) / 100, set: (v) => editShape(app, s.id, (x) => (x.rot = Math.round((-v * Math.PI) / 180 * 1e6) / 1e6)) },
      );
    } else if (s.kind === 'arc') {
      const a = arcThrough(s.pts[0], s.pts[1], s.pts[2]);
      if (a) geo.push({ kind: 'info', label: 'Radius', value: formatLength(a.r) }, { kind: 'info', label: 'Sweep', value: `${Math.round(((Math.abs(a.a1 - a.a0) * 180) / Math.PI) * 10) / 10}°` });
      geo.push({ kind: 'info', label: 'Arc Length', value: formatLength(shapeLength(s)) });
    } else if (s.kind === 'point') {
      geo.push(
        { kind: 'length', label: 'X Position', value: s.pts[0].x, set: (v) => editShape(app, s.id, (x) => (x.pts[0] = { x: v, y: x.pts[0].y })) },
        { kind: 'length', label: 'Y Position', value: s.pts[0].y, set: (v) => editShape(app, s.id, (x) => (x.pts[0] = { x: x.pts[0].x, y: v })) },
        { kind: 'text', label: 'Label', value: s.label ?? '', set: (v) => editShape(app, s.id, (x) => (v.trim() ? (x.label = v.trim()) : delete x.label)) },
      );
    } else {
      geo.push({ kind: 'info', label: s.closed ? 'Perimeter' : 'Length', value: formatLength(shapeLength(s)) });
      geo.push({ kind: 'info', label: 'Vertices', value: String(s.pts.length) });
      geo.push({ kind: 'checkbox', label: 'Closed', value: !!s.closed, set: (v) => editShape(app, s.id, (x) => (v ? (x.closed = true) : (delete x.closed, delete x.fill, delete x.rect, delete x.box))) });
    }
    if (closed) geo.push({ kind: 'info', label: 'Area', value: formatArea(shapeArea(s)) });
    const set = (fn: (t: StyleTarget) => void): void => editShape(app, s.id, (x) => fn(x));
    const out: PropSection[] = [
      { title: shapeTitle(s), panel: 'General', order: 0, fields: [...geo, { kind: 'button', label: `Delete ${shapeTitle(s).toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() }] },
      { title: 'Line Style', panel: 'Line Style', order: 1, fields: lineStyleFields(s, set, { color: s.construction ? '#6f8fb3' : CAD_COLOR, weight: s.construction ? 0.75 : 1, dash: s.construction ? 'dashed' : 'solid' }) },
    ];
    if (closed) out.push({ title: 'Fill Style', panel: 'Fill Style', order: 2, fields: fillFields(s, set) });
    else if (s.kind !== 'point' && s.kind !== 'circle' && s.kind !== 'ellipse') out.push({ title: 'Arrow', panel: 'Arrow', order: 3, fields: arrowFields(s, set) });
    out.push({ title: 'Layer', panel: 'Layer', order: 9, fields: [cadLayerField(shapeLayer(s), (v) => editShape(app, s.id, (x) => (v === (x.construction ? 'cad-construction' : 'cad') ? delete x.layer : (x.layer = v))))] });
    return out;
  },
});
