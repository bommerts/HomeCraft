// Composers for the CAD objects drawn directly on layout pages: lines with
// arrowheads, boxes, circles and ovals, revision clouds, manual dimensions
// and callouts (detail / section markers). Paper inches, y down. Pure.

import { BLACK, colorOr, parseColor, type Rgba } from './color';
import type { El, Rect, Seg } from './elements';
import { normRect } from './elements';
import { ellipseSegs, lineEl, MM, polyEl, PT, rectEl, stroke, textEl } from './els';
import { CAP_HEIGHT, fitSize, textWidth } from './fonts';
import type { CalloutItem, CircleItem, CloudItem, DimItem, LineItem, RectItem } from './model';

export interface CadResult {
  elements: El[];
  frame: Rect;
  extent: Rect;
}

/** Arrowhead length for a line weight (mm). */
export function arrowLength(weightMm: number): number {
  return Math.max(0.09, 0.125 * Math.sqrt(Math.max(0.5, Math.min(2.5, weightMm / 0.35))));
}

/** A filled arrowhead with its tip at (x, y), pointing along (ux, uy). */
export function arrowHead(x: number, y: number, ux: number, uy: number, len: number, color: Rgba): El {
  const hw = len * 0.32;
  const bx = x - ux * len;
  const by = y - uy * len;
  return polyEl(
    [
      { x, y },
      { x: bx - uy * hw, y: by + ux * hw },
      { x: bx + uy * hw, y: by - ux * hw },
    ],
    true,
    { fill: color, stroke: stroke(color, 0.1 * MM) },
  );
}

export function composeLine(it: LineItem): CadResult {
  const c = colorOr(it.color, BLACK);
  const wd = Math.max(0.05, it.weight) * MM;
  const len = Math.hypot(it.w, it.h);
  const ux = len > 0 ? it.w / len : 1;
  const uy = len > 0 ? it.h / len : 0;
  const al = Math.min(arrowLength(it.weight), len * 0.45);
  // Shorten the line under each arrowhead so a wide line does not poke through the tip.
  const x1 = it.arrowStart ? ux * al * 0.7 : 0;
  const y1 = it.arrowStart ? uy * al * 0.7 : 0;
  const x2 = it.arrowEnd ? it.w - ux * al * 0.7 : it.w;
  const y2 = it.arrowEnd ? it.h - uy * al * 0.7 : it.h;
  const out: El[] = [lineEl(x1, y1, x2, y2, { color: c, width: wd, cap: it.arrowStart || it.arrowEnd ? 'butt' : 'round', ...(it.dash ? { dash: [Math.max(0.08, wd * 8), Math.max(0.05, wd * 5)] } : {}) })];
  if (it.arrowStart) out.push(arrowHead(0, 0, -ux, -uy, al, c));
  if (it.arrowEnd) out.push(arrowHead(it.w, it.h, ux, uy, al, c));
  const r = normRect({ x: 0, y: 0, w: it.w, h: it.h });
  return { elements: out, frame: r, extent: r };
}

export function composeRect(it: RectItem): CadResult {
  const frame: Rect = { x: 0, y: 0, w: it.w, h: it.h };
  const fill = it.fill ? parseColor(it.fill) ?? undefined : undefined;
  const st = it.weight > 0 ? stroke(colorOr(it.color, BLACK), it.weight * MM) : undefined;
  return { elements: [rectEl(frame, { ...(st ? { stroke: st } : {}), ...(fill ? { fill } : {}) })], frame, extent: frame };
}

export function composeCircle(it: CircleItem): CadResult {
  const frame: Rect = { x: 0, y: 0, w: it.w, h: it.h };
  const fill = it.fill ? parseColor(it.fill) ?? undefined : undefined;
  const st = it.weight > 0 ? stroke(colorOr(it.color, BLACK), it.weight * MM) : undefined;
  return { elements: [{ t: 'path', segs: ellipseSegs(frame), ...(st ? { stroke: st } : {}), ...(fill ? { fill } : {}) }], frame, extent: frame };
}

