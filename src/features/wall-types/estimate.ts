// Materials-list lines for the layers of typed walls: siding, sheathing and
// house wrap (Siding), batt and rigid insulation (Insulation), drywall
// sheets (Wallboard) and brick/stone/block/concrete (Masonry). Areas are
// net of doors and windows, measured along each layer (outside corners make
// siding longer than drywall, and walls teeing into a wall's middle cover
// that face). Studs are left to the framing feature.

import { cross, dist, dot, norm, samePoint, sub, teePoints, type Vec2, type WallOutline } from '../../core/geometry';
import { wallLength, type Opening, type PlanData, type Wall } from '../../core/model';
import type { EstimateLine } from '../../core/registry';
import type { WallLayer, WallType } from '../../core/shared';
import { inchFraction, materialClass } from './library';
import { findType, isLayeredWall, layerBands, ponyBand, typeThickness } from './logic';

const SHEET_SF = 32;
const WASTE = 1.1;

/** One horizontal zone of a wall built of one type (the whole wall, or a pony wall's upper / lower part). */
interface Zone {
  type: WallType;
  /** Heights above the floor. */
  y0: number;
  y1: number;
  /** Exterior face offset for a pony wall's lower part (see layerBands). */
  faceAt?: number;
}

export interface WallAreas {
  /** Square inches per layer index, net of openings. */
  layerArea: number[];
  type: WallType;
}

const R_VALUES: Record<string, string> = { '2x3': 'R-11', '2x4': 'R-15', '2x6': 'R-21', '2x8': 'R-30', '2x10': 'R-38', '2x12': 'R-38' };

/** Where a wall teeing into a wall's middle covers its faces: at `s` along it, this much of each face. */
export interface StemCover {
  s: number;
  left: number;
  right: number;
}

/**
 * Per wall id, where walls ending on its middle (T stems, on either side)
 * cover its faces: a wall stays whole at a T, as in Chief, but its face
 * stops at the stem there as it does at a corner.
 */
export function stemCovers(d: PlanData): Map<string, StemCover[]> {
  const out = new Map<string, StemCover[]>();
  const byLevel = new Map<string, Wall[]>();
  for (const w of d.walls) {
    let list = byLevel.get(w.levelId);
    if (!list) byLevel.set(w.levelId, (list = []));
    list.push(w);
  }
  for (const walls of byLevel.values()) {
    const byId = new Map(walls.map((w) => [w.id, w]));
    for (const [hostId, pts] of teePoints(walls)) {
      const host = byId.get(hostId);
      if (!host) continue;
      const u = norm(sub(host.b, host.a));
      const list: StemCover[] = [];
      for (const p of pts) {
        const cover: StemCover = { s: dot(sub(p, host.a), u), left: 0, right: 0 };
        for (const x of walls) {
          if (x === host) continue;
          for (const [end, far] of [
            [x.a, x.b],
            [x.b, x.a],
          ]) {
            if (!samePoint(end, p) || dist(end, far) < 1e-6) continue;
            // A stem at an angle covers its thickness / sin(angle) of the face; one along the host overlaps it instead.
            const c = cross(u, norm(sub(far, end)));
            const absC = Math.abs(c);
            if (absC < 1e-6) continue;
            cover[c > 0 ? 'left' : 'right'] += x.thickness / Math.max(absC, 0.1);
          }
        }
        if (cover.left || cover.right) list.push(cover);
      }
      if (list.length) out.set(hostId, list);
    }
  }
  return out;
}

/**
 * Net area of each layer of each zone of a wall, under its top (a raked top
 * slopes from `height` at a to `heightB` at b). `covers` are where its T
 * stems cover its faces (stemCovers).
 */
