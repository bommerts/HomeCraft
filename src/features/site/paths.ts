// Paved areas: driveways, sidewalks and garden paths drawn as a centreline
// with a width, or paved areas drawn as polygons. Concrete, asphalt, pavers,
// gravel or flagstone; optional curbs; draped on the terrain in 3D
// (Site > Paths).

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder, Hatch } from '../../core/drawing';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerBuilder3D, registerDrawer, registerProps, registerTool, type Field, type PropSection } from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';
import { COLORS, ICONS, editItem, isSiteLevel, polyTool, registerPolyEntity, segmentDimensions } from './common';
import { heightSampler } from './field';
import { offsetPolyline, polylineLength, ribbonPolygon, signedArea } from './geom';
import { PAVED_KINDS, PAVING_MATERIALS, siteDefaults, siteLevelId, type Paved, type PavedKind } from './model';
import { meshRegion, ringSamples, ringWall } from './region-mesh';
import { bboxOf, type GridSpec } from './terrain-math';

const list = (d: { paved?: Paved[] }): Paved[] | undefined => d.paved;

/** Paving sits this far above the terrain surface. */
const RAISE = 1;
const CURB_WIDTH = 6;

/** The paved outline: the polygon, or the band around the centreline. */
export function pavedPolygon(p: Paved): Vec2[] {
  if (p.shape === 'area') return p.pts;
  return p.pts.length >= 2 ? ribbonPolygon(p.pts, p.width) : [];
}

export function pavedArea(p: Paved): number {
  const poly = pavedPolygon(p);
  return poly.length >= 3 ? Math.abs(signedArea(poly)) : 0;
}

registerPolyEntity<Paved>({
  type: 'paved',
  prefix: 'pv',
  list,
  ensureList: (d) => (d.paved ??= []),
  title: (_app, p) => p.label || PAVED_KINDS[p.kind]?.label || 'Paving',
  closed: (p) => p.shape === 'area',
  overlay(app, p, d) {
    segmentDimensions(app, d, p.pts, p.shape === 'area', p.shape === 'line' ? p.width : 0);
  },
});

// ---------------------------------------------------------------------------
// Plan

const PAVE_STYLE: Record<string, { fill: string; hatch?: Hatch }> = {
  concrete: { fill: '#e7e4dd' },
  'concrete-broom': { fill: '#e3e0d8', hatch: { spacing: 3, angle: 90, color: 'rgba(120,114,104,0.12)' } },
  'concrete-stamped': { fill: '#dfd5c7', hatch: { spacing: 24, angle: 0, color: 'rgba(120,96,72,0.28)', cross: true } },
  asphalt: { fill: '#c7c4be', hatch: { spacing: 5, angle: 45, color: 'rgba(60,60,60,0.10)' } },
  'pavers-brick': { fill: '#ead3c4', hatch: { spacing: 8, angle: 0, color: 'rgba(150,80,60,0.32)', cross: true } },
  'pavers-gray': { fill: '#dfddd7', hatch: { spacing: 12, angle: 0, color: 'rgba(90,90,90,0.28)', cross: true } },
  gravel: { fill: '#ece5d4', hatch: { spacing: 3, angle: 60, color: 'rgba(130,110,80,0.22)' } },
  flagstone: { fill: '#e1d9c9', hatch: { spacing: 22, angle: 33, color: 'rgba(120,100,70,0.30)', cross: true } },
  mulch: { fill: '#cfb99d', hatch: { spacing: 5, angle: 120, color: 'rgba(110,80,50,0.28)' } },
};

function drawPaved(d: DrawingBuilder, p: Paved): void {
  const poly = pavedPolygon(p);
  if (poly.length < 3) return;
  const style = PAVE_STYLE[p.material] ?? { fill: '#e4e1da' };
  d.polygon(poly, { fill: style.fill, hatch: style.hatch, stroke: { color: COLORS.paveStroke, width: 1 } });
  if (p.curb && p.shape === 'line') {
    for (const side of [1, -1]) d.poly(offsetPolyline(p.pts, side * (p.width / 2 - CURB_WIDTH)), { stroke: { color: COLORS.paveStroke, width: 0.6 } });
  }
}

