// Terrain: the perimeter, elevation data (points, lines, splines, regions,
// terrain breaks), terrain modifiers (hills, valleys, raised/lowered/flat
// regions) and terrain holes, contours in the plan, the 3D terrain surface
// with its soil skirt, and the tools, commands and Terrain Specification
// panels that edit them (Chief's Terrain menu, [M p.1307–1330]).

import * as THREE from 'three';
import type { App } from '../../core/app';
import { getApp } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { registerEditTool } from '../../core/edit-tools';
import { dist, pointInPolygon, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import {
  registerBuilder3D,
  registerCommand,
  registerDrawer,
  registerEntityType,
  registerOverlay,
  registerProps,
  registerTool,
  type Field,
  type Handle,
  type PropSection,
  type Tool,
} from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { formatArea, formatLength, isMetric, parseLength, unitSystem } from '../../core/units';
import { openSpecDialog } from '../../core/ui/spec-dialog';
import { COLORS, ICONS, editItem, ensureSiteLevel, formatElev, isSiteLevel, labelAt, polyHandles, polyTool, registerPolyEntity, segmentDimensions, shapeTool } from './common';
import {
  groundBelowTerrain,
  houseBounds,
  outsidePerimeter,
  rebuildTerrainField,
  resolvedPerimeter,
  siteElevationAt,
  targetCells,
  TERRAIN_DROP,
  terrainField,
  terrainOutOfDate,
} from './field';
import { pointAt, polylineLength, readableAngle, rotatePoint, signedArea, splineOf } from './geom';
import {
  contourDefaults,
  contourInterval,
  FT,
  MM,
  newTerrain,
  primaryEvery,
  siteDefaults,
  siteLevelId,
  type ContourLabelUnits,
  type ElevationLine,
  type ElevationMode,
  type ElevationPoint,
  type SiteDefaults,
  type Terrain,
  type TerrainBreak,
  type TerrainModifier,
} from './model';
import { meshRegion, ringSamples, ringWall } from './region-mesh';
import { autoPerimeter, bboxOf, clipPolyline, contourLines, modifierPolygon, smoothPolyline, type ModifierKind, type TerrainField } from './terrain-math';

export const TERRAIN_REF = { type: 'terrain', id: 'terrain' };

/** The plan's terrain, created (with an automatic perimeter) if missing. Call inside a commit. */
export function ensureTerrain(d: PlanData): Terrain {
  if (!d.terrain) d.terrain = newTerrain(d.settings.site);
  return d.terrain;
}

export const MOD_LABEL: Record<ModifierKind, string> = {
  hill: 'Hill',
  valley: 'Valley',
  flat: 'Flat Region',
  raised: 'Raised Region',
  lowered: 'Lowered Region',
  hole: 'Terrain Hole',
};

const findPoint = (d: PlanData, id: string): ElevationPoint | undefined => d.terrain?.points.find((p) => p.id === id);
const findMod = (d: PlanData, id: string): TerrainModifier | undefined => d.terrain?.modifiers.find((m) => m.id === id);

/** The outline of a modifier as drawn (circles as polygons, splines smoothed). */
export function modifierOutline(m: TerrainModifier, segments = 48): Vec2[] {
  if (m.c && m.r) return modifierPolygon(m, segments);
  const pts = m.pts ?? [];
  return m.spline ? splineOf(pts, true) : pts;
}

/** An elevation line as drawn (splines smoothed). */
function lineShape(l: ElevationLine): Vec2[] {
  return l.spline ? splineOf(l.pts, !!l.closed) : l.pts;
}

// ---------------------------------------------------------------------------
// Entities

/** Make an automatic perimeter explicit (before editing it). */
function materialize(d: PlanData): Vec2[] | undefined {
  const t = d.terrain;
  if (!t) return undefined;
  if (t.perimeter.length < 3) t.perimeter = clone(resolvedPerimeter(getApp().store, t));
  return t.perimeter;
}

/** The reference point the terrain is anchored at: placed by hand, else the automatic one (or null). */
export function referencePoint(app: App): Vec2 | null {
  const t = app.store.data.terrain;
  if (!t) return null;
  if (t.refPoint) return t.refPoint;
  return terrainField(app.store)?.refPoint ?? null;
}

registerEntityType({
  id: 'terrain',
  title: () => 'Terrain',
  exists: (app) => !!app.store.data.terrain,
  levelOf: (app) => siteLevelId(app.store.data),
  remove(d) {
    delete d.terrain;
  },
  translate(d, _id, delta) {
    const per = materialize(d);
    if (per) d.terrain!.perimeter = per.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y }));
  },
  rotate(d, _id, angle, about) {
    const per = materialize(d);
    if (per) d.terrain!.perimeter = per.map((p) => rotatePoint(p, about, angle));
  },
  handles(app): Handle[] {
    const t = app.store.data.terrain;
    if (!t) return [];
    const hs = polyHandles(app, resolvedPerimeter(app.store, t), true, (d) => materialize(d));
    // The Terrain Elevation Reference Point has its own handle once placed [M p.1309].
    if (t.refPoint) {
      hs.push({
        p: { ...t.refPoint },
        kind: 'move',
        cursor: 'move',
        drag: () => ({
          move(_p, e) {
            const tt = app.store.data.terrain;
            if (tt) tt.refPoint = { ...e.snap({ joints: false }).point };
          },
        }),
      });
    }
    return hs;
  },
  open: (app) => app.ui.showPanel('properties'),
  overlay(app, _id, d) {
    const t = app.store.data.terrain;
    if (!t) return;
    segmentDimensions(app, d, resolvedPerimeter(app.store, t), true);
    // The reference point shows only while the terrain is selected (never printed).
    const ref = referencePoint(app);
    if (ref && !t.cleared) {
      const r = 6 / Math.max(app.editor.zoom, 0.02);
      d.circle(ref, r, { stroke: { color: '#c2410c', width: 1.5 } });
      d.line({ x: ref.x - r * 1.8, y: ref.y }, { x: ref.x + r * 1.8, y: ref.y }, { color: '#c2410c', width: 1 });
      d.line({ x: ref.x, y: ref.y - r * 1.8 }, { x: ref.x, y: ref.y + r * 1.8 }, { color: '#c2410c', width: 1 });
      d.text({ x: ref.x + r * 2, y: ref.y - r * 1.4 }, t.refPoint ? 'Reference Point' : 'Reference Point (automatic)', { px: 11, color: '#c2410c', align: 'left', baseline: 'bottom', bg: COLORS.labelBg });
    }
  },
});

registerEntityType({
  id: 'elev-point',
  title: () => 'Elevation Point',
  exists: (app, id) => !!findPoint(app.store.data, id),
  levelOf: (app) => siteLevelId(app.store.data),
  remove(d, id) {
    if (d.terrain) d.terrain.points = d.terrain.points.filter((p) => p.id !== id);
  },
  translate(d, id, delta) {
    const e = findPoint(d, id);
    if (e) e.p = { x: e.p.x + delta.x, y: e.p.y + delta.y };
  },
  rotate(d, id, angle, about) {
    const e = findPoint(d, id);
    if (e) e.p = rotatePoint(e.p, about, angle);
  },
  copy: (app, id) => findPoint(app.store.data, id) ?? null,
  paste(d, data, _l, delta) {
    const src = data as ElevationPoint;
    if (!src?.p) return null;
    const e: ElevationPoint = { id: newId('ep'), p: { x: src.p.x + delta.x, y: src.p.y + delta.y }, z: src.z };
    ensureTerrain(d).points.push(e);
    return e.id;
  },
  open: (app) => app.ui.showPanel('properties'),
});

registerPolyEntity<ElevationLine>({
  type: 'elev-line',
  prefix: 'el',
  list: (d) => d.terrain?.lines,
  ensureList: (d) => ensureTerrain(d).lines,
  title: (_app, l) => (l.closed ? 'Elevation Region' : l.spline ? 'Elevation Spline' : 'Elevation Line'),
  closed: (l) => !!l.closed,
  overlay: (app, l, d) => segmentDimensions(app, d, l.pts, !!l.closed),
});

registerPolyEntity<TerrainBreak>({
  type: 'terrain-break',
  prefix: 'tb',
  list: (d) => d.terrain?.breaks,
  ensureList: (d) => (ensureTerrain(d).breaks ??= []),
  title: () => 'Terrain Break',
  closed: () => false,
  overlay: (app, b, d) => segmentDimensions(app, d, b.pts, false),
});