export function wallLayerAreas(d: PlanData, w: Wall, outline: WallOutline | undefined, openings: Opening[], covers: StemCover[] = []): WallAreas[] {
  const t = findType(d, w.typeId);
  if (!t || typeThickness(t) <= 0) return [];
  const zones: Zone[] = [];
  const lower = w.pony && findType(d, w.pony.lowerTypeId);
  if (w.pony && lower) {
    const split = Math.min(Math.max(w.pony.height, 1), w.height - 1);
    zones.push({ type: lower, y0: 0, y1: split, faceAt: ponyBand(w, lower, t).faceAt });
    zones.push({ type: t, y0: split, y1: w.height });
  } else zones.push({ type: t, y0: 0, y1: w.height });
  const L = wallLength(w);
  const u = L > 0 ? { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L } : { x: 1, y: 0 };
  const s = (p: Vec2): number => dot(sub(p, w.a), u);
  // The top zone's top at s along the wall (a raked top slopes on).
  const rise = typeof w.heightB === 'number' && Number.isFinite(w.heightB) && L > 0 ? (w.heightB - w.height) / L : 0;
  const topZone = zones[zones.length - 1];
  const topAt = (z: Zone, at: number): number => (z === topZone ? w.height + rise * at : z.y1);
  // Face extents from the joined outline (outside corners lengthen one face, inside corners shorten the other).
  const h = w.thickness / 2;
  const left = outline ? [s(outline.aLeft), s(outline.bLeft)] : [0, L];
  const right = outline ? [s(outline.aRight), s(outline.bRight)] : [0, L];
  const across = (r: number, l: number, k: number): number => r + (l - r) * k;
  /** A layer at offset `o` in zone z: along its extent, less what the T stems cover. */
  const areaAt = (z: Zone, o: number): number => {
    if (h <= 0) return L * (topAt(z, L / 2) - z.y0);
    const k = Math.min(Math.max((o + h) / (2 * h), -0.5), 1.5);
    const s0 = across(right[0], left[0], k);
    const s1 = across(right[1], left[1], k);
    let area = Math.max(0, s1 - s0) * Math.max(0, topAt(z, (s0 + s1) / 2) - z.y0);
    for (const c of covers) area -= Math.max(0, across(c.right, c.left, k)) * Math.max(0, topAt(z, c.s) - z.y0);
    return area;
  };
  return zones.map((z) => {
    let holes = 0;
    for (const o of openings) {
      const top = Math.min(topAt(z, o.offset), o.sill + o.height);
      const bottom = Math.max(z.y0, o.sill);
      if (top > bottom) holes += o.width * (top - bottom);
    }
    const bandWall = z.faceAt === undefined ? w : { thickness: typeThickness(z.type), reverseLayers: w.reverseLayers };
    const bands = layerBands(bandWall, z.type, z.faceAt);
    return {
      type: z.type,
      layerArea: bands.map((b) => Math.max(0, areaAt(z, (b.o0 + b.o1) / 2) - holes)),
    };
  });
}

interface Acc {
  line: EstimateLine;
  sf: number;
  /** Convert square feet to sheets at the end. */
  sheets?: boolean;
}

