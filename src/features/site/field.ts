// The terrain field for the current plan, cached across rebuilds: it is only
// recomputed when the terrain data, the buildings' footprints or the grade
// change. Also: the height of the ground at any plan point, which paths,
// fences and plants use to sit on the terrain.

import type { Vec2 } from '../../core/geometry';
import { pointInPolygon } from '../../core/geometry';
import type { PlanData, PlanStore } from '../../core/model';
import { gradeOf } from '../../core/shared';
import { siteLevelId, type Terrain } from './model';
import { autoPerimeter, bboxOf, computeField, type BBox, type TerrainField } from './terrain-math';

/** The rendered terrain sits this far below the field (like the core ground plane) so it never fights floors at grade. */
export const TERRAIN_DROP = 0.6;

const TARGET_CELLS = { low: 6000, medium: 16000, high: 36000 } as const;

/** Bounds of the buildings on the site level (footprints, else walls), or null. */
export function houseBounds(store: PlanStore): BBox | null {
  const level = siteLevelId(store.data);
  const fps = store.footprints(level);
  if (fps.length) return bboxOf(fps.flat());
  const walls = store.wallsOn(level);
  if (walls.length) return bboxOf(walls.flatMap((w) => [w.a, w.b]));
  return null;
}

/** The terrain perimeter: the drawn polygon, or the automatic one around the house. */
export function resolvedPerimeter(store: PlanStore, t: Terrain): Vec2[] {
  return t.perimeter.length >= 3 ? t.perimeter : autoPerimeter(houseBounds(store));
}

interface Cache {
  store: PlanStore;
  revision: number;
  key: string;
  field: TerrainField | null;
}
let cache: Cache | null = null;

/** The terrain field, or null when the plan has no terrain. */
export function terrainField(store: PlanStore): TerrainField | null {
  if (cache && cache.store === store && cache.revision === store.revision) return cache.field;
  const d = store.data;
  const t = d.terrain;
  let key = '';
  let field: TerrainField | null = null;
  if (t) {
    const level = siteLevelId(d);
    const footprints = store.footprints(level).map((fp) => fp.map((p) => ({ x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 })));
    const perimeter = resolvedPerimeter(store, t);
    const grade = gradeOf(d.settings);
    key = JSON.stringify([t, perimeter, footprints, grade]);
    if (cache && cache.store === store && cache.key === key) field = cache.field;
    else {
      field = computeField({
        perimeter,
        points: t.points,
        lines: t.lines,
        modifiers: t.modifiers,
        footprints,
        grade,
        pad: t.pad,
        padMargin: t.padMargin,
        padBlend: 8 * 12,
        datum: t.datum,
        targetCells: TARGET_CELLS[t.quality] ?? TARGET_CELLS.medium,
      });
    }
  }
  cache = { store, revision: store.revision, key, field };
  return field;
}

/** Height of the lowered ground plane around a terrain (the bottom of its skirt). */
export function groundBelowTerrain(d: PlanData, field: TerrainField): number {
  return field.minH - TERRAIN_DROP - (d.terrain?.skirt ?? 24) - 1;
}

/**
 * Absolute height of the ground at plan point p: the terrain surface inside
 * the perimeter, the lowered ground outside it, or finished grade when the
 * plan has no terrain.
 */
export function siteHeightAt(store: PlanStore, p: Vec2): number {
  const field = terrainField(store);
  if (!field) return gradeOf(store.data.settings) - TERRAIN_DROP;
  if (!pointInPolygon(p, field.perimeter)) return groundBelowTerrain(store.data, field);
  return field.heightAt(p.x, p.y) - TERRAIN_DROP;
}

/** A height function bound to one store (for many lookups during a build). */
export function heightSampler(store: PlanStore): (x: number, y: number) => number {
  const field = terrainField(store);
  if (!field) {
    const g = gradeOf(store.data.settings) - TERRAIN_DROP;
    return () => g;
  }
  const below = groundBelowTerrain(store.data, field);
  const per = field.perimeter;
  return (x, y) => (pointInPolygon({ x, y }, per) ? field.heightAt(x, y) - TERRAIN_DROP : below);
}

/** Site elevation (datum) at p, or null without terrain. */
export function siteElevationAt(store: PlanStore, p: Vec2): number | null {
  const field = terrainField(store);
  return field ? field.elevAt(p.x, p.y) : null;
}