registerEntityType({
  id: 'terrain-mod',
  title: (app, id) => MOD_LABEL[findMod(app.store.data, id)?.kind ?? 'hill'],
  exists: (app, id) => !!findMod(app.store.data, id),
  levelOf: (app) => siteLevelId(app.store.data),
  remove(d, id) {
    if (d.terrain) d.terrain.modifiers = d.terrain.modifiers.filter((m) => m.id !== id);
  },
  translate(d, id, delta) {
    const m = findMod(d, id);
    if (!m) return;
    if (m.c) m.c = { x: m.c.x + delta.x, y: m.c.y + delta.y };
    if (m.pts) m.pts = m.pts.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y }));
  },
  rotate(d, id, angle, about) {
    const m = findMod(d, id);
    if (!m) return;
    if (m.c) m.c = rotatePoint(m.c, about, angle);
    if (m.pts) m.pts = m.pts.map((p) => rotatePoint(p, about, angle));
  },
  copy: (app, id) => findMod(app.store.data, id) ?? null,
  paste(d, data, _l, delta) {
    const src = data as TerrainModifier;
    if (!src?.kind) return null;
    const m: TerrainModifier = { ...clone(src), id: newId('tm') };
    if (m.c) m.c = { x: m.c.x + delta.x, y: m.c.y + delta.y };
    if (m.pts) m.pts = m.pts.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y }));
    ensureTerrain(d).modifiers.push(m);
    return m.id;
  },
  handles(app, id): Handle[] {
    const m = findMod(app.store.data, id);
    if (!m) return [];
    if (m.c && m.r) {
      const c = m.c;
      return [
        {
          p: { x: c.x + m.r, y: c.y },
          kind: 'edge',
          cursor: 'ew-resize',
          drag: () => ({
            move(p) {
              const mm = findMod(app.store.data, id);
              if (mm) mm.r = Math.max(6, Math.round(dist(p, c)));
            },
          }),
        },
      ];
    }
    return polyHandles(app, m.pts ?? [], true, (d) => findMod(d, id)?.pts);
  },
  open: (app) => app.ui.showPanel('properties'),
});

// ---------------------------------------------------------------------------
// Plan

interface ContourLine {
  level: number;
  primary: boolean;
  pts: Vec2[];
}
let contourCache: { field: TerrainField; key: string; lines: ContourLine[] } | null = null;

function contoursFor(field: TerrainField, t: Terrain): ContourLine[] {
  const base = contourInterval(t);
  const every = primaryEvery(t);
  const offset = t.contourOffset ?? 0;
  const passes = Math.max(0, Math.round(t.contourSmoothing ?? 1));
  const key = `${base}|${every}|${offset}|${passes}`;
  if (contourCache && contourCache.field === field && contourCache.key === key) return contourCache.lines;
  const lines: ContourLine[] = [];
  let interval = base;
  // Keep the drawing readable: at most ~250 contour levels.
  while ((field.maxElev - field.minElev) / interval > 250) interval *= 2;
  const first = Math.ceil((field.minElev - offset) / interval - 1e-9);
  const last = Math.floor((field.maxElev - offset) / interval + 1e-9);
  const rings = [field.perimeter, ...field.holes];
  const inside = (p: Vec2): boolean => field.inside(p.x, p.y);
  for (let k = first; k <= last; k++) {
    const level = offset + k * interval;
    const primary = Math.round((level - offset) / base) % every === 0;
    for (const raw of contourLines(field.spec, field.elev, level)) {
      for (const piece of clipPolyline(raw, rings, inside)) lines.push({ level, primary, pts: passes ? smoothPolyline(piece, passes) : piece });
    }
  }
  contourCache = { field, key, lines };
  return lines;
}

/** Decimals needed to show multiples of `step` exactly. */
function decimalsFor(step: number): number {
  for (let d = 0; d <= 4; d++) {
    const v = step * 10 ** d;
    if (Math.abs(v - Math.round(v)) < 1e-6) return d;
  }
  return 4;
}

