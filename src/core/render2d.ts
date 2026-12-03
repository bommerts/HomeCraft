// Draws a display list (core/drawing.ts) to a 2D canvas, and hit-tests it.
// Everything here works in plan inches except stroke widths, dashes and `px`
// text sizes, which are screen pixels. Hit-testing and marquee helpers are
// pure functions (no DOM), so they can be unit-tested in node.

import type { EntityRef, Prim, Stroke, TextPrim } from './drawing';
import { primBounds } from './drawing';
import { closestOnSegment, pointInPolygon, Vec2 } from './geometry';

/** Maps plan inches to canvas CSS pixels: screen = (p - origin) * zoom. */
export interface Viewport {
  /** Pixels per inch. */
  zoom: number;
  /** Plan point at the canvas's top-left corner. */
  origin: Vec2;
}

export interface RenderOptions {
  /** Layer visibility; prims on hidden layers are skipped. Default: all visible. */
  visible?: (layer: string) => boolean;
  /** Global opacity for everything drawn (e.g. a ghosted level). */
  alpha?: number;
  /** Prims drawn at reduced opacity (e.g. the level below). */
  faded?: (p: Prim) => boolean;
  /** Redraw everything in one tint (selection / hover highlight). */
  highlight?: string;
  /**
   * With `highlight`: fills are drawn in this colour at `highlightFillAlpha`
   * (Chief's Selection Fill) instead of the tint at a fixed opacity.
   */
  highlightFill?: string;
  highlightFillAlpha?: number;
  /** Opacity of highlight lines (Chief's Selection Line opacity). Default 1. */
  highlightAlpha?: number;
  /**
   * Prims drawn as a reference (Chief's Reference Display, e.g. the floor
   * below): outlines only, in `referenceColor` at reduced opacity.
   */
  reference?: (p: Prim) => boolean;
  referenceColor?: string;
  /** Draw only the fills ('fill') or only the lines and text ('line'), e.g. to composite a selection fill once. */
  part?: 'fill' | 'line';
  /** Map every colour before drawing (e.g. black lines on a dark plan background). */
  mapColor?: (c: string) => string;
  /** Called when an image finishes loading so the caller can redraw. */
  onImageLoad?: () => void;
}

/** Chief's default Selection Line colour (Preferences > Colors); the editor uses the user's View Colors. */
export const SELECT_COLOR = '#0a64ff';
export const HOVER_COLOR = '#7a8699';

const FONT = '"Segoe UI", system-ui, -apple-system, sans-serif';

const MAX_IMAGE_CACHE = 64;
const EMPTY_DASH: number[] = [];
const images = new Map<string, HTMLImageElement>();
const imageWaiters = new Map<string, Set<() => void>>();

function imageFor(src: string, onLoad?: () => void): HTMLImageElement | null {
  let img = images.get(src);
  if (img) {
    // Refresh LRU order.
    images.delete(src);
    images.set(src, img);
  } else {
    img = new Image();
    img.decoding = 'async';
    const flush = (notify: boolean): void => {
      const set = imageWaiters.get(src);
      imageWaiters.delete(src);
      if (notify && set) for (const fn of set) fn();
    };
    img.addEventListener('load', () => flush(true), { once: true });
    img.addEventListener('error', () => flush(false), { once: true });
    img.src = src;
    images.set(src, img);
    while (images.size > MAX_IMAGE_CACHE) {
      const oldest = images.keys().next().value;
      if (oldest === undefined) break;
      images.delete(oldest);
      imageWaiters.delete(oldest);
    }
  }
  if (img.complete) return img.naturalWidth > 0 ? img : null;
  if (onLoad) {
    let set = imageWaiters.get(src);
    if (!set) imageWaiters.set(src, (set = new Set()));
    set.add(onLoad);
  }
  return null;
}

/** Release cached 2D images (e.g. when loading a different plan). */
export function clearRenderImageCache(): void {
  images.clear();
  imageWaiters.clear();
}

