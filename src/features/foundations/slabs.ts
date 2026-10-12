// Build > Slab (Chief [M p.751-755]): Slab, Slab Hole, Slab With Footing,
// Round Pier and Square Pad. A slab is a closed outline on a level with a
// thickness and a top height (from the level's floor); a slab hole cuts the
// slabs it lies in; a slab with footing has a footing around the inside of
// its perimeter. Piers and pads are concrete posts / pads placed with a click.
// Data (plan.slabs, plan.piers), plan symbols, 3D, properties, tools and the
// materials list.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, dot, labelPoint, norm, perp, pointInPolygon, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type Level, type PlanData } from '../../core/model';
import {
  registerBuilder3D,
  registerDrawer,
  registerEntityType,
  registerEstimator,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerTool,
  type DrawOptions,
  type EstimateLine,
  type Field,
  type Handle,
  type PropSection,
} from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';
import { MeshBatch } from './mesh';
import { polygonTool, r3, snapPlanPoint } from './polytool';

export interface SlabFooting {
  /** Bottom of the footing below the slab's top. */
  depth: number;
  width: number;
  /** How far the footing reaches past the slab's edges (0 = flush). */
  offset?: number;
  /** Chamfer where the footing meets the underside of the slab (Chief: Chamfer Width / Height; 0 = none). */
  chamferWidth?: number;
  chamferHeight?: number;
}

/** A slab footing's chamfer, kept within the footing's depth below the slab; null when there is none. */
export function slabChamfer(f: SlabFooting, thickness: number): { width: number; height: number } | null {
  const width = Math.max(0, Number(f.chamferWidth) || 0);
  const height = Math.min(Math.max(0, Number(f.chamferHeight) || 0), Math.max(0, f.depth - thickness));
  return width > 0.01 && height > 0.01 ? { width, height } : null;
}

export interface Slab {
  id: string;
  levelId: string;
  /** Outline, counter-clockwise (positive area). */
  pts: Vec2[];
  /** Hole in Slab: cuts the slabs it lies in. */
  hole?: boolean;
  thickness?: number;
  /** Top relative to the level's floor. */
  top?: number;
  footing?: SlabFooting | null;
}

export type PierShape = 'round' | 'square';

export interface Pier {
  id: string;
  levelId: string;
  x: number;
  y: number;
  shape: PierShape;
  width?: number;
  /** Top relative to the level's floor. */
  top?: number;
  /** Height from bottom to top. */
  height?: number;
}

declare module '../../core/model' {
  interface PlanData {
    slabs?: Slab[];
    piers?: Pier[];
  }
}

export const SLAB_DEFAULTS = { thickness: 4, top: 0, footing: { depth: 16, width: 12, offset: 0 } };
export const PIER_DEFAULTS: Record<PierShape, { width: number; height: number }> = {
  round: { width: 12, height: 24 },
  square: { width: 24, height: 8 },
};
export const PIER_LABEL: Record<PierShape, string> = { round: 'Round Pier', square: 'Square Pad' };

const CU_IN_PER_CY = 46656;
const FILL = '#e4e0d6';
const HATCH = { spacing: 4, angle: 45, color: '#a39d90' };
const LINE = '#3b3a36';

export const slabsOf = (d: PlanData): Slab[] => d.slabs ?? [];
export const piersOf = (d: PlanData): Pier[] => d.piers ?? [];

export function slabTitle(s: Pick<Slab, 'hole' | 'footing'>): string {
  return s.hole ? 'Slab Hole' : s.footing ? 'Slab With Footing' : 'Slab';
}

/** Resolved heights of a slab (absolute). */
export function slabHeights(s: Slab, level: Pick<Level, 'elevation'>): { top: number; bottom: number; thickness: number } {
  const thickness = Math.max(0.5, Number(s.thickness ?? SLAB_DEFAULTS.thickness) || SLAB_DEFAULTS.thickness);
  const top = level.elevation + (Number.isFinite(s.top) ? (s.top as number) : SLAB_DEFAULTS.top);
  return { top, bottom: top - thickness, thickness };
}

