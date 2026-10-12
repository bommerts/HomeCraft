// Site data: the terrain (perimeter, elevation data, modifiers, settings),
// property lines, paved areas and terrain features (driveways, sidewalks,
// paths, garden beds, ponds...), fences and terrain walls. Everything is
// saved in the plan and undoable. Site objects belong to the first 'floor'
// level's plan view and show in 3D whatever level is current.

import type { Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import { registerMigration, registerNormalizer } from '../../core/registry';
import { isMetric } from '../../core/units';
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
  /** A closed elevation line is an elevation region (flat inside). */
  closed?: boolean;
  /** Drawn as a smooth curve (Elevation Spline). */
  spline?: boolean;
}

/** A terrain break: elevation data on one side doesn't shape the other side. */
export interface TerrainBreak {
  id: string;
  pts: Vec2[];
}

export interface TerrainModifier {
  id: string;
  kind: ModifierKind;
  /** A closed polygon... */
  pts?: Vec2[];
  /** ...or a circle. */
  c?: Vec2;
  r?: number;
  /** The polygon is the control polygon of a smooth (spline) outline. */
  spline?: boolean;
  /** Rise of hills/raised regions, depth of valleys/lowered regions (positive). */
  height: number;
  /** Flat regions: level elevation (datum); null = the average terrain inside. */
  elevation?: number | null;
}

/** Terrain Surface Triangles (Chief: Low 1000 / Medium 2000 / High 4000 / Custom). */
export type TerrainQuality = 'low' | 'medium' | 'high' | 'custom';
/** Terrain Surface Smoothing (Chief). */
export type TerrainSmoothing = 'low' | 'medium' | 'high' | 'linear';
/** Absolute Elevation: automatic, or the surface held at the reference point, contour 0, or (older plans) a pad elevation. */
export type ElevationMode = 'auto' | 'reference' | 'contour0' | 'pad';
/** Contour label units: the plan's units, inches, decimal feet, millimetres or metres. */
export type ContourLabelUnits = 'auto' | 'in' | 'ft' | 'mm' | 'm';

export interface Terrain {
  /** Closed polygon; empty = automatic (the buildings and site objects plus a yard, at least 100' x 50'). */
  perimeter: Vec2[];
  points: ElevationPoint[];
  lines: ElevationLine[];
  modifiers: TerrainModifier[];
  breaks?: TerrainBreak[];
  /** Flatten a building pad at grade under and around the buildings. */
  pad: boolean;
  /** Flat margin around the buildings (Chief: footprint + 5'). */
  padMargin: number;
  /** 'pad' mode: the elevation (datum) that sits at finished grade. null = automatic. */
  datum: number | null;
  /** Absolute Elevation (default 'auto'; older plans with a datum are 'pad'). */
  elevationMode?: ElevationMode;
  /** Height of the terrain surface relative to Floor 1 at the reference point / contour 0 (usually negative). */
  surfaceAt?: number;
  /** Terrain Elevation Reference Point placed by hand (null/absent = automatic). */
  refPoint?: Vec2 | null;
  /** Interval between contours; null = automatic (12" imperial, 250 mm metric). */
  contourInterval: number | null;
  /** Every Nth contour is a primary (heavier, labelled) contour; null = automatic (5 imperial, 4 metric). */
  primaryEvery: number | null;
  /** Contours run at offset + k × interval. */
  contourOffset?: number;
  /** Contour smoothing passes (0 = off). Default 1. */
  contourSmoothing?: number;
  showContours: boolean;
  labelContours: boolean;
  labelSecondary?: boolean;
  highlightNegative?: boolean;
  labelUnits?: ContourLabelUnits;
  material: string;
  skirtMaterial: string;
  /** Skirt thickness below the lowest point (flat) or below the surface (follow). */
  skirt: number;
  skirtMode?: 'flat' | 'follow';
  quality: TerrainQuality;
  /** Custom triangle count (quality 'custom'). */
  triangles?: number;
  smoothing?: TerrainSmoothing;
  /** Clipping: cut the terrain where the first floor's buildings stand. Default true. */
  clipBuilding?: boolean;
  /** Clear Terrain: the contours and the 3D surface are not shown until Build Terrain. */
  cleared?: boolean;
  /** Rebuild the terrain after every change (default true); off: only on Build Terrain. */
  autoRebuild?: boolean;
  /** Plan look of the perimeter (Line Style / Fill Style panels). */
  lineColor?: string;
  lineWeight?: number;
  linePattern?: 'solid' | 'dashed' | 'dash-dot';
  fill?: boolean;
  fillColor?: string;
  /** Object Information. */
  description?: string;
  comments?: string;
  /** Label panel: show a label in the plan (default text "Terrain"). */
  showLabel?: boolean;
  labelText?: string;
}