/**
 * Call `fn` whenever window.devicePixelRatio changes without the window
 * resizing (dragging it to a monitor with other scaling, changing Windows
 * display scaling, browser zoom), so canvases can re-render crisply.
 * Returns a function that stops watching.
 */
export function watchPixelRatio(fn: () => void): () => void {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return () => {};
  let mq: MediaQueryList | null = null;
  const onChange = (): void => {
    arm();
    fn();
  };
  const arm = (): void => {
    mq?.removeEventListener('change', onChange);
    mq = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
    mq.addEventListener('change', onChange);
  };
  arm();
  return () => mq?.removeEventListener('change', onChange);
}

/** Device-pixel-ratio aware canvas setup: subsequent drawing is in CSS pixels. */
export function beginFrame(ctx: CanvasRenderingContext2D, dpr = window.devicePixelRatio || 1): void {
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}

export function renderPrims(ctx: CanvasRenderingContext2D, prims: Prim[], vp: Viewport, opts: RenderOptions = {}): void {
  const z = vp.zoom;
  const sx = (p: Vec2): number => (p.x - vp.origin.x) * z;
  const sy = (p: Vec2): number => (p.y - vp.origin.y) * z;
  const map = opts.mapColor ?? ((c: string): string => c);
  const baseAlpha = opts.alpha ?? 1;
  const refColor = opts.referenceColor ?? '#e05050';
  const fills = opts.part !== 'line';
  const strokes = opts.part !== 'fill';
  const hasHighlightFill = !!(opts.highlight && opts.highlightFill);
  const hlFillAlpha = opts.highlightFillAlpha ?? 0.12;
  const fillAlpha = (pick: number | undefined): number => (hasHighlightFill ? hlFillAlpha : (pick ?? 1) <= 0 ? 0.16 : 0.55);
  const tracePoly = (pts: Vec2[], closed?: boolean): void => {
    ctx.beginPath();
    ctx.moveTo(sx(pts[0]), sy(pts[0]));
    for (let i = 1; i < pts.length; i++) ctx.lineTo(sx(pts[i]), sy(pts[i]));
    if (closed) ctx.closePath();
  };
  for (const prim of prims) {
    if (opts.visible && !opts.visible(prim.layer)) continue;
    const isRef = !!opts.reference?.(prim);
    if (isRef && (prim.k === 'text' || prim.k === 'image')) continue;
    const tint = isRef ? refColor : opts.highlight;
    // Selection fill (Chief): its own colour and opacity; otherwise the tint at a fixed opacity.
    const fillTint = isRef ? undefined : hasHighlightFill ? opts.highlightFill : tint;
    ctx.save();
    ctx.globalAlpha = baseAlpha * (isRef ? 0.6 : opts.faded?.(prim) ? 0.35 : 1);
    const lineAlpha = tint && !isRef ? opts.highlightAlpha ?? 1 : 1;
    try {
      if (prim.k === 'poly') {
        if (prim.pts.length < 2) continue;
        tracePoly(prim.pts, prim.closed);
        if (prim.fill && !isRef && fills) {
          const a = ctx.globalAlpha;
          if (fillTint) ctx.globalAlpha = a * fillAlpha(prim.pick);
          ctx.fillStyle = fillTint ?? map(prim.fill);
          ctx.fill();
          ctx.globalAlpha = a;
        }
        if (prim.hatch && !tint && prim.closed && fills) {
          ctx.save();
          ctx.clip();
          const hColor = map(prim.hatch.color);
          const hSpace = prim.hatch.spacing * z;
          let minX = Infinity;
          let minY = Infinity;
          let maxX = -Infinity;
          let maxY = -Infinity;
          for (const p of prim.pts) {
            const px = sx(p);
            const py = sy(p);
            if (px < minX) minX = px;
            if (py < minY) minY = py;
            if (px > maxX) maxX = px;
            if (py > maxY) maxY = py;
          }
          drawHatchBox(ctx, minX, minY, maxX, maxY, hSpace, prim.hatch.angle, hColor);
          if (prim.hatch.cross) drawHatchBox(ctx, minX, minY, maxX, maxY, hSpace, prim.hatch.angle + 90, hColor);
          ctx.restore();
          tracePoly(prim.pts, prim.closed);
        }
        ctx.globalAlpha *= lineAlpha;
        if (!strokes) continue;
        if (prim.stroke) {
          applyStroke(ctx, prim.stroke, z, tint, map, isRef);
          ctx.stroke();
        } else if (tint && (!prim.fill || isRef)) {
          ctx.strokeStyle = tint;
          ctx.lineWidth = isRef ? 1 : 2;
          ctx.stroke();
        }
      } else if (prim.k === 'arc') {
        ctx.beginPath();
        ctx.arc(sx(prim.c), sy(prim.c), Math.max(0, prim.r * z), prim.a0, prim.a1, !prim.ccw);
        if (prim.fill && !isRef && fills) {
          const a = ctx.globalAlpha;
          if (fillTint) ctx.globalAlpha = a * fillAlpha(prim.pick);
          ctx.fillStyle = fillTint ?? map(prim.fill);
          ctx.fill();
          ctx.globalAlpha = a;
        }
        ctx.globalAlpha *= lineAlpha;
        if (!strokes) continue;
        if (prim.stroke) {
          applyStroke(ctx, prim.stroke, z, tint, map, isRef);
          ctx.stroke();
        } else if (isRef) {
          ctx.strokeStyle = refColor;
          ctx.lineWidth = 1;
          ctx.stroke();
        }
      } else if (prim.k === 'text') {
        if (!strokes) continue;
        ctx.globalAlpha *= lineAlpha;
        drawText(ctx, prim, sx(prim.at), sy(prim.at), z, tint, map);
      } else if (prim.k === 'image') {
        if (!strokes) continue;
        const x = sx(prim.at);
        const y = sy(prim.at);
        ctx.translate(x, y);
        if (prim.angle) ctx.rotate(prim.angle);
        const img = imageFor(prim.src, opts.onImageLoad);
        if (img && !tint) {
          ctx.globalAlpha *= prim.opacity ?? 1;
          ctx.drawImage(img, 0, 0, prim.w * z, prim.h * z);
        }
        if (tint) {
          ctx.globalAlpha *= lineAlpha;
          ctx.strokeStyle = tint;
          ctx.lineWidth = 2;
          ctx.strokeRect(0, 0, prim.w * z, prim.h * z);
        }
      }
    } finally {
      ctx.restore();
    }
  }
}

