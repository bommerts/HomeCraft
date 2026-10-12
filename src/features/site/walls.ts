// Terrain walls and curbs that sit on and follow the terrain, and retaining
// walls: a terrain break with a wall whose top meets the high side and whose
// bottom meets the low side [M p.1318] (Terrain > Terrain Wall/Curb).

import * as THREE from 'three';
import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { newId, type PlanData, type PlanStore } from '../../core/model';
import { registerBuilder3D, registerDrawer, registerProps, registerTool, type Field } from '../../core/registry';
import { formatLength, isMetric } from '../../core/units';
import { COLORS, ICONS, editItem, isSiteLevel, polyTool, registerPolyEntity, segmentDimensions } from './common';
import { heightSampler } from './field';
import { offsetPolyline, pointAt, polylineLength, splineOf } from './geom';
import { MM, siteDefaults, siteLevelId, TERRAIN_WALL_KINDS, type TerrainWall, type TerrainWallKind } from './model';
import { warnIfOutside } from './terrain';
import { TriBuilder, type V3 } from './tri-builder';

const list = (d: { terrainWalls?: TerrainWall[] }): TerrainWall[] | undefined => d.terrainWalls;

/** The line a terrain wall follows (smoothed for spline walls). */
export function wallLine(w: Pick<TerrainWall, 'pts' | 'spline'>): Vec2[] {
  return w.spline ? splineOf(w.pts, false) : w.pts;
}

export function wallTitle(w: TerrainWall): string {
  const base = TERRAIN_WALL_KINDS[w.kind]?.label ?? 'Terrain Wall';
  return w.spline ? `${w.kind === 'retaining' ? 'Curved' : 'Spline'} ${base}` : `Straight ${base}`;
}

registerPolyEntity<TerrainWall>({
  type: 'terrain-wall',
  prefix: 'tw',
  list,
  ensureList: (d) => (d.terrainWalls ??= []),
  title: (_app, w) => wallTitle(w),
  closed: () => false,
  overlay: (app, w, d) => segmentDimensions(app, d, w.pts, false, w.thickness),
});

/** Stations along a line every `step` inches (and at its corners), with the direction there. */
function stations(line: Vec2[], step: number): { p: Vec2; dir: Vec2 }[] {
  const L = polylineLength(line);
  const out: { p: Vec2; dir: Vec2 }[] = [];
  const ss = new Set<number>([0, L]);
  let acc = 0;
  for (let i = 0; i + 1 < line.length; i++) {
    acc += Math.hypot(line[i + 1].x - line[i].x, line[i + 1].y - line[i].y);
    ss.add(acc);
  }
  const n = Math.max(1, Math.ceil(L / step));
  for (let k = 1; k < n; k++) ss.add((L * k) / n);
  for (const s of [...ss].sort((a, b) => a - b)) out.push(pointAt(line, s));
  return out.map((o) => ({ p: o.p, dir: o.dir }));
}

/** Top and bottom heights of a wall at a station: walls and curbs sit on the terrain; retaining walls span its two sides. */
function wallHeights(w: TerrainWall, H: (x: number, y: number) => number, p: Vec2, dir: Vec2): { top: number; bottom: number } {
  if (w.kind !== 'retaining') {
    const g = H(p.x, p.y);
    return { top: g + w.height, bottom: g - 6 };
  }
  const nx = -dir.y;
  const ny = dir.x;
  const o = w.thickness / 2 + 8;
  const a = H(p.x + nx * o, p.y + ny * o);
  const b = H(p.x - nx * o, p.y - ny * o);
  return { top: Math.max(a, b) + w.height, bottom: Math.min(a, b) - 6 };
}

/** Exposed face area of a wall (for the materials list), square inches. */
export function wallFaceArea(store: PlanStore, w: TerrainWall): number {
  const H = heightSampler(store);
  const st = stations(wallLine(w), 24);
  let area = 0;
  for (let i = 0; i + 1 < st.length; i++) {
    const a = wallHeights(w, H, st[i].p, st[i].dir);
    const b = wallHeights(w, H, st[i + 1].p, st[i + 1].dir);
    const L = Math.hypot(st[i + 1].p.x - st[i].p.x, st[i + 1].p.y - st[i].p.y);
    area += (L * (a.top - a.bottom - 6 + (b.top - b.bottom - 6))) / 2;
  }
  return Math.max(0, area);
}