registerDrawer({
  id: 'paved',
  order: 5,
  draw(app, d, level, opts) {
    if (opts.ghost || !isSiteLevel(app, level.id)) return;
    for (const p of app.store.data.paved ?? []) {
      d.with({ layer: 'site', ref: { type: 'paved', id: p.id }, pick: 1 }, () => drawPaved(d, p));
    }
  },
});

// ---------------------------------------------------------------------------
// 3D

/** Grid aligned to whole cells for a draped slab. */
function slabGrid(poly: Vec2[], cell: number): GridSpec {
  const b = bboxOf(poly);
  const x0 = Math.floor(b.minX / cell) * cell;
  const y0 = Math.floor(b.minY / cell) * cell;
  return { x0, y0, cell, nx: Math.max(1, Math.ceil((b.maxX - x0) / cell)), ny: Math.max(1, Math.ceil((b.maxY - y0) / cell)) };
}

/** A slab following the ground: top at top(x, y), sides down by `depth`. Returns its meshes. */
export function drapedSlab(poly: Vec2[], top: (x: number, y: number) => number, depth: number, material: THREE.Material): THREE.Mesh[] {
  const out: THREE.Mesh[] = [];
  if (poly.length < 3) return out;
  const b = bboxOf(poly);
  const cell = Math.max(12, Math.min(36, Math.sqrt(((b.maxX - b.minX) * (b.maxY - b.minY)) / 4000)));
  const spec = slabGrid(poly, cell);
  const rm = meshRegion(poly, [], spec, top);
  if (rm.indices.length) {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(rm.positions, 3));
    g.setIndex(rm.indices);
    g.computeVertexNormals();
    out.push(new THREE.Mesh(g, material));
  }
  const sides = ringWall(ringSamples(poly, spec), (p) => top(p.x, p.y), (p) => top(p.x, p.y) - depth, (p) => pointInPolygon(p, poly));
  if (sides.length) {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(sides, 3));
    g.computeVertexNormals();
    out.push(new THREE.Mesh(g, material));
  }
  return out;
}

registerBuilder3D({
  id: 'site-paved',
  order: 61,
  build(ctx) {
    const items = ctx.plan.paved;
    if (!items?.length) return;
    const H = heightSampler(ctx.store);
    const levelId = siteLevelId(ctx.plan);
    for (const p of items) {
      const poly = pavedPolygon(p);
      if (poly.length < 3) continue;
      const ref = { type: 'paved', id: p.id };
      const top = (x: number, y: number): number => H(x, y) + RAISE;
      const surface = `${p.id}:surface`;
      for (const m of drapedSlab(poly, top, p.thickness + RAISE, ctx.mat(surface, p.material))) ctx.add(m, { layer: 'site', ref, levelId, surface });
      if (p.curb && p.shape === 'line') {
        const ch = p.curbHeight ?? 6;
        const curbKey = `${p.id}:curb`;
        for (const side of [1, -1]) {
          const edge = offsetPolyline(p.pts, side * (p.width / 2 - CURB_WIDTH / 2));
          const band = ribbonPolygon(edge, CURB_WIDTH);
          for (const m of drapedSlab(band, (x, y) => top(x, y) + ch, ch + p.thickness, ctx.mat(curbKey, 'concrete'))) ctx.add(m, { layer: 'site', ref, levelId, surface: curbKey });
        }
      }
      ctx.addWalkSurface({ contains: (q) => pointInPolygon(q, poly), heightAt: (q) => top(q.x, q.y) });
    }
  },
});

// ---------------------------------------------------------------------------
// Tools

const widths: Record<PavedKind, number | null> = { driveway: null, sidewalk: null, path: null, patio: null };
const materials: Record<PavedKind, string | null> = { driveway: null, sidewalk: null, path: null, patio: null };

function defaultWidth(app: App, kind: PavedKind): number {
  const s = siteDefaults(app.store.data);
  return widths[kind] ?? (kind === 'driveway' ? s.drivewayWidth : kind === 'sidewalk' ? s.sidewalkWidth : s.pathWidth);
}

function newPavedFields(app: App, kind: PavedKind, line: boolean): PropSection[] {
  const fields: Field[] = [];
  if (line)
    fields.push({
      kind: 'length',
      label: 'Width',
      value: defaultWidth(app, kind),
      min: 6,
      set: (v) => {
        widths[kind] = v;
      },
    });
  fields.push({
    kind: 'select',
    label: 'Material',
    value: materials[kind] ?? PAVED_KINDS[kind].material,
    options: PAVING_MATERIALS.map((m) => ({ value: m.id, label: m.label })),
    set: (v) => {
      materials[kind] = v;
    },
  });
  return [{ title: `New ${PAVED_KINDS[kind].label.toLowerCase()}s`, fields }];
}