function applyStroke(ctx: CanvasRenderingContext2D, s: Stroke, z: number, tint: string | undefined, map: (c: string) => string, reference = false): void {
  ctx.strokeStyle = tint ?? map(s.color);
  const w = s.planWidth !== undefined ? s.planWidth * z : s.width ?? 1;
  ctx.lineWidth = Math.max(reference ? Math.min(w, 1) : tint ? w + 1 : w, 0.5);
  ctx.setLineDash(s.dash ?? EMPTY_DASH);
  ctx.lineJoin = 'round';
  ctx.lineCap = 'butt';
}

const MAX_HATCH_LINES = 4000;

function drawHatchBox(ctx: CanvasRenderingContext2D, minX: number, minY: number, maxX: number, maxY: number, spacingPx: number, angleDeg: number, color: string): void {
  // Clamp huge off-screen polygons to the canvas bounds (in CSS pixels) when unrotated.
  const canvas = ctx.canvas;
  if (canvas && canvas.width > 0 && canvas.height > 0 && typeof ctx.getTransform === 'function') {
    const m = ctx.getTransform();
    if (m.b === 0 && m.c === 0 && m.a > 0 && m.d > 0) {
      const vx0 = -m.e / m.a;
      const vy0 = -m.f / m.d;
      const vx1 = (canvas.width - m.e) / m.a;
      const vy1 = (canvas.height - m.f) / m.d;
      if (maxX < vx0 || minX > vx1 || maxY < vy0 || minY > vy1) return;
      minX = Math.max(minX, vx0);
      minY = Math.max(minY, vy0);
      maxX = Math.min(maxX, vx1);
      maxY = Math.min(maxY, vy1);
    }
  }
  const R = Math.hypot(maxX - minX, maxY - minY) / 2 + spacingPx;
  if (!(spacingPx >= 2) || !Number.isFinite(R) || (2 * R) / spacingPx > MAX_HATCH_LINES) {
    // Too dense to read (or huge off-scale area): draw a light wash instead of hanging the canvas.
    ctx.fillStyle = color;
    ctx.globalAlpha *= 0.25;
    ctx.fill();
    return;
  }
  const cx = (minX + maxX) / 2;
  const cy = (minY + maxY) / 2;
  // Counter-clockwise on screen: negate the angle because y runs down.
  const a = (-angleDeg * Math.PI) / 180;
  const dx = Math.cos(a);
  const dy = Math.sin(a);
  const nx = -dy;
  const ny = dx;
  ctx.strokeStyle = color;
  ctx.lineWidth = 0.75;
  ctx.setLineDash(EMPTY_DASH);
  ctx.beginPath();
  for (let t = -R; t <= R; t += spacingPx) {
    const ox = cx + nx * t;
    const oy = cy + ny * t;
    ctx.moveTo(ox - dx * R, oy - dy * R);
    ctx.lineTo(ox + dx * R, oy + dy * R);
  }
  ctx.stroke();
}