/** A contour label in the chosen Label Units, rounded to the interval's precision. */
export function contourLabel(level: number, units: ContourLabelUnits, interval: number): string {
  const u = units === 'auto' ? (isMetric() ? (unitSystem() === 'mm' ? 'mm' : 'm') : 'in') : units;
  switch (u) {
    case 'ft': {
      const dec = decimalsFor(interval / 12);
      return `${Number((level / 12).toFixed(dec))}'`;
    }
    case 'mm':
      return `${Math.round(level * 25.4)} mm`;
    case 'm': {
      const dec = decimalsFor(interval * 0.0254);
      return `${Number((level * 0.0254).toFixed(Math.min(3, dec)))} m`;
    }
    default:
      return formatLength(Math.round(level), 'ft-in').replace(/ 0"$/, '');
  }
}

/** Plan dash pattern for a line style. */
const DASH: Record<string, number[] | undefined> = { solid: undefined, dashed: [12, 6], 'dash-dot': [14, 4, 3, 4] };

registerDrawer({
  id: 'terrain',
  order: 0,
  draw(app, d, level, opts) {
    if (opts.ghost || !isSiteLevel(app, level.id)) return;
    const t = app.store.data.terrain;
    if (!t) return;
    const per = resolvedPerimeter(app.store, t);
    if (t.fill !== false) d.with({ layer: 'terrain' }, () => d.polygon(per, { fill: t.fillColor ? hexAlpha(t.fillColor, 0.12) : COLORS.perimeterFill }));
    // Clear Terrain: no contours until Build Terrain.
    if (t.showContours && !t.cleared) {
      const field = terrainField(app.store);
      if (field) drawContours(d, field, t, opts.zoom);
    }
    // The perimeter is selectable along its line only (an open polyline), so clicks inside reach rooms.
    const stroke = { color: t.lineColor ?? COLORS.perimeter, width: t.lineWeight ?? 1.5, dash: DASH[t.linePattern ?? 'dash-dot'] };
    d.with({ layer: 'terrain', ref: TERRAIN_REF, pick: 1 }, () => {
      d.poly([...per, per[0]], { stroke });
      if (t.showLabel) {
        const b = bboxOf(per);
        const pxs = 1 / Math.max(opts.zoom, 0.02);
        d.text({ x: b.minX + 12 * pxs + 24, y: b.minY + 12 * pxs + 24 }, (t.labelText || 'Terrain').toUpperCase(), { size: Math.max(8, 11 * pxs), color: t.lineColor ?? COLORS.perimeter, bold: true, align: 'left', baseline: 'top' });
      }
    });
  },
});

function hexAlpha(hex: string, a: number): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return hex;
  const n = parseInt(m[1], 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
}

function drawContours(d: DrawingBuilder, field: TerrainField, t: Terrain, zoom: number): void {
  const lines = contoursFor(field, t);
  const pxs = 1 / Math.max(zoom, 0.02);
  const interval = contourInterval(t);
  const units = t.labelUnits ?? 'auto';
  d.with({ layer: 'contours' }, () => {
    for (const c of lines) {
      d.poly(c.pts, { stroke: c.primary ? { color: COLORS.contourMajor, width: 1 } : { color: COLORS.contourMinor, width: 0.5 } });
    }
    if (!t.labelContours && !t.labelSecondary) return;
    const spacing = Math.max(40 * FT, 260 * pxs);
    for (const c of lines) {
      if (c.primary ? !t.labelContours : !t.labelSecondary) continue;
      const size = Math.max(7, (c.primary ? 9 : 7.5) * pxs);
      const L = polylineLength(c.pts);
      if (L < size * 6) continue;
      const n = Math.max(1, Math.floor(L / spacing));
      const color = t.highlightNegative && c.level < -1e-6 ? '#d32f2f' : COLORS.contourLabel;
      for (let k = 0; k < n; k++) {
        const s = (L * (k + 0.5)) / n;
        const at = pointAt(c.pts, s);
        d.text(at.p, contourLabel(c.level, units, interval), { size, color, angle: readableAngle(at.dir), bg: COLORS.labelBg });
      }
    }
  });
}

const MOD_SIGN: Record<ModifierKind, string> = { hill: '+', raised: '+', valley: '−', lowered: '−', flat: '', hole: '' };

registerDrawer({
  id: 'terrain-data',
  order: 8,
  draw(app, d, level, opts) {
    if (opts.ghost || !isSiteLevel(app, level.id)) return;
    const t = app.store.data.terrain;
    if (!t) return;
    const pxs = 1 / Math.max(opts.zoom, 0.02);
    const text = Math.max(6, 9 * pxs);
    for (const m of t.modifiers) {
      const outline = modifierOutline(m);
      if (outline.length < 3) continue;
      d.with({ layer: 'terrain', ref: { type: 'terrain-mod', id: m.id }, pick: 1 }, () => {
        if (m.kind === 'hole') {
          d.polygon(outline, { fill: 'rgba(120, 96, 70, 0.10)', hatch: { spacing: 10, angle: 45, color: 'rgba(110, 80, 50, 0.35)' }, stroke: { color: COLORS.modifier, width: 1.2 } });
          d.text(labelAt(outline, true), 'Terrain Hole', { size: text, color: COLORS.modifier, italic: true, bg: COLORS.labelBg });
          return;
        }
        d.polygon(outline, { fill: COLORS.modifierFill, stroke: { color: COLORS.modifier, width: 1, dash: [6, 3] } });
        if (m.kind === 'hill' || m.kind === 'valley') {
          // Inner rings hint at the mound or dip.
          const c = m.c ?? labelAt(outline, true);
          for (const f of [0.33, 0.66]) d.poly([...outline.map((p) => ({ x: c.x + (p.x - c.x) * f, y: c.y + (p.y - c.y) * f })), { x: c.x + (outline[0].x - c.x) * f, y: c.y + (outline[0].y - c.y) * f }], { stroke: { color: COLORS.modifier, width: 0.5 } });
        }
        const at = m.c ?? labelAt(outline, true);
        const what = m.kind === 'flat' ? (m.elevation !== null && m.elevation !== undefined ? `Flat ${formatElev(m.elevation)}` : 'Flat') : `${MOD_LABEL[m.kind].replace(' Region', '')} ${MOD_SIGN[m.kind]}${formatElev(Math.abs(m.height))}`;
        d.text(at, what, { size: text, color: COLORS.modifier, italic: true, bg: COLORS.labelBg });
      });
    }
    for (const b of t.breaks ?? []) {
      d.with({ layer: 'terrain', ref: { type: 'terrain-break', id: b.id }, pick: 2 }, () => {
        d.poly(b.pts, { stroke: { color: COLORS.elev, width: 1.5, dash: [3, 3] } });
        // Tick marks across the break.
        const L = polylineLength(b.pts);
        const n = Math.max(1, Math.floor(L / Math.max(36, 30 * pxs)));
        for (let k = 0; k <= n; k++) {
          const at = pointAt(b.pts, (L * k) / n);
          const v = { x: -at.dir.y, y: at.dir.x };
          const r = 4 * pxs;
          d.line({ x: at.p.x - v.x * r, y: at.p.y - v.y * r }, { x: at.p.x + v.x * r, y: at.p.y + v.y * r }, { color: COLORS.elev, width: 1 });
        }
      });
    }
    for (const l of t.lines) {
      d.with({ layer: 'terrain', ref: { type: 'elev-line', id: l.id }, pick: 2 }, () => {
        const shape = lineShape(l);
        const pts = l.closed ? [...shape, shape[0]] : shape;
        if (l.closed) d.polygon(shape, { fill: 'rgba(107, 74, 38, 0.06)' });
        d.poly(pts, { stroke: { color: COLORS.elev, width: 1.25, dash: [10, 3, 2, 3] } });
        const L = polylineLength(pts);
        const at = pointAt(pts, L / 2);
        d.text(at.p, formatElev(l.z), { size: text, color: COLORS.elev, bold: true, angle: readableAngle(at.dir), bg: COLORS.labelBg });
      });
    }
    for (const e of t.points) {
      d.with({ layer: 'terrain', ref: { type: 'elev-point', id: e.id }, pick: 3 }, () => {
        const r = 5 * pxs;
        d.circle(e.p, r, { fill: 'rgba(255,255,255,0.85)', stroke: { color: COLORS.elev, width: 1.25 } });
        d.line({ x: e.p.x - r * 1.7, y: e.p.y }, { x: e.p.x + r * 1.7, y: e.p.y }, { color: COLORS.elev, width: 0.75 });
        d.line({ x: e.p.x, y: e.p.y - r * 1.7 }, { x: e.p.x, y: e.p.y + r * 1.7 }, { color: COLORS.elev, width: 0.75 });
        d.text({ x: e.p.x + r * 1.9, y: e.p.y - r * 1.2 }, formatElev(e.z), { size: text, color: COLORS.elev, bold: true, align: 'left', baseline: 'bottom' });
      });
    }
  },
});

// ---------------------------------------------------------------------------
// 3D

interface TerrainPadGeo {
  position: Float32Array;
  normal: Float32Array;
  uv: Float32Array;
  index: Uint32Array;
}

interface TerrainGeometry {
  field: TerrainField;
  key: string;
  surface: { position: Float32Array; normal: Float32Array; uv: Float32Array; index: Uint32Array };
  skirtPositions: Float32Array;
  pads?: { key: string; list: TerrainPadGeo[] };
}
let geometryCache: TerrainGeometry | null = null;

function padGeometries(field: TerrainField, footprints: Vec2[][]): TerrainPadGeo[] {
  const out: TerrainPadGeo[] = [];
  const base = field.spec;
  for (const fp of footprints) {
    if (fp.length < 3) continue;
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const p of fp) {
      if (p.x < minX) minX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.x > maxX) maxX = p.x;
      if (p.y > maxY) maxY = p.y;
    }
    const i0 = Math.max(0, Math.floor((minX - base.x0) / base.cell) - 1);
    const j0 = Math.max(0, Math.floor((minY - base.y0) / base.cell) - 1);
    const i1 = Math.min(base.nx, Math.ceil((maxX - base.x0) / base.cell) + 1);
    const j1 = Math.min(base.ny, Math.ceil((maxY - base.y0) / base.cell) + 1);
    if (i1 <= i0 || j1 <= j0) continue;
    const subSpec = { x0: base.x0 + i0 * base.cell, y0: base.y0 + j0 * base.cell, cell: base.cell, nx: i1 - i0, ny: j1 - j0 };
    const pm = meshRegion(fp, [], subSpec, (x, y) => field.heightAt(x, y) - TERRAIN_DROP);
    if (!pm.indices.length) continue;
    const position = new Float32Array(pm.positions);
    const uv = new Float32Array((position.length / 3) * 2);
    for (let k = 0; k < position.length / 3; k++) {
      uv[k * 2] = position[k * 3];
      uv[k * 2 + 1] = -position[k * 3 + 2];
    }
    const index = new Uint32Array(pm.indices);
    const tmp = new THREE.BufferGeometry();
    tmp.setAttribute('position', new THREE.BufferAttribute(position, 3));
    tmp.setIndex(new THREE.BufferAttribute(index, 1));
    tmp.computeVertexNormals();
    const normal = new Float32Array((tmp.getAttribute('normal') as THREE.BufferAttribute).array as Float32Array);
    tmp.dispose();
    out.push({ position, normal, uv, index });
  }
  return out;
}

function terrainGeometry(field: TerrainField, skirt: number, follow: boolean): TerrainGeometry {
  const key = `${skirt}|${follow}`;
  if (geometryCache && geometryCache.field === field && geometryCache.key === key) return geometryCache;
  const W = field.spec.nx + 1;
  const top = (x: number, y: number): number => field.heightAt(x, y) - TERRAIN_DROP;
  const rm = meshRegion(field.perimeter, field.holes, field.spec, top, (i, j) => field.h[j * W + i] - TERRAIN_DROP);
  const position = new Float32Array(rm.positions);
  const uv = new Float32Array((position.length / 3) * 2);
  for (let k = 0; k < position.length / 3; k++) {
    uv[k * 2] = position[k * 3];
    uv[k * 2 + 1] = -position[k * 3 + 2];
  }
  const index = new Uint32Array(rm.indices);
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(position, 3));
  g.setIndex(new THREE.BufferAttribute(index, 1));
  g.computeVertexNormals();
  const normal = new Float32Array((g.getAttribute('normal') as THREE.BufferAttribute).array as Float32Array);
  g.dispose();
  // Soil skirt around the perimeter (down to a flat base, or a constant depth below the surface) and around the holes.
  const flatBottom = field.minH - TERRAIN_DROP - skirt;
  const at = (p: Vec2): number => top(p.x, p.y);
  const bottom = (p: Vec2): number => (follow ? at(p) - skirt : flatBottom);
  // (Where a building straddles the perimeter, each skirt keeps only the part bordering terrain.)
  const inHole = (p: Vec2): boolean => field.holes.some((h) => pointInPolygon(p, h));
  const walls: number[] = ringWall(ringSamples(field.perimeter, field.spec), at, bottom, (p) => pointInPolygon(p, field.perimeter), (m) => !inHole(m));
  for (const hole of field.holes) walls.push(...ringWall(ringSamples(hole, field.spec), at, (p) => at(p) - skirt, (p) => !pointInPolygon(p, hole), (m) => pointInPolygon(m, field.perimeter)));
  geometryCache = { field, key, surface: { position, normal, uv, index }, skirtPositions: new Float32Array(walls) };
  return geometryCache;
}

