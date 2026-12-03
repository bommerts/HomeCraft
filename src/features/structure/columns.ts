// Library columns (Structure/Columns) and soffits (Structure/Soffits).
// Columns stand floor to ceiling and soffits reach up to the ceiling, and
// they stay fitted as the ceiling changes until resized by hand (fit.ts).

import type * as THREE from 'three';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { registerCatalogItem, registerMaterial, type CatalogItem, type ModelKit } from '../../core/registry';
import { TriSink } from '../ceilings/build';
import { fitFields } from './fit';

// Fallbacks for non-core materials (the Materials feature replaces them with textured versions).
registerMaterial({ id: 'wood-cedar', name: 'Cedar', category: 'Wood', color: '#b07a52', roughness: 0.75 });
registerMaterial({ id: 'wood-pine', name: 'Pine', category: 'Wood', color: '#c9a273', roughness: 0.7 });
registerMaterial({ id: 'stone-ledgestone', name: 'Ledgestone', category: 'Stone', color: '#9c9387', roughness: 0.95 });

const INK = '#3d3a33';
const THIN: Stroke = { color: INK, width: 0.6 };
const CUT: Stroke = { color: INK, width: 1.4 };
const HIDDEN: Stroke = { color: '#6f6a5f', width: 0.75, dash: [5, 3] };
const WHITE = '#ffffff';

/** An ellipse (circle when rx = ry) in an object's local frame. */
function ellipse(local: (p: Vec2) => Vec2, rx: number, ry: number, n = 40): Vec2[] {
  const pts: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    pts.push(local({ x: Math.cos(a) * rx, y: Math.sin(a) * ry }));
  }
  return pts;
}

function rectPts(local: (p: Vec2) => Vec2, w: number, h: number): Vec2[] {
  return [local({ x: -w / 2, y: -h / 2 }), local({ x: w / 2, y: -h / 2 }), local({ x: w / 2, y: h / 2 }), local({ x: -w / 2, y: h / 2 })];
}

/** A mesh for a slot with the painter's surface key. */
function part(kit: ModelKit, o: PlacedObject, geo: THREE.BufferGeometry, slot: string): THREE.Mesh {
  const m = new kit.THREE.Mesh(geo, kit.mat(slot));
  m.userData.surface = `${o.id}:${slot}`;
  return m;
}

/** A tapered square shaft (flat faces): bottom wb x db at y0 to top wt x dt at y1. */
export function frustumGeometry(kit: ModelKit, wb: number, db: number, wt: number, dt: number, y0: number, y1: number): THREE.BufferGeometry {
  const T = kit.THREE;
  const B = [
    [-wb / 2, -db / 2],
    [wb / 2, -db / 2],
    [wb / 2, db / 2],
    [-wb / 2, db / 2],
  ].map(([x, z]) => new T.Vector3(x, y0, z));
  const U = [
    [-wt / 2, -dt / 2],
    [wt / 2, -dt / 2],
    [wt / 2, dt / 2],
    [-wt / 2, dt / 2],
  ].map(([x, z]) => new T.Vector3(x, y1, z));
  const sink = new TriSink();
  for (let i = 0; i < 4; i++) {
    const j = (i + 1) % 4;
    const mid = B[i].clone().add(B[j]).multiplyScalar(0.5);
    sink.quad(B[i], B[j], U[j], U[i], new T.Vector3(mid.x, 0, mid.z));
  }
  sink.quad(U[0], U[1], U[2], U[3], new T.Vector3(0, 1, 0));
  sink.quad(B[0], B[1], B[2], B[3], new T.Vector3(0, -1, 0));
  return sink.geometry();
}

/** A lathed (round) part, stretched to an elliptical footprint when depth differs from width. */
function lathe(kit: ModelKit, o: PlacedObject, profile: Vec2[], slot: string): THREE.Mesh {
  const m = kit.lathe(profile, slot, 40);
  if (Math.abs(o.depth - o.width) > 1e-6) m.scale.z = o.depth / o.width;
  return m;
}

const columnBase = {
  mount: 'floor' as const,
  layer: 'beams',
  defaultProps: { autoFit: true },
  props: fitFields('column'),
};