function textPx(t: TextPrim, z: number): number {
  return t.px ?? t.size * z;
}

function drawText(ctx: CanvasRenderingContext2D, t: TextPrim, x: number, y: number, z: number, tint: string | undefined, map: (c: string) => string): void {
  const px = textPx(t, z);
  if (px < 3) return;
  ctx.font = `${t.italic ? 'italic ' : ''}${t.bold ? '600 ' : ''}${px}px ${FONT}`;
  ctx.textAlign = t.align ?? 'center';
  ctx.textBaseline = t.baseline === 'top' ? 'top' : t.baseline === 'bottom' ? 'bottom' : 'middle';
  ctx.translate(x, y);
  if (t.angle) ctx.rotate(t.angle);
  const lines = t.text.split('\n');
  const lh = px * 1.2;
  if (t.bg) {
    const w = Math.max(...lines.map((l) => ctx.measureText(l).width)) + px * 0.6;
    const h = lh * lines.length + px * 0.2;
    const left = ctx.textAlign === 'left' ? -px * 0.3 : ctx.textAlign === 'right' ? -w + px * 0.3 : -w / 2;
    const top = t.baseline === 'top' ? -px * 0.1 : t.baseline === 'bottom' ? -h + px * 0.1 : -h / 2;
    ctx.fillStyle = map(t.bg);
    ctx.fillRect(left, top, w, h);
  }
  ctx.fillStyle = tint ?? map(t.color ?? '#000000');
  const startY = t.baseline === 'top' ? 0 : t.baseline === 'bottom' ? -(lines.length - 1) * lh : (-(lines.length - 1) * lh) / 2;
  lines.forEach((line, i) => ctx.fillText(line, 0, startY + i * lh));
}

// ---------------------------------------------------------------------------
// Hit-testing (pure)

function rotate(p: Vec2, a: number): Vec2 {
  const c = Math.cos(a);
  const s = Math.sin(a);
  return { x: p.x * c - p.y * s, y: p.x * s + p.y * c };
}

/** Approximate box of a text prim in its own frame (relative to `at`, before rotation), in plan inches. */
function textBox(t: TextPrim, zoom: number): { x0: number; y0: number; x1: number; y1: number } {
  const size = t.px !== undefined ? t.px / Math.max(zoom, 1e-6) : t.size;
  const lines = t.text.split('\n');
  const w = Math.max(...lines.map((l) => l.length)) * size * 0.6;
  const h = size * 1.2 * lines.length;
  const align = t.align ?? 'center';
  const x0 = align === 'left' ? 0 : align === 'right' ? -w : -w / 2;
  const y0 = t.baseline === 'top' ? 0 : t.baseline === 'bottom' ? -h : -h / 2;
  return { x0, y0, x1: x0 + w, y1: y0 + h };
}

