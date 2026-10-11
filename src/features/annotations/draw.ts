// Plan drawing for dimensions and annotations. Everything is emitted into
// the display list (so it prints and exports) in plan inches, with thin
// professional line weights: dimension and extension lines 0.6–0.75 px,
// architectural ticks 1.5 px, text sized in plan inches.

import type { App } from '../../core/app';
import type { DrawingBuilder, EntityRef } from '../../core/drawing';
import { add, dist, labelPoint, norm, perp, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { catalog, entityTypes, registerDrawer } from '../../core/registry';
import { formatAngle } from '../../core/units';
import { anchorWorld, dimStyleOf, resolvedPoints, roundingStep } from './data';
import { angularLayout, dimLabel, linearLayout, measureAxis, textWidth, tickDir, type DimDrawStyle, type DimLayout } from './dimgeom';
import { openingPoint } from './anchors';
import {
  ANNO_COLOR,
  LAYER_OF,
  ENTITY_OF,
  type ArrowNote,
  type ArrowStyle,
  type CalloutNote,
  type Dimension,
  type LabelNote,
  type NorthArrow,
  type RevisionCloud,
  type TextNote,
} from './types';

export const PICK_DIM = 5;
export const PICK_DIM_EXT = 0.5;
export const PICK_TEXT = 6;
export const PICK_ANNO = 5;

/** Ids of annotations currently open in the inline text editor (drawn by the editor instead). */
export const editingIds = new Set<string>();

// ---------------------------------------------------------------------------
// Arrowheads

/** An end mark at `tip`, pointing along `dir` (unit), `size` = length in plan inches. */
export function drawMark(d: DrawingBuilder, tip: Vec2, dir: Vec2, style: ArrowStyle, size: number, color: string, tick?: Vec2): void {
  const u = norm(dir);
  const n = perp(u);
  switch (style) {
    case 'arrow': {
      const back = sub(tip, scale(u, size));
      d.polygon([tip, add(back, scale(n, size * 0.28)), sub(back, scale(n, size * 0.28))], { fill: color });
      break;
    }
    case 'open': {
      const back = sub(tip, scale(u, size));
      d.poly([add(back, scale(n, size * 0.32)), tip, sub(back, scale(n, size * 0.32))], { stroke: { color, width: 1 } });
      break;
    }
    case 'dot':
      d.circle(tip, size * 0.22, { fill: color });
      break;
    case 'tick': {
      const t = tick ?? norm(add(u, n));
      const h = size * 0.5;
      d.line(sub(tip, scale(t, h)), add(tip, scale(t, h)), { color, width: 1.5 });
      break;
    }
    case 'none':
      break;
  }
}

// ---------------------------------------------------------------------------
// Dimensions

export function dimDrawStyle(app: App, dim: Pick<Dimension, 'arrow' | 'textSize'>): DimDrawStyle & { color: string } {
  const s = dimStyleOf(app.store.data.settings);
  return { textSize: dim.textSize ?? s.textSize, arrow: dim.arrow ?? s.arrow, extGap: s.extGap, extOver: s.extOver, color: s.color };
}

/** Layout of a dimension with given (resolved) points. */
export function layoutDim(dim: Dimension, pts: Vec2[], style: DimDrawStyle, step: number): DimLayout {
  if (dim.kind === 'angular') {
    const c = pts[pts.length - 1];
    return angularLayout(c, pts[0], pts[pts.length - 2], dim.offset, style, (deg) => dimLabel(deg, dim.textOverride, (v) => formatAngle(Math.round(v * 10) / 10)));
  }
  const axis = measureAxis(dim.kind, pts[0], pts[pts.length - 1], dim.dir);
  return linearLayout(pts, axis, dim.offset, style, (v) => dimLabel(v, dim.textOverride), step);
}

/** The current layout of a stored dimension (anchors resolved). */
export function currentLayout(app: App, dim: Dimension): DimLayout {
  const pts = resolvedPoints(dim, anchorWorld(app, dim.levelId));
  return layoutDim(dim, pts, dimDrawStyle(app, dim), roundingStep(app));
}

/** Emit a dimension layout. Extension lines get a low pick so walls under them stay clickable. */
export function emitDimension(d: DrawingBuilder, L: DimLayout, style: DimDrawStyle & { color: string }, opts: { ref?: EntityRef | null; layer?: string; color?: string } = {}): void {
  const color = opts.color ?? style.color;
  const size = style.textSize;
  const layer = opts.layer;
  d.with({ layer, ref: opts.ref ?? null, pick: PICK_DIM_EXT }, () => {
    for (const [a, b] of L.exts) d.line(a, b, { color, width: 0.6 });
  });
  d.with({ layer, ref: opts.ref ?? null, pick: PICK_DIM }, () => {
    for (const [a, b] of L.lines) d.line(a, b, { color, width: 0.75 });
    for (const arc of L.arcs) d.arc(arc.c, arc.r, arc.a0, arc.a1, { stroke: { color, width: 0.75 }, ccw: arc.ccw });
    const markSize = style.arrow === 'tick' ? size : size * 0.75;
    if (style.arrow === 'tick' || style.arrow === 'dot') {
      if (L.arcs.length) {
        const arc = L.arcs[0];
        for (const m of L.marks) {
          const radial = norm(sub(m.at, arc.c));
          drawMark(d, m.at, m.dir, style.arrow, markSize, color, norm(add(radial, perp(radial))));
        }
      } else {
        const t = tickDir(L.angle);
        for (const f of L.feet) drawMark(d, f, L.u, style.arrow, markSize, color, t);
      }
    } else {
      for (const m of L.marks) drawMark(d, m.at, m.dir, style.arrow, markSize, color);
    }
    for (const t of L.texts) {
      if (t.leader) d.line(t.leader[0], t.leader[1], { color, width: 0.6 });
      d.text(t.at, t.text, { size, color, angle: t.angle, baseline: 'bottom', align: 'center' });
    }
  });
}

registerDrawer({
  id: 'dimensions',
  order: 82,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const dims = app.store.data.dimensions?.filter((x) => x.levelId === level.id);
    if (!dims?.length) return;
    const world = anchorWorld(app, level.id);
    const step = roundingStep(app);
    for (const dim of dims) {
      const pts = resolvedPoints(dim, world);
      if (pts.length < 2) continue;
      const style = dimDrawStyle(app, dim);
      const L = layoutDim(dim, pts, style, step);
      emitDimension(d, L, style, { ref: { type: 'dimension', id: dim.id }, layer: dim.auto ? 'dimensions-auto' : 'dimensions' });
    }
  },
});