/** Move each edge of a counter-clockwise polygon outward by `d` (negative = inward). */
export function grow(poly: Vec2[], d: number): Vec2[] {
  const n = poly.length;
  const lines = poly.map((p, i) => {
    const u = norm(sub(poly[(i + 1) % n], p));
    return { p: add(p, scale(perp(u), -d)), u };
  });
  return lines.map((cur, i) => {
    const prev = lines[(i - 1 + n) % n];
    const den = prev.u.x * cur.u.y - prev.u.y * cur.u.x;
    if (Math.abs(den) < 1e-9) return cur.p;
    const t = ((cur.p.x - prev.p.x) * cur.u.y - (cur.p.y - prev.p.y) * cur.u.x) / den;
    return add(prev.p, scale(prev.u, t));
  });
}

/** Holes (on the same level) that lie in a slab. */
export function holesOf(d: PlanData, s: Slab): Vec2[][] {
  if (s.hole) return [];
  return slabsOf(d)
    .filter((h) => h.hole && h.levelId === s.levelId && h.pts.length >= 3 && pointInPolygon(labelPoint(h.pts), s.pts))
    .map((h) => h.pts);
}

/** Area (square inches) of a slab minus its holes. */
export function slabArea(d: PlanData, s: Slab): number {
  return Math.max(0, Math.abs(polygonArea(s.pts)) - holesOf(d, s).reduce((a, h) => a + Math.abs(polygonArea(h)), 0));
}

/** Concrete in a slab and its footing (cubic inches). */
export function slabVolume(d: PlanData, s: Slab): number {
  if (s.hole) return 0;
  const t = Number(s.thickness ?? SLAB_DEFAULTS.thickness) || SLAB_DEFAULTS.thickness;
  let v = slabArea(d, s) * t;
  const f = s.footing;
  if (f && f.depth > t) {
    const outer = grow(s.pts, f.offset ?? 0);
    const inner = grow(s.pts, (f.offset ?? 0) - f.width);
    v += (Math.abs(polygonArea(outer)) - Math.abs(polygonArea(inner))) * (f.depth - t);
    const ch = slabChamfer(f, t);
    if (ch) v += inner.reduce((a, p, i) => a + dist(p, inner[(i + 1) % inner.length]), 0) * ((ch.width * ch.height) / 2);
  }
  return v;
}

/** Make an outline counter-clockwise and drop repeated points (in place). */
export function normalizeSlab(s: Slab): void {
  const pts: Vec2[] = [];
  for (const p of s.pts) {
    const last = pts[pts.length - 1];
    if (!last || dist(last, p) > 0.25) pts.push({ x: p.x, y: p.y });
  }
  while (pts.length > 1 && dist(pts[0], pts[pts.length - 1]) <= 0.25) pts.pop();
  if (polygonArea(pts) < 0) pts.reverse();
  s.pts = pts;
}

/** One closed outline with each hole joined to it by a hairline bridge (for a hatched plan fill). */
function keyhole(outer: Vec2[], holes: Vec2[][]): Vec2[] {
  let ring = [...outer];
  for (const h of holes) {
    let bi = 0;
    let bj = 0;
    let bd = Infinity;
    ring.forEach((p, i) =>
      h.forEach((q, j) => {
        const dd = dist(p, q);
        if (dd < bd) {
          bd = dd;
          bi = i;
          bj = j;
        }
      }),
    );
    // Walk the hole the other way round (clockwise) and come back.
    const rev = [...h.slice(bj), ...h.slice(0, bj)].concat([h[bj]]).reverse();
    ring = [...ring.slice(0, bi + 1), ...rev, ring[bi], ...ring.slice(bi + 1)];
  }
  return ring;
}

// ---------------------------------------------------------------------------
// Data

registerLayer({ id: 'slabs', name: 'Slabs', group: 'Architectural', order: 31, has3d: true });

