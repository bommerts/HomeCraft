// Landscape plan symbols: scalloped canopies for deciduous trees, star-shaped
// conifers, palm fronds, cloud-outlined shrubs, perennial rosettes and grass
// fountains, groundcover drifts. Each plant is varied by its object id.

import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { hashString, mulberry32 } from './model3d';
import type { Species } from './species';

const C = {
  treeFill: 'rgba(122, 163, 92, 0.20)',
  treeLine: '#4b7334',
  conFill: 'rgba(74, 112, 78, 0.24)',
  conLine: '#2f5a3a',
  shrubFill: 'rgba(122, 163, 92, 0.30)',
  shrubLine: '#527a3a',
  detail: 'rgba(60, 90, 45, 0.55)',
  trunk: '#5b4636',
};

const FLOWER_COLOR: Record<string, string> = {
  'flower-white': '#f2efe7',
  'flower-pink': '#e48fb1',
  'flower-red': '#c8283a',
  'flower-purple': '#8c64ba',
  'flower-blue': '#6c8fd8',
  'flower-yellow': '#efbe2c',
  'flower-orange': '#ec8a2c',
  'grass-plume': '#cdb37f',
};

/** 2D Plant Symbol choices (Chief's Image panel); 'auto' follows the species. */
export const SYMBOL_KINDS: { value: string; label: string }[] = [
  { value: 'auto', label: 'Automatic (by plant type)' },
  { value: 'deciduous', label: 'Deciduous tree' },
  { value: 'conifer', label: 'Conifer' },
  { value: 'palm', label: 'Palm' },
  { value: 'shrub', label: 'Shrub' },
  { value: 'perennial', label: 'Perennial' },
  { value: 'grass', label: 'Ornamental grass' },
  { value: 'groundcover', label: 'Groundcover' },
  { value: 'circle', label: 'Circle' },
];

const SYMBOL_AS: Record<string, Pick<Species, 'type' | 'form'>> = {
  deciduous: { type: 'deciduous-tree', form: 'round' },
  conifer: { type: 'evergreen-tree', form: 'conical' },
  palm: { type: 'palm', form: 'palm-fan' },
  shrub: { type: 'shrub', form: 'mound' },
  perennial: { type: 'perennial', form: 'hosta' },
  grass: { type: 'grass', form: 'grass' },
  groundcover: { type: 'groundcover', form: 'mat' },
};

export interface SymbolStyle {
  /** A SYMBOL_KINDS value. */
  kind?: string;
  /** Fill Style: undefined = the symbol's own, null = none (transparent), or a colour. */
  fill?: string | null;
}

function tint(hex: string, a: number): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return hex;
  const n = parseInt(m[1], 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
}

/**
 * Draw a plant symbol. `rx`/`ry` are the canopy half-sizes along the local
 * axes; `local` maps local points to the plan (rotation and mirroring).
 */