// ---------------------------------------------------------------------------
// Annotation symbols

/** Unit vector of north for a plan's north angle (degrees clockwise from plan up). */
export function northVector(northAngleDeg: number): Vec2 {
  const t = (northAngleDeg * Math.PI) / 180;
  return { x: Math.sin(t), y: -Math.cos(t) };
}

/** Box of multi-line text centred at c: half sizes. */
export function textHalfSize(text: string, size: number): { hw: number; hh: number } {
  const lines = text.split('\n');
  return { hw: textWidth(text, size) / 2, hh: (size * 1.2 * lines.length) / 2 };
}

export function drawTextNote(d: DrawingBuilder, t: TextNote): void {
  d.text(t.at, t.text || ' ', {
    size: t.size,
    color: t.color ?? ANNO_COLOR,
    bold: t.bold,
    italic: t.italic,
    align: t.align ?? 'left',
    baseline: 'top',
    angle: t.angle || undefined,
  });
}

/** Outline of a callout's shape around text centred at `at`. */
export function calloutOutline(c: CalloutNote): Vec2[] {
  const { hw, hh } = textHalfSize(c.text || ' ', c.size);
  const pad = c.size * 0.5;
  const w = hw + pad;
  const h = hh + pad * 0.6;
  const at = c.at;
  switch (c.shape) {
    case 'circle': {
      const r = Math.max(w, h) * 1.02;
      return Array.from({ length: 40 }, (_, i) => {
        const a = (i / 40) * Math.PI * 2;
        return { x: at.x + Math.cos(a) * r, y: at.y + Math.sin(a) * r };
      });
    }
    case 'hexagon': {
      const hx = w + h * 0.6;
      return [
        { x: at.x - hx, y: at.y },
        { x: at.x - w, y: at.y - h },
        { x: at.x + w, y: at.y - h },
        { x: at.x + hx, y: at.y },
        { x: at.x + w, y: at.y + h },
        { x: at.x - w, y: at.y + h },
      ];
    }
    case 'bubble': {
      const r = Math.min(h, w) * 0.9;
      const pts: Vec2[] = [];
      const corner = (cx: number, cy: number, a0: number): void => {
        for (let i = 0; i <= 6; i++) {
          const a = a0 + (i / 6) * (Math.PI / 2);
          pts.push({ x: cx + Math.cos(a) * r, y: cy + Math.sin(a) * r });
        }
      };
      corner(at.x + w - r, at.y + h - r, 0);
      corner(at.x - w + r, at.y + h - r, Math.PI / 2);
      corner(at.x - w + r, at.y - h + r, Math.PI);
      corner(at.x + w - r, at.y - h + r, Math.PI * 1.5);
      return pts;
    }
    default:
      return [
        { x: at.x - w, y: at.y - h },
        { x: at.x + w, y: at.y - h },
        { x: at.x + w, y: at.y + h },
        { x: at.x - w, y: at.y + h },
      ];
  }
}