function pavedTool(kind: PavedKind, label: string, icon: string, order: number): void {
  const line = kind !== 'patio';
  registerTool(
    polyTool({
      id: `site-${kind}`,
      label,
      menu: 'Site/Paths',
      order,
      icon,
      close: line ? 'never' : 'always',
      noun: line ? `${label.toLowerCase()} centreline` : 'paved area',
      preview(app, d, pts) {
        const style = PAVE_STYLE[materials[kind] ?? PAVED_KINDS[kind].material];
        const poly = line ? (pts.length >= 2 ? ribbonPolygon(pts, defaultWidth(app, kind)) : []) : pts;
        if (poly.length >= 3) d.polygon(poly, { fill: style?.fill ?? '#e4e1da', stroke: { color: COLORS.paveStroke, width: 1, dash: [5, 3] } });
      },
      finish(app, pts, closed) {
        const s = siteDefaults(app.store.data);
        const item: Paved = {
          id: newId('pv'),
          kind,
          shape: line ? 'line' : 'area',
          pts: pts.map((p) => ({ ...p })),
          width: defaultWidth(app, kind),
          material: materials[kind] ?? PAVED_KINDS[kind].material,
          thickness: s.pavingThickness,
        };
        if (!line && !closed) return;
        app.store.commit((d) => {
          (d.paved ??= []).push(item);
        });
      },
      idleProps: (app) => newPavedFields(app, kind, line),
    }),
  );
}

pavedTool('driveway', 'Driveway', ICONS.driveway, 30);
pavedTool('sidewalk', 'Sidewalk', ICONS.sidewalk, 31);
pavedTool('path', 'Garden Path', ICONS.path, 32);
pavedTool('patio', 'Paved Area', ICONS.paved, 33);

// ---------------------------------------------------------------------------
// Properties

registerProps({
  id: 'paved',
  type: 'paved',
  order: 0,
  sections(app, ref) {
    const p = app.store.data.paved?.find((x) => x.id === ref.id);
    if (!p) return null;
    const edit = (fn: (x: Paved, d: PlanData) => void): void => editItem(app, list, ref.id, fn);
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Type',
        value: p.kind,
        options: (Object.keys(PAVED_KINDS) as PavedKind[]).map((k) => ({ value: k, label: PAVED_KINDS[k].label })),
        set: (v) => edit((x) => (x.kind = v as PavedKind)),
      },
      {
        kind: 'select',
        label: 'Material',
        value: PAVING_MATERIALS.some((m) => m.id === p.material) ? p.material : 'concrete',
        options: PAVING_MATERIALS.map((m) => ({ value: m.id, label: m.label })),
        set: (v) =>
          edit((x, d) => {
            x.material = v;
            delete d.materials[`${x.id}:surface`];
          }),
      },
    ];
    if (p.shape === 'line') fields.push({ kind: 'length', label: 'Width', value: p.width, min: 6, max: 100 * 12, set: (v) => edit((x) => (x.width = v)) });
    fields.push({ kind: 'length', label: 'Thickness', value: p.thickness, min: 0.5, max: 24, set: (v) => edit((x) => (x.thickness = v)) });
    if (p.shape === 'line') {
      fields.push({ kind: 'checkbox', label: 'Curbs', value: !!p.curb, set: (v) => edit((x) => (x.curb = v || undefined)) });
      if (p.curb) fields.push({ kind: 'length', label: 'Curb height', value: p.curbHeight ?? 6, min: 1, max: 24, set: (v) => edit((x) => (x.curbHeight = v)) });
    }
    fields.push(
      { kind: 'text', label: 'Label', value: p.label ?? '', set: (v) => edit((x) => (x.label = v.trim() || undefined)) },
      { kind: 'info', label: 'Area', value: formatArea(pavedArea(p)) },
    );
    if (p.shape === 'line') fields.push({ kind: 'info', label: 'Length', value: formatLength(polylineLength(p.pts)) });
    fields.push({ kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() });
    return { title: p.label || PAVED_KINDS[p.kind].label, order: 0, fields };
  },
});
