// Plan drawing of pipes and ducts: colour-coded single lines for pipes
// (cold blue, hot red, drain green dashed, vent grey dashed, gas yellow
// dash-dot) with fitting dots, riser symbols and size labels; ducts as double
// lines with diagonal hatching (flex ducts wavy).

import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import {
  ductShape,
  elbowPoints,
  isDuct,
  kindInfo,
  longestSegment,
  offsetPolyline,
  runLabel,
  runWidth,
  type MepRun,
} from './model';

export interface RunDrawOptions {
  /** Pixels per inch the drawing is viewed at. */
  zoom: number;
  metric: boolean;
  /** Tee points of this run (fitting dots where it joins another run). */
  tees?: Vec2[];
  /** Height of the run's centerline above its level's floor (decides riser up/down symbols). */
  heightAboveFloor: number;
  /** Tool preview: lighter, no label background. */
  preview?: boolean;
}

/** '#rrggbb' -> 'rgba(r,g,b,a)'. */
export function withAlpha(hex: string, a: number): string {
  const h = hex.replace('#', '');
  const n = parseInt(h.length === 3 ? h.replace(/(.)/g, '$1$1') : h, 16);
  return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${a})`;
}

const clamp = (n: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, n));

/** Draw one run into the builder (layer/ref are the caller's). */
export function drawRun(d: DrawingBuilder, run: MepRun, opts: RunDrawOptions): void {
  if (run.pts.length < 2) return;
  if (isDuct(run)) drawDuct(d, run, opts);
  else drawPipe(d, run, opts);
  drawRisers(d, run, opts);
  drawLabel(d, run, opts);
}

function drawPipe(d: DrawingBuilder, run: MepRun, opts: RunDrawOptions): void {
  const info = kindInfo(run.kind);
  const color = opts.preview ? withAlpha(info.color, 0.85) : info.color;
  d.poly(run.pts, { stroke: { color, width: info.width, dash: info.dash } });
  // Fitting dots: a constant ~2.2 px on the page, never bigger than 3".
  const r = clamp(2.2 / Math.max(opts.zoom, 0.01), 0.6, 3);
  for (const p of elbowPoints(run.pts)) d.circle(p, r, { fill: color });
  for (const p of opts.tees ?? []) d.circle(p, r * 1.15, { fill: color });
}

function drawDuct(d: DrawingBuilder, run: MepRun, opts: RunDrawOptions): void {
  const info = kindInfo(run.kind);
  const w = runWidth(run);
  const half = w / 2;
  const pts = run.pts;
  const left = offsetPolyline(pts, half);
  const right = offsetPolyline(pts, -half);
  const color = opts.preview ? withAlpha(info.color, 0.85) : info.color;
  const flex = run.kind === 'flex-duct';
  const fill = opts.preview ? 'rgba(47,125,225,0.10)' : 'rgba(255,255,255,0.55)';
  // Per-segment bodies: hatched diagonally relative to the run (supply one way, return the other).
  for (let i = 0; i + 1 < pts.length; i++) {
    const quad = [left[i], left[i + 1], right[i + 1], right[i]];
    const ang = (-Math.atan2(pts[i + 1].y - pts[i].y, pts[i + 1].x - pts[i].x) * 180) / Math.PI;
    if (flex) d.polygon(quad, { fill });
    else
      d.polygon(quad, {
        fill,
        hatch: { spacing: clamp(w * 0.45, 2.5, 8), angle: ang + (run.kind === 'return-duct' ? -45 : 45), color: withAlpha(info.color, 0.5) },
      });
  }
  const stroke = { color, width: 1 };
  if (flex) {
    for (let i = 0; i + 1 < pts.length; i++) {
      d.poly(wavy(left[i], left[i + 1], w), { stroke: { color, width: 0.9 } });
      d.poly(wavy(right[i], right[i + 1], w), { stroke: { color, width: 0.9 } });
    }
  } else {
    d.poly(left, { stroke });
    d.poly(right, { stroke });
  }
  d.line(left[0], right[0], stroke);
  d.line(left[left.length - 1], right[right.length - 1], stroke);
  // Round ducts: a thin centerline marks them apart from rectangular ones.
  if (!flex && ductShape(run) === 'round') d.poly(pts, { stroke: { color: withAlpha(info.color, 0.6), width: 0.5, dash: [8, 3, 2, 3] } });
}

/** A gently corrugated line from a to b (flex duct jacket), zero at both ends. */
function wavy(a: Vec2, b: Vec2, w: number): Vec2[] {
  const L = Math.hypot(b.x - a.x, b.y - a.y);
  if (L < 1e-6) return [a, b];
  const u = { x: (b.x - a.x) / L, y: (b.y - a.y) / L };
  const n = { x: -u.y, y: u.x };
  const lambda = clamp(w * 0.45, 2, 6);
  const waves = Math.max(1, Math.round(L / lambda));
  const amp = clamp(w * 0.07, 0.3, 1.2);
  const steps = waves * 8;
  const out: Vec2[] = [];
  for (let k = 0; k <= steps; k++) {
    const s = (k / steps) * L;
    const o = amp * Math.sin((2 * Math.PI * waves * k) / steps);
    out.push({ x: a.x + u.x * s + n.x * o, y: a.y + u.y * s + n.y * o });
  }
  return out;
}

/** Riser symbols: a circle with a dot (turns up) or a slash (turns down); ducts a box with an X or a slash. */
function drawRisers(d: DrawingBuilder, run: MepRun, opts: RunDrawOptions): void {
  const info = kindInfo(run.kind);
  const color = info.color;
  const ends: { p: Vec2; rise: number | undefined }[] = [
    { p: run.pts[0], rise: run.riseStart },
    { p: run.pts[run.pts.length - 1], rise: run.riseEnd },
  ];
  for (const e of ends) {
    if (typeof e.rise !== 'number') continue;
    const up = e.rise > opts.heightAboveFloor;
    if (isDuct(run)) {
      const h = runWidth(run) / 2;
      const c = e.p;
      const box = [
        { x: c.x - h, y: c.y - h },
        { x: c.x + h, y: c.y - h },
        { x: c.x + h, y: c.y + h },
        { x: c.x - h, y: c.y + h },
      ];
      if (ductShape(run) === 'round') d.circle(c, h, { stroke: { color, width: 1 }, fill: 'rgba(255,255,255,0.7)' });
      else d.polygon(box, { stroke: { color, width: 1 }, fill: 'rgba(255,255,255,0.7)' });
      const k = ductShape(run) === 'round' ? h * 0.7 : h;
      d.line({ x: c.x - k, y: c.y - k }, { x: c.x + k, y: c.y + k }, { color, width: 0.75 });
      if (up) d.line({ x: c.x - k, y: c.y + k }, { x: c.x + k, y: c.y - k }, { color, width: 0.75 });
      continue;
    }
    const r = Math.max(1.5, runWidth(run) * 0.62);
    d.circle(e.p, r, { stroke: { color, width: 1 }, fill: '#ffffff' });
    if (up) d.circle(e.p, r * 0.38, { fill: color });
    else {
      const k = r * 0.7071;
      d.line({ x: e.p.x - k, y: e.p.y + k }, { x: e.p.x + k, y: e.p.y - k }, { color, width: 1 });
    }
  }
}

/** Where along its longest leg each system puts its label, so side-by-side runs (hot beside cold) don't stack their labels. */
const LABEL_AT: Partial<Record<MepRun['kind'], number>> = { hot: 0.3, cold: 0.5, gas: 0.7, drain: 0.4, vent: 0.62 };

function drawLabel(d: DrawingBuilder, run: MepRun, opts: RunDrawOptions): void {
  const text = runLabel(run, opts.metric);
  const i = longestSegment(run.pts);
  const a = run.pts[i];
  const b = run.pts[i + 1];
  const L = Math.hypot(b.x - a.x, b.y - a.y);
  const duct = isDuct(run);
  const size = duct ? clamp(runWidth(run) * 0.42, 3, 5.5) : 4.5;
  const textW = text.length * size * 0.62;
  if (L < textW + (duct ? 6 : 10)) return;
  let ang = Math.atan2(b.y - a.y, b.x - a.x);
  if (ang > Math.PI / 2 + 1e-6) ang -= Math.PI;
  else if (ang < -Math.PI / 2 + 1e-6) ang += Math.PI;
  const margin = textW / 2 + (duct ? 3 : 5);
  const s = clamp((LABEL_AT[run.kind] ?? 0.5) * L, margin, L - margin) / L;
  const mid = { x: a.x + (b.x - a.x) * s, y: a.y + (b.y - a.y) * s };
  d.text(mid, text, {
    size,
    angle: ang,
    color: kindInfo(run.kind).color,
    bold: !duct,
    bg: opts.preview ? undefined : duct ? 'rgba(255,255,255,0.8)' : '#ffffff',
  });
}
