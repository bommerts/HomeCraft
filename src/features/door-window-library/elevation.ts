// Front elevations of doors and windows as SVG: thumbnails in the Doors &
// Windows library and a live preview at the top of an opening's properties.
// Drawn with the same leaf layouts, arch curves and lite patterns as the 3D
// models, using the usual elevation conventions (dashed opening indicators
// pointing to the hinge side).

import type { Vec2 } from '../../core/geometry';
import type { Opening } from '../../core/model';
import { leafLayout, type Rect } from './designs';
import { bayComponents, bayPolyline } from './bays';
import { mullComponents } from './mulled';
import { resolve, specFor, type Resolved } from './resolve';
import { liteLines, offsetPolygon, openingOutline, shapeOutline, type PanePos } from './shapes';
import type { LeafDesign, StyleSpec } from './styles';
import type { LiteStyle } from './types';

const INK = '#2b2a26';
const GLASS = '#cfe5f2';
const LEAF = '#ffffff';
const WOOD = '#d8b48a';
const TRIM = '#f6f3ec';
const SOFT = '#8c887e';

class Svg {
  parts: string[] = [];
  constructor(private top: number) {}
  Y(y: number): number {
    return +(this.top - y).toFixed(2);
  }
  pts(p: Vec2[]): string {
    return p.map((q) => `${q.x.toFixed(2)},${this.Y(q.y)}`).join(' ');
  }
  poly(p: Vec2[], fill: string, stroke = INK, w = 1, extra = ''): void {
    this.parts.push(`<polygon points="${this.pts(p)}" fill="${fill}" stroke="${stroke}" stroke-width="${w}" vector-effect="non-scaling-stroke" ${extra}/>`);
  }
  rect(r: Rect, fill: string, stroke = INK, w = 1): void {
    this.poly(
      [
        { x: r.x0, y: r.y0 },
        { x: r.x1, y: r.y0 },
        { x: r.x1, y: r.y1 },
        { x: r.x0, y: r.y1 },
      ],
      fill,
      stroke,
      w,
    );
  }
  line(a: Vec2, b: Vec2, stroke = INK, w = 1, dash = false): void {
    this.parts.push(
      `<line x1="${a.x.toFixed(2)}" y1="${this.Y(a.y)}" x2="${b.x.toFixed(2)}" y2="${this.Y(b.y)}" stroke="${stroke}" stroke-width="${w}" vector-effect="non-scaling-stroke"${dash ? ' stroke-dasharray="3 2"' : ''}/>`,
    );
  }
  polyline(p: Vec2[], stroke = INK, w = 1, dash = false): void {
    this.parts.push(`<polyline points="${this.pts(p)}" fill="none" stroke="${stroke}" stroke-width="${w}" vector-effect="non-scaling-stroke"${dash ? ' stroke-dasharray="3 2"' : ''}/>`);
  }
}

const R = (x0: number, y0: number, x1: number, y1: number): Rect => ({ x0, y0, x1, y1 });
const rp = (r: Rect): Vec2[] => [
  { x: r.x0, y: r.y0 },
  { x: r.x1, y: r.y0 },
  { x: r.x1, y: r.y1 },
  { x: r.x0, y: r.y1 },
];

function glassPane(g: Svg, outline: Vec2[], lites: LiteStyle, pos: PanePos, fixed: [Vec2, Vec2][] = []): void {
  g.poly(outline, GLASS, INK, 0.75);
  for (const [a, b] of [...liteLines(lites, outline, pos), ...fixed]) g.line(a, b, INK, 0.9);
}