function arcContainsAngle(a0: number, a1: number, ccw: boolean | undefined, ang: number): boolean {
  const TAU = Math.PI * 2;
  const norm = (x: number): number => ((x % TAU) + TAU) % TAU;
  // Sweep from a0 to a1 in the drawing direction.
  const sweep = ccw ? a1 - a0 : a0 - a1;
  if (Math.abs(sweep) >= TAU - 1e-9) return true;
  const span = norm(sweep);
  const rel = ccw ? norm(ang - a0) : norm(a0 - ang);
  return rel <= span + 1e-9;
}

function strokeTol(prim: Prim, zoom: number): number {
  const s = (prim as { stroke?: { width?: number; planWidth?: number } }).stroke;
  if (!s) return 0;
  return s.planWidth !== undefined ? s.planWidth / 2 : (s.width ?? 1) / 2 / Math.max(zoom, 1e-6);
}

/**
 * Distance in plan inches from p to what a primitive draws (0 inside a closed
 * shape, an arc's filled disc, a text or image box); strokes count from
 * their edge. Boxes measure the larger of the two axis distances.
 */
export function primDistance(prim: Prim, p: Vec2, zoom = 1): number {
  const s = strokeTol(prim, zoom);
  let d = Infinity;
  if (prim.k === 'poly') {
    const pts = prim.pts;
    if (prim.closed && pts.length >= 3 && pointInPolygon(p, pts)) return 0;
    const n = prim.closed ? pts.length : pts.length - 1;
    for (let i = 0; i < n; i++) d = Math.min(d, closestOnSegment(p, pts[i], pts[(i + 1) % pts.length]).d);
  } else if (prim.k === 'arc') {
    const r = Math.hypot(p.x - prim.c.x, p.y - prim.c.y);
    const full = Math.abs(prim.a1 - prim.a0) >= Math.PI * 2 - 1e-9;
    if (prim.fill && full && r <= prim.r) return 0;
    if (arcContainsAngle(prim.a0, prim.a1, prim.ccw, Math.atan2(p.y - prim.c.y, p.x - prim.c.x))) d = Math.abs(r - prim.r);
    else
      for (const a of [prim.a0, prim.a1]) d = Math.min(d, Math.hypot(p.x - prim.c.x - Math.cos(a) * prim.r, p.y - prim.c.y - Math.sin(a) * prim.r));
  } else {
    const local = rotate({ x: p.x - prim.at.x, y: p.y - prim.at.y }, -(prim.angle ?? 0));
    const b = prim.k === 'text' ? textBox(prim, zoom) : { x0: 0, y0: 0, x1: prim.w, y1: prim.h };
    d = Math.max(b.x0 - local.x, local.x - b.x1, b.y0 - local.y, local.y - b.y1, 0);
  }
  return Math.max(0, d - s);
}

/** Does a primitive cover plan point p (within tol inches)? */
export function primHit(prim: Prim, p: Vec2, tol: number, zoom = 1): boolean {
  return primDistance(prim, p, zoom) <= tol;
}

interface HitCandidate {
  prim: Prim;
  /** 0: selectable (pick > 0) within tol; 1: selectable within `near`; 2: background (pick <= 0) within tol. */
  tier: number;
  pick: number;
  d: number;
  /** Draw order: later wins a tie. */
  i: number;
}

/** Negative when hit a ranks before hit b (see rankHits). */
function compareHits(a: HitCandidate, b: HitCandidate): number {
  if (a.tier !== b.tier) return a.tier - b.tier;
  if (a.tier === 1) {
    if (a.d !== b.d) return a.d - b.d;
    if (a.pick !== b.pick) return b.pick - a.pick;
  } else {
    if (a.pick !== b.pick) return b.pick - a.pick;
    if (a.d !== b.d) return a.d - b.d;
  }
  return b.i - a.i;
}