registerBuilder3D({
  id: 'site-terrain',
  order: 60,
  build(ctx) {
    const t = ctx.plan.terrain;
    if (!t || t.cleared) return;
    const field = terrainField(ctx.store);
    if (!field) return;
    const levelId = siteLevelId(ctx.plan);
    const g = terrainGeometry(field, t.skirt, t.skirtMode === 'follow');
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.BufferAttribute(g.surface.position, 3));
    geo.setAttribute('normal', new THREE.BufferAttribute(g.surface.normal, 3));
    geo.setAttribute('uv', new THREE.BufferAttribute(g.surface.uv, 2));
    geo.setIndex(new THREE.BufferAttribute(g.surface.index, 1));
    const surface = new THREE.Mesh(geo, ctx.mat('terrain:surface', t.material));
    surface.name = 'terrain';
    ctx.add(surface, { layer: 'terrain', ref: TERRAIN_REF, levelId, surface: 'terrain:surface', keepUVs: true });
    // The building pad under the house, hidden in the model (the house stands there) but shown
    // by the Terrain Specification preview, which draws the terrain without the house.
    if (t.clipBuilding !== false) {
      const fps = ctx.store.footprints(levelId);
      const padKey = fps.map((fp) => fp.map((p) => `${p.x.toFixed(2)},${p.y.toFixed(2)}`).join(';')).join('|');
      if (!g.pads || g.pads.key !== padKey) g.pads = { key: padKey, list: padGeometries(field, fps) };
      for (const pm of g.pads.list) {
        const pg = new THREE.BufferGeometry();
        pg.setAttribute('position', new THREE.BufferAttribute(pm.position, 3));
        pg.setAttribute('normal', new THREE.BufferAttribute(pm.normal, 3));
        pg.setAttribute('uv', new THREE.BufferAttribute(pm.uv, 2));
        pg.setIndex(new THREE.BufferAttribute(pm.index, 1));
        const pad = new THREE.Mesh(pg, surface.material);
        pad.visible = false;
        pad.userData = { ref: TERRAIN_REF, previewOnly: true };
        surface.add(pad);
      }
    }
    if (g.skirtPositions.length) {
      const sg = new THREE.BufferGeometry();
      sg.setAttribute('position', new THREE.BufferAttribute(g.skirtPositions.slice(), 3));
      sg.computeVertexNormals();
      const skirt = new THREE.Mesh(sg, ctx.mat('terrain:skirt', t.skirtMaterial));
      skirt.name = 'terrain-skirt';
      ctx.add(skirt, { layer: 'terrain', ref: TERRAIN_REF, levelId, surface: 'terrain:skirt', shadows: false });
    }
    // Walk on the terrain; off its edge you drop to the lowered ground.
    ctx.addWalkSurface({ contains: (p) => field.inside(p.x, p.y), heightAt: (p) => field.heightAt(p.x, p.y) - TERRAIN_DROP });
    const below = groundBelowTerrain(ctx.plan, field);
    const per = field.perimeter;
    ctx.addWalkSurface({ contains: (p) => !pointInPolygon(p, per), heightAt: () => below });
  },
});

// ---------------------------------------------------------------------------
// Tools

/** Round an elevation to the plan's precision (whole inches, or 10 mm). */
function roundElev(v: number): number {
  return isMetric() ? Math.round(v / (10 * MM)) * 10 * MM : Math.round(v);
}

async function askElevation(app: App, initial: number, what = 'Elevation'): Promise<number | null> {
  const example = isMetric() ? 'e.g. 30 m or 30500 mm' : `e.g. 100' or 101' 6"`;
  const text = await app.ui.prompt(`${what} (site elevation, ${example})`, formatElev(initial));
  if (text === null) return null;
  const v = parseLength(text);
  if (v === null || !Number.isFinite(v)) {
    app.ui.toast(`"${text}" is not an elevation.`, 'error');
    return null;
  }
  return v;
}

let lastElevation: number | null = null;

function defaultElevation(app: App, p: Vec2): number {
  if (lastElevation !== null) return lastElevation;
  const e = siteElevationAt(app.store, p);
  return e === null ? 0 : roundElev(e);
}

function afterTerrainCreated(app: App, had: boolean): void {
  if (!had) app.ui.toast('Terrain created around the house. Add elevation points, lines or hills to shape it.', 'success');
}

/** Chief: Create Terrain Perimeter makes the perimeter at once, fitted to the structures (50' × 100' in a blank plan). */
export function createTerrainPerimeter(app: App): void {
  ensureSiteLevel(app);
  if (app.store.data.terrain) {
    app.select(TERRAIN_REF);
    app.ui.toast('This plan already has a terrain perimeter: drag its edit handles to reshape it, or draw a new one with Create Terrain Perimeter while it is selected.');
    return;
  }
  app.store.commit((d) => {
    const t = ensureTerrain(d);
    t.cleared = undefined;
  });
  app.setTool('select');
  app.select(TERRAIN_REF);
  app.ui.toast('Terrain perimeter created around the house and site objects. Drag its edit handles to reshape it.', 'success');
}

const perimeterDraw = polyTool({
  id: 'site-terrain-perimeter',
  label: 'Terrain Perimeter',
  menu: 'Site/Terrain',
  order: 0,
  icon: ICONS.perimeter,
  close: 'always',
  noun: 'terrain perimeter',
  startHint: 'Click the corners of a new terrain perimeter (it replaces the current one), or press Esc.',
  finish(app, pts) {
    const had = !!app.store.data.terrain;
    app.store.commit((d) => {
      ensureTerrain(d).perimeter = pts.map((p) => ({ ...p }));
    });
    app.setTool('select');
    app.select(TERRAIN_REF);
    app.ui.toast(had ? 'Terrain perimeter replaced.' : 'Terrain created.', 'success');
  },
});

registerTool({
  ...perimeterDraw,
  activate(app) {
    // No terrain yet: create the perimeter in one step (Chief). With one, draw a replacement polygon.
    if (!app.store.data.terrain) {
      setTimeout(() => createTerrainPerimeter(app), 0);
      return;
    }
    perimeterDraw.activate?.(app);
  },
});

/** Build Terrain: regenerate the contours and 3D surface; create the terrain, or grow its perimeter to hold the buildings. */
export function buildTerrain(app: App): void {
  ensureSiteLevel(app);
  const store = app.store;
  const t = store.data.terrain;
  rebuildTerrainField();
  if (!t) {
    store.commit((d) => {
      ensureTerrain(d);
    });
    afterTerrainCreated(app, false);
  } else {
    let grew = false;
    const hb = houseBounds(store);
    store.commit((d) => {
      const tt = d.terrain!;
      tt.cleared = undefined;
      if (tt.perimeter.length >= 3 && hb) {
        const corners = [
          { x: hb.minX, y: hb.minY },
          { x: hb.maxX, y: hb.minY },
          { x: hb.maxX, y: hb.maxY },
          { x: hb.minX, y: hb.maxY },
        ];
        if (corners.some((c) => !pointInPolygon(c, tt.perimeter))) {
          const auto = autoPerimeter(hb);
          const b = bboxOf([...tt.perimeter, ...auto]);
          tt.perimeter = [
            { x: b.minX, y: b.minY },
            { x: b.maxX, y: b.minY },
            { x: b.maxX, y: b.maxY },
            { x: b.minX, y: b.maxY },
          ];
          grew = true;
        }
      }
    });
    app.ui.toast(grew ? 'Terrain rebuilt; the perimeter grew to fit the house.' : 'Terrain rebuilt.', 'success');
  }
  app.view3d.requestRebuild();
  app.select(TERRAIN_REF);
}

/** Clear Terrain [M p.1309]: remove the generated contours and 3D surface; the perimeter and data stay. */
export function clearTerrain(app: App): void {
  if (!app.store.data.terrain || app.store.data.terrain.cleared) return;
  app.store.commit((d) => {
    if (d.terrain) d.terrain.cleared = true;
  });
  app.view3d.requestRebuild();
  app.ui.toast('Terrain cleared: the contours and the 3D surface return with Build Terrain.');
}

registerTool({
  id: 'site-build-terrain',
  label: 'Build Terrain',
  group: 'site',
  order: 1,
  icon: ICONS.buildTerrain,
  activate(app) {
    // An action rather than a mode: build, then return to Select.
    setTimeout(() => {
      app.setTool('select');
      buildTerrain(app);
    }, 0);
  },
});