// ---------------------------------------------------------------------------
// Plan

function drawWall(d: DrawingBuilder, w: TerrainWall): void {
  const line = wallLine(w);
  if (line.length < 2) return;
  const left = offsetPolyline(line, w.thickness / 2);
  const right = offsetPolyline(line, -w.thickness / 2);
  const outline = [...left, ...[...right].reverse()];
  const fill = w.kind === 'curb' ? '#e2dfd8' : '#d9d5cc';
  d.polygon(outline, { fill, hatch: w.kind === 'curb' ? undefined : { spacing: 6, angle: 45, color: 'rgba(90,85,75,0.35)' }, stroke: { color: COLORS.fence, width: w.kind === 'curb' ? 0.75 : 1 } });
  if (w.kind === 'retaining') {
    // Ticks on the left side mark the retained (high) side.
    const L = polylineLength(line);
    const n = Math.max(1, Math.floor(L / 24));
    for (let k = 0; k <= n; k++) {
      const at = pointAt(line, (L * k) / n);
      const nx = -at.dir.y;
      const ny = at.dir.x;
      const a = { x: at.p.x + nx * (w.thickness / 2), y: at.p.y + ny * (w.thickness / 2) };
      d.line(a, { x: a.x + nx * 5, y: a.y + ny * 5 }, { color: COLORS.fence, width: 0.6 });
    }
  }
}

registerDrawer({
  id: 'terrain-walls',
  order: 44,
  draw(app, d, level, opts) {
    if (opts.ghost || !isSiteLevel(app, level.id)) return;
    for (const w of app.store.data.terrainWalls ?? []) d.with({ layer: 'site', ref: { type: 'terrain-wall', id: w.id }, pick: 2 }, () => drawWall(d, w));
  },
});

// ---------------------------------------------------------------------------
// 3D

function wallGeometry(w: TerrainWall, H: (x: number, y: number) => number): THREE.BufferGeometry | null {
  const line = wallLine(w);
  if (line.length < 2) return null;
  const st = stations(line, 18);
  const tb = new TriBuilder();
  const half = w.thickness / 2;
  for (let i = 0; i + 1 < st.length; i++) {
    const a = st[i];
    const b = st[i + 1];
    const ha = wallHeights(w, H, a.p, a.dir);
    const hb = wallHeights(w, H, b.p, b.dir);
    // Corner-mitred offsets: average the directions at shared stations.
    const nA = { x: -a.dir.y, y: a.dir.x };
    const nB = { x: -b.dir.y, y: b.dir.x };
    const seg = { x: b.p.x - a.p.x, y: b.p.y - a.p.y };
    const L = Math.hypot(seg.x, seg.y);
    if (L < 1e-3) continue;
    const ns = { x: -seg.y / L, y: seg.x / L };
    const na = i === 0 ? ns : nA;
    const nb = i + 1 === st.length - 1 ? ns : nB;
    const bottom: V3[] = [
      [a.p.x + na.x * half, ha.bottom, a.p.y + na.y * half],
      [b.p.x + nb.x * half, hb.bottom, b.p.y + nb.y * half],
      [b.p.x - nb.x * half, hb.bottom, b.p.y - nb.y * half],
      [a.p.x - na.x * half, ha.bottom, a.p.y - na.y * half],
    ];
    const top: V3[] = bottom.map((q, k) => [q[0], k === 0 || k === 3 ? ha.top : hb.top, q[2]]);
    tb.hexa(bottom, top);
  }
  return tb.empty ? null : tb.geometry();
}

