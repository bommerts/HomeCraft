// Site data: the terrain (perimeter, elevation data, modifiers, settings),
// property lines, paved areas (driveways, sidewalks, paths) and fences.
// Everything is saved in the plan and undoable. Site objects belong to the
// first 'floor' level's plan view and show in 3D whatever level is current.

import type { Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import { registerMigration, registerNormalizer } from '../../core/registry';
import { cleanPoints } from './geom';
import type { ModifierKind } from './terrain-math';

export interface ElevationPoint {
  id: string;
  p: Vec2;
  /** Elevation in the site datum (e.g. 100'-0"). */
  z: number;
}

export interface ElevationLine {
  id: string;
  pts: Vec2[];
  z: number;
  /** A closed elevation line is an elevation region. */
  closed?: boolean;
}

export interface TerrainModifier {
  id: string;
  kind: ModifierKind;
  /** A closed polygon... */
  pts?: Vec2[];
  /** ...or a circle. */
  c?: Vec2;
  r?: number;
  /** Rise of hills/raised regions, depth of valleys/lowered regions (positive). */
  height: number;
  /** Flat regions: level elevation (datum); null = the average terrain inside. */
  elevation?: number | null;
}

export type TerrainQuality = 'low' | 'medium' | 'high';

export interface Terrain {
  /** Closed polygon; empty = automatic (the buildings plus a 25' yard, at least 100' x 50'). */
  perimeter: Vec2[];
  points: ElevationPoint[];
  lines: ElevationLine[];
  modifiers: TerrainModifier[];
  /** Flatten a building pad at grade under and around the buildings. */
  pad: boolean;
  /** Flat margin around the buildings (Chief: footprint + 5'). */
  padMargin: number;
  /** The elevation (datum) that sits at finished grade; null = automatic (average along the footprint). */
  datum: number | null;
  contourInterval: number;
  /** Every Nth contour is a primary (heavier, labelled) contour. */
  primaryEvery: number;
  showContours: boolean;
  labelContours: boolean;
  material: string;
  skirtMaterial: string;
  /** Skirt thickness below the lowest point. */
  skirt: number;
  quality: TerrainQuality;
}

export type PavedKind = 'driveway' | 'sidewalk' | 'path' | 'patio';

export interface Paved {
  id: string;
  kind: PavedKind;
  /** 'line': a centreline with a width; 'area': a closed polygon. */
  shape: 'line' | 'area';
  pts: Vec2[];
  width: number;
  material: string;
  thickness: number;
  curb?: boolean;
  curbHeight?: number;
  label?: string;
}

export type FenceStyle = 'picket' | 'privacy' | 'split-rail' | 'chain-link' | 'wrought-iron' | 'horizontal';

export interface FenceGate {
  /** Distance along the fence to the gate's centre. */
  s: number;
  width: number;
}

export interface Fence {
  id: string;
  pts: Vec2[];
  closed?: boolean;
  style: FenceStyle;
  height: number;
  postSpacing: number;
  gates?: FenceGate[];
}

export interface PropertyLine {
  id: string;
  pts: Vec2[];
  closed: boolean;
  /** Setback line offset inside the parcel (0 / absent = none). */
  setback?: number;
  label?: string;
  /** Label each leg with its bearing and distance. Default true. */
  showBearings?: boolean;
}

export interface SiteDefaults {
  drivewayWidth: number;
  sidewalkWidth: number;
  pathWidth: number;
  pavingThickness: number;
  fenceStyle: FenceStyle;
  postSpacing: number;
}

declare module '../../core/model' {
  interface PlanData {
    terrain?: Terrain;
    propertyLines?: PropertyLine[];
    paved?: Paved[];
    fences?: Fence[];
  }
  interface PlanSettings {
    /** Defaults for new site objects (Default Settings > Site). */
    site?: Partial<SiteDefaults>;
  }
}

export const FT = 12;

export const SITE_DEFAULTS: SiteDefaults = {
  drivewayWidth: 12 * FT,
  sidewalkWidth: 4 * FT,
  pathWidth: 3 * FT,
  pavingThickness: 4,
  fenceStyle: 'privacy',
  postSpacing: 8 * FT,
};

export function siteDefaults(d: PlanData): SiteDefaults {
  return { ...SITE_DEFAULTS, ...(d.settings.site ?? {}) };
}

export const FENCE_STYLES: Record<FenceStyle, { label: string; height: number }> = {
  picket: { label: 'Picket', height: 42 },
  privacy: { label: 'Privacy Board', height: 72 },
  'split-rail': { label: 'Split Rail', height: 48 },
  'chain-link': { label: 'Chain Link', height: 48 },
  'wrought-iron': { label: 'Wrought Iron', height: 48 },
  horizontal: { label: 'Horizontal Slat', height: 72 },
};

export const PAVING_MATERIALS: { id: string; label: string }[] = [
  { id: 'concrete', label: 'Concrete' },
  { id: 'concrete-broom', label: 'Concrete, broom finish' },
  { id: 'concrete-stamped', label: 'Concrete, stamped' },
  { id: 'asphalt', label: 'Asphalt' },
  { id: 'pavers-brick', label: 'Brick pavers' },
  { id: 'pavers-gray', label: 'Concrete pavers' },
  { id: 'gravel', label: 'Gravel' },
  { id: 'flagstone', label: 'Flagstone' },
  { id: 'mulch', label: 'Mulch' },
];

export const PAVED_KINDS: Record<PavedKind, { label: string; material: string }> = {
  driveway: { label: 'Driveway', material: 'concrete' },
  sidewalk: { label: 'Sidewalk', material: 'concrete-broom' },
  path: { label: 'Garden Path', material: 'flagstone' },
  patio: { label: 'Paved Area', material: 'pavers-gray' },
};

/** A new terrain with Chief Architect's defaults and an automatic perimeter. */
export function newTerrain(): Terrain {
  return {
    perimeter: [],
    points: [],
    lines: [],
    modifiers: [],
    pad: true,
    padMargin: 5 * FT,
    datum: null,
    contourInterval: 12,
    primaryEvery: 5,
    showContours: true,
    labelContours: true,
    material: 'ground-grass',
    skirtMaterial: 'dirt',
    skirt: 24,
    quality: 'medium',
  };
}

/** The first 'floor' level: site objects live on its plan view. */
export function siteLevelId(d: PlanData): string {
  return (d.levels.find((l) => l.kind === 'floor') ?? d.levels[0]).id;
}

// ---------------------------------------------------------------------------
// Loading and consistency

const num = (x: unknown, fallback: number): number => {
  const n = Number(x);
  return Number.isFinite(n) ? n : fallback;
};

function pts(x: unknown): Vec2[] {
  if (!Array.isArray(x)) return [];
  return x.filter((p) => p && typeof p === 'object').map((p) => ({ x: num((p as Vec2).x, 0), y: num((p as Vec2).y, 0) }));
}

const arr = <T>(x: unknown): T[] => (Array.isArray(x) ? (x as T[]) : []);

function migrateTerrain(raw: unknown): Terrain {
  const t = (raw ?? {}) as Partial<Terrain>;
  const base = newTerrain();
  const kinds: ModifierKind[] = ['hill', 'valley', 'flat', 'raised', 'lowered'];
  return {
    ...base,
    ...t,
    perimeter: pts(t.perimeter),
    points: arr<ElevationPoint>(t.points)
      .filter((e) => e && e.p)
      .map((e) => ({ ...e, id: String(e.id), p: { x: num(e.p.x, 0), y: num(e.p.y, 0) }, z: num(e.z, 0) })),
    lines: arr<ElevationLine>(t.lines).map((l) => ({ ...l, id: String(l.id), pts: pts(l.pts), z: num(l.z, 0) })),
    modifiers: arr<TerrainModifier>(t.modifiers)
      .filter((m) => m && kinds.includes(m.kind))
      .map((m) => ({
        ...m,
        id: String(m.id),
        pts: m.pts ? pts(m.pts) : undefined,
        c: m.c ? { x: num(m.c.x, 0), y: num(m.c.y, 0) } : undefined,
        r: m.r !== undefined ? num(m.r, 60) : undefined,
        height: num(m.height, 48),
      })),
    pad: t.pad !== false,
    padMargin: num(t.padMargin, base.padMargin),
    datum: t.datum === null || t.datum === undefined ? null : num(t.datum, 0),
    contourInterval: Math.max(1, num(t.contourInterval, base.contourInterval)),
    primaryEvery: Math.max(1, Math.round(num(t.primaryEvery, base.primaryEvery))),
    showContours: t.showContours !== false,
    labelContours: t.labelContours !== false,
    material: typeof t.material === 'string' ? t.material : base.material,
    skirtMaterial: typeof t.skirtMaterial === 'string' ? t.skirtMaterial : base.skirtMaterial,
    skirt: Math.max(1, num(t.skirt, base.skirt)),
    quality: t.quality === 'low' || t.quality === 'high' ? t.quality : 'medium',
  };
}

registerMigration((d) => {
  if (d.terrain !== undefined && d.terrain !== null) d.terrain = migrateTerrain(d.terrain);
  else delete d.terrain;
  if (d.propertyLines !== undefined) d.propertyLines = arr<PropertyLine>(d.propertyLines).map((p) => ({ ...p, id: String(p.id), pts: pts(p.pts), closed: !!p.closed }));
  if (d.paved !== undefined)
    d.paved = arr<Paved>(d.paved).map((p) => ({
      ...p,
      id: String(p.id),
      kind: p.kind in PAVED_KINDS ? p.kind : 'path',
      shape: p.shape === 'area' ? 'area' : 'line',
      pts: pts(p.pts),
      width: Math.max(1, num(p.width, 48)),
      material: typeof p.material === 'string' ? p.material : 'concrete',
      thickness: Math.max(0.5, num(p.thickness, 4)),
    }));
  if (d.fences !== undefined)
    d.fences = arr<Fence>(d.fences).map((f) => ({
      ...f,
      id: String(f.id),
      pts: pts(f.pts),
      style: f.style in FENCE_STYLES ? f.style : 'privacy',
      height: Math.max(12, num(f.height, 72)),
      postSpacing: Math.max(24, num(f.postSpacing, 96)),
      gates: f.gates ? arr<FenceGate>(f.gates).map((g) => ({ s: num(g.s, 0), width: Math.max(12, num(g.width, 42)) })) : undefined,
    }));
});

const MIN_GAP = 0.5;

registerNormalizer((d) => {
  const t = d.terrain;
  if (t) {
    if (t.perimeter.length) {
      t.perimeter = cleanPoints(t.perimeter, true, MIN_GAP);
      if (t.perimeter.length < 3) t.perimeter = [];
    }
    t.lines = t.lines.filter((l) => (l.pts = cleanPoints(l.pts, !!l.closed, MIN_GAP)).length >= 2);
    t.modifiers = t.modifiers.filter((m) => {
      if (m.c) return (m.r ?? 0) >= 6;
      m.pts = cleanPoints(m.pts ?? [], true, MIN_GAP);
      return m.pts.length >= 3;
    });
    t.contourInterval = Math.max(1, t.contourInterval);
  }
  if (d.propertyLines) d.propertyLines = d.propertyLines.filter((p) => (p.pts = cleanPoints(p.pts, p.closed, MIN_GAP)).length >= (p.closed ? 3 : 2));
  if (d.paved) d.paved = d.paved.filter((p) => (p.pts = cleanPoints(p.pts, p.shape === 'area', MIN_GAP)).length >= (p.shape === 'area' ? 3 : 2));
  if (d.fences) {
    d.fences = d.fences.filter((f) => (f.pts = cleanPoints(f.pts, !!f.closed, MIN_GAP)).length >= 2);
    for (const f of d.fences) {
      if (!f.gates?.length) {
        delete f.gates;
        continue;
      }
      let L = 0;
      const n = f.closed ? f.pts.length : f.pts.length - 1;
      for (let i = 0; i < n; i++) L += Math.hypot(f.pts[(i + 1) % f.pts.length].x - f.pts[i].x, f.pts[(i + 1) % f.pts.length].y - f.pts[i].y);
      for (const g of f.gates) {
        g.width = Math.min(g.width, Math.max(12, L - 12));
        g.s = Math.max(g.width / 2, Math.min(L - g.width / 2, g.s));
      }
    }
  }
});
