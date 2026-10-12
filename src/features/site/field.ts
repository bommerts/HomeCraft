// The terrain field for the current plan, cached across rebuilds: it is only
// recomputed when the terrain data, the buildings' footprints, the grade or
// the level paving change (or, with Auto Rebuild Terrain off, on Build
// Terrain). Also: the height of the ground at any plan point, which paths,
// fences and plants use to sit on the terrain.

import type { Vec2 } from '../../core/geometry';
import { closestOnSegment, pointInPolygon } from '../../core/geometry';
import type { PlanData, PlanStore } from '../../core/model';
import { gradeOf } from '../../core/shared';
import { pavedCentreline, pavedRing, splineOf } from './geom';
import { builtTerrain, siteLevelId, type Paved, type Terrain } from './model';
import { autoPerimeter, bboxOf, computeField, type BBox, type FieldAnchor, type FieldInput, type GradeBand, type TerrainField } from './terrain-math';

/** The rendered terrain sits this far below the field (like the core ground plane) so it never fights floors at grade. */
export const TERRAIN_DROP = 0.6;

/** Grid cells for each Triangle Count setting (each cell is two triangles). */
const TARGET_CELLS = { low: 6000, medium: 16000, high: 36000 } as const;

export function targetCells(t: Terrain): number {
  if (t.quality === 'custom') return Math.max(100, Math.min(62000, Math.round((t.triangles ?? 32000) / 2)));
  return TARGET_CELLS[t.quality as keyof typeof TARGET_CELLS] ?? TARGET_CELLS.medium;
}

/** Bounds of the buildings on the site level (footprints, else walls), or null. */
export function houseBounds(store: PlanStore): BBox | null {
  const level = siteLevelId(store.data);
  const fps = store.footprints(level);
  if (fps.length) return bboxOf(fps.flat());
  const walls = store.wallsOn(level);
  if (walls.length) return bboxOf(walls.flatMap((w) => [w.a, w.b]));
  return null;
}

/** Every point of the site objects (property lines, fences, paving, terrain walls). */
export function sitePoints(d: PlanData): Vec2[] {
  return [
    ...(d.propertyLines ?? []).flatMap((p) => p.pts),
    ...(d.fences ?? []).flatMap((f) => f.pts),
    ...(d.paved ?? []).flatMap((p) => (p.shape === 'line' ? widened(p) : p.pts)),
    ...(d.terrainWalls ?? []).flatMap((w) => w.pts),
  ];
}

/** A line paving's centreline pushed out by half its width (enough for bounds). */
function widened(p: Paved): Vec2[] {
  const h = p.width / 2;
  return p.pts.flatMap((q) => [
    { x: q.x - h, y: q.y - h },
    { x: q.x + h, y: q.y + h },
  ]);
}

/** Bounds of the site objects, or null. */
export function siteBounds(d: PlanData): BBox | null {
  const pts = sitePoints(d);
  return pts.length ? bboxOf(pts) : null;
}

/** The terrain perimeter: the drawn polygon, or the automatic one around the house and the site objects. */
export function resolvedPerimeter(store: PlanStore, t: Terrain): Vec2[] {
  return t.perimeter.length >= 3 ? t.perimeter : autoPerimeter(houseBounds(store), siteBounds(store.data));
}

/** Site objects with points outside an explicit perimeter (they sit level with its edge there). */
export function outsidePerimeter(d: PlanData, per: Vec2[]): number {
  let n = 0;
  const lists: { pts: Vec2[] }[][] = [d.propertyLines ?? [], d.fences ?? [], d.paved ?? [], d.terrainWalls ?? []];
  for (const list of lists) for (const o of list) if (o.pts.some((p) => !pointInPolygon(p, per))) n += 1;
  return n;
}

/** Straight driveways and sidewalks are level across their width: the terrain is graded to them. */
export function gradeBands(d: PlanData): GradeBand[] {
  return (d.paved ?? [])
    .filter((p) => p.shape === 'line' && (p.kind === 'driveway' || p.kind === 'sidewalk') && p.pts.length >= 2)
    .map((p) => ({ id: p.id, line: pavedCentreline(p), width: p.width + (p.curb ? 0 : 6), margin: Math.max(18, Math.min(60, p.width * 0.3)) }));
}

/** Absolute height the anchor sits at, and the anchor (Chief: Absolute Elevation). */
function anchorOf(d: PlanData, t: Terrain): { anchor: FieldAnchor; grade: number } {
  const grade = gradeOf(d.settings);
  switch (t.elevationMode) {
    case 'reference':
      return { anchor: t.refPoint ? { kind: 'point', p: t.refPoint } : { kind: 'auto' }, grade: t.surfaceAt ?? grade };
    case 'contour0':
      return { anchor: { kind: 'elevation', z: 0 }, grade: t.surfaceAt ?? grade };
    case 'pad':
      return { anchor: t.datum === null ? { kind: 'auto' } : { kind: 'elevation', z: t.datum }, grade };
    default:
      return { anchor: { kind: 'auto' }, grade };
  }
}