/**
 * Every entity at plan point p, best first, one primitive each (the one that
 * ranks it): selectable objects (pick > 0) within `tol` by highest `pick`,
 * then nearest, then drawn last; then (Chief's Snap Distance) selectable
 * objects within `near` by distance; then backgrounds (pick <= 0, rooms)
 * within `tol`, so a click inside a room near a wall still takes the wall.
 * `tol` and `near` are plan inches; `zoom` (px/inch) sizes pixel-based
 * strokes and text.
 */
export function rankHits(prims: Prim[], p: Vec2, tol: number, zoom = 1, near = tol): Prim[] {
  const best = new Map<string, HitCandidate>();
  const reach = Math.max(tol, near);
  for (let i = 0; i < prims.length; i++) {
    const prim = prims[i];
    if (!prim.ref) continue;
    const pick = prim.pick ?? 0;
    const d = primDistance(prim, p, zoom);
    if (d > (pick > 0 ? reach : tol)) continue;
    const c: HitCandidate = { prim, tier: pick <= 0 ? 2 : d <= tol ? 0 : 1, pick, d, i };
    const k = refKey(prim.ref);
    const old = best.get(k);
    if (!old || compareHits(c, old) < 0) best.set(k, c);
  }
  return [...best.values()].sort(compareHits).map((c) => c.prim);
}

/**
 * The top primitive with a `ref` under plan point p (the first of rankHits):
 * highest `pick` wins, then the nearest, then the one drawn last. With `near`
 * wider than `tol`, the nearest selectable primitive within it wins when no
 * selectable one is within `tol`.
 */
export function hitTest(prims: Prim[], p: Vec2, tol: number, zoom = 1, near = tol): Prim | null {
  let best: HitCandidate | null = null;
  const reach = Math.max(tol, near);
  for (let i = 0; i < prims.length; i++) {
    const prim = prims[i];
    if (!prim.ref) continue;
    const pick = prim.pick ?? 0;
    // Skip background or lower-tier primitives once we already have a better tier candidate.
    if (best && best.tier === 0 && pick <= 0) continue;
    const d = primDistance(prim, p, zoom);
    if (d > (pick > 0 ? reach : tol)) continue;
    const c: HitCandidate = { prim, tier: pick <= 0 ? 2 : d <= tol ? 0 : 1, pick, d, i };
    if (!best || compareHits(c, best) < 0) best = c;
  }
  return best ? best.prim : null;
}

export interface Rect {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

function primPoints(prim: Prim, zoom: number): Vec2[] {
  if (prim.k === 'poly') return prim.pts;
  if (prim.k === 'arc') {
    const full = Math.abs(prim.a1 - prim.a0) >= Math.PI * 2 - 1e-9;
    let sweep = prim.ccw ? prim.a1 - prim.a0 : prim.a0 - prim.a1;
    if (full) sweep = Math.PI * 2;
    else sweep = ((sweep % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2);
    const out: Vec2[] = [];
    const n = 24;
    for (let i = 0; i <= n; i++) {
      const a = prim.a0 + (prim.ccw ? 1 : -1) * (sweep * i) / n;
      out.push({ x: prim.c.x + Math.cos(a) * prim.r, y: prim.c.y + Math.sin(a) * prim.r });
    }
    return out;
  }
  if (prim.k === 'text') {
    const b = textBox(prim, zoom);
    return [
      { x: b.x0, y: b.y0 },
      { x: b.x1, y: b.y0 },
      { x: b.x1, y: b.y1 },
      { x: b.x0, y: b.y1 },
    ].map((q) => {
      const r = rotate(q, prim.angle ?? 0);
      return { x: r.x + prim.at.x, y: r.y + prim.at.y };
    });
  }
  return [
    { x: 0, y: 0 },
    { x: prim.w, y: 0 },
    { x: prim.w, y: prim.h },
    { x: 0, y: prim.h },
  ].map((q) => {
    const r = rotate(q, prim.angle ?? 0);
    return { x: r.x + prim.at.x, y: r.y + prim.at.y };
  });
}

const inRect = (p: Vec2, r: Rect): boolean => p.x >= r.minX && p.x <= r.maxX && p.y >= r.minY && p.y <= r.maxY;

function segmentsCross(a: Vec2, b: Vec2, c: Vec2, d: Vec2): boolean {
  const o = (p: Vec2, q: Vec2, r: Vec2): number => (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
  const d1 = o(c, d, a);
  const d2 = o(c, d, b);
  const d3 = o(a, b, c);
  const d4 = o(a, b, d);
  return ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0));
}

function primTouchesRect(prim: Prim, r: Rect, zoom: number): boolean {
  const pts = primPoints(prim, zoom);
  if (pts.some((p) => inRect(p, r))) return true;
  const corners = [
    { x: r.minX, y: r.minY },
    { x: r.maxX, y: r.minY },
    { x: r.maxX, y: r.maxY },
    { x: r.minX, y: r.maxY },
  ];
  const closed =
    prim.k === 'poly' ? !!prim.closed : prim.k === 'arc' ? !!prim.fill || Math.abs(prim.a1 - prim.a0) >= Math.PI * 2 - 1e-9 : true;
  if (closed && pts.length >= 3 && corners.some((c) => pointInPolygon(c, pts))) return true;
  const n = closed ? pts.length : pts.length - 1;
  for (let i = 0; i < n; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % pts.length];
    for (let j = 0; j < 4; j++) if (segmentsCross(a, b, corners[j], corners[(j + 1) % 4])) return true;
  }
  return false;
}