registerMigration((d) => {
  const rs = (d as { slabs?: unknown }).slabs;
  d.slabs = (Array.isArray(rs) ? (rs as Partial<Slab>[]) : [])
    .filter((s) => s && typeof s === 'object' && Array.isArray(s.pts))
    .map((s) => ({ ...s, id: String(s.id ?? newId('sl')), levelId: String(s.levelId ?? ''), pts: s.pts!.map((p) => ({ x: Number(p?.x) || 0, y: Number(p?.y) || 0 })) }) as Slab);
  const rp = (d as { piers?: unknown }).piers;
  d.piers = (Array.isArray(rp) ? (rp as Partial<Pier>[]) : [])
    .filter((p) => p && typeof p === 'object')
    .map((p) => ({ ...p, id: String(p.id ?? newId('pr')), levelId: String(p.levelId ?? ''), x: Number(p.x) || 0, y: Number(p.y) || 0, shape: p.shape === 'square' ? 'square' : 'round' }) as Pier);
  const first = d.levels.find((l) => l.kind === 'floor') ?? d.levels[0];
  for (const x of [...d.slabs, ...d.piers]) if (!d.levels.some((l) => l.id === x.levelId)) x.levelId = first.id;
});

registerNormalizer((d) => {
  if (!d.slabs?.length && !d.piers?.length) return;
  const levels = new Set(d.levels.map((l) => l.id));
  if (d.slabs) {
    d.slabs = d.slabs.filter((s) => levels.has(s.levelId));
    for (const s of d.slabs) normalizeSlab(s);
    d.slabs = d.slabs.filter((s) => s.pts.length >= 3 && Math.abs(polygonArea(s.pts)) >= 1);
  }
  if (d.piers) d.piers = d.piers.filter((p) => levels.has(p.levelId));
});

const findSlab = (d: PlanData, id: string): Slab | undefined => d.slabs?.find((s) => s.id === id);
const findPier = (d: PlanData, id: string): Pier | undefined => d.piers?.find((p) => p.id === id);

function overridesOf(d: PlanData, id: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, m] of Object.entries(d.materials)) if (k.startsWith(`${id}:`)) out[k.slice(id.length + 1)] = m;
  return out;
}

const rot = (p: Vec2, about: Vec2, angle: number): Vec2 => {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return r3({ x: about.x + x * c - y * s, y: about.y + x * s + y * c });
};

// ---------------------------------------------------------------------------
// Entities

registerEntityType({
  id: 'slab',
  title: (app, id) => slabTitle(findSlab(app.store.data, id) ?? {}),
  exists: (app, id) => !!findSlab(app.store.data, id),
  levelOf: (app, id) => findSlab(app.store.data, id)?.levelId,
  remove(d, id) {
    if (d.slabs) d.slabs = d.slabs.filter((s) => s.id !== id);
  },
  translate(d, id, delta) {
    const s = findSlab(d, id);
    if (s) s.pts = s.pts.map((p) => r3(add(p, delta)));
  },
  rotate(d, id, angle, about) {
    const s = findSlab(d, id);
    if (s) s.pts = s.pts.map((p) => rot(p, about, angle));
  },
  copy(app, id) {
    const s = findSlab(app.store.data, id);
    return s ? { slab: clone(s), materials: overridesOf(app.store.data, id) } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as { slab?: Slab; materials?: Record<string, string> };
    if (!src?.slab?.pts) return null;
    const s: Slab = { ...clone(src.slab), id: newId('sl'), levelId, pts: src.slab.pts.map((p) => r3(add(p, delta))) };
    (d.slabs ??= []).push(s);
    for (const [slot, m] of Object.entries(src.materials ?? {})) d.materials[`${s.id}:${slot}`] = m;
    return s.id;
  },
  handles(app, id): Handle[] {
    const s = findSlab(app.store.data, id);
    if (!s) return [];
    const n = s.pts.length;
    const hs: Handle[] = s.pts.map((p, i) => ({
      p: { ...p },
      kind: 'corner',
      cursor: 'crosshair',
      drag: (a: App) => ({
        move(_p, e) {
          const x = findSlab(a.store.data, id);
          if (x) x.pts[i] = snapPlanPoint(a, e, null, [x.pts[i]]).point;
        },
      }),
    }));
    for (let i = 0; i < n; i++) {
      const p = s.pts[i];
      const q = s.pts[(i + 1) % n];
      if (dist(p, q) < 12) continue;
      const nrm = perp(norm(sub(q, p)));
      hs.push({
        p: scale(add(p, q), 0.5),
        kind: 'edge',
        cursor: 'move',
        drag: (a: App, start: Vec2) => {
          const p0 = { ...p };
          const q0 = { ...q };
          const grid = Number(a.prefs.get('grid')) || 1;
          return {
            move(pt) {
              const x = findSlab(a.store.data, id);
              if (!x) return;
              const off = Math.round(dot(sub(pt, start), nrm) / grid) * grid;
              x.pts[i] = r3(add(p0, scale(nrm, off)));
              x.pts[(i + 1) % x.pts.length] = r3(add(q0, scale(nrm, off)));
            },
          };
        },
      });
    }
    return hs;
  },
  open: (app) => app.ui.showPanel('properties'),
});