/** Where the segment from inside point `from` toward `to` leaves polygon `poly`. */
function exitPoint(poly: Vec2[], from: Vec2, to: Vec2): Vec2 {
  const dir = sub(to, from);
  let best = 1;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    const e = sub(b, a);
    const den = dir.x * e.y - dir.y * e.x;
    if (Math.abs(den) < 1e-9) continue;
    const w = sub(a, from);
    const t = (w.x * e.y - w.y * e.x) / den;
    const s = (w.x * dir.y - w.y * dir.x) / den;
    if (t > 0 && t < best && s >= -1e-9 && s <= 1 + 1e-9) best = t;
  }
  return add(from, scale(dir, best));
}

export function drawCallout(d: DrawingBuilder, c: CalloutNote): void {
  const color = c.color ?? ANNO_COLOR;
  const outline = calloutOutline(c);
  d.polygon(outline, { fill: '#ffffff', stroke: { color, width: 1 } });
  d.text(c.at, c.text || ' ', { size: c.size, color, bold: c.bold, align: 'center', baseline: 'middle' });
  if (dist(c.at, c.tip) > 1) {
    const start = exitPoint(outline, c.at, c.tip);
    if (dist(start, c.tip) > c.size * 0.5) {
      d.line(start, c.tip, { color, width: 0.9 });
      drawMark(d, c.tip, sub(c.tip, start), c.arrow ?? 'arrow', c.size * 1.25, color);
    }
  }
}

/** Points of an arrow's path (a smooth Catmull-Rom curve when curved). */
export function arrowPath(a: ArrowNote): Vec2[] {
  if (!a.curved || a.pts.length < 3) return a.pts;
  const p = a.pts;
  const out: Vec2[] = [];
  for (let i = 0; i + 1 < p.length; i++) {
    const p0 = p[Math.max(0, i - 1)];
    const p1 = p[i];
    const p2 = p[i + 1];
    const p3 = p[Math.min(p.length - 1, i + 2)];
    for (let k = 0; k < 12; k++) {
      const t = k / 12;
      const t2 = t * t;
      const t3 = t2 * t;
      const f = (a0: number, a1: number, a2: number, a3: number): number =>
        0.5 * (2 * a1 + (-a0 + a2) * t + (2 * a0 - 5 * a1 + 4 * a2 - a3) * t2 + (-a0 + 3 * a1 - 3 * a2 + a3) * t3);
      out.push({ x: f(p0.x, p1.x, p2.x, p3.x), y: f(p0.y, p1.y, p2.y, p3.y) });
    }
  }
  out.push(p[p.length - 1]);
  return out;
}

export function drawArrow(d: DrawingBuilder, a: ArrowNote): void {
  if (a.pts.length < 2) return;
  const color = a.color ?? ANNO_COLOR;
  const path = arrowPath(a);
  const size = a.size ?? 9;
  d.poly(path, { stroke: { color, width: a.weight ?? 1 } });
  const n = path.length;
  drawMark(d, path[n - 1], sub(path[n - 1], path[n - 2]), a.head, size, color);
  if (a.tail && a.tail !== 'none') drawMark(d, path[0], sub(path[0], path[1]), a.tail, size, color);
}

