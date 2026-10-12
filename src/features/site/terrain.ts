// Terrain: the perimeter, elevation points and lines, terrain modifiers
// (hills, valleys, raised/lowered/flat regions), contours in the plan, the
// 3D terrain surface with soil skirts, and the tools, properties and
// commands that edit them (Site > Terrain).

import * as THREE from 'three';
import type { App } from '../../core/app';
import { getApp } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { dist, pointInPolygon, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import {
  registerBuilder3D,
  registerCommand,
  registerDrawer,
  registerEntityType,
  registerProps,
  registerTool,
  type Field,
  type Handle,
  type PropSection,
  type Tool,
} from '../../core/registry';
import { formatArea, formatLength, parseLength } from '../../core/units';
import { COLORS, ICONS, editItem, ensureSiteLevel, formatElev, isSiteLevel, labelAt, polyHandles, polyTool, registerPolyEntity, segmentDimensions } from './common';
import { groundBelowTerrain, houseBounds, resolvedPerimeter, siteElevationAt, TERRAIN_DROP, terrainField } from './field';
import { pointAt, polylineLength, readableAngle, rotatePoint, signedArea } from './geom';
import { FT, newTerrain, siteLevelId, type ElevationLine, type ElevationPoint, type Terrain, type TerrainModifier } from './model';
import { meshRegion, ringSamples, ringWall } from './region-mesh';
import { autoPerimeter, bboxOf, clipPolyline, contourLines, smoothPolyline, type ModifierKind, type TerrainField } from './terrain-math';
import { openSpecDialog } from '../../core/ui/spec-dialog';

export const TERRAIN_REF = { type: 'terrain', id: 'terrain' };

/** The plan's terrain, created (with an automatic perimeter) if missing. Call inside a commit. */
export function ensureTerrain(d: PlanData): Terrain {
  if (!d.terrain) d.terrain = newTerrain();
  return d.terrain;
}

const MOD_LABEL: Record<ModifierKind, string> = {
  hill: 'Hill',
  valley: 'Valley',
  flat: 'Flat Region',
  raised: 'Raised Region',
  lowered: 'Lowered Region',
};

const findPoint = (d: PlanData, id: string): ElevationPoint | undefined => d.terrain?.points.find((p) => p.id === id);
const findMod = (d: PlanData, id: string): TerrainModifier | undefined => d.terrain?.modifiers.find((m) => m.id === id);

// ---------------------------------------------------------------------------
// Entities

/** Make an automatic perimeter explicit (before editing it). */
function materialize(d: PlanData): Vec2[] | undefined {
  const t = d.terrain;
  if (!t) return undefined;
  if (t.perimeter.length < 3) t.perimeter = clone(resolvedPerimeter(getApp().store, t));
  return t.perimeter;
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
    return polyHandles(app, resolvedPerimeter(app.store, t), true, (d) => materialize(d));
  },
  open: (app) => app.ui.showPanel('properties'),
  overlay(app, _id, d) {
    const t = app.store.data.terrain;
    if (t) segmentDimensions(app, d, resolvedPerimeter(app.store, t), true);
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
  title: (_app, l) => (l.closed ? 'Elevation Region' : 'Elevation Line'),
  closed: (l) => !!l.closed,
  overlay: (app, l, d) => segmentDimensions(app, d, l.pts, !!l.closed),
});

function modifierOutline(m: TerrainModifier, segments = 48): Vec2[] {
  if (m.c && m.r) {
    const out: Vec2[] = [];
    for (let i = 0; i < segments; i++) {
      const a = (i / segments) * Math.PI * 2;
      out.push({ x: m.c.x + Math.cos(a) * m.r, y: m.c.y + Math.sin(a) * m.r });
    }
    return out;
  }
  return m.pts ?? [];
}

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
let contourCache: { field: TerrainField; interval: number; every: number; lines: ContourLine[] } | null = null;