/** Scalloped outline around a rect: arcs bulging outward along each edge. */
export function cloudSegs(r: Rect, arc?: number): Seg[] {
  const R = normRect(r);
  const a = arc ?? Math.max(0.12, Math.min(0.45, Math.min(R.w, R.h) / 4));
  const corners = [
    { x: R.x, y: R.y },
    { x: R.x + R.w, y: R.y },
    { x: R.x + R.w, y: R.y + R.h },
    { x: R.x, y: R.y + R.h },
  ];
  const segs: Seg[] = [{ k: 'M', x: corners[0].x, y: corners[0].y }];
  for (let i = 0; i < 4; i++) {
    const p = corners[i];
    const q = corners[(i + 1) % 4];
    const len = Math.hypot(q.x - p.x, q.y - p.y);
    if (len < 1e-9) continue;
    const ux = (q.x - p.x) / len;
    const uy = (q.y - p.y) / len;
    // Clockwise on screen (y down): outward is to the left of the travel direction.
    const ox = uy;
    const oy = -ux;
    const n = Math.max(1, Math.round(len / a));
    const c = len / n;
    for (let j = 0; j < n; j++) {
      const sx = p.x + ux * c * j;
      const sy = p.y + uy * c * j;
      const ex = sx + ux * c;
      const ey = sy + uy * c;
      const b = c * 0.55;
      segs.push({ k: 'C', x1: sx + ox * b, y1: sy + oy * b, x2: ex + ox * b, y2: ey + oy * b, x: ex, y: ey });
    }
  }
  segs.push({ k: 'Z' });
  return segs;
}

export function composeCloud(it: CloudItem): CadResult {
  const frame = normRect({ x: 0, y: 0, w: it.w, h: it.h });
  const segs = cloudSegs(frame);
  const bulge = Math.max(0.12, Math.min(0.45, Math.min(frame.w, frame.h) / 4)) * 0.45;
  return {
    elements: [{ t: 'path', segs, stroke: { ...stroke(colorOr(it.color, BLACK), Math.max(0.05, it.weight) * MM), join: 'round' } }],
    frame,
    extent: { x: frame.x - bulge, y: frame.y - bulge, w: frame.w + 2 * bulge, h: frame.h + 2 * bulge },
  };
}

/**
 * A manual dimension from (0, 0) to (w, h) in item coordinates, its line
 * `offset` to the left of that direction (above, for a left-to-right
 * dimension). `ratio` = paper inches per measured inch (1 on the page, the
 * drawing scale over a view); `format` turns the measured length into text.
 */
export function composeDim(it: DimItem, ratio: number, format: (inches: number) => string): CadResult {
  const len = Math.hypot(it.w, it.h);
  const ux = len > 1e-9 ? it.w / len : 1;
  const uy = len > 1e-9 ? it.h / len : 0;
  const nx = uy;
  const ny = -ux;
  const o = it.offset;
  const sgn = o < 0 ? -1 : 1;
  const gap = 1 / 16;
  const ext = 1 / 16;
  const ink = BLACK;
  const thin = stroke(ink, 0.18 * MM);
  const out: El[] = [];
  const ax = nx * o;
  const ay = ny * o;
  const bx = it.w + nx * o;
  const by = it.h + ny * o;
  // Extension lines (from a small gap off the measured point to just past the dimension line).
  if (Math.abs(o) > gap) {
    out.push(lineEl(nx * gap * sgn, ny * gap * sgn, ax + nx * ext * sgn, ay + ny * ext * sgn, thin));
    out.push(lineEl(it.w + nx * gap * sgn, it.h + ny * gap * sgn, bx + nx * ext * sgn, by + ny * ext * sgn, thin));
  }
  // Dimension line, run a little past the ticks.
  const over = 1 / 16;
  out.push(lineEl(ax - ux * over, ay - uy * over, bx + ux * over, by + uy * over, thin));
  // Architectural ticks: heavy 45° slashes.
  const t = 1 / 16;
  const tx = (ux + nx) * Math.SQRT1_2 * t;
  const ty = (uy + ny) * Math.SQRT1_2 * t;
  const tick = stroke(ink, 0.35 * MM);
  out.push(lineEl(ax - tx, ay - ty, ax + tx, ay + ty, tick), lineEl(bx - tx, by - ty, bx + tx, by + ty, tick));
  // Text above the line, readable (never upside down).
  let ang = Math.atan2(uy, ux);
  if (ang > Math.PI / 2 + 1e-6 || ang <= -Math.PI / 2 + 1e-6) ang += ang > 0 ? -Math.PI : Math.PI;
  const upx = Math.sin(ang);
  const upy = -Math.cos(ang);
  const size = Math.max(3, it.fontSize) * PT;
  const text = format(len / Math.max(ratio, 1e-9));
  const mx = (ax + bx) / 2 + upx * size * 0.35;
  const my = (ay + by) / 2 + upy * size * 0.35;
  out.push(textEl(mx, my, text, size, { align: 'center', angle: ang }));
  // Extent: the measured points, the dimension line and the text.
  const tw = textWidth(text, size) / 2;
  const xs = [0, it.w, ax, bx, mx + Math.cos(ang) * tw + upx * size, mx - Math.cos(ang) * tw + upx * size];
  const ys = [0, it.h, ay, by, my + Math.sin(ang) * tw + upy * size, my - Math.sin(ang) * tw + upy * size];
  const x0 = Math.min(...xs);
  const y0 = Math.min(...ys);
  const extent = { x: x0, y: y0, w: Math.max(...xs) - x0, h: Math.max(...ys) - y0 };
  return { elements: out, frame: normRect({ x: 0, y: 0, w: it.w, h: it.h }), extent };
}