export function drawNorthArrow(d: DrawingBuilder, nArrow: NorthArrow, northAngleDeg: number): void {
  const color = nArrow.color ?? ANNO_COLOR;
  const N = northVector(northAngleDeg);
  const E = { x: -N.y, y: N.x };
  const c = nArrow.at;
  const r = nArrow.size / 2;
  const P = (along: number, across: number): Vec2 => add(c, add(scale(N, along * r), scale(E, across * r)));
  const letter = (p: Vec2, s: string, size: number): void => d.text(p, s, { size, color, bold: true, align: 'center', baseline: 'middle' });
  const fontN = Math.max(4, r * 0.42);
  switch (nArrow.style) {
    case 'compass': {
      d.circle(c, r * 0.72, { stroke: { color, width: 0.75 } });
      const tips: [number, number][] = [
        [1, 0],
        [0, 1],
        [-1, 0],
        [0, -1],
      ];
      tips.forEach(([al, ac], i) => {
        const tip = P(al * 0.95, ac * 0.95);
        const side1 = P(ac * 0.16, -al * 0.16);
        const side2 = P(-ac * 0.16, al * 0.16);
        // Each point split in a dark and a light half.
        d.polygon([c, tip, side1], { fill: i === 0 ? color : '#ffffff', stroke: { color, width: 0.75 } });
        d.polygon([c, tip, side2], { fill: i === 0 ? '#ffffff' : color, stroke: { color, width: 0.75 } });
      });
      letter(P(1.32, 0), 'N', fontN);
      break;
    }
    case 'simple': {
      d.line(P(-0.9, 0), P(0.55, 0), { color, width: 1.25 });
      d.polygon([P(1, 0), P(0.45, 0.28), P(0.55, 0), P(0.45, -0.28)], { fill: color });
      letter(P(-0.9 - 0.45, 0), 'N', fontN);
      break;
    }
    default: {
      d.circle(c, r, { fill: '#ffffff', stroke: { color, width: 1 } });
      const tip = P(0.92, 0);
      const tail = P(-0.62, 0);
      d.polygon([tip, P(-0.75, -0.42), tail], { fill: color, stroke: { color, width: 0.75 } });
      d.polygon([tip, P(-0.75, 0.42), tail], { fill: '#ffffff', stroke: { color, width: 0.75 } });
      letter(P(1.32, 0), 'N', fontN);
    }
  }
}