registerTool({
  id: 'site-elev-point',
  label: 'Elevation Point',
  group: 'site',
  menu: 'Site/Terrain',
  order: 2,
  icon: ICONS.elevPoint,
  hint: () => 'Click to place an elevation point, then type its elevation. Esc ends.',
  activate: (app) => ensureSiteLevel(app),
  async pointerDown(app, e) {
    if (e.button !== 0) return;
    const p = e.snap().point;
    const z = await askElevation(app, defaultElevation(app, p));
    if (z === null) return;
    lastElevation = z;
    const had = !!app.store.data.terrain;
    app.store.commit((d) => {
      ensureTerrain(d).points.push({ id: newId('ep'), p: { ...p }, z });
    });
    afterTerrainCreated(app, had);
  },
});

function elevLineTool(id: string, label: string, order: number, icon: string, spline: boolean): Tool {
  return polyTool({
    id,
    label,
    menu: 'Site/Terrain',
    order,
    icon,
    close: 'optional',
    noun: spline ? 'elevation spline' : 'elevation line',
    preview: spline
      ? (_app, d, pts) => {
          if (pts.length >= 3) d.poly(splineOf(pts, false), { stroke: { color: COLORS.elev, width: 1, dash: [6, 3] } });
        }
      : undefined,
    async finish(app, pts, closed) {
      const z = await askElevation(app, defaultElevation(app, pts[0]), closed ? 'Elevation of the region' : 'Elevation of the line');
      if (z === null) return;
      lastElevation = z;
      const had = !!app.store.data.terrain;
      app.store.commit((d) => {
        ensureTerrain(d).lines.push({ id: newId('el'), pts: pts.map((p) => ({ ...p })), z, closed: closed || undefined, spline: spline || undefined });
      });
      afterTerrainCreated(app, had);
    },
  });
}

registerTool(elevLineTool('site-elev-line', 'Elevation Line', 3, ICONS.elevLine, false));
registerTool(elevLineTool('site-elev-spline', 'Elevation Spline', 3.1, ICONS.elevSpline, true));

registerTool(
  shapeTool({
    id: 'site-elev-region',
    label: 'Elevation Region',
    menu: 'Site/Terrain',
    order: 3.2,
    icon: ICONS.elevRegion,
    shape: 'rect',
    noun: 'elevation region',
    clickSize: isMetric() ? 600 * MM : 8 * FT,
    async finish(app, pts) {
      const c = labelAt(pts, true);
      const z = await askElevation(app, defaultElevation(app, c), 'Elevation of the region');
      if (z === null) return;
      lastElevation = z;
      const had = !!app.store.data.terrain;
      app.store.commit((d) => {
        ensureTerrain(d).lines.push({ id: newId('el'), pts, z, closed: true });
      });
      afterTerrainCreated(app, had);
    },
  }),
);

registerTool(
  polyTool({
    id: 'site-terrain-break',
    label: 'Terrain Break',
    menu: 'Site/Terrain',
    order: 3.3,
    icon: ICONS.terrainBreak,
    close: 'never',
    noun: 'terrain break',
    finish(app, pts) {
      const had = !!app.store.data.terrain;
      app.store.commit((d) => {
        (ensureTerrain(d).breaks ??= []).push({ id: newId('tb'), pts: pts.map((p) => ({ ...p })) });
      });
      afterTerrainCreated(app, had);
      app.ui.toast('Terrain break added: elevation data on one side no longer shapes the other side.');
    },
  }),
);

const MOD_DEFAULT_KEY: Partial<Record<ModifierKind, keyof SiteDefaults>> = { hill: 'hillHeight', valley: 'valleyDepth', raised: 'raisedHeight', lowered: 'loweredDepth' };

function modDefault(d: PlanData, kind: ModifierKind): number {
  const k = MOD_DEFAULT_KEY[kind];
  return k ? (siteDefaults(d)[k] as number) : 0;
}

function regionTool(kind: ModifierKind, icon: string, order: number): Tool {
  const label = MOD_LABEL[kind];
  const spline = kind === 'hill' || kind === 'valley';
  return shapeTool({
    id: `site-${kind}`,
    label,
    menu: 'Site/Terrain',
    order,
    icon,
    shape: 'rect',
    noun: label.toLowerCase(),
    clickSize: isMetric() ? 4000 * MM : 10 * FT,
    finish(app, pts) {
      const had = !!app.store.data.terrain;
      app.store.commit((d) => {
        const m: TerrainModifier = { id: newId('tm'), kind, height: modDefault(d, kind), pts };
        if (spline) m.spline = true;
        ensureTerrain(d).modifiers.push(m);
      });
      afterTerrainCreated(app, had);
    },
    idleProps: (app) => {
      const k = MOD_DEFAULT_KEY[kind];
      if (!k) return null;
      return [
        {
          title: `New ${label.toLowerCase()}s`,
          fields: [
            {
              kind: 'length',
              label: kind === 'valley' || kind === 'lowered' ? 'Depth' : 'Height',
              value: modDefault(app.store.data, kind),
              min: 1,
              set: (v) =>
                app.store.commit((d) => {
                  d.settings.site = { ...(d.settings.site ?? {}), [k]: v };
                }),
            },
          ],
        },
      ];
    },
  });
}

registerTool(regionTool('hill', ICONS.hill, 4));
registerTool(regionTool('valley', ICONS.valley, 5));
registerTool(regionTool('flat', ICONS.flat, 6));
registerTool(regionTool('raised', ICONS.raised, 7));
registerTool(regionTool('lowered', ICONS.lowered, 8));
registerTool(regionTool('hole', ICONS.hole, 8.5));

/** Place Terrain Elevation Reference Point [M p.1310]: after the edit button, the next click in the plan (terrain selected) sets it. */
let placingRef = false;

registerOverlay({
  id: 'terrain-ref-point',
  draw(app, d) {
    if (!placingRef) return;
    if (!app.selection.some((r) => r.type === 'terrain')) {
      placingRef = false;
      return;
    }
    const m = app.editor.mouse;
    const r = 6 / Math.max(app.editor.zoom, 0.02);
    d.circle(m, r, { stroke: { color: '#c2410c', width: 1.5, dash: [3, 2] } });
  },
  click(app, e) {
    if (!placingRef) return false;
    placingRef = false;
    if (!app.selection.some((r) => r.type === 'terrain') || e.button !== 0) return false;
    placeReferencePoint(app, e.snap().point);
    app.select(TERRAIN_REF);
    return true;
  },
});

/** Hold the terrain where it is now at p and make p the reference point. */
export function placeReferencePoint(app: App, p: Vec2): void {
  const field = terrainField(app.store);
  const h = field ? field.heightAt(p.x, p.y) : gradeOf(app.store.data.settings);
  app.store.commit((d) => {
    const t = d.terrain;
    if (!t) return;
    if (t.elevationMode !== 'reference') {
      t.elevationMode = 'reference';
      t.surfaceAt = Math.round(h * 100) / 100;
    }
    t.refPoint = { x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 };
  });
}

// ---------------------------------------------------------------------------
// Commands

registerCommand({
  id: 'site.buildTerrain',
  label: 'Build Terrain',
  menu: 'Site/Terrain',
  order: -2,
  run: (app) => buildTerrain(app),
});

registerCommand({
  id: 'site.terrainSpec',
  label: 'Terrain Specification…',
  menu: 'Site/Terrain',
  order: -1,
  // Chief: the dialog edits the existing Terrain Perimeter.
  enabled: (app) => !!app.store.data.terrain,
  run(app) {
    if (!app.store.data.terrain) return;
    ensureSiteLevel(app);
    app.setTool('select');
    app.select(TERRAIN_REF);
    openSpecDialog(app, [TERRAIN_REF]);
  },
});

registerCommand({
  id: 'site.showContours',
  label: 'Show Contours',
  menu: 'Site/Terrain',
  order: 20,
  separator: true,
  enabled: (app) => !!app.store.data.terrain,
  checked: (app) => !!app.store.data.terrain?.showContours,
  run(app) {
    app.store.commit((d) => {
      if (d.terrain) d.terrain.showContours = !d.terrain.showContours;
    });
  },
});

registerCommand({
  id: 'site.clearTerrain',
  label: 'Clear Terrain',
  menu: 'Site/Terrain',
  order: 21,
  description: 'Remove the generated contours and 3D terrain surface; the perimeter, elevation data and features stay (Build Terrain brings them back).',
  enabled: (app) => !!app.store.data.terrain && !app.store.data.terrain.cleared,
  run: (app) => clearTerrain(app),
});

