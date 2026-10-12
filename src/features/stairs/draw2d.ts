// Plan symbols. On its own floor a stair shows its outline and tread lines,
// railings with newel posts, a walkline with an arrow and "UP", and a break
// line about 4' above the floor (or at its Distance from Start); past the
// break is dashed (Current Floor Display: Normal / Outline / Nothing). On the
// floor above, the part past the break shows solid with "DN" (and the part
// before it per Floor Above Display, default Nothing). Ramps show an
// arrow; landings a plain platform. Railing walls (and stairwell guards) are
// a thin double line with a dashed centre line and newel squares.

import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { App } from '../../core/app';
import { footprint, toPlan, type Piece } from './layout';
import type { StairInfo } from './heights';
import { WALL_RAIL_CLEAR, openLandingEdges, railInsetOf } from './build3d';
import { HANDRAIL_WIDTH, WALKLINE, type BreakDisplay } from './model';
import { stairRails } from './railsides';

const RAIL_INSET = 1.75;

export type SymbolMode = 'below' | 'above' | 'preview';

export const INK = '#2a2925';
const INK_SOFT = '#55524a';
const DASHED = '#6b675e';
const PREVIEW = '#2f7de1';

interface Pen {
  outline: Stroke;
  tread: Stroke;
  walk: Stroke;
  rail: Stroke;
  fill: string | null;
  text: string;
}

/** Pens for a part of a stair: preview, dashed (Outline: past the break on its own floor) or normal. */
function pens(mode: SymbolMode, dashed: boolean): Pen {
  if (mode === 'preview') {
    return {
      outline: { color: PREVIEW, width: 1.25 },
      tread: { color: PREVIEW, width: 0.75 },
      walk: { color: PREVIEW, width: 0.75 },
      rail: { color: PREVIEW, width: 0.6 },
      fill: 'rgba(47,125,225,0.10)',
      text: PREVIEW,
    };
  }
  if (dashed) {
    return {
      outline: { color: DASHED, width: 1, dash: [6, 4] },
      tread: { color: DASHED, width: 0.6, dash: [4, 3] },
      walk: { color: DASHED, width: 0.75, dash: [4, 3] },
      rail: { color: DASHED, width: 0.5, dash: [4, 3] },
      fill: 'rgba(255,255,255,0.55)',
      text: INK,
    };
  }
  return {
    outline: { color: INK, width: 1.25 },
    tread: { color: INK_SOFT, width: 0.75 },
    walk: { color: INK, width: 0.75 },
    rail: { color: INK_SOFT, width: 0.6 },
    fill: '#ffffff',
    text: INK,
  };
}

/** Clip a polygon to the half-plane dot(p - o, n) <= 0 (keep = -1) or >= 0 (keep = 1). */
function clipHalf(poly: Vec2[], o: Vec2, n: Vec2, keep: 1 | -1): Vec2[] {
  const f = (p: Vec2): number => keep * dot(sub(p, o), n);
  const out: Vec2[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const fp = f(p);
    const fq = f(q);
    if (fp >= 0) out.push(p);
    if (fp >= 0 !== fq >= 0) {
      const t = fp / (fp - fq);
      out.push({ x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t });
    }
  }
  return out;
}