/** Scalloped outline of a revision cloud: arcs bulging outward along each edge. */
export function cloudArcs(c: RevisionCloud): { c: Vec2; r: number; a0: number; a1: number; ccw: boolean }[] {
  const pts = c.pts;
  if (pts.length < 2) return [];
  const area = polygonArea(pts);
  const out: { c: Vec2; r: number; a0: number; a1: number; ccw: boolean }[] = [];
  const arcLen = Math.max(2, c.arc);
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    const L = dist(p, q);
    if (L < 0.5) continue;
    const e = norm(sub(q, p));
    // Outward normal for this winding.
    const outward = area > 0 ? { x: e.y, y: -e.x } : { x: -e.y, y: e.x };
    const k = Math.max(1, Math.round(L / arcLen));
    const chord = L / k;
    const sag = chord * 0.32;
    const R = (chord * chord) / 4 / (2 * sag) + sag / 2;
    for (let j = 0; j < k; j++) {
      const s0 = add(p, scale(e, chord * j));
      const s1 = add(p, scale(e, chord * (j + 1)));
      const mid = scale(add(s0, s1), 0.5);
      const cc = sub(mid, scale(outward, R - sag));
      const a0 = Math.atan2(s0.y - cc.y, s0.x - cc.x);
      const a1 = Math.atan2(s1.y - cc.y, s1.x - cc.x);
      const via = Math.atan2(outward.y, outward.x);
      // Sweep through the bulge.
      const wrap = (x: number): number => ((x % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
      const up = wrap(a1 - a0);
      const ccw = wrap(via - a0) <= up;
      out.push({ c: cc, r: R, a0, a1: ccw ? a0 + up : a0 - wrap(a0 - a1), ccw });
    }
  }
  return out;
}

export function drawCloud(d: DrawingBuilder, c: RevisionCloud): void {
  const color = c.color ?? ANNO_COLOR;
  for (const a of cloudArcs(c)) d.arc(a.c, a.r, a.a0, a.a1, { stroke: { color, width: c.weight ?? 1.25 }, ccw: a.ccw });
  if (c.tag) {
    // Delta symbol with the revision number at the top-right corner.
    let best = c.pts[0];
    for (const p of c.pts) if (p.x - p.y > best.x - best.y) best = p;
    const s = Math.max(10, c.arc * 0.9);
    const at = add(best, { x: s * 0.6, y: -s * 0.6 });
    d.polygon([{ x: at.x, y: at.y - s * 0.62 }, { x: at.x + s * 0.6, y: at.y + s * 0.42 }, { x: at.x - s * 0.6, y: at.y + s * 0.42 }], { fill: '#ffffff', stroke: { color, width: 1 } });
    d.text({ x: at.x, y: at.y + s * 0.08 }, c.tag, { size: s * 0.42, color, bold: true, align: 'center', baseline: 'middle' });
  }
}

// ---------------------------------------------------------------------------
// Labels

/** Window/door size code like Chief's labels: 36" × 80" -> "3068". */
export function sizeCode(width: number, height: number): string {
  const part = (v: number): string => {
    const ft = Math.floor(Math.round(v) / 12);
    const inch = Math.round(v) - ft * 12;
    return `${ft}${inch}`;
  };
  return `${part(width)}${part(height)}`;
}

/** The text a label shows for its target (its name, or a size code for doors and windows). */
export function labelText(app: App, l: LabelNote): string {
  if (l.text?.trim()) return l.text;
  const { type, id } = l.target;
  if (type === 'opening') {
    const o = app.store.opening(id);
    if (o) return sizeCode(o.width, o.height);
  }
  if (type === 'object') {
    const o = app.store.object(id);
    if (o) return o.label || catalog.get(o.catalogId)?.name || 'Object';
  }
  try {
    return entityTypes.get(type)?.title(app, id) ?? type;
  } catch {
    return type;
  }
}

/** Where a label's leader points: the live position of its target, else the stored tip. */
export function labelTip(app: App, l: LabelNote): Vec2 {
  const { type, id } = l.target;
  if (type === 'wall') {
    const w = app.store.wall(id);
    if (w) return scale(add(w.a, w.b), 0.5);
  } else if (type === 'opening') {
    const o = app.store.opening(id);
    const w = o && app.store.wall(o.wallId);
    if (o && w) return openingPoint(w, o, 'c', 0);
  } else if (type === 'object') {
    const o = app.store.object(id);
    if (o) return { x: o.x, y: o.y };
  } else if (type === 'room') {
    const r = app.store.room(id);
    if (r) return labelPoint(r.inner);
  }
  return l.tip;
}

export function drawLabel(app: App, d: DrawingBuilder, l: LabelNote): void {
  const color = l.color ?? ANNO_COLOR;
  const text = labelText(app, l);
  const tip = labelTip(app, l);
  const { hw, hh } = textHalfSize(text, l.size);
  d.text(l.at, text, { size: l.size, color, align: 'center', baseline: 'middle' });
  if (dist(tip, l.at) < hw + l.size) return;
  // Leader from the side of the text facing the target, with a short shoulder.
  const side = tip.x < l.at.x ? -1 : 1;
  const shoulder = { x: l.at.x + side * (hw + l.size * 0.3), y: l.at.y + Math.min(hh * 0.2, l.size * 0.1) };
  const knee = { x: shoulder.x + side * l.size * 0.9, y: shoulder.y };
  d.poly([shoulder, knee, tip], { stroke: { color, width: 0.75 } });
  drawMark(d, tip, sub(tip, knee), l.arrow ?? 'dot', l.size * 0.8, color);
}

registerDrawer({
  id: 'annotations',
  order: 86,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const list = app.store.data.annotations;
    if (!list?.length) return;
    const north = app.store.data.settings.northAngle ?? 0;
    for (const a of list) {
      // North arrows show on every floor.
      if (a.kind !== 'north' && a.levelId !== level.id) continue;
      if (editingIds.has(a.id)) continue;
      const ref = { type: ENTITY_OF[a.kind], id: a.id };
      d.with({ layer: LAYER_OF[a.kind], ref, pick: a.kind === 'text' || a.kind === 'callout' || a.kind === 'label' ? PICK_TEXT : PICK_ANNO }, () => {
        switch (a.kind) {
          case 'text':
            drawTextNote(d, a);
            break;
          case 'callout':
            drawCallout(d, a);
            break;
          case 'arrow':
            drawArrow(d, a);
            break;
          case 'north':
            drawNorthArrow(d, a, north);
            break;
          case 'cloud':
            drawCloud(d, a);
            break;
          case 'label':
            drawLabel(app, d, a);
            break;
        }
      });
    }
  },
});