function primInsideRect(prim: Prim, r: Rect, zoom: number): boolean {
  return primPoints(prim, zoom).every((p) => inRect(p, r));
}

const refKey = (r: EntityRef): string => `${r.type}\u0000${r.id}`;

/**
 * Entities selected by a marquee: 'window' (dragged left to right) takes
 * entities whose every primitive lies inside the rectangle; 'crossing'
 * (right to left) takes entities with any primitive touching it.
 */
export function primsInRect(prims: Prim[], rect: Rect, mode: 'window' | 'crossing', zoom = 1): EntityRef[] {
  const groups = new Map<string, { ref: EntityRef; prims: Prim[] }>();
  for (const p of prims) {
    if (!p.ref) continue;
    const k = refKey(p.ref);
    let g = groups.get(k);
    if (!g) groups.set(k, (g = { ref: p.ref, prims: [] }));
    g.prims.push(p);
  }
  const out: EntityRef[] = [];
  for (const g of groups.values()) {
    const ok = mode === 'window' ? g.prims.every((p) => primInsideRect(p, rect, zoom)) : g.prims.some((p) => primTouchesRect(p, rect, zoom));
    if (ok) out.push(g.ref);
  }
  return out;
}

/** Center of the bounds of all prims owned by any of `refs`, or null. */
export function refsCenter(prims: Prim[], refs: EntityRef[]): Vec2 | null {
  const keys = new Set(refs.map(refKey));
  const b = primBounds(prims.filter((p) => p.ref && keys.has(refKey(p.ref))));
  return b ? { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 } : null;
}

/**
 * Render prims into a new canvas of the given CSS size, fitted with padding
 * (used for library thumbnails).
 */
export function renderThumbnail(prims: Prim[], width: number, height: number, opts: { padding?: number; background?: string } = {}): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);
  canvas.style.width = `${width}px`;
  canvas.style.height = `${height}px`;
  const ctx = canvas.getContext('2d');
  if (!ctx) return canvas;
  beginFrame(ctx, dpr);
  if (opts.background) {
    ctx.fillStyle = opts.background;
    ctx.fillRect(0, 0, width, height);
  }
  const b = primBounds(prims.filter((p) => p.k !== 'text'));
  if (!b) return canvas;
  const pad = opts.padding ?? 6;
  const bw = Math.max(b.maxX - b.minX, 1);
  const bh = Math.max(b.maxY - b.minY, 1);
  const zoom = Math.min((width - pad * 2) / bw, (height - pad * 2) / bh);
  const origin = { x: (b.minX + b.maxX) / 2 - width / 2 / zoom, y: (b.minY + b.maxY) / 2 - height / 2 / zoom };
  renderPrims(ctx, prims, { zoom, origin });
  return canvas;
}