const columns: CatalogItem[] = [
  {
    ...columnBase,
    id: 'col-square-post',
    name: 'Square Post 5 1/2"',
    category: 'Structure/Columns',
    width: 5.5,
    depth: 5.5,
    height: 96,
    slots: { post: 'wood-cedar' },
    keywords: ['post', '6x6', 'wood', 'column', 'support'],
    symbol(d, o, local) {
      const pts = rectPts(local, o.width, o.depth);
      d.polygon(pts, { fill: WHITE, stroke: CUT });
      d.line(pts[0], pts[2], THIN);
      d.line(pts[1], pts[3], THIN);
    },
    model: (o, kit) => kit.box(o.width, o.height, o.depth, 0, 0, 0, 'post'),
  },
  {
    ...columnBase,
    id: 'col-round',
    name: 'Round Column 10"',
    category: 'Structure/Columns',
    width: 10,
    depth: 10,
    height: 96,
    slots: { column: 'trim-white' },
    keywords: ['round', 'pillar', 'column', 'support'],
    symbol(d, o, local) {
      const k = o.depth / o.width;
      const r = o.width / 2;
      d.polygon(ellipse(local, r + 1, (r + 1) * k), { stroke: HIDDEN });
      d.polygon(ellipse(local, r, r * k), { fill: WHITE, stroke: CUT });
    },
    model(o, kit) {
      const r = o.width / 2;
      const H = o.height;
      const top = r * 0.92;
      const profile: Vec2[] = [
        { x: 0, y: 0 },
        { x: r + 1, y: 0 },
        { x: r + 1, y: 1.5 },
        { x: r + 0.75, y: 2.1 },
        { x: r + 0.3, y: 2.6 },
        { x: r, y: 3 },
        { x: r, y: H * 0.33 },
        { x: (r + top) / 2, y: H * 0.66 },
        { x: top, y: H - 3.2 },
        { x: top + 0.25, y: H - 2.8 },
        { x: r + 0.55, y: H - 2.1 },
        { x: r + 0.9, y: H - 1.5 },
        { x: r + 0.9, y: H },
        { x: 0, y: H },
      ];
      return lathe(kit, o, profile, 'column');
    },
  },
  {
    ...columnBase,
    id: 'col-craftsman',
    name: 'Craftsman Tapered Column on Pedestal',
    category: 'Structure/Columns',
    width: 16,
    depth: 16,
    height: 96,
    slots: { pedestal: 'stone-ledgestone', trim: 'trim-white', shaft: 'trim-white' },
    keywords: ['craftsman', 'tapered', 'porch', 'pedestal', 'stone', 'column', 'bungalow'],
    symbol(d, o, local) {
      d.polygon(rectPts(local, o.width, o.depth), { fill: WHITE, stroke: THIN });
      d.polygon(rectPts(local, o.width - 1.5, o.depth - 1.5), { stroke: HIDDEN });
      // The shaft where the plan cuts it (about 4' up).
      d.polygon(rectPts(local, o.width * 0.64, o.depth * 0.64), { fill: WHITE, stroke: CUT });
    },
    model(o, kit) {
      const w = o.width;
      const dd = o.depth;
      const H = Math.max(1, o.height);
      const ped = Math.min(36, H * 0.4);
      const capH = Math.min(5, H * 0.06);
      const baseTrim = Math.min(4, ped * 0.4);
      const pedTrim = Math.min(1.5, ped * 0.25);
      const pedBody = Math.max(0.1, ped - baseTrim - pedTrim);
      const capTop = Math.min(1.5, capH * 0.45);
      const capBot = Math.max(0.1, capH - capTop);
      return kit.group(
        kit.box(w, baseTrim, dd, 0, 0, 0, 'trim'),
        kit.box(Math.max(0.5, w - 1.5), pedBody, Math.max(0.5, dd - 1.5), 0, baseTrim, 0, 'pedestal'),
        kit.box(w, pedTrim, dd, 0, ped - pedTrim, 0, 'trim'),
        part(kit, o, frustumGeometry(kit, w * 0.72, dd * 0.72, w * 0.5, dd * 0.5, ped, Math.max(ped + 0.1, H - capH)), 'shaft'),
        kit.box(w * 0.6, capBot, dd * 0.6, 0, H - capH, 0, 'trim'),
        kit.box(w * 0.72, capTop, dd * 0.72, 0, H - capTop, 0, 'trim'),
      );
    },
  },
  {
    ...columnBase,
    id: 'col-tuscan',
    name: 'Tuscan Column',
    category: 'Structure/Columns',
    width: 14,
    depth: 14,
    height: 96,
    slots: { column: 'trim-white' },
    keywords: ['tuscan', 'classical', 'doric', 'round', 'porch', 'column', 'capital', 'base'],
    symbol(d, o, local) {
      d.polygon(rectPts(local, o.width, o.depth), { fill: WHITE, stroke: THIN });
      const r = o.width * 0.36;
      d.polygon(ellipse(local, r, (r * o.depth) / o.width), { fill: WHITE, stroke: CUT });
    },
    model(o, kit) {
      const w = o.width;
      const H = Math.max(1, o.height);
      const D = w * 0.72;
      const R = D / 2;
      // Scale vertical proportions down on very short columns so the lathe profile never folds/inverts.
      const vScale = Math.min(1, H / Math.max(1e-3, 1.25 * D));
      const dV = D * vScale;
      const y0 = 0.28 * dV;
      const ys0 = y0 + 0.3 * dV;
      const ys1 = Math.max(ys0 + 0.1, H - 0.4 * dV);
      const top = 0.84 * R;
      const shaft: Vec2[] = [];
      for (let i = 0; i <= 6; i++) {
        const f = i / 6;
        // Entasis: straight for the lower third, then a gentle taper.
        const t = f <= 1 / 3 ? 0 : (f - 1 / 3) / (2 / 3);
        shaft.push({ x: R - (R - top) * (t * t * 0.4 + t * 0.6), y: ys0 + (ys1 - ys0) * f });
      }
      const yE = ys1 + 0.16 * dV;
      const profile: Vec2[] = [
        { x: 0, y: y0 },
        { x: R + 0.13 * D, y: y0 },
        { x: R + 0.16 * D, y: y0 + 0.05 * dV },
        { x: R + 0.16 * D, y: y0 + 0.11 * dV },
        { x: R + 0.12 * D, y: y0 + 0.17 * dV },
        { x: R + 0.05 * D, y: y0 + 0.2 * dV },
        { x: R + 0.04 * D, y: y0 + 0.25 * dV },
        ...shaft,
        { x: top + 0.06 * D, y: ys1 + 0.02 * dV },
        { x: top + 0.06 * D, y: ys1 + 0.07 * dV },
        { x: top, y: ys1 + 0.09 * dV },
        { x: top, y: yE },
        { x: top + 0.08 * D, y: yE + 0.02 * dV },
        { x: R + 0.04 * D, y: yE + 0.06 * dV },
        { x: R + 0.1 * D, y: yE + 0.1 * dV },
        { x: R + 0.12 * D, y: yE + 0.12 * dV },
        { x: 0, y: yE + 0.12 * dV },
      ];
      const abacusY = yE + 0.12 * dV;
      return kit.group(
        kit.box(w, Math.max(0.1, y0), o.depth, 0, 0, 0, 'column'),
        lathe(kit, o, profile, 'column'),
        kit.box(w * 0.94, Math.max(0.1, H - abacusY), o.depth * 0.94, 0, abacusY, 0, 'column'),
      );
    },
  },
];

