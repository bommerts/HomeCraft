// CAD data plumbing: defaults (Default Settings > CAD), lookups, migration
// and normalization, and the temporary CAD points of Place Point / Input
// Point (kept for this session only, like Chief's temporary points).

import type { PlanData, PlanSettings } from '../../core/model';
import { registerMigration, registerNormalizer } from '../../core/registry';
import { dist, type Vec2 } from '../../core/geometry';
import { DEFAULT_CAD, type CadDefaults, type CadShape } from './types';

export const findShape = (d: PlanData, id: string): CadShape | undefined => d.cadShapes?.find((s) => s.id === id);
export const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

export function cadDefaultsOf(s: PlanSettings): CadDefaults {
  return { ...DEFAULT_CAD, ...(s.cadDefaults ?? {}) };
}

/** The layer a CAD shape draws on. */
export function shapeLayer(s: CadShape): string {
  return s.layer ?? (s.construction ? 'cad-construction' : 'cad');
}

registerMigration((d) => {
  if (!Array.isArray(d.cadShapes)) d.cadShapes = [];
});

registerNormalizer((d) => {
  if (!d.cadShapes?.length) return;
  const levels = new Set(d.levels.map((l) => l.id));
  d.cadShapes = d.cadShapes.filter((s) => {
    if (!levels.has(s.levelId)) return false;
    if (s.kind === 'circle') return (s.r ?? 0) > 0.05 && s.pts.length >= 1;
    if (s.kind === 'ellipse') return (s.rx ?? 0) > 0.05 && (s.ry ?? 0) > 0.05 && s.pts.length >= 1;
    if (s.kind === 'point') return s.pts.length >= 1;
    if (s.kind === 'arc') return s.pts.length === 3;
    return s.pts.length >= 2 && s.pts.some((p) => dist(p, s.pts[0]) > 0.05);
  });
});

// ---------------------------------------------------------------------------
// Temporary CAD points (CAD > Points > Place Point / Input Point)

export const tempPoints: { levelId: string; p: Vec2 }[] = [];

/** The Current Point: the last temporary point placed on the floor, else the origin. */
export function currentPoint(levelId: string): Vec2 | null {
  for (let i = tempPoints.length - 1; i >= 0; i--) if (tempPoints[i].levelId === levelId) return tempPoints[i].p;
  return null;
}