/** Draws one stair's symbol in plan coordinates. */
export function drawStairSymbol(d: DrawingBuilder, app: App | null, info: StairInfo, mode: SymbolMode): void {
  const { s, L, f } = info;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  // Stairs drawn down (DN) show whole on their floor, like the part seen from above.
  const down = !!s.down && mode !== 'above';
  const brk = s.breakline === false || s.type === 'spiral' || mode === 'preview' || down ? null : L.brk;
  const polys = footprint(L);

  // Where an element (in piece `pi`) sits relative to the break: split segments at it.
  type Part = { a: Vec2; b: Vec2; after: boolean };
  const split = (a: Vec2, b: Vec2, pi: number): Part[] => {
    if (!brk) return [{ a, b, after: false }];
    if (pi < brk.piece) return [{ a, b, after: false }];
    if (pi > brk.piece || !brk.normal) return [{ a, b, after: true }];
    const fa = dot(sub(a, brk.a), brk.normal);
    const fb = dot(sub(b, brk.a), brk.normal);
    if (fa <= 0 && fb <= 0) return [{ a, b, after: false }];
    if (fa >= 0 && fb >= 0) return [{ a, b, after: true }];
    const t = fa / (fa - fb);
    const m = { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
    return [
      { a, b: m, after: fa > 0 },
      { a: m, b, after: fb > 0 },
    ];
  };
  // Chief's Current Floor Display (past the break, on the stair's floor) and
  // Floor Above Display (before the break, seen from the floor above).
  const look = (after: boolean): BreakDisplay => {
    if (!brk || mode === 'preview') return 'normal';
    if (mode === 'below') return after ? s.breakAfter ?? 'outline' : 'normal';
    return after ? 'normal' : s.breakBefore ?? 'nothing';
  };
  const show = (after: boolean): boolean => look(after) !== 'nothing';
  const penOf = (after: boolean): Pen => pens(mode, mode !== 'preview' && look(after) === 'outline');
  const line = (a: Vec2, b: Vec2, pi: number, which: 'outline' | 'tread' | 'walk' | 'rail'): void => {
    for (const part of split(a, b, pi)) {
      if (!show(part.after) || dist(part.a, part.b) < 0.01) continue;
      d.line(P(part.a), P(part.b), penOf(part.after)[which]);
    }
  };

  // Fills (also what makes the stair clickable).
  L.pieces.forEach((_piece, pi) => {
    const poly = polys[pi];
    if (poly.length < 3 || Math.abs(polyArea(poly)) < 0.5) return;
    if (brk && pi === brk.piece && brk.normal) {
      for (const keep of [-1, 1] as const) {
        const part = clipHalf(poly, brk.a, brk.normal, keep);
        const after = keep === 1;
        if (part.length >= 3 && show(after)) {
          const fill = penOf(after).fill;
          if (fill) d.polygon(part.map(P), { fill });
        }
      }
      return;
    }
    const after = !!brk && pi > brk.piece - (brk.normal ? 0 : 1);
    if (!show(after)) return;
    const fill = penOf(after).fill;
    if (fill) d.polygon(poly.map(P), { fill });
  });

  // Outlines and tread lines.
  L.pieces.forEach((piece, pi) => drawPiece(piece, pi, polys[pi], line));

  // Break line with its zigzag.
  if (brk) {
    const a = P(brk.a);
    const b = P(brk.b);
    const len = dist(a, b);
    const u = norm(sub(b, a));
    const n = perp(u);
    const m = scale(add(a, b), 0.5);
    const z = Math.min(4, len / 8);
    d.poly([a, sub(m, scale(u, z * 1.1)), add(sub(m, scale(u, z * 0.35)), scale(n, z * 1.5)), sub(add(m, scale(u, z * 0.35)), scale(n, z * 1.5)), add(m, scale(u, z * 1.1)), b], {
      stroke: { color: mode === 'preview' ? PREVIEW : INK, width: 1 },
    });
  }

  // Spiral centre column.
  if (L.arc && s.type === 'spiral') {
    const pen = penOf(false);
    d.circle(P({ x: 0, y: 0 }), L.arc.r0, { stroke: pen.outline, fill: pen.fill ?? undefined });
  }

  // Railings (handrail line and newel squares), per section.
  const rails = s.type === 'landing' ? null : stairRails(app?.store.data ?? null, info);
  const inset = railInsetOf(s);
  const newels = s.newels !== false;
  const hw = (s.newelWidth ?? (s.type === 'spiral' ? 2 : 3.5)) / 2;
  for (const side of rails ? [rails.left, rails.right] : []) {
    for (const seg of side.segs) {
      const off = scale(seg.inward, inset);
      line(add(seg.a, off), add(seg.b, off), seg.piece, 'rail');
    }
    for (const post of newels ? side.posts : []) {
      const touching = side.segs.filter((sg) => dist(sg.a, post.p) < 0.5 || dist(sg.b, post.p) < 0.5);
      let c = post.p;
      const ins: Vec2[] = [];
      for (const sg of touching) if (!ins.some((v) => Math.abs(v.x * sg.inward.y - v.y * sg.inward.x) < 0.5)) ins.push(sg.inward);
      for (const v of ins) c = add(c, scale(v, inset));
      const pi = touching[0]?.piece ?? 0;
      const after = split(c, c, pi)[0].after;
      if (!show(after)) continue;
      const pen = penOf(after);
      const u = touching[0] ? norm(sub(touching[0].b, touching[0].a)) : { x: 1, y: 0 };
      const n = perp(u);
      const h = hw;
      const sq = [add(add(c, scale(u, -h)), scale(n, -h)), add(add(c, scale(u, h)), scale(n, -h)), add(add(c, scale(u, h)), scale(n, h)), add(add(c, scale(u, -h)), scale(n, h))];
      d.polygon(sq.map(P), { stroke: { ...pen.outline, width: 0.75, dash: pen.outline.dash }, fill: mode === 'preview' ? undefined : '#ffffff' });
    }
  }

  // Railing at Wall: the handrail line just off the wall.
  if (rails) {
    const off = WALL_RAIL_CLEAR + (s.handrailWidth ?? HANDRAIL_WIDTH) / 2;
    for (const seg of rails.wall) line(add(seg.a, scale(seg.inward, off)), add(seg.b, scale(seg.inward, off)), seg.piece, 'rail');
  }

  // Landing railings on open edges (and edges set to Has Railing).
  if (s.type === 'landing' && app && mode !== 'preview') {
    for (const e of openLandingEdges(app.store.data, info)) {
      if (!s.railLeft && s.railEdges?.[`edge:${e.edge}`] !== 'on') continue;
      const off = scale(e.inward, RAIL_INSET + (s.railOffset ?? 0));
      d.line(add(e.a, off), add(e.b, off), penOf(false).rail);
    }
  }

  if (s.type === 'landing') return;

  // Chief's Walkline (Show Walkline): dashed, 12" from the right edge (curved: the inner edge).
  if (s.showWalkline && mode !== 'above') {
    const wl = { color: mode === 'preview' ? PREVIEW : '#2f7de1', width: 0.6, dash: [6, 3] };
    if (L.arc && s.type !== 'spiral') {
      const { a0, da, sign, m, r0 } = L.arc;
      const rw = r0 + Math.min(L.width, s.walkline ?? WALKLINE);
      const pts: Vec2[] = [];
      const steps = Math.max(8, m * 3);
      for (let k = 0; k <= steps; k++) {
        const phi = (m * da * k) / steps;
        pts.push(P({ x: rw * Math.cos(a0 + sign * phi), y: rw * Math.sin(a0 + sign * phi) }));
      }
      d.poly(pts, { stroke: wl });
    } else {
      for (const p of L.pieces) {
        if (p.kind !== 'flight' || p.len < 0.01) continue;
        const x = Math.max(0, p.width - Math.min(p.width, s.walkline ?? WALKLINE));
        const o = add(p.a, scale(p.across, x));
        d.line(P(o), P(add(o, scale(p.dir, p.len))), wl);
      }
    }
  }

  // Walkline with arrow, and the UP / DN label.
  const pen = pens(mode, false);
  const flat = L.path.flatMap((part) => part.pts.slice(0, -1).map((p, i) => ({ a: p, b: part.pts[i + 1], piece: part.piece })));
  if (!flat.length) return;
  const arrowSize = Math.min(8, Math.max(4, L.width * 0.16));
  if (mode === 'above' || down) {
    // From the top down to the break (or the whole way when there is none);
    // the arrow points down the stair where the visible part begins.
    let tip: { p: Vec2; dir: Vec2 } | null = null;
    for (const sgm of flat) {
      for (const part of split(sgm.a, sgm.b, sgm.piece)) {
        if (brk && !part.after) continue;
        line(part.a, part.b, sgm.piece, 'walk');
        if (!tip && dist(part.a, part.b) > 0.01) tip = { p: part.a, dir: norm(sub(sgm.a, sgm.b)) };
      }
    }
    if (!tip) return;
    arrowHead(d, P(tip.p), dirPlan(f, tip.dir), arrowSize, pen.walk.color);
    const last = flat[flat.length - 1];
    const back = norm(sub(last.a, last.b));
    label(d, P(add(last.b, scale(back, Math.min(dist(last.a, last.b) * 0.5, Math.max(7, L.t * 0.7))))), 'DN', pen.text);
    return;
  }
  for (const sgm of flat) line(sgm.a, sgm.b, sgm.piece, 'walk');
  const first = flat[0];
  // The arrow ends the visible walkline (at the break when nothing shows past it).
  let end: { p: Vec2; dir: Vec2; after: boolean } | null = null;
  for (const sgm of flat) {
    for (const part of split(sgm.a, sgm.b, sgm.piece)) {
      if (show(part.after) && dist(part.a, part.b) > 0.01) end = { p: part.b, dir: norm(sub(sgm.b, sgm.a)), after: part.after };
    }
  }
  d.circle(P(first.a), 1.25, { fill: pen.walk.color });
  if (end) arrowHead(d, P(end.p), dirPlan(f, end.dir), arrowSize, penOf(end.after).walk.color);
  const fwd = norm(sub(first.b, first.a));
  label(d, P(add(first.a, scale(fwd, Math.min(dist(first.a, first.b) * 0.5, Math.max(7, (s.type === 'ramp' ? 24 : L.t) * 0.7))))), 'UP', pen.text);
  if (s.type === 'ramp' && L.rise > 0) {
    // The slope, e.g. "1:12", at the middle of the ramp.
    const r = L.t / L.rise;
    const mid = add(first.a, scale(sub(first.b, first.a), 0.5));
    d.text(P(mid), `1:${Math.abs(r - Math.round(r)) < 0.05 ? Math.round(r) : r.toFixed(1)}`, { size: 5, color: pen.text, bg: 'rgba(255,255,255,0.9)' });
  }
}

function polyArea(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

function dirPlan(f: StairInfo['f'], v: Vec2): Vec2 {
  return { x: f.right.x * v.x + f.fwd.x * v.y, y: f.right.y * v.x + f.fwd.y * v.y };
}

function drawPiece(piece: Piece, pi: number, poly: Vec2[], line: (a: Vec2, b: Vec2, pi: number, which: 'outline' | 'tread' | 'walk' | 'rail') => void): void {
  if (piece.kind === 'flight') {
    if (piece.len < 0.01) return;
    const { a, dir, across, width, len } = piece;
    const r = add(a, scale(across, width));
    const end = scale(dir, len);
    line(a, add(a, end), pi, 'outline');
    line(r, add(r, end), pi, 'outline');
    line(a, r, pi, 'outline');
    line(add(a, end), add(r, end), pi, 'outline');
    for (let i = 1; i < piece.m; i++) {
      const o = scale(dir, i * piece.t);
      line(add(a, o), add(r, o), pi, 'tread');
    }
    return;
  }
  for (let i = 0; i < poly.length; i++) line(poly[i], poly[(i + 1) % poly.length], pi, 'outline');
}

function arrowHead(d: DrawingBuilder, tip: Vec2, dir: Vec2, size: number, color: string): void {
  const u = norm(dir);
  const n = perp(u);
  const back = sub(tip, scale(u, size));
  d.polygon([tip, add(back, scale(n, size * 0.38)), sub(back, scale(n, size * 0.38))], { fill: color });
}

function label(d: DrawingBuilder, at: Vec2, text: string, color: string): void {
  d.text(at, text, { size: 5.5, bold: true, color, bg: 'rgba(255,255,255,0.9)' });
}

// ---------------------------------------------------------------------------
// Railing symbol (railing walls and stairwell guards)

export interface RailingSymbol {
  /** The two faces (left and right lines). */
  left: [Vec2, Vec2];
  right: [Vec2, Vec2];
  /** Centre line. */
  a: Vec2;
  b: Vec2;
  posts: Vec2[];
  postSize: number;
  solid: boolean;
}

export function drawRailingSymbol(d: DrawingBuilder, r: RailingSymbol, opts: { ghost?: boolean; color?: string } = {}): void {
  const ink = opts.color ?? (opts.ghost ? '#a29e94' : INK);
  const outline = [r.left[0], r.left[1], r.right[1], r.right[0]];
  d.polygon(outline, { fill: opts.ghost ? undefined : r.solid ? '#d9d5cc' : '#ffffff' });
  d.line(r.left[0], r.left[1], { color: ink, width: opts.ghost ? 0.75 : 1 });
  d.line(r.right[0], r.right[1], { color: ink, width: opts.ghost ? 0.75 : 1 });
  if (opts.ghost) return;
  if (!r.solid) d.line(r.a, r.b, { color: INK_SOFT, width: 0.5, dash: [5, 3] });
  const u = norm(sub(r.b, r.a));
  const n = perp(u);
  const h = r.postSize / 2;
  for (const c of r.posts) {
    const sq = [add(add(c, scale(u, -h)), scale(n, -h)), add(add(c, scale(u, h)), scale(n, -h)), add(add(c, scale(u, h)), scale(n, h)), add(add(c, scale(u, -h)), scale(n, h))];
    d.polygon(sq, { fill: '#ffffff', stroke: { color: ink, width: 0.9 } });
  }
}

/** Post positions along a railing: both ends and intermediate posts at most `spacing` apart. */
export function railingPosts(a: Vec2, b: Vec2, spacing: number, ends: [boolean, boolean] = [true, true]): Vec2[] {
  const len = dist(a, b);
  const out: Vec2[] = [];
  if (ends[0]) out.push(a);
  if (spacing > 0 && len > spacing) {
    const k = Math.ceil(len / spacing);
    for (let i = 1; i < k; i++) out.push(add(a, scale(sub(b, a), i / k)));
  }
  if (ends[1]) out.push(b);
  return out;
}