const soffitBase = {
  mount: 'floor' as const,
  slots: { body: 'paint-white' },
  defaultProps: { autoFit: true },
  props: fitFields('soffit'),
  symbol(d: DrawingBuilder, o: PlacedObject, local: (p: Vec2) => Vec2): void {
    // Overhead: dashed outline with a dashed cross.
    const pts = rectPts(local, o.width, o.depth);
    d.polygon(pts, { fill: 'rgba(255,255,255,0.35)', stroke: HIDDEN });
    d.line(pts[0], pts[2], HIDDEN);
    d.line(pts[1], pts[3], HIDDEN);
  },
  model: (o: PlacedObject, kit: ModelKit) => kit.box(o.width, o.height, o.depth, 0, 0, 0, 'body'),
};

const soffits: CatalogItem[] = [
  {
    ...soffitBase,
    id: 'soffit-box',
    name: 'Box Soffit (over cabinets)',
    category: 'Structure/Soffits',
    width: 36,
    depth: 14,
    height: 12,
    elevation: 84,
    keywords: ['soffit', 'bulkhead', 'cabinet', 'drywall', 'furr down', 'kitchen'],
  },
  {
    ...soffitBase,
    id: 'soffit-bulkhead',
    name: 'Bulkhead Soffit (ducts)',
    category: 'Structure/Soffits',
    width: 48,
    depth: 24,
    height: 14,
    elevation: 82,
    keywords: ['soffit', 'bulkhead', 'duct', 'chase', 'drywall', 'drop'],
  },
];

for (const item of [...columns, ...soffits]) registerCatalogItem(item);

export const COLUMN_IDS = columns.map((c) => c.id);
export const SOFFIT_IDS = soffits.map((c) => c.id);