registerBuilder3D({
  id: 'site-terrain-walls',
  order: 62.5,
  build(ctx) {
    const walls = ctx.plan.terrainWalls;
    if (!walls?.length) return;
    const H = heightSampler(ctx.store);
    const levelId = siteLevelId(ctx.plan);
    for (const w of walls) {
      const g = wallGeometry(w, H);
      if (!g) continue;
      const surface = `${w.id}:wall`;
      ctx.add(new THREE.Mesh(g, ctx.mat(surface, w.material)), { layer: 'site', ref: { type: 'terrain-wall', id: w.id }, levelId, surface });
      if (w.kind !== 'curb') {
        const line = wallLine(w);
        for (let i = 0; i + 1 < line.length; i++) {
          const a = line[i];
          const b = line[i + 1];
          ctx.addBlocker({ a, b, thickness: w.thickness, y0: H(a.x, a.y) - 12, y1: Math.max(H(a.x, a.y), H(b.x, b.y)) + w.height + 48 });
        }
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Tools

function defaultHeight(d: PlanData, kind: TerrainWallKind): number {
  const s = siteDefaults(d);
  return kind === 'curb' ? s.curbHeight : kind === 'retaining' ? 6 : s.terrainWallHeight;
}

function wallTool(id: string, label: string, kind: TerrainWallKind, spline: boolean, icon: string, order: number): void {
  registerTool(
    polyTool({
      id,
      label,
      menu: 'Site/Terrain',
      order,
      icon,
      close: 'never',
      noun: label.toLowerCase(),
      preview(_app, d, pts) {
        const line = spline ? splineOf(pts, false) : pts;
        if (line.length >= 2) d.poly(line, { stroke: { color: COLORS.fence, width: 2, dash: [4, 3] } });
      },
      finish(app, pts) {
        const k = TERRAIN_WALL_KINDS[kind];
        const w: TerrainWall = { id: newId('tw'), kind, pts: pts.map((p) => ({ ...p })), height: defaultHeight(app.store.data, kind), thickness: isMetric() ? Math.round(k.thickness * 25.4 / 50) * 50 * MM : k.thickness, material: k.material };
        if (spline) w.spline = true;
        app.store.commit((d) => {
          (d.terrainWalls ??= []).push(w);
        });
        warnIfOutside(app, w.pts, k.label.toLowerCase());
        if (kind === 'retaining' && !app.store.data.terrain) app.ui.toast('A retaining wall acts as a terrain break: add a terrain (Terrain > Create Terrain Perimeter) and elevation data on each side.');
      },
    }),
  );
}

wallTool('site-terrain-wall', 'Straight Terrain Wall', 'wall', false, ICONS.terrainWall, 38);
wallTool('site-terrain-wall-spline', 'Spline Terrain Wall', 'wall', true, ICONS.terrainWall, 38.1);
wallTool('site-retaining-wall', 'Straight Retaining Wall', 'retaining', false, ICONS.retaining, 38.2);
wallTool('site-retaining-wall-curved', 'Curved Retaining Wall', 'retaining', true, ICONS.retaining, 38.3);
wallTool('site-terrain-curb', 'Straight Terrain Curb', 'curb', false, ICONS.curb, 38.4);
wallTool('site-terrain-curb-spline', 'Spline Terrain Curb', 'curb', true, ICONS.curb, 38.5);

// ---------------------------------------------------------------------------
// Properties

registerProps({
  id: 'terrain-wall',
  type: 'terrain-wall',
  order: 0,
  sections(app, ref) {
    const w = app.store.data.terrainWalls?.find((x) => x.id === ref.id);
    if (!w) return null;
    const edit = (fn: (x: TerrainWall) => void): void => editItem(app, list, ref.id, fn);
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Type',
        value: w.kind,
        options: (Object.keys(TERRAIN_WALL_KINDS) as TerrainWallKind[]).map((k) => ({ value: k, label: TERRAIN_WALL_KINDS[k].label })),
        set: (v) =>
          edit((x) => {
            x.kind = v as TerrainWallKind;
            x.height = defaultHeight(app.store.data, x.kind);
          }),
      },
      {
        kind: 'length',
        label: w.kind === 'retaining' ? 'Height above the high side' : 'Height',
        value: w.height,
        min: 0,
        max: 30 * 12,
        set: (v) => edit((x) => (x.height = v)),
      },
      { kind: 'length', label: 'Thickness', value: w.thickness, min: 2, max: 48, set: (v) => edit((x) => (x.thickness = v)) },
      { kind: 'checkbox', label: 'Spline (curved)', value: !!w.spline, set: (v) => edit((x) => (x.spline = v || undefined)) },
      { kind: 'info', label: 'Length', value: formatLength(polylineLength(wallLine(w))) },
      { kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() },
    ];
    return { title: wallTitle(w), order: 0, fields };
  },
});

