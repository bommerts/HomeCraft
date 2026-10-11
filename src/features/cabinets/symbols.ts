// Plan symbols for cabinets, drawn like a CAD cabinet plan: base and full
// height boxes in solid line (full height with an X), wall cabinets dashed
// with a diagonal, doors hinted with light 45° swings, sinks, faucets and
// cooktops drawn in the top. Countertop outlines and labels come from the
// cabinets drawers (they depend on neighbouring cabinets).

import type { DrawingBuilder, Stroke } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { cabinetFaces, fridgePanel } from './fronts';
import { bowlOutline, cooktopRect, cornerLeg, localFootprint, radiusArc, sinkLayout } from './shapes';
import { cornerTypeOf, hasCountertop, kindOf, propsOf, seatingOf, type PlanLike } from './spec';

export const INK = '#3d3a33';
const DETAIL = '#6f6a60';
const HINT = '#a8a397';

const solid: Stroke = { color: INK, width: 1 };
const dashed: Stroke = { color: INK, width: 0.9, dash: [6, 3] };
const thin: Stroke = { color: DETAIL, width: 0.6 };
const hint: Stroke = { color: HINT, width: 0.6, dash: [3, 2] };

function circle(c: Vec2, r: number, n = 20): Vec2[] {
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    out.push({ x: c.x + r * Math.cos(a), y: c.y + r * Math.sin(a) });
  }
  return out;
}

/** Door swing hints for the doors on a cabinet's faces. */
function swings(d: DrawingBuilder, plan: PlanLike | undefined, o: PlacedObject, local: (p: Vec2) => Vec2): void {
  for (const face of cabinetFaces(plan, o)) {
    const L = face.length;
    if (L < 1) continue;
    const u = { x: (face.b.x - face.a.x) / L, y: (face.b.y - face.a.y) / L };
    const n = { x: -u.y, y: u.x };
    const at = (s: number, out: number): Vec2 => local({ x: face.a.x + u.x * s + n.x * out, y: face.a.y + u.y * s + n.y * out });
    for (const it of face.items) {
      if (it.kind !== 'door') continue;
      const hingeS = it.hinge === 'left' ? it.x0 : it.x1;
      const dir = it.hinge === 'left' ? 1 : -1;
      const r = (it.x1 - it.x0) * 0.6;
      const pts: Vec2[] = [];
      const steps = 6;
      for (let i = 0; i <= steps; i++) {
        const a = (i / steps) * (Math.PI / 4);
        pts.push(at(hingeS + dir * r * Math.cos(a), r * Math.sin(a)));
      }
      d.poly(pts, { stroke: hint });
      d.line(at(hingeS, 0), pts[pts.length - 1], { color: HINT, width: 0.6 });
    }
  }
}

function sinks(d: DrawingBuilder, o: PlacedObject, local: (p: Vec2) => Vec2): void {
  const s = sinkLayout(o);
  if (!s) return;
  for (const b of s.bowls) {
    d.polygon(bowlOutline(b, 0, 28).map(local), { stroke: { color: INK, width: 0.8 }, fill: 'rgba(255,255,255,0.65)' });
    if (s.type !== 'vessel') {
      const inner = bowlOutline({ ...b, w: b.w * (b.oval ? 0.62 : 0.88), l: b.l * (b.oval ? 0.62 : 0.88), r: b.r * 0.8 }, 0, 24);
      d.polygon(inner.map(local), { stroke: thin });
    }
    if (s.type === 'single' || s.type === 'double') d.polygon(bowlOutline(b, 1.1, 28).map(local), { stroke: thin });
    d.polygon(circle({ x: b.cx, y: b.cy + (b.oval ? 0 : b.l * 0.15) }, 1.4, 12).map(local), { stroke: thin });
  }
  for (const f of s.faucets) {
    d.polygon(circle(f, 1.1, 12).map(local), { stroke: { color: INK, width: 0.7 }, fill: '#ffffff' });
    d.line(local({ x: f.x, y: f.y + 1.1 }), local({ x: f.x, y: f.y + (s.kind === 'kitchen' ? 6 : 4) }), { color: INK, width: 0.9 });
  }
}