/** The input the field is computed from (also its cache key). */
export function fieldInput(store: PlanStore, t: Terrain): FieldInput {
  const d = store.data;
  const level = siteLevelId(d);
  const footprints = store.footprints(level).map((fp) => fp.map((p) => ({ x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 })));
  const { anchor, grade } = anchorOf(d, t);
  return {
    perimeter: resolvedPerimeter(store, t),
    points: t.points,
    lines: t.lines.map((l) => ({ pts: l.spline ? splineOf(l.pts, !!l.closed) : l.pts, z: l.z, closed: l.closed })),
    modifiers: [
      ...t.modifiers.map((m) => (m.spline && m.pts && m.pts.length >= 3 ? { ...m, pts: splineOf(m.pts, true) } : m)),
      // Ponds sit in a basin cut into the terrain.
      ...(d.paved ?? []).filter((p) => p.kind === 'pond' && p.shape === 'area' && p.pts.length >= 3).map((p) => ({ kind: 'hole' as const, height: 0, pts: pavedRing(p) })),
    ],
    footprints,
    grade,
    pad: t.pad,
    padMargin: t.padMargin,
    padBlend: 8 * 12,
    datum: null,
    anchor,
    targetCells: targetCells(t),
    smoothing: t.smoothing ?? 'high',
    clipBuilding: t.clipBuilding !== false,
    breaks: [...(t.breaks ?? []).map((b) => b.pts), ...(d.terrainWalls ?? []).filter((w) => w.kind === 'retaining').map((w) => w.pts)],
    bands: gradeBands(d),
  };
}

interface Cache {
  store: PlanStore;
  revision: number;
  key: string;
  field: TerrainField | null;
}
let cache: Cache | null = null;
/** With Auto Rebuild Terrain off, the field as last built. */
let frozen: { store: PlanStore; field: TerrainField; key: string } | null = null;

/** The terrain field, or null when the plan has no terrain or it was cleared. */
export function terrainField(store: PlanStore): TerrainField | null {
  if (cache && cache.store === store && cache.revision === store.revision) return cache.field;
  const t = builtTerrain(store.data);
  let key = '';
  let field: TerrainField | null = null;
  if (t) {
    if (t.autoRebuild === false && frozen && frozen.store === store) {
      field = frozen.field;
      key = frozen.key;
    } else {
      const input = fieldInput(store, t);
      key = JSON.stringify(input);
      field = cache && cache.store === store && cache.key === key && cache.field ? cache.field : computeField(input);
      if (t.autoRebuild === false) frozen = { store, field, key };
    }
  }
  if (!t || t.autoRebuild !== false) frozen = null;
  cache = { store, revision: store.revision, key, field };
  return field;
}

/** With Auto Rebuild Terrain off: has the terrain changed since it was last built? */
export function terrainOutOfDate(store: PlanStore): boolean {
  const t = builtTerrain(store.data);
  if (!t || t.autoRebuild !== false || !frozen || frozen.store !== store) return false;
  return JSON.stringify(fieldInput(store, t)) !== frozen.key;
}

/** Build Terrain: forget the frozen field so the next lookup computes the current one. */
export function rebuildTerrainField(): void {
  frozen = null;
  cache = null;
}

/** Height of the lowered ground plane around a terrain (the bottom of its skirt). */
export function groundBelowTerrain(d: PlanData, field: TerrainField): number {
  return field.minH - TERRAIN_DROP - (d.terrain?.skirt ?? 24) - 1;
}

/** The closest point on a ring, nudged a little inside it. */
function nearestOnRing(ring: Vec2[], p: Vec2): Vec2 {
  let best = { d: Infinity, point: ring[0] };
  for (let i = 0; i < ring.length; i++) {
    const c = closestOnSegment(p, ring[i], ring[(i + 1) % ring.length]);
    if (c.d < best.d) best = { d: c.d, point: c.point };
  }
  const q = best.point;
  // Step 0.5" back toward the inside so the lookup lands on the surface.
  const dx = q.x - p.x;
  const dy = q.y - p.y;
  const L = Math.hypot(dx, dy) || 1;
  return { x: q.x + (dx / L) * 0.5, y: q.y + (dy / L) * 0.5 };
}

/**
 * A height function bound to one store (for many lookups during a build):
 * the terrain surface inside the perimeter, the height at the nearest point
 * of the perimeter outside it (so fences and paving that run past the
 * terrain stay level with its edge), or finished grade without a terrain.
 */
export function heightSampler(store: PlanStore): (x: number, y: number) => number {
  const field = terrainField(store);
  if (!field) {
    const g = gradeOf(store.data.settings) - TERRAIN_DROP;
    return () => g;
  }
  const per = field.perimeter;
  return (x, y) => {
    const p = pointInPolygon({ x, y }, per) ? { x, y } : nearestOnRing(per, { x, y });
    return field.heightAt(p.x, p.y) - TERRAIN_DROP;
  };
}

/** Absolute height of the ground at plan point p (see heightSampler). */
export function siteHeightAt(store: PlanStore, p: Vec2): number {
  return heightSampler(store)(p.x, p.y);
}

/** Site elevation (datum) at p, or null without a (built) terrain. */
export function siteElevationAt(store: PlanStore, p: Vec2): number | null {
  const field = terrainField(store);
  return field ? field.elevAt(p.x, p.y) : null;
}