// The Chief menu and the Terrain toolbar name this id for Clear Terrain; the true
// delete stays on the Delete key and the Edit Toolbar.
registerCommand({
  id: 'site.deleteTerrain',
  label: 'Clear Terrain',
  menu: 'Site/Terrain',
  order: 21,
  description: 'Remove the generated contours and 3D terrain surface; the perimeter, elevation data and features stay (Build Terrain brings them back).',
  enabled: (app) => !!app.store.data.terrain && !app.store.data.terrain.cleared,
  run: (app) => clearTerrain(app),
});

registerEditTool({
  id: 'site.placeRefPoint',
  label: 'Place Terrain Elevation Reference Point',
  icon: ICONS.refPoint,
  types: ['terrain'],
  multi: false,
  views: ['plan'],
  order: 310,
  description: 'Click in the plan to place the point where the terrain keeps its height relative to Floor 1.',
  run(app) {
    ensureSiteLevel(app);
    placingRef = true;
    app.ui.setHint('Click in the plan to place the Terrain Elevation Reference Point.');
    app.editor.requestDraw();
  },
});

registerEditTool({
  id: 'site.removeRefPoint',
  label: 'Remove Terrain Elevation Reference Point',
  icon: ICONS.refPointRemove,
  types: ['terrain'],
  multi: false,
  views: ['plan'],
  order: 311,
  enabled: (app) => !!app.store.data.terrain?.refPoint,
  run: (app) =>
    app.store.commit((d) => {
      if (d.terrain) d.terrain.refPoint = null;
    }),
});

registerEditTool({
  id: 'site.holesAroundBuildings',
  label: 'Make Terrain Hole(s) Around Building(s)',
  icon: ICONS.hole,
  types: ['terrain'],
  multi: false,
  views: ['plan'],
  order: 312,
  description: 'Replace the automatic holes around the buildings with Terrain Hole polylines you can edit.',
  run(app) {
    const fps = app.store.footprints(siteLevelId(app.store.data));
    if (!fps.length) {
      app.ui.toast('There are no buildings on the terrain’s floor.');
      return;
    }
    app.store.commit((d) => {
      const t = ensureTerrain(d);
      for (const fp of fps) t.modifiers.push({ id: newId('tm'), kind: 'hole', height: 0, pts: fp.map((p) => ({ x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 })) });
      t.clipBuilding = false;
    });
    app.ui.toast(`${fps.length} terrain hole${fps.length === 1 ? '' : 's'} made around the building${fps.length === 1 ? '' : 's'}.`, 'success');
  },
});

// ---------------------------------------------------------------------------
// Terrain Specification

function editTerrain(app: App, fn: (t: Terrain, d: PlanData) => void): void {
  app.store.commit((d) => {
    if (d.terrain) fn(d.terrain, d);
  });
}

const fmtVolume = (cubicInches: number): string => (isMetric() ? `${(cubicInches * 0.0254 ** 3).toFixed(1)} m³` : `${(cubicInches / 46656).toFixed(1)} cu yd`);

/** Earth volume between the surface and the flat bottom of the skirt. */
function terrainVolume(field: TerrainField, skirt: number): number {
  const { spec, h } = field;
  const bottom = field.minH - skirt;
  const W = spec.nx + 1;
  let v = 0;
  for (let j = 0; j < spec.ny; j++) {
    for (let i = 0; i < spec.nx; i++) {
      const x = spec.x0 + (i + 0.5) * spec.cell;
      const y = spec.y0 + (j + 0.5) * spec.cell;
      if (!field.inside(x, y)) continue;
      const mean = (h[j * W + i] + h[j * W + i + 1] + h[(j + 1) * W + i] + h[(j + 1) * W + i + 1]) / 4;
      v += (mean - bottom) * spec.cell * spec.cell;
    }
  }
  return v;
}

const ELEV_MODES: { value: ElevationMode; label: string }[] = [
  { value: 'reference', label: 'Reference Point' },
  { value: 'contour0', label: 'Contour 0' },
  { value: 'pad', label: 'Building Pad Elevation' },
];