function leafSvg(g: Svg, x0: number, y0: number, design: LeafDesign, w: number, h: number, lites: LiteStyle, fill: string): void {
  const L = leafLayout(design, w, h);
  const t = (r: Rect): Rect => R(x0 + r.x0, y0 + r.y0, x0 + r.x1, y0 + r.y1);
  g.rect(R(x0, y0, x0 + w, y0 + h), fill, INK, 1);
  for (const p of L.panels) {
    g.rect(t(p.r), fill, INK, 0.7);
    if (p.raised) {
      const i = Math.min(1.75, (p.r.x1 - p.r.x0) / 4, (p.r.y1 - p.r.y0) / 4);
      g.rect(t(R(p.r.x0 + i, p.r.y0 + i, p.r.x1 - i, p.r.y1 - i)), fill, SOFT, 0.6);
    }
  }
  for (const gl of L.glass) {
    const r = t(gl.r);
    const fixed = (gl.fixedLites ?? []).map(([a, b]) => [{ x: a.x + x0, y: a.y + y0 }, { x: b.x + x0, y: b.y + y0 }] as [Vec2, Vec2]);
    glassPane(g, rp(r), lites, gl.pos, fixed);
  }
  for (const q of L.louvers) {
    const r = t(q);
    g.rect(r, fill, INK, 0.7);
    for (let y = r.y0 + 1.6; y < r.y1 - 0.5; y += 2.4) g.line({ x: r.x0, y }, { x: r.x1, y }, SOFT, 0.6);
  }
  if (design === 'barn') {
    for (const q of L.frame.slice(1)) g.line({ x: x0 + q.x0, y: y0 }, { x: x0 + q.x0, y: y0 + h }, SOFT, 0.6);
    for (const br of L.braces) {
      const dx = br.b.x - br.a.x;
      const dy = br.b.y - br.a.y;
      const len = Math.hypot(dx, dy) || 1;
      const nx = (-dy / len) * (br.w / 2);
      const ny = (dx / len) * (br.w / 2);
      g.poly(
        [
          { x: x0 + br.a.x + nx, y: y0 + br.a.y + ny },
          { x: x0 + br.b.x + nx, y: y0 + br.b.y + ny },
          { x: x0 + br.b.x - nx, y: y0 + br.b.y - ny },
          { x: x0 + br.a.x - nx, y: y0 + br.a.y - ny },
        ],
        fill,
        INK,
        0.7,
      );
    }
  }
  for (const s of L.shelves) g.rect(t(s), fill, INK, 0.7);
}

/** Dashed opening indicator: lines from the far corners meeting at the hinge side. */
function indicator(g: Svg, r: Rect, hinge: 'left' | 'right' | 'top' | 'bottom'): void {
  const mx = (r.x0 + r.x1) / 2;
  const my = (r.y0 + r.y1) / 2;
  const pts: Vec2[] =
    hinge === 'left'
      ? [{ x: r.x1, y: r.y1 }, { x: r.x0, y: my }, { x: r.x1, y: r.y0 }]
      : hinge === 'right'
        ? [{ x: r.x0, y: r.y1 }, { x: r.x1, y: my }, { x: r.x0, y: r.y0 }]
        : hinge === 'top'
          ? [{ x: r.x0, y: r.y0 }, { x: mx, y: r.y1 }, { x: r.x1, y: r.y0 }]
          : [{ x: r.x0, y: r.y1 }, { x: mx, y: r.y0 }, { x: r.x1, y: r.y1 }];
  g.polyline(pts, SOFT, 0.7, true);
}

function sash(g: Svg, r: Rect, m: number, lites: LiteStyle, pos: PanePos): void {
  g.rect(r, LEAF, INK, 0.9);
  glassPane(g, rp(R(r.x0 + m, r.y0 + m, r.x1 - m, r.y1 - m)), lites, pos);
}