/** Materials-list lines for every typed wall in the plan. `outlineOf` gives a wall's joined outline. */
export function estimateWallLayers(d: PlanData, outlineOf: (w: Wall) => WallOutline | undefined, materialName: (id: string) => string): EstimateLine[] {
  const acc = new Map<string, Acc>();
  const add = (code: string, make: () => Omit<EstimateLine, 'qty' | 'code'>, sqIn: number, sheets = false): void => {
    if (sqIn <= 0) return;
    let a = acc.get(code);
    if (!a) acc.set(code, (a = { line: { ...make(), code, qty: 0 }, sf: 0, sheets }));
    a.sf += sqIn / 144;
  };
  const covers = stemCovers(d);
  const openingsByWall = new Map<string, Opening[]>();
  for (const o of d.openings) {
    let list = openingsByWall.get(o.wallId);
    if (!list) openingsByWall.set(o.wallId, (list = []));
    list.push(o);
  }
  for (const w of d.walls) {
    if (!isLayeredWall(w)) continue;
    const openings = openingsByWall.get(w.id) ?? [];
    for (const zone of wallLayerAreas(d, w, outlineOf(w), openings, covers.get(w.id))) {
      const layers = zone.type.layers;
      const main = zone.type.main;
      const hasFinishOutside = (i: number): boolean => layers.slice(0, i).some((l) => l.role === 'cladding' || isVeneer(l));
      const hasWrapLayer = layers.some((l) => materialClass(l.material) === 'wrap');
      layers.forEach((layer, i) => {
        const area = zone.layerArea[i] ?? 0;
        if (layer.role === 'air' || area <= 0) return;
        const cls = materialClass(layer.material);
        const thk = inchFraction(layer.thickness);
        if (layer.role === 'framing') {
          if (layer.insulation) {
            const r = R_VALUES[layer.stud ?? ''];
            const item = r ? `${r} batt insulation, ${layer.stud} walls` : `Batt insulation, ${thk} walls`;
            add(`wall-insulation-${layer.stud ?? layer.thickness}`, () => ({ category: 'Insulation', item, unit: 'sf', unitCost: 1.1 }), area);
          }
          return;
        }
        if (layer.insulation || cls === 'insulation') {
          add(`wall-insulation-rigid-${layer.thickness}`, () => ({ category: 'Insulation', item: `${thk} rigid insulation (${layer.name})`, unit: 'sf', unitCost: 1.6 }), area);
          return;
        }
        switch (cls) {
          case 'drywall':
            add(`drywall-${layer.thickness}`, () => ({ category: 'Wallboard', item: `${thk} drywall, 4' x 8' sheets`, unit: 'ea', unitCost: 16 }), area, true);
            return;
          case 'sheathing':
            add(`wall-sheathing-${layer.material}-${layer.thickness}`, () => ({
              category: 'Siding',
              item: `${thk} ${layer.material === 'osb' ? 'OSB' : 'plywood'} wall sheathing, 4' x 8' sheets`,
              unit: 'ea',
              unitCost: layer.material === 'osb' ? 22 : 38,
            }), area, true);
            // House wrap goes over sheathing behind siding or veneer.
            if (i < main && hasFinishOutside(i) && !hasWrapLayer) add('house-wrap', () => ({ category: 'Siding', item: 'House wrap', unit: 'sf', unitCost: 0.25 }), area);
            return;
          case 'wrap':
            add('house-wrap', () => ({ category: 'Siding', item: 'House wrap', unit: 'sf', unitCost: 0.25 }), area);
            return;
          case 'brick':
          case 'stone':
          case 'block':
            add(`masonry-${layer.material}`, () => ({
              category: 'Masonry',
              item: `${layer.name} (${materialName(layer.material)}), ${thk}`,
              unit: 'sf',
              unitCost: cls === 'brick' ? 14 : cls === 'stone' ? 22 : 12,
            }), area);
            return;
          case 'concrete':
            add(`masonry-concrete-${layer.thickness}`, () => ({ category: 'Masonry', item: `${thk} concrete wall`, unit: 'sf', unitCost: 18 }), area);
            return;
          case 'siding':
          case 'stucco':
            add(`siding-${layer.material}`, () => ({
              category: 'Siding',
              item: `${layer.name} (${materialName(layer.material)})`,
              unit: 'sf',
              unitCost: cls === 'stucco' ? 9 : layer.material.includes('shake') ? 7 : 4.5,
            }), area);
            return;
          default:
            if (layer.role === 'cladding') add(`siding-${layer.material}`, () => ({ category: 'Siding', item: `${layer.name} (${materialName(layer.material)})`, unit: 'sf', unitCost: 5 }), area);
        }
      });
    }
  }
  const out: EstimateLine[] = [];
  for (const a of acc.values()) {
    const sf = Math.round(a.sf * 10) / 10;
    if (a.sheets) {
      out.push({ ...a.line, qty: Math.ceil((a.sf * WASTE) / SHEET_SF), notes: `${Math.round(sf)} sq ft net of openings, +10% waste` });
    } else out.push({ ...a.line, qty: Math.round(sf), notes: 'Net of openings' });
  }
  const order = ['Siding', 'Masonry', 'Insulation', 'Wallboard'];
  return out.filter((l) => l.qty > 0).sort((p, q) => order.indexOf(p.category) - order.indexOf(q.category) || p.item.localeCompare(q.item));
}

function isVeneer(l: WallLayer): boolean {
  const c = materialClass(l.material);
  return c === 'brick' || c === 'stone' || c === 'stucco' || c === 'siding';
}