registerEntityType({
  id: 'pier',
  title: (app, id) => PIER_LABEL[findPier(app.store.data, id)?.shape ?? 'round'],
  exists: (app, id) => !!findPier(app.store.data, id),
  levelOf: (app, id) => findPier(app.store.data, id)?.levelId,
  remove(d, id) {
    if (d.piers) d.piers = d.piers.filter((p) => p.id !== id);
  },
  translate(d, id, delta) {
    const p = findPier(d, id);
    if (!p) return;
    p.x = Math.round((p.x + delta.x) * 1000) / 1000;
    p.y = Math.round((p.y + delta.y) * 1000) / 1000;
  },
  rotate(d, id, angle, about) {
    const p = findPier(d, id);
    if (!p) return;
    const q = rot({ x: p.x, y: p.y }, about, angle);
    p.x = q.x;
    p.y = q.y;
  },
  copy(app, id) {
    const p = findPier(app.store.data, id);
    return p ? { pier: clone(p), materials: overridesOf(app.store.data, id) } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as { pier?: Pier; materials?: Record<string, string> };
    if (!src?.pier) return null;
    const p: Pier = { ...clone(src.pier), id: newId('pr'), levelId, x: src.pier.x + delta.x, y: src.pier.y + delta.y };
    (d.piers ??= []).push(p);
    for (const [slot, m] of Object.entries(src.materials ?? {})) d.materials[`${p.id}:${slot}`] = m;
    return p.id;
  },
  open: (app) => app.ui.showPanel('properties'),
});

// ---------------------------------------------------------------------------
// Properties (Slab Specification, Pier/Pad Specification)

function editSlab(app: App, id: string, fn: (s: Slab) => void): void {
  app.store.commit((d) => {
    const s = findSlab(d, id);
    if (s) fn(s);
  });
}

function editPier(app: App, id: string, fn: (p: Pier) => void): void {
  app.store.commit((d) => {
    const p = findPier(d, id);
    if (p) fn(p);
  });
}

function materialField(app: App, key: string, label: string, def: string): Field {
  return {
    kind: 'material',
    label,
    value: app.store.data.materials[key] ?? def,
    set: (m) =>
      app.store.commit((d) => {
        if (m && m !== def) d.materials[key] = m;
        else delete d.materials[key];
      }),
  };
}