function contoursFor(field: TerrainField, t: Terrain): ContourLine[] {
  if (contourCache && contourCache.field === field && contourCache.interval === t.contourInterval && contourCache.every === t.primaryEvery) return contourCache.lines;
  const lines: ContourLine[] = [];
  let interval = Math.max(1, t.contourInterval);
  // Keep the drawing readable: at most ~250 contour levels.
  while ((field.maxElev - field.minElev) / interval > 250) interval *= 2;
  const first = Math.ceil(field.minElev / interval - 1e-9);
  const last = Math.floor(field.maxElev / interval + 1e-9);
  const rings = [field.perimeter, ...field.holes];
  const inside = (p: Vec2): boolean => field.inside(p.x, p.y);
  for (let k = first; k <= last; k++) {
    const level = k * interval;
    const primary = Math.round(level / Math.max(1, t.contourInterval)) % Math.max(1, t.primaryEvery) === 0;
    for (const raw of contourLines(field.spec, field.elev, level)) {
      for (const piece of clipPolyline(raw, rings, inside)) lines.push({ level, primary, pts: smoothPolyline(piece, 1) });
    }
  }
  contourCache = { field, interval: t.contourInterval, every: t.primaryEvery, lines };
  return lines;
}

registerDrawer({
  id: 'terrain',
  order: 0,
  draw(app, d, level, opts) {
    if (opts.ghost || !isSiteLevel(app, level.id)) return;
    const t = app.store.data.terrain;
    if (!t) return;
    const per = resolvedPerimeter(app.store, t);
    d.with({ layer: 'terrain' }, () => d.polygon(per, { fill: COLORS.perimeterFill }));
    if (t.showContours) {
      const field = terrainField(app.store);
      if (field) drawContours(d, field, t, opts.zoom);
    }
    // The perimeter is selectable along its line only (an open polyline), so clicks inside reach rooms.
    d.with({ layer: 'terrain', ref: TERRAIN_REF, pick: 1 }, () => d.poly([...per, per[0]], { stroke: { color: COLORS.perimeter, width: 1.5, dash: [14, 4, 3, 4] } }));
  },
});

function drawContours(d: DrawingBuilder, field: TerrainField, t: Terrain, zoom: number): void {
  const lines = contoursFor(field, t);
  const pxs = 1 / Math.max(zoom, 0.02);
  d.with({ layer: 'contours' }, () => {
    for (const c of lines) {
      d.poly(c.pts, { stroke: c.primary ? { color: COLORS.contourMajor, width: 1 } : { color: COLORS.contourMinor, width: 0.5 } });
    }
    if (!t.labelContours) return;
    const size = Math.max(7, 9 * pxs);
    const spacing = Math.max(40 * FT, 260 * pxs);
    for (const c of lines) {
      if (!c.primary) continue;
      const L = polylineLength(c.pts);
      if (L < size * 6) continue;
      const n = Math.max(1, Math.floor(L / spacing));
      for (let k = 0; k < n; k++) {
        const s = (L * (k + 0.5)) / n;
        const at = pointAt(c.pts, s);
        d.text(at.p, formatElev(c.level), { size, color: COLORS.contourLabel, angle: readableAngle(at.dir), bg: COLORS.labelBg });
      }
    }
  });
}