registerProps({
  id: 'terrain',
  type: 'terrain',
  order: 0,
  sections(app): PropSection[] | null {
    const t = app.store.data.terrain;
    if (!t) return null;
    const field = terrainField(app.store);
    const per = resolvedPerimeter(app.store, t);
    const auto = t.perimeter.length < 3;
    const mode = t.elevationMode ?? 'auto';
    const area = Math.abs(signedArea(per));
    const out: PropSection[] = [];

    // General: options
    const general: Field[] = [
      {
        kind: 'checkbox',
        label: 'Auto Rebuild Terrain',
        value: t.autoRebuild !== false,
        set: (v) =>
          editTerrain(app, (tt) => {
            tt.autoRebuild = v;
            rebuildTerrainField();
          }),
      },
    ];
    if (t.cleared) general.push({ kind: 'info', label: 'Status', value: 'Cleared (Build Terrain shows it again)' });
    else if (terrainOutOfDate(app.store)) general.push({ kind: 'info', label: 'Status', value: 'Out of date: Build Terrain to update it' });
    general.push(
      {
        kind: 'checkbox',
        label: 'Automatic perimeter (fits the house and site objects)',
        value: auto,
        set: (v) =>
          editTerrain(app, (tt) => {
            tt.perimeter = v ? [] : clone(per);
          }),
      },
      { kind: 'info', label: 'Elevations', value: field ? `${formatElev(field.minElev)} to ${formatElev(field.maxElev)}` : '—' },
    );
    if (!auto) {
      const outside = outsidePerimeter(app.store.data, per);
      if (outside) general.push({ kind: 'info', label: 'Outside the perimeter', value: `${outside} site object${outside === 1 ? '' : 's'} (paving is cut at the perimeter in 3D)` });
    }
    general.push({ kind: 'button', label: 'Fit Perimeter to Building', run: () => buildTerrain(app) });
    out.push({ title: 'Terrain', order: 0, panel: 'General', fields: general });

    // General: Absolute Elevation [M p.1323]
    const ref = referencePoint(app);
    const elevation: Field[] = [
      {
        kind: 'checkbox',
        label: 'Automatic',
        value: mode === 'auto',
        set: (v) =>
          editTerrain(app, (tt) => {
            if (v) tt.elevationMode = 'auto';
            else {
              tt.elevationMode = 'reference';
              tt.surfaceAt = Math.round((field?.grade ?? gradeOf(app.store.data.settings)) * 100) / 100;
            }
          }),
      },
    ];
    if (mode === 'auto') {
      elevation.push({ kind: 'info', label: 'Surface at Reference Point', value: formatLength(field?.grade ?? gradeOf(app.store.data.settings)) });
    } else {
      elevation.push({
        kind: 'select',
        label: 'Retain Surface Elevation At',
        value: mode,
        options: ELEV_MODES,
        set: (v) =>
          editTerrain(app, (tt) => {
            const next = v as ElevationMode;
            if (next === 'pad' && tt.datum === null) tt.datum = Math.round(field?.datum ?? 0);
            if (next === 'contour0' && field) tt.surfaceAt = Math.round((field.grade - field.datum) * 100) / 100;
            if (next === 'reference' && field) tt.surfaceAt = Math.round(field.grade * 100) / 100;
            tt.elevationMode = next;
          }),
      });
      if (mode === 'pad')
        elevation.push({ kind: 'length', label: 'Building Pad Elevation', value: t.datum ?? Math.round(field?.datum ?? 0), set: (v) => editTerrain(app, (tt) => (tt.datum = v)) });
      else
        elevation.push({
          kind: 'length',
          label: mode === 'contour0' ? 'Surface at Contour 0' : 'Surface at Reference Point',
          value: t.surfaceAt ?? gradeOf(app.store.data.settings),
          min: -1000 * FT,
          max: 1000 * FT,
          set: (v) => editTerrain(app, (tt) => (tt.surfaceAt = v)),
        });
    }
    if (mode !== 'contour0' && mode !== 'pad') {
      const setRef = (axis: 'x' | 'y', v: number): void =>
        editTerrain(app, (tt) => {
          const base = tt.refPoint ?? ref ?? { x: 0, y: 0 };
          if (tt.elevationMode !== 'reference') {
            tt.elevationMode = 'reference';
            tt.surfaceAt = Math.round((field?.heightAt(base.x, base.y) ?? gradeOf(app.store.data.settings)) * 100) / 100;
          }
          tt.refPoint = { ...base, [axis]: v };
        });
      elevation.push(
        { kind: 'length', label: 'X Position of Reference Point', value: Math.round((ref?.x ?? 0) * 100) / 100, set: (v) => setRef('x', v) },
        { kind: 'length', label: 'Y Position of Reference Point', value: Math.round((ref?.y ?? 0) * 100) / 100, set: (v) => setRef('y', v) },
      );
    }
    elevation.push({ kind: 'checkbox', label: 'Flatten Pad', value: t.pad, set: (v) => editTerrain(app, (tt) => (tt.pad = v)) });
    if (t.pad) elevation.push({ kind: 'length', label: 'Pad margin', value: t.padMargin, min: 0, max: 50 * FT, set: (v) => editTerrain(app, (tt) => (tt.padMargin = v)) });
    if (field) elevation.push({ kind: 'info', label: 'Building Pad Elevation', value: formatElev(field.datum) });
    out.push({ title: 'Absolute Elevation', order: 1, panel: 'General', fields: elevation });

    out.push({
      title: 'Skirt',
      order: 2,
      panel: 'General',
      fields: [
        {
          kind: 'select',
          label: 'Base',
          value: t.skirtMode ?? 'flat',
          options: [
            { value: 'flat', label: 'Flat' },
            { value: 'follow', label: 'Follow Terrain' },
          ],
          set: (v) => editTerrain(app, (tt) => (tt.skirtMode = v === 'follow' ? 'follow' : 'flat')),
        },
        { kind: 'length', label: 'Thickness', value: t.skirt, min: 1, max: 30 * FT, set: (v) => editTerrain(app, (tt) => (tt.skirt = v)) },
      ],
    });
    out.push({
      title: 'Terrain Surface Smoothing',
      order: 3,
      panel: 'General',
      fields: [
        {
          kind: 'select',
          label: 'Smoothing',
          value: t.smoothing ?? 'high',
          options: [
            { value: 'low', label: 'Low' },
            { value: 'medium', label: 'Medium' },
            { value: 'high', label: 'High' },
            { value: 'linear', label: 'Linear' },
          ],
          set: (v) => editTerrain(app, (tt) => (tt.smoothing = v as Terrain['smoothing'])),
        },
      ],
    });
    const cells = targetCells(t);
    const triangles: Field[] = [
      {
        kind: 'select',
        label: 'Triangle Count',
        value: t.quality,
        options: [
          { value: 'low', label: 'Low' },
          { value: 'medium', label: 'Medium' },
          { value: 'high', label: 'High' },
          { value: 'custom', label: 'Custom' },
        ],
        set: (v) =>
          editTerrain(app, (tt) => {
            tt.quality = v as Terrain['quality'];
            if (v === 'custom' && !tt.triangles) tt.triangles = cells * 2;
          }),
      },
    ];
    if (t.quality === 'custom')
      triangles.push(
        { kind: 'number', label: 'Custom', value: t.triangles ?? cells * 2, min: 200, max: 120000, step: 500, unit: 'triangles', set: (v) => editTerrain(app, (tt) => (tt.triangles = Math.round(v))) },
        {
          kind: 'length',
          label: 'Triangle Size',
          value: Math.round(Math.sqrt((area / Math.max(1, t.triangles ?? cells * 2)) * 2)),
          min: 3,
          set: (v) => editTerrain(app, (tt) => (tt.triangles = Math.round(Math.max(200, Math.min(120000, (area / (v * v)) * 2))))),
        },
      );
    else triangles.push({ kind: 'info', label: 'Triangles', value: `about ${(cells * 2).toLocaleString()} (${formatArea(area / (cells * 2))} each)` });
    out.push({ title: 'Triangle Count', order: 4, panel: 'General', fields: triangles });
    out.push({
      title: 'Clipping',
      order: 5,
      panel: 'General',
      fields: [{ kind: 'checkbox', label: 'Hide Terrain Intersected by Building', value: t.clipBuilding !== false, set: (v) => editTerrain(app, (tt) => (tt.clipBuilding = v)) }],
    });

    // Contours [M p.1325]
    const dflt = contourDefaults();
    out.push({
      title: 'Frequency',
      order: 10,
      panel: 'Contours',
      fields: [
        { kind: 'checkbox', label: 'Show contours', value: t.showContours, set: (v) => editTerrain(app, (tt) => (tt.showContours = v)) },
        { kind: 'length', label: 'Interval', value: contourInterval(t), min: 0.5, max: 100 * FT, set: (v) => editTerrain(app, (tt) => (tt.contourInterval = v)) },
        { kind: 'length', label: 'Offset', value: t.contourOffset ?? 0, min: -1000 * FT, max: 1000 * FT, set: (v) => editTerrain(app, (tt) => (tt.contourOffset = v)) },
        {
          kind: 'number',
          label: 'Primary contour every',
          value: primaryEvery(t),
          min: 1,
          max: 50,
          step: 1,
          unit: 'contours',
          set: (v) => editTerrain(app, (tt) => (tt.primaryEvery = Math.max(1, Math.round(v)))),
        },
        {
          kind: 'button',
          label: `Use ${formatLength(dflt.interval)} / every ${dflt.every} (plan units)`,
          run: () =>
            editTerrain(app, (tt) => {
              tt.contourInterval = null;
              tt.primaryEvery = null;
            }),
        },
      ],
    });
    const passes = Math.max(0, Math.round(t.contourSmoothing ?? 1));
    const smoothing: Field[] = [{ kind: 'checkbox', label: 'Smoothing', value: passes > 0, set: (v) => editTerrain(app, (tt) => (tt.contourSmoothing = v ? Math.max(1, passes || 1) : 0)) }];
    if (passes > 0) smoothing.push({ kind: 'number', label: 'Passes', value: passes, min: 1, max: 6, step: 1, set: (v) => editTerrain(app, (tt) => (tt.contourSmoothing = Math.max(1, Math.min(6, Math.round(v))))) });
    out.push({ title: 'Smoothing', order: 11, panel: 'Contours', fields: smoothing });
    out.push({
      title: 'Label Options',
      order: 12,
      panel: 'Contours',
      fields: [
        { kind: 'checkbox', label: 'Label Primary Contours', value: t.labelContours, set: (v) => editTerrain(app, (tt) => (tt.labelContours = v)) },
        { kind: 'checkbox', label: 'Label Secondary Contours', value: !!t.labelSecondary, set: (v) => editTerrain(app, (tt) => (tt.labelSecondary = v || undefined)) },
        { kind: 'checkbox', label: 'Highlight Negative Elevations', value: !!t.highlightNegative, set: (v) => editTerrain(app, (tt) => (tt.highlightNegative = v || undefined)) },
        {
          kind: 'select',
          label: 'Label Units',
          value: t.labelUnits ?? 'auto',
          options: [
            { value: 'auto', label: 'Plan units' },
            { value: 'in', label: 'Inches (feet and inches)' },
            { value: 'ft', label: 'Decimal Feet' },
            { value: 'mm', label: 'Millimeters' },
            { value: 'm', label: 'Meters' },
          ],
          set: (v) => editTerrain(app, (tt) => (tt.labelUnits = v as ContourLabelUnits)),
        },
      ],
    });

    // Polyline [M p.1326]
    const perimeterLength = polylineLength(per, true);
    out.push({
      title: 'Polyline',
      order: 20,
      panel: 'Polyline',
      fields: [
        { kind: 'info', label: 'Perimeter', value: formatLength(perimeterLength) },
        { kind: 'info', label: 'Area', value: formatArea(area - (field ? field.holes.reduce((s, h) => s + Math.abs(signedArea(h)), 0) : 0)) },
        { kind: 'info', label: 'Volume', value: field ? fmtVolume(terrainVolume(field, t.skirt)) : '—' },
        { kind: 'info', label: 'Number of Lines', value: String(per.length) },
      ],
    });
    out.push({
      title: 'Line Style',
      order: 21,
      panel: 'Line Style',
      fields: [
        { kind: 'color', label: 'Line Color', value: t.lineColor ?? COLORS.perimeter, set: (v) => editTerrain(app, (tt) => (tt.lineColor = v)) },
        { kind: 'number', label: 'Line Weight', value: t.lineWeight ?? 1.5, min: 0.25, max: 8, step: 0.25, unit: 'px', set: (v) => editTerrain(app, (tt) => (tt.lineWeight = v)) },
        {
          kind: 'select',
          label: 'Line Style',
          value: t.linePattern ?? 'dash-dot',
          options: [
            { value: 'solid', label: 'Solid' },
            { value: 'dashed', label: 'Dashed' },
            { value: 'dash-dot', label: 'Dash-dot' },
          ],
          set: (v) => editTerrain(app, (tt) => (tt.linePattern = v as Terrain['linePattern'])),
        },
      ],
    });
    const fill: Field[] = [{ kind: 'checkbox', label: 'Fill Style', value: t.fill !== false, set: (v) => editTerrain(app, (tt) => (tt.fill = v)) }];
    if (t.fill !== false) fill.push({ kind: 'color', label: 'Fill Color', value: t.fillColor ?? '#769c54', set: (v) => editTerrain(app, (tt) => (tt.fillColor = v)) });
    out.push({ title: 'Fill Style', order: 22, panel: 'Fill Style', fields: fill });

    const data: Field[] = [
      { kind: 'info', label: 'Elevation points', value: String(t.points.length) },
      { kind: 'info', label: 'Elevation lines and regions', value: String(t.lines.length) },
      { kind: 'info', label: 'Terrain breaks', value: String(t.breaks?.length ?? 0) },
      { kind: 'info', label: 'Modifiers and holes', value: String(t.modifiers.length) },
      { kind: 'button', label: 'Import Terrain Data…', run: () => app.runCommand('site.importTerrainData') },
    ];
    if (t.points.length + t.lines.length + t.modifiers.length + (t.breaks?.length ?? 0))
      data.push({
        kind: 'button',
        label: 'Remove all elevation data',
        danger: true,
        run: () =>
          editTerrain(app, (tt) => {
            tt.points = [];
            tt.lines = [];
            tt.modifiers = [];
            delete tt.breaks;
          }),
      });
    out.push({ title: 'Elevation data', order: 30, panel: 'Elevation Data', fields: data });

    out.push({
      title: 'Materials',
      order: 40,
      panel: 'Materials',
      fields: [
        { kind: 'material', label: 'Surface', value: t.material, set: (v) => editTerrain(app, (tt, d) => ((tt.material = v ?? 'ground-grass'), delete d.materials['terrain:surface'])) },
        { kind: 'material', label: 'Skirt', value: t.skirtMaterial, set: (v) => editTerrain(app, (tt, d) => ((tt.skirtMaterial = v ?? 'dirt'), delete d.materials['terrain:skirt'])) },
      ],
    });
    out.push({
      title: 'Label',
      order: 45,
      panel: 'Label',
      fields: [
        { kind: 'checkbox', label: 'Show label', value: !!t.showLabel, set: (v) => editTerrain(app, (tt) => (tt.showLabel = v || undefined)) },
        { kind: 'text', label: 'Label text', value: t.labelText ?? '', set: (v) => editTerrain(app, (tt) => (tt.labelText = v.trim() || undefined)) },
      ],
    });
    out.push({
      title: 'Object Information',
      order: 50,
      panel: 'Object Information',
      fields: [
        { kind: 'text', label: 'Description', value: t.description ?? '', set: (v) => editTerrain(app, (tt) => (tt.description = v.trim() || undefined)) },
        { kind: 'text', label: 'Comments', value: t.comments ?? '', multiline: true, set: (v) => editTerrain(app, (tt) => (tt.comments = v.trim() || undefined)) },
      ],
    });
    return out;
  },
});