registerProps({
  id: 'slab',
  type: 'slab',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const s = findSlab(app.store.data, ref.id);
    const level = s && app.store.level(s.levelId);
    if (!s || !level) return null;
    const { top, bottom, thickness } = slabHeights(s, level);
    const rel = top - level.elevation;
    const general: Field[] = [
      { kind: 'checkbox', label: 'Hole in slab', value: !!s.hole, set: (v) => editSlab(app, s.id, (x) => (v ? (x.hole = true) : delete x.hole)) },
    ];
    if (!s.hole) {
      general.push(
        { kind: 'length', label: 'Thickness', value: thickness, min: 0.5, max: 120, set: (v) => editSlab(app, s.id, (x) => (x.thickness = v)) },
        { kind: 'length', label: 'Top (from floor)', value: rel, min: -2400, max: 2400, set: (v) => editSlab(app, s.id, (x) => (x.top = v)) },
        { kind: 'length', label: 'Bottom (from floor)', value: bottom - level.elevation, min: -2400, max: 2400, set: (v) => editSlab(app, s.id, (x) => (x.thickness = Math.max(0.5, rel - v))) },
      );
    }
    const sections: PropSection[] = [{ title: slabTitle(s), order: 0, fields: general }];
    if (!s.hole) {
      const f = s.footing;
      const footing: Field[] = [
        {
          kind: 'checkbox',
          label: 'Has footing',
          value: !!f,
          set: (v) => editSlab(app, s.id, (x) => (v ? (x.footing = { ...SLAB_DEFAULTS.footing }) : delete x.footing)),
        },
      ];
      if (f) {
        footing.push(
          { kind: 'length', label: 'Footing depth (below top)', value: f.depth, min: thickness, max: 120, set: (v) => editSlab(app, s.id, (x) => x.footing && (x.footing.depth = v)) },
          { kind: 'length', label: 'Footing width', value: f.width, min: 2, max: 96, set: (v) => editSlab(app, s.id, (x) => x.footing && (x.footing.width = v)) },
          { kind: 'length', label: 'Footing offset', value: f.offset ?? 0, min: 0, max: 48, set: (v) => editSlab(app, s.id, (x) => x.footing && (x.footing.offset = v)) },
          { kind: 'length', label: 'Chamfer width', value: f.chamferWidth ?? 0, min: 0, max: 48, set: (v) => editSlab(app, s.id, (x) => x.footing && (x.footing.chamferWidth = v)) },
          { kind: 'length', label: 'Chamfer height', value: f.chamferHeight ?? 0, min: 0, max: 48, set: (v) => editSlab(app, s.id, (x) => x.footing && (x.footing.chamferHeight = v)) },
        );
      }
      sections.push({ title: 'Footing', order: 1, panel: 'General', fields: footing });
      sections.push({ title: 'Slab material', order: 3, panel: 'Materials', fields: [materialField(app, `${s.id}:slab`, 'Slab', 'concrete'), ...(f ? [materialField(app, `${s.id}:footing`, 'Footing', 'concrete')] : [])] });
    }
    const perim = s.pts.reduce((a, p, i) => a + dist(p, s.pts[(i + 1) % s.pts.length]), 0);
    sections.push({
      title: 'Polyline',
      order: 2,
      panel: 'Polyline',
      fields: [
        { kind: 'info', label: 'Perimeter', value: formatLength(perim) },
        { kind: 'info', label: 'Area', value: formatArea(s.hole ? Math.abs(polygonArea(s.pts)) : slabArea(app.store.data, s)) },
        ...(s.hole ? [] : [{ kind: 'info' as const, label: 'Volume', value: `${(slabVolume(app.store.data, s) / CU_IN_PER_CY).toFixed(2)} cu yd` }]),
        { kind: 'info', label: 'Number of lines', value: String(s.pts.length) },
      ],
    });
    return sections;
  },
});

registerProps({
  id: 'pier',
  type: 'pier',
  order: 0,
  sections(app, ref): PropSection | null {
    const p = findPier(app.store.data, ref.id);
    if (!p) return null;
    const def = PIER_DEFAULTS[p.shape];
    const width = p.width ?? def.width;
    const top = p.top ?? 0;
    const height = p.height ?? def.height;
    return {
      title: PIER_LABEL[p.shape],
      order: 0,
      fields: [
        {
          kind: 'select',
          label: 'Type',
          value: p.shape,
          options: (Object.keys(PIER_LABEL) as PierShape[]).map((k) => ({ value: k, label: PIER_LABEL[k] })),
          set: (v) =>
            editPier(app, p.id, (x) => {
              x.shape = v as PierShape;
              delete x.width;
              delete x.height;
            }),
        },
        { kind: 'length', label: p.shape === 'round' ? 'Diameter' : 'Width', value: width, min: 2, max: 120, set: (v) => editPier(app, p.id, (x) => (x.width = v)) },
        { kind: 'length', label: 'Top height (from floor)', value: top, min: -2400, max: 2400, set: (v) => editPier(app, p.id, (x) => (x.top = v)) },
        { kind: 'length', label: 'Bottom height (from floor)', value: top - height, min: -2400, max: 2400, set: (v) => editPier(app, p.id, (x) => (x.height = Math.max(1, (x.top ?? 0) - v))) },
        materialField(app, `${p.id}:body`, 'Material', 'concrete'),
      ],
    };
  },
});