export type PavedKind = 'driveway' | 'sidewalk' | 'path' | 'patio' | 'garden-bed' | 'pond' | 'grass' | 'stepping';

export interface Paved {
  id: string;
  kind: PavedKind;
  /** 'line': a centreline with a width; 'area': a closed polygon. */
  shape: 'line' | 'area';
  pts: Vec2[];
  /** Line paving: the centreline is a smooth curve (Spline Driveway). Area: rounded outline (Round / Kidney feature). */
  spline?: boolean;
  width: number;
  material: string;
  thickness: number;
  /** Terrain features: the top above (positive) or below (ponds, negative) the terrain. */
  raise?: number;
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

export type TerrainWallKind = 'wall' | 'curb' | 'retaining';

/** Terrain walls and curbs that follow the terrain, and retaining walls along a terrain break. */
export interface TerrainWall {
  id: string;
  kind: TerrainWallKind;
  pts: Vec2[];
  spline?: boolean;
  /** Height above the terrain (walls, curbs); retaining walls: extra height above the high side. */
  height: number;
  thickness: number;
  material: string;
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
  drivewayMaterial: string;
  drivewayThickness: number;
  drivewayCurb: boolean;
  sidewalkWidth: number;
  sidewalkMaterial: string;
  sidewalkThickness: number;
  pathWidth: number;
  pavingThickness: number;
  fenceStyle: FenceStyle;
  fenceHeight: number | null;
  postSpacing: number;
  /** Terrain modifier heights for new hills, valleys, raised and lowered regions. */
  hillHeight: number;
  valleyDepth: number;
  raisedHeight: number;
  loweredDepth: number;
  /** New terrains. */
  terrainMaterial: string;
  skirtMaterial: string;
  skirt: number;
  pad: boolean;
  padMargin: number;
  /** Terrain walls and curbs. */
  terrainWallHeight: number;
  curbHeight: number;
}

declare module '../../core/model' {
  interface PlanData {
    terrain?: Terrain;
    propertyLines?: PropertyLine[];
    paved?: Paved[];
    fences?: Fence[];
    terrainWalls?: TerrainWall[];
  }
  interface PlanSettings {
    /** Defaults for new site objects (Default Settings > Terrain). */
    site?: Partial<SiteDefaults>;
  }
}

export const FT = 12;
export const MM = 1 / 25.4;

export const SITE_DEFAULTS: SiteDefaults = {
  drivewayWidth: 12 * FT,
  drivewayMaterial: 'concrete',
  drivewayThickness: 4,
  drivewayCurb: false,
  sidewalkWidth: 4 * FT,
  sidewalkMaterial: 'concrete-broom',
  sidewalkThickness: 4,
  pathWidth: 3 * FT,
  pavingThickness: 4,
  fenceStyle: 'privacy',
  fenceHeight: null,
  postSpacing: 8 * FT,
  hillHeight: 48,
  valleyDepth: 48,
  raisedHeight: 24,
  loweredDepth: 24,
  terrainMaterial: 'ground-grass',
  skirtMaterial: 'dirt',
  skirt: 24,
  pad: true,
  padMargin: 5 * FT,
  terrainWallHeight: 5 * FT,
  curbHeight: 6,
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
  { id: 'dirt', label: 'Soil' },
  { id: 'sand', label: 'Sand' },
  { id: 'ground-grass', label: 'Grass' },
  { id: 'water', label: 'Water' },
];

/** Every kind of paving and terrain feature: its label, default material, and how it sits on the terrain. */
export const PAVED_KINDS: Record<PavedKind, { label: string; material: string; raise: number; thickness: number; feature: boolean }> = {
  driveway: { label: 'Driveway', material: 'concrete', raise: 1, thickness: 4, feature: false },
  sidewalk: { label: 'Sidewalk', material: 'concrete-broom', raise: 1, thickness: 4, feature: false },
  path: { label: 'Garden Path', material: 'flagstone', raise: 1, thickness: 2, feature: false },
  patio: { label: 'Terrain Feature', material: 'concrete', raise: 1, thickness: 4, feature: true },
  'garden-bed': { label: 'Garden Bed', material: 'mulch', raise: 3, thickness: 3, feature: true },
  pond: { label: 'Pond', material: 'water', raise: -12, thickness: 1, feature: true },
  grass: { label: 'Grass Region', material: 'ground-grass', raise: 0.75, thickness: 1, feature: true },
  stepping: { label: 'Stepping Stone', material: 'flagstone', raise: 1.5, thickness: 2, feature: true },
};

export const TERRAIN_WALL_KINDS: Record<TerrainWallKind, { label: string; thickness: number; material: string }> = {
  wall: { label: 'Terrain Wall', thickness: 8, material: 'concrete' },
  curb: { label: 'Terrain Curb', thickness: 6, material: 'concrete' },
  retaining: { label: 'Retaining Wall', thickness: 8, material: 'concrete' },
};

/** Automatic contour interval and primary frequency for the plan's units (Chief: 12" / every 5th; metric 250 mm / every 4th). */
export function contourDefaults(metric = isMetric()): { interval: number; every: number } {
  return metric ? { interval: 250 * MM, every: 4 } : { interval: 12, every: 5 };
}

export function contourInterval(t: Terrain): number {
  return Math.max(0.1, t.contourInterval ?? contourDefaults().interval);
}

export function primaryEvery(t: Terrain): number {
  return Math.max(1, Math.round(t.primaryEvery ?? contourDefaults().every));
}

/** A new terrain with Chief Architect's defaults and an automatic perimeter. */
export function newTerrain(s: Partial<SiteDefaults> = {}): Terrain {
  const def = { ...SITE_DEFAULTS, ...s };
  return {
    perimeter: [],
    points: [],
    lines: [],
    modifiers: [],
    pad: def.pad,
    padMargin: def.padMargin,
    datum: null,
    elevationMode: 'auto',
    contourInterval: null,
    primaryEvery: null,
    showContours: true,
    labelContours: true,
    material: def.terrainMaterial,
    skirtMaterial: def.skirtMaterial,
    skirt: def.skirt,
    skirtMode: 'flat',
    quality: 'medium',
    smoothing: 'high',
    clipBuilding: true,
    autoRebuild: true,
  };
}

/** The first 'floor' level: site objects live on its plan view. */
export function siteLevelId(d: PlanData): string {
  return (d.levels.find((l) => l.kind === 'floor') ?? d.levels[0]).id;
}

/** The terrain as built (null when there is none or it was cleared). */
export function builtTerrain(d: PlanData): Terrain | null {
  return d.terrain && !d.terrain.cleared ? d.terrain : null;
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
const oneOf = <T extends string>(v: unknown, list: readonly T[], fallback: T): T => (list.includes(v as T) ? (v as T) : fallback);

export const MODIFIER_KINDS: ModifierKind[] = ['hill', 'valley', 'flat', 'raised', 'lowered', 'hole'];

export function migrateTerrain(raw: unknown): Terrain {
  const t = (raw ?? {}) as Partial<Terrain>;
  const base = newTerrain();
  const datum = t.datum === null || t.datum === undefined ? null : num(t.datum, 0);
  // Older plans stored the defaults (12" / every 5th) explicitly: let them follow the units.
  const legacyDefault = t.contourInterval === 12 && (t.primaryEvery === 5 || t.primaryEvery === undefined);
  const interval = t.contourInterval === null || t.contourInterval === undefined || legacyDefault ? null : Math.max(0.1, num(t.contourInterval, 12));
  const every = t.primaryEvery === null || t.primaryEvery === undefined || legacyDefault ? null : Math.max(1, Math.round(num(t.primaryEvery, 5)));
  return {
    ...base,
    ...t,
    perimeter: pts(t.perimeter),
    points: arr<ElevationPoint>(t.points)
      .filter((e) => e && e.p)
      .map((e) => ({ ...e, id: String(e.id), p: { x: num(e.p.x, 0), y: num(e.p.y, 0) }, z: num(e.z, 0) })),
    lines: arr<ElevationLine>(t.lines).map((l) => ({ ...l, id: String(l.id), pts: pts(l.pts), z: num(l.z, 0) })),
    modifiers: arr<TerrainModifier>(t.modifiers)
      .filter((m) => m && MODIFIER_KINDS.includes(m.kind))
      .map((m) => ({
        ...m,
        id: String(m.id),
        pts: m.pts ? pts(m.pts) : undefined,
        c: m.c ? { x: num(m.c.x, 0), y: num(m.c.y, 0) } : undefined,
        r: m.r !== undefined ? num(m.r, 60) : undefined,
        height: num(m.height, 48),
      })),
    breaks: t.breaks ? arr<TerrainBreak>(t.breaks).map((b) => ({ id: String(b.id), pts: pts(b.pts) })) : undefined,
    pad: t.pad !== false,
    padMargin: num(t.padMargin, base.padMargin),
    datum,
    elevationMode: oneOf(t.elevationMode, ['auto', 'reference', 'contour0', 'pad'] as const, datum === null ? 'auto' : 'pad'),
    surfaceAt: t.surfaceAt === undefined ? undefined : num(t.surfaceAt, -8),
    refPoint: t.refPoint ? { x: num(t.refPoint.x, 0), y: num(t.refPoint.y, 0) } : null,
    contourInterval: interval,
    primaryEvery: every,
    contourOffset: num(t.contourOffset, 0),
    contourSmoothing: Math.max(0, Math.min(6, Math.round(num(t.contourSmoothing, 1)))),
    showContours: t.showContours !== false,
    labelContours: t.labelContours !== false,
    labelSecondary: !!t.labelSecondary,
    highlightNegative: !!t.highlightNegative,
    labelUnits: oneOf(t.labelUnits, ['auto', 'in', 'ft', 'mm', 'm'] as const, 'auto'),
    material: typeof t.material === 'string' ? t.material : base.material,
    skirtMaterial: typeof t.skirtMaterial === 'string' ? t.skirtMaterial : base.skirtMaterial,
    skirt: Math.max(1, num(t.skirt, base.skirt)),
    skirtMode: t.skirtMode === 'follow' ? 'follow' : 'flat',
    quality: oneOf(t.quality, ['low', 'medium', 'high', 'custom'] as const, 'medium'),
    triangles: t.triangles === undefined ? undefined : Math.max(200, Math.min(120000, Math.round(num(t.triangles, 4000)))),
    smoothing: oneOf(t.smoothing, ['low', 'medium', 'high', 'linear'] as const, 'high'),
    clipBuilding: t.clipBuilding !== false,
    cleared: t.cleared ? true : undefined,
    autoRebuild: t.autoRebuild !== false,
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
  if (d.terrainWalls !== undefined)
    d.terrainWalls = arr<TerrainWall>(d.terrainWalls).map((w) => ({
      ...w,
      id: String(w.id),
      kind: w.kind in TERRAIN_WALL_KINDS ? w.kind : 'wall',
      pts: pts(w.pts),
      height: Math.max(0, num(w.height, 24)),
      thickness: Math.max(1, num(w.thickness, 8)),
      material: typeof w.material === 'string' ? w.material : 'concrete',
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
    if (t.breaks) {
      t.breaks = t.breaks.filter((b) => (b.pts = cleanPoints(b.pts, false, MIN_GAP)).length >= 2);
      if (!t.breaks.length) delete t.breaks;
    }
    if (t.contourInterval !== null) t.contourInterval = Math.max(0.1, t.contourInterval);
  }
  if (d.propertyLines) d.propertyLines = d.propertyLines.filter((p) => (p.pts = cleanPoints(p.pts, p.closed, MIN_GAP)).length >= (p.closed ? 3 : 2));
  if (d.paved) d.paved = d.paved.filter((p) => (p.pts = cleanPoints(p.pts, p.shape === 'area', MIN_GAP)).length >= (p.shape === 'area' ? 3 : 2));
  if (d.terrainWalls) d.terrainWalls = d.terrainWalls.filter((w) => (w.pts = cleanPoints(w.pts, false, MIN_GAP)).length >= 2);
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