const MOD_SIGN: Record<ModifierKind, string> = { hill: '+', raised: '+', valley: '−', lowered: '−', flat: '' };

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
    for (const l of t.lines) {
      d.with({ layer: 'terrain', ref: { type: 'elev-line', id: l.id }, pick: 2 }, () => {
        const pts = l.closed ? [...l.pts, l.pts[0]] : l.pts;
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

interface TerrainGeometry {
  field: TerrainField;
  skirt: number;
  surface: { position: Float32Array; normal: Float32Array; uv: Float32Array; index: Uint32Array };
  skirtPositions: Float32Array;
}
let geometryCache: TerrainGeometry | null = null;

function terrainGeometry(field: TerrainField, skirt: number): TerrainGeometry {
  if (geometryCache && geometryCache.field === field && geometryCache.skirt === skirt) return geometryCache;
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
  // Soil skirt around the perimeter (down to a flat base) and around the building holes.
  const bottom = field.minH - TERRAIN_DROP - skirt;
  const at = (p: Vec2): number => top(p.x, p.y);
  // (Where a building straddles the perimeter, each skirt keeps only the part bordering terrain.)
  const inHole = (p: Vec2): boolean => field.holes.some((h) => pointInPolygon(p, h));
  const walls: number[] = ringWall(ringSamples(field.perimeter, field.spec), at, () => bottom, (p) => pointInPolygon(p, field.perimeter), (m) => !inHole(m));
  for (const hole of field.holes) walls.push(...ringWall(ringSamples(hole, field.spec), at, (p) => at(p) - skirt, (p) => !pointInPolygon(p, hole), (m) => pointInPolygon(m, field.perimeter)));
  geometryCache = { field, skirt, surface: { position, normal, uv, index }, skirtPositions: new Float32Array(walls) };
  return geometryCache;
}

registerBuilder3D({
  id: 'site-terrain',
  order: 60,
  build(ctx) {
    const t = ctx.plan.terrain;
    if (!t) return;
    const field = terrainField(ctx.store);
    if (!field) return;
    const levelId = siteLevelId(ctx.plan);
    const g = terrainGeometry(field, t.skirt);
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.BufferAttribute(g.surface.position, 3));
    geo.setAttribute('normal', new THREE.BufferAttribute(g.surface.normal, 3));
    geo.setAttribute('uv', new THREE.BufferAttribute(g.surface.uv, 2));
    geo.setIndex(new THREE.BufferAttribute(g.surface.index, 1));
    const surface = new THREE.Mesh(geo, ctx.mat('terrain:surface', t.material));
    surface.name = 'terrain';
    ctx.add(surface, { layer: 'terrain', ref: TERRAIN_REF, levelId, surface: 'terrain:surface', keepUVs: true });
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

async function askElevation(app: App, initial: number, what = 'Elevation'): Promise<number | null> {
  const text = await app.ui.prompt(`${what} (site elevation, e.g. 100' or 101' 6")`, formatElev(initial));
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
  return e === null ? 0 : Math.round(e);
}

function afterTerrainCreated(app: App, had: boolean): void {
  if (!had) app.ui.toast('Terrain created around the house. Add elevation points, lines or hills to shape it.', 'success');
}

registerTool(
  polyTool({
    id: 'site-terrain-perimeter',
    label: 'Terrain Perimeter',
    menu: 'Site/Terrain',
    order: 0,
    icon: ICONS.perimeter,
    close: 'always',
    noun: 'terrain perimeter',
    finish(app, pts) {
      const had = !!app.store.data.terrain;
      app.store.commit((d) => {
        ensureTerrain(d).perimeter = pts.map((p) => ({ ...p }));
      });
      app.setTool('select');
      app.select(TERRAIN_REF);
      app.ui.toast(had ? 'Terrain perimeter replaced.' : 'Terrain created.', 'success');
    },
  }),
);

/** Build (or fit) the terrain: create it around the house, or grow the perimeter to contain the buildings. */
export function buildTerrain(app: App): void {
  ensureSiteLevel(app);
  const store = app.store;
  const t = store.data.terrain;
  if (!t) {
    store.commit((d) => {
      ensureTerrain(d);
    });
    afterTerrainCreated(app, false);
  } else if (t.perimeter.length >= 3) {
    const hb = houseBounds(store);
    if (hb) {
      const corners = [
        { x: hb.minX, y: hb.minY },
        { x: hb.maxX, y: hb.minY },
        { x: hb.maxX, y: hb.maxY },
        { x: hb.minX, y: hb.maxY },
      ];
      if (corners.some((c) => !pointInPolygon(c, t.perimeter))) {
        const auto = autoPerimeter(hb);
        const b = bboxOf([...t.perimeter, ...auto]);
        store.commit((d) => {
          d.terrain!.perimeter = [
            { x: b.minX, y: b.minY },
            { x: b.maxX, y: b.minY },
            { x: b.maxX, y: b.maxY },
            { x: b.minX, y: b.maxY },
          ];
        });
        app.ui.toast('The terrain perimeter grew to fit the house.', 'success');
      } else app.ui.toast('Terrain rebuilt.');
    }
  } else app.ui.toast('Terrain rebuilt.');
  app.view3d.requestRebuild();
  app.select(TERRAIN_REF);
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

registerTool(
  polyTool({
    id: 'site-elev-line',
    label: 'Elevation Line',
    menu: 'Site/Terrain',
    order: 3,
    icon: ICONS.elevLine,
    close: 'optional',
    noun: 'elevation line',
    async finish(app, pts, closed) {
      const z = await askElevation(app, defaultElevation(app, pts[0]), closed ? 'Elevation of the region' : 'Elevation of the line');
      if (z === null) return;
      lastElevation = z;
      const had = !!app.store.data.terrain;
      app.store.commit((d) => {
        ensureTerrain(d).lines.push({ id: newId('el'), pts: pts.map((p) => ({ ...p })), z, closed: closed || undefined });
      });
      afterTerrainCreated(app, had);
    },
  }),
);

const modDefaults: Record<ModifierKind, number> = { hill: 48, valley: 48, flat: 0, raised: 24, lowered: 24 };

function regionTool(kind: ModifierKind, icon: string, order: number): Tool {
  const st = { start: null as Vec2 | null, cur: null as Vec2 | null };
  const round = kind === 'hill' || kind === 'valley';
  const label = MOD_LABEL[kind];
  const shapeFor = (app: App, a: Vec2, b: Vec2): Pick<TerrainModifier, 'c' | 'r' | 'pts'> => {
    const dragged = dist(a, b) * app.editor.zoom >= 6;
    if (round) return { c: { ...a }, r: dragged ? Math.max(12, Math.round(dist(a, b))) : 60 };
    if (!dragged || Math.abs(b.x - a.x) < 12 || Math.abs(b.y - a.y) < 12) {
      const h = 60;
      return {
        pts: [
          { x: a.x - h, y: a.y - h },
          { x: a.x + h, y: a.y - h },
          { x: a.x + h, y: a.y + h },
          { x: a.x - h, y: a.y + h },
        ],
      };
    }
    return {
      pts: [
        { x: a.x, y: a.y },
        { x: b.x, y: a.y },
        { x: b.x, y: b.y },
        { x: a.x, y: b.y },
      ],
    };
  };
  return {
    id: `site-${kind}`,
    label,
    group: 'site',
    menu: 'Site/Terrain',
    order,
    icon,
    hint: () =>
      round
        ? `Click to place a 10' ${label.toLowerCase()}, or drag from its centre to set its radius.`
        : `Click to place a 10' square ${label.toLowerCase()}, or drag a rectangle.`,
    activate: (app) => ensureSiteLevel(app),
    deactivate() {
      st.start = null;
      st.cur = null;
    },
    pointerDown(_app, e) {
      if (e.button !== 0) return;
      st.start = e.snap().point;
      st.cur = st.start;
    },
    pointerMove(_app, e) {
      if (st.start) st.cur = e.snap({ from: round ? st.start : null, joints: false }).point;
    },
    pointerUp(app, e) {
      if (!st.start || e.button !== 0) return;
      const a = st.start;
      const b = st.cur ?? a;
      st.start = null;
      st.cur = null;
      const shape = shapeFor(app, a, b);
      const had = !!app.store.data.terrain;
      app.store.commit((d) => {
        ensureTerrain(d).modifiers.push({ id: newId('tm'), kind, height: modDefaults[kind], ...shape });
      });
      afterTerrainCreated(app, had);
    },
    keyDown(_app, e) {
      if (e.key === 'Escape' && st.start) {
        st.start = null;
        st.cur = null;
        return true;
      }
      return false;
    },
    overlay(app, d) {
      if (!st.start || !st.cur) return;
      const s = shapeFor(app, st.start, st.cur);
      const outline = modifierOutline({ id: '', kind, height: 0, ...s });
      d.polygon(outline, { fill: 'rgba(47,125,225,0.10)', stroke: { color: COLORS.preview, width: 1.25, dash: [6, 3] } });
      if (s.r) d.text({ x: st.start.x, y: st.start.y }, `R ${formatLength(s.r)}`, { px: 11, color: COLORS.preview, bold: true, bg: 'rgba(255,255,255,0.9)' });
    },
    idleProps: (app) =>
      kind === 'flat'
        ? null
        : [
            {
              title: `New ${label.toLowerCase()}s`,
              fields: [
                {
                  kind: 'length',
                  label: kind === 'valley' || kind === 'lowered' ? 'Depth' : 'Height',
                  value: modDefaults[kind],
                  min: 1,
                  set: (v) => {
                    modDefaults[kind] = v;
                    app.ui.refreshPanels();
                  },
                },
              ],
            },
          ],
  };
}

registerTool(regionTool('hill', ICONS.hill, 4));
registerTool(regionTool('valley', ICONS.valley, 5));
registerTool(regionTool('flat', ICONS.flat, 6));
registerTool(regionTool('raised', ICONS.raised, 7));
registerTool(regionTool('lowered', ICONS.lowered, 8));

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
  run(app) {
    if (!app.store.data.terrain) buildTerrain(app);
    ensureSiteLevel(app);
    app.setTool('select');
    app.select(TERRAIN_REF);
    // Chief: Terrain > Terrain Specification opens the Terrain Specification dialog.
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
  id: 'site.deleteTerrain',
  label: 'Delete Terrain…',
  menu: 'Site/Terrain',
  order: 21,
  enabled: (app) => !!app.store.data.terrain,
  async run(app) {
    if (!(await app.ui.confirm('Delete the terrain with its elevation data and modifiers? (Undo brings it back.)', 'Delete terrain'))) return;
    app.store.commit((d) => {
      delete d.terrain;
    });
  },
});

// ---------------------------------------------------------------------------
// Properties

function editTerrain(app: App, fn: (t: Terrain, d: PlanData) => void): void {
  app.store.commit((d) => {
    if (d.terrain) fn(d.terrain, d);
  });
}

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
    const general: Field[] = [
      {
        kind: 'checkbox',
        label: 'Automatic perimeter (fits the house)',
        value: auto,
        set: (v) =>
          editTerrain(app, (tt) => {
            tt.perimeter = v ? [] : clone(per);
          }),
      },
      { kind: 'info', label: 'Area', value: formatArea(Math.abs(signedArea(per))) },
    ];
    if (field) general.push({ kind: 'info', label: 'Elevations', value: `${formatElev(field.minElev)} to ${formatElev(field.maxElev)}` });
    general.push(
      {
        kind: 'checkbox',
        label: 'Automatic pad elevation',
        value: t.datum === null,
        set: (v) =>
          editTerrain(app, (tt) => {
            tt.datum = v ? null : Math.round(field?.datum ?? 0);
          }),
      },
      t.datum === null
        ? { kind: 'info', label: 'Pad elevation', value: field ? formatElev(field.datum) : '—' }
        : { kind: 'length', label: 'Pad elevation', value: t.datum, set: (v) => editTerrain(app, (tt) => (tt.datum = v)) },
      { kind: 'checkbox', label: 'Flatten building pad', value: t.pad, set: (v) => editTerrain(app, (tt) => (tt.pad = v)) },
    );
    if (t.pad) general.push({ kind: 'length', label: 'Pad margin', value: t.padMargin, min: 0, max: 50 * FT, set: (v) => editTerrain(app, (tt) => (tt.padMargin = v)) });
    general.push({
      kind: 'select',
      label: 'Surface detail',
      value: t.quality,
      options: [
        { value: 'low', label: 'Low (fast)' },
        { value: 'medium', label: 'Medium' },
        { value: 'high', label: 'High (smooth)' },
      ],
      set: (v) => editTerrain(app, (tt) => (tt.quality = v as Terrain['quality'])),
    });
    const contours: Field[] = [
      { kind: 'checkbox', label: 'Show contours', value: t.showContours, set: (v) => editTerrain(app, (tt) => (tt.showContours = v)) },
      { kind: 'length', label: 'Interval', value: t.contourInterval, min: 1, max: 100 * FT, set: (v) => editTerrain(app, (tt) => (tt.contourInterval = v)) },
      { kind: 'number', label: 'Primary every', value: t.primaryEvery, min: 1, max: 50, step: 1, unit: 'contours', set: (v) => editTerrain(app, (tt) => (tt.primaryEvery = Math.max(1, Math.round(v)))) },
      { kind: 'checkbox', label: 'Label primary contours', value: t.labelContours, set: (v) => editTerrain(app, (tt) => (tt.labelContours = v)) },
    ];
    const look: Field[] = [
      { kind: 'material', label: 'Surface', value: t.material, set: (v) => editTerrain(app, (tt, d) => ((tt.material = v ?? 'ground-grass'), delete d.materials['terrain:surface'])) },
      { kind: 'material', label: 'Skirt', value: t.skirtMaterial, set: (v) => editTerrain(app, (tt, d) => ((tt.skirtMaterial = v ?? 'dirt'), delete d.materials['terrain:skirt'])) },
      { kind: 'length', label: 'Skirt thickness', value: t.skirt, min: 1, max: 30 * FT, set: (v) => editTerrain(app, (tt) => (tt.skirt = v)) },
    ];
    const data: Field[] = [
      { kind: 'info', label: 'Elevation points', value: String(t.points.length) },
      { kind: 'info', label: 'Elevation lines', value: String(t.lines.length) },
      { kind: 'info', label: 'Modifiers', value: String(t.modifiers.length) },
      { kind: 'button', label: 'Fit perimeter to house', run: () => buildTerrain(app) },
    ];
    if (t.points.length + t.lines.length + t.modifiers.length)
      data.push({
        kind: 'button',
        label: 'Remove all elevation data',
        danger: true,
        run: () =>
          editTerrain(app, (tt) => {
            tt.points = [];
            tt.lines = [];
            tt.modifiers = [];
          }),
      });
    data.push({ kind: 'button', label: 'Delete terrain', danger: true, run: () => app.editor.deleteSelection() });
    return [
      { title: 'Terrain', order: 0, fields: general },
      { title: 'Contours', order: 1, fields: contours },
      { title: 'Materials', order: 2, fields: look },
      { title: 'Elevation data', order: 3, fields: data },
    ];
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
      title: l.closed ? 'Elevation Region' : 'Elevation Line',
      order: 0,
      fields: [
        { kind: 'length', label: 'Elevation', value: l.z, set: (v) => edit((x) => (x.z = v)) },
        { kind: 'checkbox', label: 'Closed (elevation region)', value: !!l.closed, set: (v) => edit((x) => (x.closed = v && x.pts.length >= 3 ? true : undefined)) },
        { kind: 'info', label: 'Length', value: formatLength(polylineLength(l.pts, !!l.closed)) },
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
    const m = findMod(app.store.data, ref.id);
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
      const auto = m.elevation === null || m.elevation === undefined;
      fields.push({ kind: 'checkbox', label: 'Level at the average terrain', value: auto, set: (v) => edit((x) => (x.elevation = v ? null : Math.round(siteElevationAt(app.store, x.c ?? labelAt(x.pts ?? [], true)) ?? 0))) });
      if (!auto) fields.push({ kind: 'length', label: 'Elevation', value: m.elevation!, set: (v) => edit((x) => (x.elevation = v)) });
    } else {
      fields.push({ kind: 'length', label: m.kind === 'valley' || m.kind === 'lowered' ? 'Depth' : 'Height', value: Math.abs(m.height), min: 1, set: (v) => edit((x) => (x.height = v)) });
    }
    if (m.c && m.r) fields.push({ kind: 'length', label: 'Radius', value: m.r, min: 6, set: (v) => edit((x) => (x.r = v)) });
    else fields.push({ kind: 'info', label: 'Area', value: formatArea(Math.abs(signedArea(m.pts ?? []))) });
    fields.push({ kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() });
    return { title: MOD_LABEL[m.kind], order: 0, fields };
  },
});