// ---------------------------------------------------------------------------
// Plan

function pierOutline(p: Pier, n = 24): Vec2[] {
  const w = p.width ?? PIER_DEFAULTS[p.shape].width;
  if (p.shape === 'square') {
    const h = w / 2;
    return [
      { x: p.x - h, y: p.y - h },
      { x: p.x + h, y: p.y - h },
      { x: p.x + h, y: p.y + h },
      { x: p.x - h, y: p.y + h },
    ];
  }
  return Array.from({ length: n }, (_, i) => ({ x: p.x + (Math.cos((i / n) * Math.PI * 2) * w) / 2, y: p.y + (Math.sin((i / n) * Math.PI * 2) * w) / 2 }));
}

export function drawSlabs(app: App, d: DrawingBuilder, level: Level, opts: DrawOptions): void {
  if (opts.ghost) return;
  const data = app.store.data;
  for (const s of slabsOf(data)) {
    if (s.levelId !== level.id || s.pts.length < 3 || s.hole) continue;
    const holes = holesOf(data, s);
    d.with({ layer: 'slabs', ref: { type: 'slab', id: s.id }, pick: 0.6 }, () => {
      d.polygon(keyhole(s.pts, holes), { fill: FILL, hatch: HATCH });
      d.polygon(s.pts, { stroke: { color: LINE, width: 1 } });
    });
    if (s.footing) {
      const inner = grow(s.pts, (s.footing.offset ?? 0) - s.footing.width);
      const outer = grow(s.pts, s.footing.offset ?? 0);
      d.with({ layer: 'footings', ref: { type: 'slab', id: s.id }, pick: 0.6 }, () => {
        d.polygon(inner, { stroke: { color: '#55524b', width: 0.75, dash: [7, 4] } });
        if ((s.footing!.offset ?? 0) > 0.01) d.polygon(outer, { stroke: { color: '#55524b', width: 0.75, dash: [7, 4] } });
      });
    }
  }
  for (const s of slabsOf(data)) {
    if (s.levelId !== level.id || s.pts.length < 3 || !s.hole) continue;
    d.with({ layer: 'slabs', ref: { type: 'slab', id: s.id }, pick: 0.7 }, () => {
      d.polygon(s.pts, { fill: 'rgba(255,255,255,0.001)', stroke: { color: LINE, width: 1, dash: [6, 3] } });
      const c = labelPoint(s.pts);
      const r = Math.min(8, Math.sqrt(Math.abs(polygonArea(s.pts))) / 4);
      d.line({ x: c.x - r, y: c.y - r }, { x: c.x + r, y: c.y + r }, { color: LINE, width: 0.75 });
      d.line({ x: c.x + r, y: c.y - r }, { x: c.x - r, y: c.y + r }, { color: LINE, width: 0.75 });
    });
  }
  for (const p of piersOf(data)) {
    if (p.levelId !== level.id) continue;
    d.with({ layer: 'footings', ref: { type: 'pier', id: p.id }, pick: 1.5 }, () => {
      d.polygon(pierOutline(p), { fill: FILL, hatch: HATCH, stroke: { color: LINE, width: 1 } });
    });
  }
}

registerDrawer({ id: 'slabs', order: 28, draw: drawSlabs });

// ---------------------------------------------------------------------------
// 3D

