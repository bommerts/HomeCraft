// Roads, driveways, sidewalks and terrain features [M p.1316, p.1348]:
// straight and spline driveways and sidewalks drawn as a centreline with a
// width (flat across their width, the terrain cut and filled to meet them),
// polyline driveways, garden paths, and terrain features (polyline, round
// and kidney-shaped features, garden beds, ponds, grass regions, stepping
// stones) drawn as areas that follow the terrain.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder, Hatch } from '../../core/drawing';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerBuilder3D, registerDrawer, registerProps, registerTool, type Build3DContext, type Field, type PropSection } from '../../core/registry';
import { formatArea, formatLength, isMetric } from '../../core/units';
import { COLORS, ICONS, editItem, isSiteLevel, polyTool, registerPolyEntity, segmentDimensions, shapeTool, type ShapeKind } from './common';
import { heightSampler, TERRAIN_DROP, terrainField } from './field';
import { offsetPolyline, pavedCentreline, pavedRing, polylineLength, ribbonPolygon, signedArea } from './geom';
import { FT, MM, PAVED_KINDS, PAVING_MATERIALS, siteDefaults, siteLevelId, type Paved, type PavedKind, type SiteDefaults } from './model';
import { meshRegion, ringSamples, ringWall } from './region-mesh';
import { bboxOf, nearestOnLine, profileAt, type GridSpec } from './terrain-math';
import { warnIfOutside } from './terrain';

const list = (d: { paved?: Paved[] }): Paved[] | undefined => d.paved;

const CURB_WIDTH = 6;

/** The paved outline: the (smoothed) polygon, or the band around the centreline. */
export function pavedPolygon(p: Paved): Vec2[] {
  if (p.shape === 'area') return pavedRing(p);
  return p.pts.length >= 2 ? ribbonPolygon(pavedCentreline(p), p.width) : [];
}

export function pavedArea(p: Paved): number {
  const poly = pavedPolygon(p);
  return poly.length >= 3 ? Math.abs(signedArea(poly)) : 0;
}

/** The material a paving shows: its painted surface, else its own material. */
export function pavedMaterial(d: PlanData, p: Paved): string {
  return d.materials[`${p.id}:surface`] ?? p.material;
}

/** "Straight Driveway", "Round Garden Bed"... */
export function pavedTitle(p: Paved): string {
  if (p.label) return p.label;
  const base = PAVED_KINDS[p.kind]?.label ?? 'Paving';
  if (p.kind === 'driveway' || p.kind === 'sidewalk') return p.shape === 'area' ? `Polyline ${base}` : p.spline ? `Spline ${base}` : `Straight ${base}`;
  return base;
}