/** Draw an opening's elevation into g (x centred, y up from its sill). */
function drawElevation(g: Svg, spec: StyleSpec, r: Resolved, o: Pick<Opening, 'hingeAtB'> & Partial<Opening>): void {
  const W = r.W;
  const H = r.H;
  const fam = spec.family;
  if (fam === 'mulled' && o.mulled) {
    // A mulled unit: each component in place, with the mullions between them.
    const unit = o as Opening;
    g.rect({ x0: -W / 2, y0: 0, x1: W / 2, y1: H }, LEAF, INK, 0.8);
    for (const sub of mullComponents(unit)) {
      const cs = specFor(sub);
      const dx = sub.offset - unit.offset;
      const dy = sub.sill - unit.sill;
      g.parts.push(`<g transform="translate(${dx.toFixed(2)} ${(-dy).toFixed(2)})">`);
      drawElevation(g, cs, resolve(sub, cs), sub);
      g.parts.push('</g>');
    }
    return;
  }
  const outline = openingOutline(W, H, r.arch, r.rise, 32);
  const hingeLeft = !o.hingeAtB;
  // Casing.
  const c = r.casing;
  if (c.interior && c.style !== 'none' && fam !== 'shaped') {
    const cw = c.width;
    if (r.rise > 0) {
      const outer = offsetPolygon(outline, cw - 0.5);
      g.poly(outer, TRIM, INK, 0.8);
    } else {
      const bottom = spec.kind === 'window' ? -cw + 0.5 : 0;
      g.rect(R(-W / 2 + 0.5 - cw, bottom, W / 2 - 0.5 + cw, H - 0.5 + cw), TRIM, INK, 0.8);
      if (c.style === 'craftsman') g.rect(R(-W / 2 - cw - 1.5, H - 0.5 + cw * 1.3, W / 2 + cw + 1.5, H - 0.5 + cw * 1.3 + 1), TRIM, INK, 0.8);
    }
  }
  if (fam === 'shaped') {
    const shape = shapeOutline(spec.shape ?? 'round', W, H, 48);
    if (c.interior && c.style !== 'none') g.poly(offsetPolygon(shape, c.width), TRIM, INK, 0.8);
    g.poly(shape, LEAF, INK, 1);
    glassPane(g, offsetPolygon(shape, -1.75), r.lites, 'single');
    return;
  }
  // The opening itself (frame / jamb face).
  const frameFill = fam === 'niche' ? '#cbc6bb' : fam === 'cased' || fam === 'wrapped' || fam === 'pass-through' ? '#ece8df' : LEAF;
  g.poly(outline, frameFill, INK, 1);
  const inner = offsetPolygon(outline, -1.5);
  const archTop = (y0: number): void => {
    if (r.rise <= 0) return;
    const region = clipAbove(inner, y0);
    if (region.length >= 3) glassPane(g, region, r.lites, 'single');
    g.line({ x: -W / 2 + 1.5, y: y0 }, { x: W / 2 - 1.5, y: y0 }, INK, 1);
  };
  const rectTop = r.rise > 0 ? r.spring - 1.5 : H - 1.5;
  switch (fam) {
    case 'hinged':
    case 'double':
    case 'fixed-door': {
      const design = spec.design ?? 'six-panel';
      const top = r.rise > 0 ? r.spring - 1.75 : H - 0.75;
      const fill = spec.mats?.leaf === 'door-wood' ? WOOD : LEAF;
      if (r.pair) {
        const lw = (W - 1.5) / 2;
        leafSvg(g, -W / 2 + 0.75, 0, design, lw, top, r.lites, fill);
        leafSvg(g, 0, 0, design, lw, top, r.lites, fill);
        indicator(g, R(-W / 2 + 0.75, 0, 0, top), 'left');
        indicator(g, R(0, 0, W / 2 - 0.75, top), 'right');
      } else {
        leafSvg(g, -W / 2 + 0.75, 0, design, W - 1.5, top, r.lites, fill);
        if (fam !== 'fixed-door') indicator(g, R(-W / 2 + 0.75, 0, W / 2 - 0.75, top), hingeLeft ? 'left' : 'right');
      }
      archTop(top);
      break;
    }
    case 'entry': {
      const clear = W - 1.5;
      const post = 2.5;
      const dw = clear >= 52 ? Math.min(36, clear - 2 * post - 20) : clear;
      const sl = clear >= 52 ? (clear - dw - 2 * post) / 2 : 0;
      const top = r.rise > 0 ? r.spring : H - 0.75;
      const doorH = Math.min(80, top - 0.75);
      const x0 = -W / 2 + 0.75;
      if (sl > 0) {
        for (const sx of [x0, x0 + sl + 2 * post + dw]) {
          g.rect(R(sx, 0, sx + sl, doorH), LEAF, INK, 0.8);
          glassPane(g, rp(R(sx + 2, 9, sx + sl - 2, doorH - 2.5)), r.lites, 'single');
        }
      }
      const dx0 = x0 + (sl > 0 ? sl + post : 0);
      leafSvg(g, dx0, 0, spec.design ?? 'craftsman', dw, doorH, 'none', WOOD);
      indicator(g, R(dx0, 0, dx0 + dw, doorH), hingeLeft ? 'left' : 'right');
      if (top - doorH > 8 || r.rise > 0) {
        g.line({ x: x0, y: doorH + 1.75 }, { x: -x0, y: doorH + 1.75 }, INK, 1);
        if (r.rise > 0) {
          const region = clipAbove(offsetPolygon(outline, -0.75), doorH + 1.75);
          if (region.length >= 3) glassPane(g, offsetPolygon(region, -1.5), r.lites, 'single');
        } else glassPane(g, rp(R(x0 + 2, doorH + 3.75, -x0 - 2, top - 2)), r.lites, 'single');
      }
      break;
    }
    case 'shower':
      glassPane(g, rp(R(-W / 2 + 1, 0.5, W / 2 - 1, H - 1)), 'none', 'single');
      g.line({ x: hingeLeft ? W / 2 - 3.5 : -W / 2 + 3.5, y: 31 }, { x: hingeLeft ? W / 2 - 3.5 : -W / 2 + 3.5, y: 47 }, INK, 2);
      indicator(g, R(-W / 2 + 1, 0.5, W / 2 - 1, H - 1), hingeLeft ? 'left' : 'right');
      break;
    case 'sliding':
    case 'bypass': {
      const n = spec.panels ?? 2;
      const ov = 1.75;
      const clear = W - 3;
      const pw = (clear + ov * (n - 1)) / n;
      for (let i = 0; i < n; i++) {
        const x0 = -W / 2 + 1.5 + i * (pw - ov);
        if (fam === 'bypass') leafSvg(g, x0, 0, spec.design ?? 'shaker', pw, H - 2.25, r.lites, LEAF);
        else sash(g, R(x0, 1.25, x0 + pw, H - 1.5), 3, r.lites, 'single');
      }
      const ax = n === 3 ? 0 : -W / 4;
      g.polyline([{ x: ax - 6, y: H * 0.5 }, { x: ax + 6, y: H * 0.5 }], INK, 0.8);
      g.polyline([{ x: ax + 3, y: H * 0.5 + 2 }, { x: ax + 6, y: H * 0.5 }, { x: ax + 3, y: H * 0.5 - 2 }], INK, 0.8);
      break;
    }
    case 'pocket': {
      const design = spec.design ?? 'shaker';
      if (r.pair) {
        leafSvg(g, -W / 2 + 0.75, 0, design, (W - 1.5) / 2, H - 1.25, r.lites, LEAF);
        leafSvg(g, 0, 0, design, (W - 1.5) / 2, H - 1.25, r.lites, LEAF);
      } else leafSvg(g, -W / 2 + 0.75, 0, design, W - 1.5, H - 1.25, r.lites, LEAF);
      break;
    }
    case 'bifold': {
      const n = r.bifoldPanels || 2;
      const pw = (W - 1.5) / n;
      for (let i = 0; i < n; i++) leafSvg(g, -W / 2 + 0.75 + i * pw, 0, spec.design ?? 'louvered', pw, H - 2, r.lites, LEAF);
      break;
    }
    case 'barn': {
      g.rect(R(-W / 2 - 4, H + 4, W / 2 + W + 6, H + 5.5), '#3a3a3a', INK, 0.6);
      leafSvg(g, -W / 2 - 2, 0, 'barn', W + 4, H + 2, 'none', WOOD);
      break;
    }
    case 'garage': {
      const sections = H > 90 ? 5 : 4;
      const sh = H / sections;
      const across = Math.max(2, Math.round(W / 24));
      for (let i = 0; i < sections; i++) {
        const y0 = i * sh;
        g.rect(R(-W / 2 + 0.75, y0, W / 2 - 0.75, y0 + sh), LEAF, INK, 0.8);
        const pw = (W - 1.5 - 2.5 * (across + 1)) / across;
        for (let k = 0; k < across; k++) {
          const x0 = -W / 2 + 0.75 + 2.5 + k * (pw + 2.5);
          const box = R(x0, y0 + 2.5, x0 + pw, y0 + sh - 2.5);
          if (i === sections - 1 && r.garageWindows) g.rect(box, GLASS, INK, 0.6);
          else g.rect(box, LEAF, SOFT, 0.6);
        }
      }
      break;
    }
    case 'win-fixed':
      glassPane(g, inner, r.lites, 'single');
      break;
    case 'single-hung':
    case 'double-hung': {
      const n = W > 96 ? 3 : W > 54 ? 2 : 1;
      const cw = (W - 3 - 2 * (n - 1)) / n;
      for (let k = 0; k < n; k++) {
        const x0 = -W / 2 + 1.5 + k * (cw + 2);
        const mid = (1.5 + rectTop) / 2;
        sash(g, R(x0, mid - 0.6, x0 + cw, rectTop), 1.75, r.lites, 'upper');
        sash(g, R(x0, 1.5, x0 + cw, mid + 0.6), 1.75, r.lites, 'lower');
      }
      archTop(rectTop);
      break;
    }
    case 'casement':
    case 'awning':
    case 'hopper': {
      const n = fam === 'casement' ? spec.panels ?? 1 : 1;
      const cw = (W - 3 - 1.75 * (n - 1)) / n;
      for (let k = 0; k < n; k++) {
        const x0 = -W / 2 + 1.5 + k * (cw + 1.75);
        const box = R(x0, 1.5, x0 + cw, rectTop);
        sash(g, box, 2.25, r.lites, 'single');
        if (fam === 'awning') indicator(g, box, 'top');
        else if (fam === 'hopper') indicator(g, box, 'bottom');
        else if (!(n === 3 && k === 1)) indicator(g, box, n === 1 ? (hingeLeft ? 'left' : 'right') : k === 0 ? 'left' : 'right');
      }
      archTop(rectTop);
      break;
    }
    case 'win-sliding': {
      const n = spec.panels ?? 2;
      const clear = W - 3;
      const widths = n === 3 ? [clear / 4, clear / 2, clear / 4] : [clear / 2, clear / 2];
      let x = -W / 2 + 1.5;
      for (const w of widths) {
        sash(g, R(x, 1.5, x + w, H - 1.5), 2, r.lites, 'single');
        x += w;
      }
      break;
    }
    case 'bay':
    case 'box':
    case 'bow':
    case 'garden': {
      const depth = r.bayDepth;
      // Each section's run along the wall (sides seen at an angle; a box's square sides get a sliver so they read).
      const pts = fam === 'garden' ? bayPolyline('box', W, 0, depth, 0, 90) : bayPolyline(fam, W, 0, depth, r.bowSections, r.bayAngle);
      const minSide = fam === 'garden' ? 4 : depth * 0.35;
      const runs = pts.slice(1).map((p, i) => Math.abs(p.x - pts[i].x));
      const last = runs.length - 1;
      if (runs.length === 3 || fam === 'bow') {
        for (const i of [0, last]) {
          const add = Math.max(0, minSide - runs[i]);
          runs[i] += add;
          runs[Math.min(Math.max(1, i === 0 ? 1 : last - 1), last)] -= add;
        }
      }
      const units = new Map(bayComponents(fam, W, 0, r).map((k) => [k.i, k.unit]));
      let x = -W / 2;
      g.rect(R(-W / 2 - 2, -10, W / 2 + 2, 0), TRIM, INK, 0.8);
      runs.forEach((w, i) => {
        if (w < 1) return;
        const shade = i === 0 || i === last ? '#e9eef2' : LEAF;
        g.rect(R(x, 0, x + w, H), shade, INK, 0.9);
        glassPane(g, rp(R(x + 1.75, 1.75, x + w - 1.75, H - 1.75)), r.lites, 'single');
        const unit = units.get(i);
        if (unit === 'double-hung' || unit === 'single-hung') g.line({ x: x + 1.75, y: H / 2 }, { x: x + w - 1.75, y: H / 2 }, INK, 0.9);
        // Casements: the dashed opening indicator points to the hinge (the wall side).
        if (unit === 'casement') {
          const hx = i === last ? x + w - 1.75 : x + 1.75;
          const fx = i === last ? x + 1.75 : x + w - 1.75;
          g.polyline([{ x: fx, y: 1.75 }, { x: hx, y: H / 2 }, { x: fx, y: H - 1.75 }], SOFT, 0.7, true);
        }
        if (unit === 'awning') g.polyline([{ x: x + 1.75, y: 1.75 }, { x: x + w / 2, y: H - 1.75 }, { x: x + w - 1.75, y: 1.75 }], SOFT, 0.7, true);
        x += w;
      });
      const roofH = Math.min(16, depth * 0.6);
      if (fam === 'garden') g.poly([{ x: -W / 2 - 1, y: H }, { x: W / 2 + 1, y: H }, { x: W / 2 + 1, y: H + 4 }, { x: -W / 2 - 1, y: H + 4 }], GLASS, INK, 0.8);
      else g.poly([{ x: -W / 2 - 3, y: H + 2 }, { x: W / 2 + 3, y: H + 2 }, { x: W / 2 - runs[0] * 0.5, y: H + 2 + roofH }, { x: -W / 2 + runs[0] * 0.5, y: H + 2 + roofH }], '#5e5f60', INK, 0.8);
      break;
    }
    case 'niche':
      g.poly(offsetPolygon(outline, -2), '#bdb7aa', SOFT, 0.6);
      g.line({ x: -W / 2, y: 0.75 }, { x: W / 2, y: 0.75 }, INK, 0.8);
      break;
    case 'pass-through':
      g.rect(R(-W / 2 - 4, -1.25, W / 2 + 4, 0), TRIM, INK, 0.9);
      break;
    case 'cased':
    case 'wrapped':
      break;
  }
}