registerProps({
  id: 'elev-point',
  type: 'elev-point',
  order: 0,
  sections(app, ref) {
    const e = findPoint(app.store.data, ref.id);
    if (!e) return null;
    const edit = (fn: (x: ElevationPoint) => void): void =>
      app.store.commit((d) => {
        const x = findPoint(d, ref.id);
        if (x) fn(x);
      });
    return {
      title: 'Elevation Point',
      order: 0,
      fields: [
        { kind: 'length', label: 'Elevation', value: e.z, set: (v) => edit((x) => (x.z = v)) },
        { kind: 'length', label: 'X position', value: e.p.x, set: (v) => edit((x) => (x.p = { ...x.p, x: v })) },
        { kind: 'length', label: 'Y position', value: e.p.y, set: (v) => edit((x) => (x.p = { ...x.p, y: v })) },
        { kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() },
      ],
    };
  },
});

registerProps({
  id: 'elev-line',
  type: 'elev-line',
  order: 0,
  sections(app, ref) {
    const l = app.store.data.terrain?.lines.find((x) => x.id === ref.id);
    if (!l) return null;
    const edit = (fn: (x: ElevationLine) => void): void => editItem(app, (d) => d.terrain?.lines, ref.id, fn);
    return {
      title: l.closed ? 'Elevation Region' : l.spline ? 'Elevation Spline' : 'Elevation Line',
      order: 0,
      fields: [
        { kind: 'length', label: 'Elevation', value: l.z, set: (v) => edit((x) => (x.z = v)) },
        { kind: 'checkbox', label: 'Closed (elevation region, flat inside)', value: !!l.closed, set: (v) => edit((x) => (x.closed = v && x.pts.length >= 3 ? true : undefined)) },
        { kind: 'checkbox', label: 'Spline (smooth curve)', value: !!l.spline, set: (v) => edit((x) => (x.spline = v || undefined)) },
        { kind: 'info', label: l.closed ? 'Perimeter' : 'Length', value: formatLength(polylineLength(lineShape(l), !!l.closed)) },
        { kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() },
      ],
    };
  },
});

registerProps({
  id: 'terrain-break',
  type: 'terrain-break',
  order: 0,
  sections(app, ref) {
    const b = app.store.data.terrain?.breaks?.find((x) => x.id === ref.id);
    if (!b) return null;
    return {
      title: 'Terrain Break',
      order: 0,
      fields: [
        { kind: 'info', label: 'Length', value: formatLength(polylineLength(b.pts)) },
        { kind: 'info', label: 'Effect', value: 'Elevation data on one side does not shape the other side where the break divides the terrain.' },
        { kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() },
      ],
    };
  },
});

registerProps({
  id: 'terrain-mod',
  type: 'terrain-mod',
  order: 0,
  sections(app, ref) {
    const m = findMod(app.store.data, ref.id) as TerrainModifier | undefined;
    if (!m) return null;
    const edit = (fn: (x: TerrainModifier) => void): void =>
      app.store.commit((d) => {
        const x = findMod(d, ref.id);
        if (x) fn(x);
      });
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Type',
        value: m.kind,
        options: (Object.keys(MOD_LABEL) as ModifierKind[]).map((k) => ({ value: k, label: MOD_LABEL[k] })),
        set: (v) => edit((x) => (x.kind = v as ModifierKind)),
      },
    ];
    if (m.kind === 'flat') {
      const autoLevel = m.elevation === null || m.elevation === undefined;
      fields.push({ kind: 'checkbox', label: 'Level at the average terrain', value: autoLevel, set: (v) => edit((x) => (x.elevation = v ? null : roundElev(siteElevationAt(app.store, x.c ?? labelAt(x.pts ?? [], true)) ?? 0))) });
      if (!autoLevel) fields.push({ kind: 'length', label: 'Elevation', value: m.elevation!, set: (v) => edit((x) => (x.elevation = v)) });
    } else if (m.kind !== 'hole') {
      fields.push({ kind: 'length', label: m.kind === 'valley' || m.kind === 'lowered' ? 'Depth' : 'Height', value: Math.abs(m.height), min: 1, set: (v) => edit((x) => (x.height = v)) });
    }
    if (m.c && m.r) fields.push({ kind: 'length', label: 'Radius', value: m.r, min: 6, set: (v) => edit((x) => (x.r = v)) });
    else {
      fields.push({ kind: 'checkbox', label: 'Spline (smooth outline)', value: !!m.spline, set: (v) => edit((x) => (x.spline = v || undefined)) });
      fields.push({ kind: 'info', label: 'Area', value: formatArea(Math.abs(signedArea(modifierOutline(m)))) });
    }
    fields.push({ kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() });
    return { title: MOD_LABEL[m.kind], order: 0, fields };
  },
});

/**
 * After drawing a site object: warn when part of it lies outside an explicit
 * terrain perimeter. Paving and terrain features are not drawn there in 3D
 * (Chief); fences and walls stay level with the terrain's edge.
 */
export function warnIfOutside(app: App, pts: Vec2[], noun: string, clipped = false): void {
  const t = app.store.data.terrain;
  if (!t || t.perimeter.length < 3 || t.cleared) return;
  if (pts.every((p) => pointInPolygon(p, t.perimeter))) return;
  const what = clipped ? 'that part is not drawn in 3D' : 'it stays level with the terrain’s edge there';
  app.ui.toast(`Part of the ${noun} is outside the terrain perimeter, so ${what}. Reshape the perimeter, or turn on Automatic perimeter in Terrain Specification, to take it in.`);
}