registerBuilder3D({
  id: 'slabs',
  order: 16,
  build(ctx) {
    const d = ctx.plan;
    for (const s of slabsOf(d)) {
      if (s.hole || s.pts.length < 3) continue;
      const level = ctx.store.level(s.levelId);
      if (!level) continue;
      try {
        const { top, bottom } = slabHeights(s, level);
        const holes = holesOf(d, s);
        const meta = { layer: 'slabs', ref: { type: 'slab', id: s.id }, levelId: s.levelId };
        ctx.prism(s.pts, bottom, top, ctx.mat(`${s.id}:slab`, 'concrete'), { ...meta, surface: `${s.id}:slab` }, holes);
        const f = s.footing;
        if (f && f.depth > top - bottom + 0.01) {
          const outer = grow(s.pts, f.offset ?? 0);
          const inner = grow(s.pts, (f.offset ?? 0) - f.width);
          const innerOk = polygonArea(inner) > 1;
          ctx.prism(outer, top - f.depth, bottom, ctx.mat(`${s.id}:footing`, 'concrete'), { ...meta, layer: 'footings', surface: `${s.id}:footing` }, innerOk ? [inner] : []);
          const ch = slabChamfer(f, top - bottom);
          if (ch && innerOk) {
            const cb = new MeshBatch();
            cb.chamfer(inner, ch.width, ch.height, bottom);
            const mesh = cb.mesh(ctx.mat(`${s.id}:footing`, 'concrete'));
            if (mesh) ctx.add(mesh, { ...meta, layer: 'footings', surface: `${s.id}:footing` });
          }
        }
        const poly = s.pts;
        ctx.addWalkSurface({ contains: (p) => pointInPolygon(p, poly) && !holes.some((h) => pointInPolygon(p, h)), heightAt: () => top });
      } catch (err) {
        console.error(`Slab ${s.id} failed to build`, err);
      }
    }
    for (const p of piersOf(d)) {
      const level = ctx.store.level(p.levelId);
      if (!level) continue;
      const def = PIER_DEFAULTS[p.shape];
      const top = level.elevation + (p.top ?? 0);
      const bottom = top - Math.max(1, p.height ?? def.height);
      const w = p.width ?? def.width;
      const batch = new MeshBatch();
      if (p.shape === 'round') batch.cylinder({ x: p.x, y: p.y }, w / 2, bottom, top, 20);
      else batch.post({ x: p.x, y: p.y }, w, bottom, top);
      const mesh = batch.mesh(ctx.mat(`${p.id}:body`, 'concrete'));
      if (mesh) ctx.add(mesh, { layer: 'footings', ref: { type: 'pier', id: p.id }, levelId: p.levelId, surface: `${p.id}:body` });
    }
  },
});

// ---------------------------------------------------------------------------
// Materials list

export function slabEstimate(d: PlanData): EstimateLine[] {
  const out: EstimateLine[] = [];
  let slabs = 0;
  for (const s of slabsOf(d)) slabs += slabVolume(d, s);
  if (slabs > 0) out.push({ category: 'Foundation', item: 'Concrete, slabs and slab footings', code: 'concrete-slab-custom', qty: Math.ceil((slabs / CU_IN_PER_CY) * 10) / 10, unit: 'cy', unitCost: 150 });
  for (const shape of ['round', 'square'] as PierShape[]) {
    const list = piersOf(d).filter((p) => p.shape === shape);
    if (!list.length) continue;
    const vol = list.reduce((a, p) => {
      const w = p.width ?? PIER_DEFAULTS[shape].width;
      const h = p.height ?? PIER_DEFAULTS[shape].height;
      return a + (shape === 'round' ? Math.PI * (w / 2) ** 2 : w * w) * h;
    }, 0);
    out.push({ category: 'Foundation', item: PIER_LABEL[shape], code: `pier-${shape}`, qty: list.length, unit: 'ea', unitCost: shape === 'round' ? 45 : 60, notes: `${Math.ceil((vol / CU_IN_PER_CY) * 10) / 10} cy of concrete` });
  }
  return out;
}

registerEstimator({ id: 'slabs', estimate: (app) => slabEstimate(app.store.data) });

// ---------------------------------------------------------------------------
// Tools