registerPolyEntity<Paved>({
  type: 'paved',
  prefix: 'pv',
  list,
  ensureList: (d) => (d.paved ??= []),
  title: (_app, p) => pavedTitle(p),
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
  dirt: { fill: '#d6c2a6', hatch: { spacing: 6, angle: 30, color: 'rgba(110,80,50,0.2)' } },
  sand: { fill: '#efe3c3', hatch: { spacing: 4, angle: 75, color: 'rgba(150,120,70,0.18)' } },
  'ground-grass': { fill: '#cfe0b8', hatch: { spacing: 6, angle: 90, color: 'rgba(70,120,50,0.25)' } },
  water: { fill: '#bcd9ea', hatch: { spacing: 7, angle: 0, color: 'rgba(40,110,160,0.25)' } },
};

function drawPaved(d: DrawingBuilder, p: Paved, material: string): void {
  const poly = pavedPolygon(p);
  if (poly.length < 3) return;
  const style = PAVE_STYLE[material] ?? { fill: '#e4e1da' };
  const stroke = p.kind === 'pond' ? { color: '#3f7ea6', width: 1.2 } : p.kind === 'garden-bed' ? { color: '#7a5a3a', width: 1 } : { color: COLORS.paveStroke, width: 1 };
  d.polygon(poly, { fill: style.fill, hatch: style.hatch, stroke });
  if (p.curb && p.shape === 'line') {
    const line = pavedCentreline(p);
    for (const side of [1, -1]) d.poly(offsetPolyline(line, side * (p.width / 2 - CURB_WIDTH)), { stroke: { color: COLORS.paveStroke, width: 0.6 } });
  }
}

registerDrawer({
  id: 'paved',
  order: 5,
  draw(app, d, level, opts) {
    if (opts.ghost || !isSiteLevel(app, level.id)) return;
    const plan = app.store.data;
    for (const p of plan.paved ?? []) {
      d.with({ layer: 'site', ref: { type: 'paved', id: p.id }, pick: 1 }, () => drawPaved(d, p, pavedMaterial(plan, p)));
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

function cellFor(poly: Vec2[]): number {
  const b = bboxOf(poly);
  return Math.max(12, Math.min(36, Math.sqrt(((b.maxX - b.minX) * (b.maxY - b.minY)) / 4000)));
}

function meshOf(positions: number[], indices?: number[]): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  if (indices) g.setIndex(indices);
  g.computeVertexNormals();
  return g;
}

/** A slab with its top at top(x, y) and sides down by `depth`, cut to `clip` when given. Returns its meshes. */
export function drapedSlab(poly: Vec2[], top: (x: number, y: number) => number, depth: number, material: THREE.Material, clip?: Vec2[]): THREE.Mesh[] {
  const out: THREE.Mesh[] = [];
  if (poly.length < 3) return out;
  const spec = slabGrid(poly, cellFor(poly));
  const rm = meshRegion(poly, [], spec, top, undefined, clip);
  if (rm.indices.length) out.push(new THREE.Mesh(meshOf(rm.positions, rm.indices), material));
  const keep = clip ? (m: Vec2): boolean => pointInPolygon(m, clip) : undefined;
  const sides = ringWall(ringSamples(poly, spec), (p) => top(p.x, p.y), (p) => top(p.x, p.y) - depth, (p) => pointInPolygon(p, poly), keep);
  if (sides.length) out.push(new THREE.Mesh(meshOf(sides), material));
  return out;
}

registerBuilder3D({
  id: 'site-paved',
  order: 61,
  build(ctx) {
    const items = ctx.plan.paved;
    if (!items?.length) return;
    const H = heightSampler(ctx.store);
    const field = terrainField(ctx.store);
    const levelId = siteLevelId(ctx.plan);
    for (const p of items) {
      const poly = pavedPolygon(p);
      if (poly.length < 3) continue;
      const ref = { type: 'paved', id: p.id };
      const surface = `${p.id}:surface`;
      const kind = PAVED_KINDS[p.kind] ?? PAVED_KINDS.patio;
      const raise = p.raise ?? kind.raise;
      if (p.kind === 'pond') {
        buildPond(ctx, p, poly, H, ref, levelId);
        continue;
      }
      // Straight and spline driveways and sidewalks are level across their width (Chief [M p.1349]).
      const band = p.shape === 'line' ? field?.bands.get(p.id) : undefined;
      let top: (x: number, y: number) => number;
      if (band && field) {
        const line = pavedCentreline(p);
        top = (x, y) => field.grade + (profileAt(band, nearestOnLine(line, { x, y }).s) - field.datum) - TERRAIN_DROP + raise;
      } else top = (x, y) => H(x, y) + raise;
      // Chief draws terrain objects only inside the Terrain Perimeter [M p.1316, p.1351].
      const clip = field?.perimeter;
      for (const m of drapedSlab(poly, top, p.thickness + Math.max(0, raise), ctx.mat(surface, p.material), clip)) ctx.add(m, { layer: 'site', ref, levelId, surface });
      if (p.curb && p.shape === 'line') {
        const ch = p.curbHeight ?? 6;
        const curbKey = `${p.id}:curb`;
        const line = pavedCentreline(p);
        for (const side of [1, -1]) {
          const edge = offsetPolyline(line, side * (p.width / 2 - CURB_WIDTH / 2));
          const strip = ribbonPolygon(edge, CURB_WIDTH);
          for (const m of drapedSlab(strip, (x, y) => top(x, y) + ch, ch + p.thickness, ctx.mat(curbKey, 'concrete'), clip)) ctx.add(m, { layer: 'site', ref, levelId, surface: curbKey });
        }
      }
      ctx.addWalkSurface({ contains: (q) => pointInPolygon(q, poly) && (!clip || pointInPolygon(q, clip)), heightAt: (q) => top(q.x, q.y) });
    }
  },
});

type BuildCtx = Build3DContext;

/** A pond: still water a little below the lowest point of its rim, in a basin cut into the terrain. */
function buildPond(ctx: BuildCtx, p: Paved, poly: Vec2[], H: (x: number, y: number) => number, ref: { type: string; id: string }, levelId: string): void {
  const spec = slabGrid(poly, cellFor(poly));
  const rim = ringSamples(poly, spec, 12);
  let low = Infinity;
  for (const q of rim) low = Math.min(low, H(q.x, q.y));
  const water = low - 4;
  const bottom = water - Math.max(6, Math.abs(p.raise ?? PAVED_KINDS.pond.raise));
  const surface = `${p.id}:surface`;
  const waterMesh = meshRegion(poly, [], spec, () => water);
  const bank = `${p.id}:bank`;
  if (waterMesh.indices.length) {
    ctx.add(new THREE.Mesh(meshOf(waterMesh.positions, waterMesh.indices), ctx.mat(surface, p.material)), { layer: 'site', ref, levelId, surface, shadows: false });
    const bedPos = waterMesh.positions.slice();
    for (let k = 1; k < bedPos.length; k += 3) bedPos[k] = bottom;
    ctx.add(new THREE.Mesh(meshOf(bedPos, waterMesh.indices), ctx.mat(bank, 'dirt')), { layer: 'site', ref, levelId, surface: bank });
  }
  // Banks face into the pond.
  const walls = ringWall(rim, (q) => H(q.x, q.y), () => bottom, (q) => !pointInPolygon(q, poly));
  if (walls.length) ctx.add(new THREE.Mesh(meshOf(walls), ctx.mat(bank, 'dirt')), { layer: 'site', ref, levelId, surface: bank });
}

// ---------------------------------------------------------------------------
// Tools

/** Tool settings for kinds without plan defaults (session only). */
const toolMaterial: Partial<Record<PavedKind, string>> = {};

const DEFAULT_KEYS: Partial<Record<PavedKind, { width: keyof SiteDefaults; material?: keyof SiteDefaults; thickness?: keyof SiteDefaults; curb?: keyof SiteDefaults }>> = {
  driveway: { width: 'drivewayWidth', material: 'drivewayMaterial', thickness: 'drivewayThickness', curb: 'drivewayCurb' },
  sidewalk: { width: 'sidewalkWidth', material: 'sidewalkMaterial', thickness: 'sidewalkThickness' },
  path: { width: 'pathWidth' },
};

/** New paving of a kind: width, material, thickness and curbs from the defaults. */
export function newPavedSettings(d: PlanData, kind: PavedKind): { width: number; material: string; thickness: number; curb: boolean } {
  const s = siteDefaults(d);
  const keys = DEFAULT_KEYS[kind];
  const k = PAVED_KINDS[kind];
  return {
    width: keys ? (s[keys.width] as number) : s.pathWidth,
    material: keys?.material ? (s[keys.material] as string) : (toolMaterial[kind] ?? k.material),
    thickness: keys?.thickness ? (s[keys.thickness] as number) : kind === 'path' ? s.pavingThickness : k.thickness,
    curb: keys?.curb ? !!s[keys.curb] : false,
  };
}

function setDefault(app: App, key: keyof SiteDefaults, v: unknown): void {
  app.store.commit((d) => {
    d.settings.site = { ...(d.settings.site ?? {}), [key]: v };
  });
}

function newPavedFields(app: App, kind: PavedKind, line: boolean): PropSection[] {
  const s = newPavedSettings(app.store.data, kind);
  const keys = DEFAULT_KEYS[kind];
  const fields: Field[] = [];
  if (line && keys) fields.push({ kind: 'length', label: 'Width', value: s.width, min: 6, set: (v) => setDefault(app, keys.width, v) });
  fields.push({
    kind: 'select',
    label: 'Material',
    value: s.material,
    options: PAVING_MATERIALS.map((m) => ({ value: m.id, label: m.label })),
    set: (v) => {
      if (keys?.material) setDefault(app, keys.material, v);
      else toolMaterial[kind] = v;
      app.ui.refreshPanels();
    },
  });
  return [{ title: `New ${PAVED_KINDS[kind].label.toLowerCase()}s`, fields }];
}

const near = (a: Vec2, b: Vec2): boolean => Math.hypot(a.x - b.x, a.y - b.y) < 1;

/** Chief: straight driveway and sidewalk sections drawn end to end join into one. Returns the joined item's id, or null. */
export function joinSection(list: Paved[], item: Paved): string | null {
  for (const o of list) {
    if (o.kind !== item.kind || o.shape !== 'line' || o.spline || item.spline || Math.abs(o.width - item.width) > 0.5 || o.material !== item.material || !!o.curb !== !!item.curb) continue;
    const a = o.pts[0];
    const b = o.pts[o.pts.length - 1];
    const s = item.pts[0];
    const e = item.pts[item.pts.length - 1];
    if (near(b, s)) o.pts.push(...item.pts.slice(1));
    else if (near(a, e)) o.pts.unshift(...item.pts.slice(0, -1));
    else if (near(b, e)) o.pts.push(...item.pts.slice(0, -1).reverse());
    else if (near(a, s)) o.pts.unshift(...item.pts.slice(1).reverse());
    else continue;
    return o.id;
  }
  return null;
}

function createPaved(app: App, item: Paved, material: string, join: boolean): void {
  app.store.commit((d) => {
    const l = (d.paved ??= []);
    if (join && joinSection(l, item)) return;
    l.push(item);
    // The chosen material is the paving's painted surface, so the Materials panel shows it by name.
    if (material !== item.material) d.materials[`${item.id}:surface`] = material;
  });
  warnIfOutside(app, pavedPolygon(item), PAVED_KINDS[item.kind].label.toLowerCase(), true);
}

/** Centreline tools: straight (click-and-drag sections that join) or spline driveways and sidewalks, garden paths. */
function lineTool(id: string, label: string, kind: PavedKind, icon: string, order: number, spline: boolean): void {
  const straight = !spline && kind !== 'path';
  registerTool(
    polyTool({
      id,
      label,
      menu: 'Site/Paths',
      order,
      icon,
      close: 'never',
      noun: `${label.toLowerCase()} centreline`,
      dragFinishes: straight,
      startHint: straight ? `Click and drag a ${label.toLowerCase()} section (sections drawn end to end join), or click its points.` : undefined,
      preview(app, d, pts) {
        const s = newPavedSettings(app.store.data, kind);
        const style = PAVE_STYLE[s.material];
        const line = spline ? pavedCentreline({ pts, spline: true }) : pts;
        const poly = line.length >= 2 ? ribbonPolygon(line, s.width) : [];
        if (poly.length >= 3) d.polygon(poly, { fill: style?.fill ?? '#e4e1da', stroke: { color: COLORS.paveStroke, width: 1, dash: [5, 3] } });
      },
      finish(app, pts) {
        const s = newPavedSettings(app.store.data, kind);
        const def = PAVED_KINDS[kind];
        const item: Paved = {
          id: newId('pv'),
          kind,
          shape: 'line',
          pts: pts.map((p) => ({ ...p })),
          width: s.width,
          material: kind === 'path' ? s.material : def.material,
          thickness: s.thickness,
        };
        if (spline) item.spline = true;
        if (s.curb) item.curb = true;
        createPaved(app, item, s.material, straight);
      },
      idleProps: (app) => newPavedFields(app, kind, true),
    }),
  );
}

/** Area tools: polyline, round and kidney-shaped features and polyline driveways. */
function areaTool(id: string, label: string, kind: PavedKind, shape: ShapeKind, icon: string, order: number, clickSize: number): void {
  const metric = isMetric();
  registerTool(
    shapeTool({
      id,
      label,
      menu: 'Site/Paths',
      order,
      icon,
      shape,
      noun: PAVED_KINDS[kind].label.toLowerCase(),
      clickSize,
      clickArea: shape === 'round' ? (metric ? 13.6 / 0.00064516 : 150 * 144) : shape === 'kidney' ? (metric ? 6 / 0.00064516 : 67 * 144) : undefined,
      finish(app, pts, spline) {
        const s = newPavedSettings(app.store.data, kind);
        const def = PAVED_KINDS[kind];
        const item: Paved = { id: newId('pv'), kind, shape: 'area', pts, width: s.width, material: def.material, thickness: s.thickness };
        if (spline) item.spline = true;
        createPaved(app, item, s.material, false);
      },
      idleProps: (app) => newPavedFields(app, kind, false),
    }),
  );
}

const TEN_FT = isMetric() ? 4000 * MM : 10 * FT;

lineTool('site-driveway', 'Straight Driveway', 'driveway', ICONS.driveway, 30, false);
lineTool('site-driveway-spline', 'Spline Driveway', 'driveway', ICONS.drivewaySpline, 30.1, true);
areaTool('site-driveway-polyline', 'Polyline Driveway', 'driveway', 'rect', ICONS.drivewayPoly, 30.2, 12 * FT);
lineTool('site-sidewalk', 'Straight Sidewalk', 'sidewalk', ICONS.sidewalk, 31, false);
lineTool('site-sidewalk-spline', 'Spline Sidewalk', 'sidewalk', ICONS.drivewaySpline, 31.1, true);
areaTool('site-sidewalk-polyline', 'Polyline Sidewalk', 'sidewalk', 'rect', ICONS.sidewalk, 31.2, 4 * FT);
lineTool('site-path', 'Garden Path', 'path', ICONS.path, 32, false);
areaTool('site-patio', 'Polyline Feature', 'patio', 'rect', ICONS.paved, 33, TEN_FT);
areaTool('site-feature-round', 'Round Feature', 'patio', 'round', ICONS.roundFeature, 33.1, TEN_FT);
areaTool('site-feature-kidney', 'Kidney Shaped Feature', 'patio', 'kidney', ICONS.kidney, 33.2, TEN_FT);
areaTool('site-garden-bed', 'Polyline Garden Bed', 'garden-bed', 'rect', ICONS.gardenBed, 34, TEN_FT);
areaTool('site-garden-bed-round', 'Round Garden Bed', 'garden-bed', 'round', ICONS.gardenBed, 34.1, TEN_FT);
areaTool('site-garden-bed-kidney', 'Kidney Shaped Garden Bed', 'garden-bed', 'kidney', ICONS.gardenBed, 34.2, TEN_FT);
areaTool('site-grass', 'Polyline Grass Region', 'grass', 'rect', ICONS.grass, 35, TEN_FT);
areaTool('site-grass-round', 'Round Grass Region', 'grass', 'round', ICONS.grass, 35.1, TEN_FT);
areaTool('site-pond', 'Polyline Pond', 'pond', 'rect', ICONS.pond, 36, TEN_FT);
areaTool('site-pond-round', 'Round Pond', 'pond', 'round', ICONS.pond, 36.1, TEN_FT);
areaTool('site-pond-kidney', 'Kidney Shaped Pond', 'pond', 'kidney', ICONS.pond, 36.2, TEN_FT);
areaTool('site-stepping', 'Polyline Stepping Stone', 'stepping', 'rect', ICONS.stepping, 37, 2 * FT);
areaTool('site-stepping-round', 'Round Stepping Stone', 'stepping', 'round', ICONS.stepping, 37.1, 2 * FT);

// ---------------------------------------------------------------------------
// Properties

const FEATURE_KINDS: PavedKind[] = ['patio', 'garden-bed', 'pond', 'grass', 'stepping'];

registerProps({
  id: 'paved',
  type: 'paved',
  order: 0,
  sections(app, ref) {
    const p = app.store.data.paved?.find((x) => x.id === ref.id);
    if (!p) return null;
    const edit = (fn: (x: Paved, d: PlanData) => void): void => editItem(app, list, ref.id, fn);
    const def = PAVED_KINDS[p.kind];
    const kinds: PavedKind[] = def.feature ? FEATURE_KINDS : p.shape === 'line' ? ['driveway', 'sidewalk', 'path'] : ['driveway', 'sidewalk', ...FEATURE_KINDS];
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Type',
        value: p.kind,
        options: kinds.map((k) => ({ value: k, label: PAVED_KINDS[k].label })),
        set: (v) =>
          edit((x) => {
            x.kind = v as PavedKind;
            x.raise = undefined;
          }),
      },
    ];
    // The surface material is chosen on the Materials panel (one control, Chief's); General only names it.
    const mat = pavedMaterial(app.store.data, p);
    fields.push({ kind: 'info', label: 'Material', value: PAVING_MATERIALS.find((m) => m.id === mat)?.label ?? mat });
    if (p.shape === 'line') fields.push({ kind: 'length', label: 'Width', value: p.width, min: 6, max: 100 * 12, set: (v) => edit((x) => (x.width = v)) });
    fields.push({ kind: 'length', label: 'Thickness', value: p.thickness, min: 0.5, max: 24, set: (v) => edit((x) => (x.thickness = v)) });
    if (def.feature) {
      const raise = p.raise ?? def.raise;
      fields.push({
        kind: 'length',
        label: p.kind === 'pond' ? 'Depth' : 'Height above terrain',
        value: p.kind === 'pond' ? Math.abs(raise) : raise,
        min: p.kind === 'pond' ? 6 : 0,
        max: 120,
        set: (v) => edit((x) => (x.raise = x.kind === 'pond' ? -Math.abs(v) : v)),
      });
    }
    if (p.shape === 'area' || p.shape === 'line')
      fields.push({ kind: 'checkbox', label: p.shape === 'area' ? 'Spline (smooth outline)' : 'Spline (smooth centreline)', value: !!p.spline, set: (v) => edit((x) => (x.spline = v || undefined)) });
    if (p.shape === 'line' && p.kind !== 'path') {
      fields.push({ kind: 'checkbox', label: 'Curbs', value: !!p.curb, set: (v) => edit((x) => (x.curb = v || undefined)) });
      if (p.curb) fields.push({ kind: 'length', label: 'Curb height', value: p.curbHeight ?? 6, min: 1, max: 24, set: (v) => edit((x) => (x.curbHeight = v)) });
    }
    fields.push(
      { kind: 'text', label: 'Label', value: p.label ?? '', set: (v) => edit((x) => (x.label = v.trim() || undefined)) },
      { kind: 'info', label: 'Area', value: formatArea(pavedArea(p)) },
    );
    if (p.shape === 'line') fields.push({ kind: 'info', label: 'Length', value: formatLength(polylineLength(pavedCentreline(p))) });
    if (p.shape === 'line' && (p.kind === 'driveway' || p.kind === 'sidewalk')) fields.push({ kind: 'info', label: 'Across its width', value: 'Level (the terrain is cut and filled to meet it)' });
    fields.push({ kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() });
    return { title: pavedTitle(p), order: 0, fields };
  },
});