/** Draw a cabinet's plan symbol (`plan` supplies dynamic defaults; may be undefined for thumbnails). */
export function drawCabinetSymbol(d: DrawingBuilder, plan: PlanLike | undefined, o: PlacedObject, local: (p: Vec2) => Vec2): void {
  const k = kindOf(o);
  if (!k) return;
  const fp = localFootprint(o);
  const pts = fp.pts.map(local);
  const w = o.width / 2;
  const dd = o.depth / 2;

  if (k.family === 'wall') {
    d.polygon(pts, { stroke: dashed });
    if (k.type === 'wall-corner') {
      const L = cornerLeg(o);
      d.line(local({ x: -w, y: -dd }), local({ x: (w + (-w + L)) / 2, y: (-dd + L + dd) / 2 }), { ...dashed, width: 0.7 });
    } else d.line(local({ x: -w, y: -dd }), local({ x: w, y: dd }), { ...dashed, width: 0.7 });
    if (k.type === 'wall-microwave' && propsOf(o).microwave !== false) {
      const md = Math.min(15.5, o.depth + 4);
      const mw = Math.min(29.9, o.width - 0.2) / 2;
      d.polygon(
        [
          { x: -mw, y: -dd },
          { x: mw, y: -dd },
          { x: mw, y: -dd + md },
          { x: -mw, y: -dd + md },
        ].map(local),
        { stroke: { color: DETAIL, width: 0.7, dash: [2, 2] } },
      );
    }
    return;
  }

  if (k.type === 'fridge') {
    const p = fridgePanel(o);
    for (const x of [-w, w - p]) {
      d.polygon(
        [
          { x, y: -dd },
          { x: x + p, y: -dd },
          { x: x + p, y: dd },
          { x, y: dd },
        ].map(local),
        { stroke: solid, fill: '#d9d5cc' },
      );
    }
    // The bridge cabinet above the refrigerator.
    const bw0 = -w + p;
    const bw1 = w - p;
    d.polygon(
      [
        { x: bw0, y: -dd },
        { x: bw1, y: -dd },
        { x: bw1, y: dd },
        { x: bw0, y: dd },
      ].map(local),
      { stroke: dashed },
    );
    d.line(local({ x: bw0, y: -dd }), local({ x: bw1, y: dd }), { ...dashed, width: 0.7 });
    return;
  }

  if (k.family === 'tall') {
    d.polygon(pts, { stroke: solid });
    d.line(local({ x: -w, y: -dd }), local({ x: w, y: dd }), thin);
    d.line(local({ x: w, y: -dd }), local({ x: -w, y: dd }), thin);
    swings(d, plan, o, local);
    return;
  }

  // Base, vanity, island.
  d.polygon(pts, { stroke: solid });
  if (k.type === 'island') {
    const seat = seatingOf(o);
    if (seat > 0.5) d.line(local({ x: -w, y: -dd + seat }), local({ x: w, y: -dd + seat }), { color: DETAIL, width: 0.7, dash: [4, 3] });
  }
  if (k.type === 'corner' && cornerTypeOf(o) === 'lazy-susan') {
    const L = cornerLeg(o);
    const r = Math.min(L, o.width) * 0.62;
    d.polygon(circle({ x: -w + L * 0.62, y: -dd + L * 0.62 }, r, 32).map(local), { stroke: hint });
  }
  if (k.type === 'corner' && cornerTypeOf(o) === 'blind') {
    const blind = Math.min(cornerLeg(o), o.width - 9);
    d.line(local({ x: -w + blind, y: dd }), local({ x: -w + blind, y: dd - 3 }), thin);
  }
  if (k.type === 'shelf-end') {
    for (const inset of [4, 8]) d.poly(radiusArc(o, inset, 10).map(local), { stroke: hint });
  }
  swings(d, plan, o, local);
  if (hasCountertop(plan, o)) {
    sinks(d, o, local);
    const c = cooktopRect(o);
    if (c) {
      d.polygon(
        [
          { x: c.cx - c.w / 2, y: c.cy - c.l / 2 },
          { x: c.cx + c.w / 2, y: c.cy - c.l / 2 },
          { x: c.cx + c.w / 2, y: c.cy + c.l / 2 },
          { x: c.cx - c.w / 2, y: c.cy + c.l / 2 },
        ].map(local),
        { stroke: { color: INK, width: 0.8 }, fill: '#e9e7e2' },
      );
      for (const [bx, by, r] of [
        [-c.w / 4, -c.l / 4, 3.6],
        [c.w / 4, -c.l / 4, 3],
        [-c.w / 4, c.l / 4, 3],
        [c.w / 4, c.l / 4, 4],
      ]) {
        d.polygon(circle({ x: c.cx + bx, y: c.cy + by }, r, 20).map(local), { stroke: thin });
      }
    }
  }
}