function clipAbove(poly: Vec2[], y: number): Vec2[] {
  const out: Vec2[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const ip = p.y >= y;
    const iq = q.y >= y;
    if (ip) out.push(p);
    if (ip !== iq) out.push({ x: p.x + ((q.x - p.x) * (y - p.y)) / (q.y - p.y), y });
  }
  return out;
}

/**
 * SVG markup of an opening's (or a style's default) front elevation,
 * scaled to fit a box of w x h pixels.
 */
export function elevationSvg(spec: StyleSpec, o: Opening | null, w = 56, h = 56, opts: { floor?: boolean } = {}): string {
  const op: Opening = o ?? { id: 'thumb', wallId: '', kind: spec.kind, style: spec.id, offset: 0, width: spec.defaults.width, height: spec.defaults.height, sill: spec.defaults.sill };
  const r = resolve(op, spec);
  const extra = spec.family === 'barn' ? r.W : 0;
  const cw = r.casing.interior && r.casing.style !== 'none' ? r.casing.width + 2 : 2;
  const roof = spec.family === 'bay' || spec.family === 'box' || spec.family === 'bow' ? 18 : 0;
  const top = r.H + cw + roof + 2;
  const bottom = spec.kind === 'window' ? -cw - 12 : -3;
  const x0 = -r.W / 2 - cw - 2;
  const x1 = r.W / 2 + cw + 2 + extra;
  const g = new Svg(top);
  drawElevation(g, spec, r, op);
  if (opts.floor && spec.kind !== 'window') g.line({ x: x0, y: 0 }, { x: x1, y: 0 }, SOFT, 0.8);
  const vbH = top - bottom;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="${x0.toFixed(2)} 0 ${(x1 - x0).toFixed(2)} ${vbH.toFixed(2)}" preserveAspectRatio="xMidYMid meet" aria-hidden="true">${g.parts.join('')}</svg>`;
}