export function drawPlantSymbol(d: DrawingBuilder, species: Species, rx: number, ry: number, local: (p: Vec2) => Vec2, seedKey: string, style: SymbolStyle = {}): void {
  const rnd = mulberry32(hashString(seedKey) ^ 0x5bd1e995);
  const F = (own: string): string | undefined => (style.fill === undefined ? own : style.fill === null ? undefined : tint(style.fill, 0.32));
  if (style.kind === 'circle') {
    const c = local({ x: 0, y: 0 });
    d.circle(c, Math.min(rx, ry), { fill: F(C.treeFill), stroke: { color: C.treeLine, width: 1 } });
    d.line(local({ x: -rx * 0.15, y: 0 }), local({ x: rx * 0.15, y: 0 }), { color: C.treeLine, width: 0.6 });
    d.line(local({ x: 0, y: -ry * 0.15 }), local({ x: 0, y: ry * 0.15 }), { color: C.treeLine, width: 0.6 });
    return;
  }
  const sp: Species = style.kind && SYMBOL_AS[style.kind] ? { ...species, ...SYMBOL_AS[style.kind] } : species;
  const rot = rnd() * Math.PI * 2;
  const P = (a: number, r: number): Vec2 => local({ x: Math.cos(a) * r * rx, y: Math.sin(a) * r * ry });
  const outline = (fn: (a: number) => number, samples: number): Vec2[] => {
    const pts: Vec2[] = [];
    for (let i = 0; i < samples; i++) {
      const a = rot + (i / samples) * Math.PI * 2;
      pts.push(P(a, fn(a - rot)));
    }
    return pts;
  };
  const flower = sp.flower ? FLOWER_COLOR[sp.flower] : undefined;
  const dots = (n: number, rMax: number, size: number, color: string): void => {
    for (let i = 0; i < n; i++) {
      const a = rnd() * Math.PI * 2;
      const r = Math.sqrt(rnd()) * rMax;
      d.circle(P(a, r), size * Math.min(rx, ry), { fill: color, stroke: { color: 'rgba(0,0,0,0.25)', width: 0.4 } });
    }
  };
  switch (sp.type) {
    case 'deciduous-tree': {
      // Scalloped canopy with a trunk dot and branch lines.
      const n = Math.max(9, Math.min(16, Math.round(9 + Math.max(rx, ry) / 60)));
      const pts = outline((a) => 0.86 + 0.14 * Math.abs(Math.sin((n * a) / 2)), n * 8);
      d.polygon(pts, { fill: F(C.treeFill), stroke: { color: C.treeLine, width: 1 } });
      const branches = 5 + Math.floor(rnd() * 3);
      for (let i = 0; i < branches; i++) {
        const a = rot + (i / branches) * Math.PI * 2 + (rnd() - 0.5) * 0.5;
        const mid = a + (rnd() - 0.5) * 0.35;
        d.poly([P(a, 0), P(mid, 0.3), P(a + (rnd() - 0.5) * 0.3, 0.58)], { stroke: { color: C.detail, width: 0.6 } });
      }
      d.circle(local({ x: 0, y: 0 }), Math.max(1.5, Math.min(rx, ry) * 0.05), { fill: C.trunk });
      if (flower) dots(Math.round(10 + Math.min(rx, ry) / 12), 0.8, 0.045, flower);
      break;
    }
    case 'evergreen-tree': {
      if (sp.form === 'columnar') {
        const pts = outline((a) => 0.9 + 0.1 * Math.abs(Math.sin(4 * a)), 48);
        d.polygon(pts, { fill: F(C.conFill), stroke: { color: C.conLine, width: 1 } });
        for (let i = 0; i < 6; i++) d.line(P(rot + (i / 6) * Math.PI * 2, 0.15), P(rot + (i / 6) * Math.PI * 2 + 0.3, 0.75), { color: C.detail, width: 0.5 });
        break;
      }
      if (sp.form === 'oval') {
        // Broadleaf evergreens (southern magnolia): a heavier scalloped canopy.
        const n = 12;
        const pts = outline((a) => 0.84 + 0.16 * Math.abs(Math.sin((n * a) / 2)), n * 8);
        d.polygon(pts, { fill: F(C.conFill), stroke: { color: C.conLine, width: 1.1 } });
        d.circle(local({ x: 0, y: 0 }), Math.max(1.5, Math.min(rx, ry) * 0.05), { fill: C.trunk });
        if (flower) dots(8, 0.75, 0.06, flower);
        break;
      }
      // Conifer star: sharp points with radial needles.
      const n = sp.form === 'pine' ? 14 : 18;
      const pts: Vec2[] = [];
      for (let i = 0; i < n * 2; i++) {
        const a = rot + (i / (n * 2)) * Math.PI * 2;
        pts.push(P(a, i % 2 === 0 ? 1 : 0.68 + rnd() * 0.06));
      }
      d.polygon(pts, { fill: F(C.conFill), stroke: { color: C.conLine, width: 1 } });
      for (let i = 0; i < n; i++) {
        const a = rot + (i / n) * Math.PI * 2;
        d.line(P(a, 0.08), P(a, 0.92), { color: C.detail, width: 0.5 });
      }
      d.circle(local({ x: 0, y: 0 }), Math.max(1.5, Math.min(rx, ry) * 0.05), { fill: C.trunk });
      break;
    }
    case 'palm': {
      const fronds = sp.form === 'palm-fan' ? 11 : 9;
      d.circle(local({ x: 0, y: 0 }), Math.min(rx, ry), { stroke: { color: 'rgba(75,115,52,0.35)', width: 0.5, dash: [3, 3] } });
      for (let i = 0; i < fronds; i++) {
        const a = rot + (i / fronds) * Math.PI * 2;
        const w = sp.form === 'palm-fan' ? 0.32 : 0.16;
        const tip = P(a, 1);
        const leaf: Vec2[] = [P(a, 0.08)];
        for (let k = 1; k <= 6; k++) {
          const t = k / 7;
          leaf.push(P(a + w * Math.sin(Math.PI * t) * (sp.form === 'palm-fan' ? t : 1), t));
        }
        leaf.push(tip);
        for (let k = 6; k >= 1; k--) {
          const t = k / 7;
          leaf.push(P(a - w * Math.sin(Math.PI * t) * (sp.form === 'palm-fan' ? t : 1), t));
        }
        d.polygon(leaf, { fill: F(C.treeFill), stroke: { color: C.treeLine, width: 0.8 } });
        d.line(P(a, 0.08), tip, { color: C.detail, width: 0.5 });
      }
      d.circle(local({ x: 0, y: 0 }), Math.max(2, Math.min(rx, ry) * 0.08), { fill: C.trunk });
      break;
    }
    case 'shrub': {
      if (sp.form === 'conical') {
        const n = 12;
        const pts: Vec2[] = [];
        for (let i = 0; i < n * 2; i++) pts.push(P(rot + (i / (n * 2)) * Math.PI * 2, i % 2 === 0 ? 1 : 0.72));
        d.polygon(pts, { fill: F(C.conFill), stroke: { color: C.conLine, width: 0.9 } });
        for (let i = 0; i < n; i++) d.line(P(rot + (i / n) * Math.PI * 2, 0.1), P(rot + (i / n) * Math.PI * 2, 0.9), { color: C.detail, width: 0.4 });
        break;
      }
      const n = 7 + Math.floor(rnd() * 3);
      const jit = Array.from({ length: n }, () => 0.9 + rnd() * 0.1);
      const pts = outline((a) => {
        const k = Math.floor(((a / (Math.PI * 2)) * n + n) % n);
        return jit[k] * (0.84 + 0.16 * Math.abs(Math.sin((n * a) / 2)));
      }, n * 9);
      d.polygon(pts, { fill: F(C.shrubFill), stroke: { color: C.shrubLine, width: 0.9 } });
      d.circle(local({ x: 0, y: 0 }), Math.max(0.8, Math.min(rx, ry) * 0.06), { fill: C.detail });
      if (flower) dots(sp.id === 'hydrangea' ? 6 : 9, 0.7, sp.id === 'hydrangea' ? 0.13 : 0.07, flower);
      break;
    }
    case 'perennial':
    case 'grass': {
      if (sp.type === 'grass' || sp.form === 'strappy' || sp.form === 'spiky') {
        // A fountain of blades.
        d.circle(local({ x: 0, y: 0 }), Math.min(rx, ry), { fill: F('rgba(122,163,92,0.16)'), stroke: { color: C.shrubLine, width: 0.6 } });
        const n = 16;
        for (let i = 0; i < n; i++) {
          const a = rot + (i / n) * Math.PI * 2;
          d.poly([P(a, 0.06), P(a + 0.15, 0.55), P(a + 0.05, 0.95)], { stroke: { color: C.shrubLine, width: 0.6 } });
        }
        if (flower) dots(6, 0.65, 0.08, flower);
        break;
      }
      // Rosette of leaves (hosta, fern, coneflower).
      const n = sp.form === 'fern' ? 9 : 7;
      for (let i = 0; i < n; i++) {
        const a = rot + (i / n) * Math.PI * 2;
        const w = sp.form === 'fern' ? 0.18 : 0.35;
        const leaf: Vec2[] = [];
        for (let k = 0; k <= 8; k++) leaf.push(P(a + w * Math.sin((Math.PI * k) / 8), k === 0 ? 0.05 : (k / 8) * 0.98));
        for (let k = 7; k >= 1; k--) leaf.push(P(a - w * Math.sin((Math.PI * k) / 8), (k / 8) * 0.98));
        d.polygon(leaf, { fill: F(C.shrubFill), stroke: { color: C.shrubLine, width: 0.7 } });
      }
      if (flower) dots(5, 0.6, 0.1, flower);
      break;
    }
    case 'groundcover': {
      const n = 10;
      const pts = outline((a) => 0.82 + 0.12 * Math.abs(Math.sin((n * a) / 2)) + 0.06 * Math.sin(3 * a + rot), n * 6);
      d.polygon(pts, { fill: F('rgba(122,163,92,0.24)'), stroke: { color: C.shrubLine, width: 0.7, dash: [5, 2] } });
      dots(12, 0.75, 0.035, flower ?? 'rgba(70,110,55,0.6)');
      break;
    }
  }
}