export function composeCallout(it: CalloutItem): CadResult {
  const frame: Rect = { x: 0, y: 0, w: it.w, h: it.h };
  const s = stroke(BLACK, Math.max(0.05, it.weight) * MM);
  const out: El[] = [];
  const cx = it.w / 2;
  const cy = it.h / 2;
  const d = Math.min(Math.abs(it.w), Math.abs(it.h));
  const r = d / 2;
  let inner = d * 0.72;
  const size0 = Math.max(3, it.fontSize) * PT;
  switch (it.shape) {
    case 'box':
      out.push(rectEl(frame, { stroke: s, fill: { r: 255, g: 255, b: 255, a: 1 } }));
      inner = Math.abs(it.w) * 0.86;
      break;
    case 'hexagon': {
      const pts = Array.from({ length: 6 }, (_, i) => ({ x: cx + r * Math.cos((i * Math.PI) / 3), y: cy + r * Math.sin((i * Math.PI) / 3) }));
      out.push(polyEl(pts, true, { stroke: s, fill: { r: 255, g: 255, b: 255, a: 1 } }));
      break;
    }
    default:
      out.push({ t: 'path', segs: ellipseSegs({ x: cx - r, y: cy - r, w: d, h: d }), stroke: s, fill: { r: 255, g: 255, b: 255, a: 1 } });
  }
  if (it.shape === 'split') {
    out.push(lineEl(cx - r, cy, cx + r, cy, s));
    const half = r * 0.62;
    const top = it.text || '';
    const sub = it.sub || '';
    const ts = fitSize(top, inner * 0.92, Math.min(size0, half * 0.95), true);
    const ss = fitSize(sub, inner * 0.92, Math.min(size0 * 0.8, half * 0.8));
    if (top) out.push(textEl(cx, cy - r * 0.22, top, ts, { bold: true, align: 'center' }));
    if (sub) out.push(textEl(cx, cy + r * 0.22 + ss * CAP_HEIGHT, sub, ss, { align: 'center' }));
  } else if (it.text) {
    const lines = it.text.split('\n').slice(0, 3);
    const room = Math.abs(it.h) * (it.shape === 'box' ? 0.8 : 0.62);
    let size = Math.min(size0, room / (lines.length * 1.2));
    for (const l of lines) size = fitSize(l, inner, size, true);
    const lh = size * 1.2;
    const y0 = cy - ((lines.length - 1) * lh) / 2 + (size * CAP_HEIGHT) / 2;
    lines.forEach((l, i) => out.push(textEl(cx, y0 + i * lh, l, size, { bold: true, align: 'center' })));
  }
  return { elements: out, frame, extent: frame };
}