function addSlab(app: App, pts: Vec2[], o: { hole?: boolean; footing?: boolean }): void {
  const s: Slab = { id: newId('sl'), levelId: app.levelId, pts: pts.map(r3) };
  if (o.hole) s.hole = true;
  if (o.footing) s.footing = { ...SLAB_DEFAULTS.footing };
  normalizeSlab(s);
  if (s.pts.length < 3 || Math.abs(polygonArea(s.pts)) < 36) {
    app.ui.toast(`That ${slabTitle(s).toLowerCase()} is too small.`, 'error');
    return;
  }
  if (o.hole && !slabsOf(app.store.data).some((x) => !x.hole && x.levelId === s.levelId && pointInPolygon(labelPoint(s.pts), x.pts))) {
    app.ui.toast('Draw a slab hole inside a slab on this floor.', 'error');
    return;
  }
  app.store.commit((d) => {
    (d.slabs ??= []).push(s);
  });
  app.select({ type: 'slab', id: s.id });
}

const slabCorners = (app: App): Vec2[] => slabsOf(app.store.data).filter((s) => s.levelId === app.levelId).flatMap((s) => s.pts);

const ICON_SLAB =
  '<svg viewBox="0 0 16 16"><path d="M1.5 7.5l6.5-3l6.5 3l-6.5 3z" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M1.5 7.5v2l6.5 3l6.5-3v-2" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>';

registerTool(
  polygonTool({
    id: 'slab',
    label: 'Slab',
    group: 'foundation',
    menu: 'Build/Slab',
    order: 30,
    icon: ICON_SLAB,
    noun: 'Slab',
    description: 'Draw a concrete slab: drag a rectangle or click its corners.',
    idleHint: 'Drag a rectangle for the slab, or click its corners (4" thick, top at this floor).',
    corners: slabCorners,
    create: (app, pts) => addSlab(app, pts, {}),
  }),
);

registerTool(
  polygonTool({
    id: 'slab-with-footing',
    label: 'Slab With Footing',
    group: 'foundation',
    menu: 'Build/Slab',
    order: 31,
    icon: ICON_SLAB,
    noun: 'Slab',
    description: 'Draw a slab with a footing around the inside of its perimeter.',
    idleHint: 'Drag a rectangle for the slab with footing, or click its corners.',
    corners: slabCorners,
    create: (app, pts) => addSlab(app, pts, { footing: true }),
  }),
);

registerTool(
  polygonTool({
    id: 'slab-hole',
    label: 'Slab Hole',
    group: 'foundation',
    menu: 'Build/Slab',
    order: 32,
    icon: ICON_SLAB,
    noun: 'Slab hole',
    description: 'Cut a hole in a slab.',
    idleHint: 'Drag a rectangle inside a slab for the hole, or click its corners.',
    corners: slabCorners,
    create: (app, pts) => addSlab(app, pts, { hole: true }),
  }),
);

function pierTool(shape: PierShape, order: number): void {
  const st = { cursor: null as Vec2 | null };
  registerTool({
    id: shape === 'round' ? 'pier-round' : 'pad-square',
    label: PIER_LABEL[shape],
    group: 'foundation',
    menu: 'Build/Slab',
    order,
    icon: ICON_SLAB,
    description: shape === 'round' ? 'Click to place a round concrete pier.' : 'Click to place a square concrete pad.',
    hint: () => `Click to place a ${PIER_LABEL[shape].toLowerCase()} (snaps to walls and their corners).`,
    pointerDown(app, e) {
      if (e.button !== 0) return;
      const at = e.snap({ free: e.shift }).point;
      const p: Pier = { id: newId('pr'), levelId: app.levelId, x: at.x, y: at.y, shape };
      app.store.commit((d) => {
        (d.piers ??= []).push(p);
      });
    },
    pointerMove(_app, e) {
      st.cursor = e.snap({ free: e.shift }).point;
    },
    deactivate: () => {
      st.cursor = null;
    },
    overlay(_app, d) {
      if (!st.cursor) return;
      const def = PIER_DEFAULTS[shape];
      d.polygon(pierOutline({ id: '', levelId: '', x: st.cursor.x, y: st.cursor.y, shape, width: def.width }), { fill: 'rgba(47,125,225,0.15)', stroke: { color: '#2f7de1', width: 1.25 } });
    },
  });
}

pierTool('round', 33);
pierTool('square', 34);
