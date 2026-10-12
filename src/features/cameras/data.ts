// Saved cameras (plan.cameras, the SavedCamera shape from core/shared.ts,
// which the layout feature reads) plus this feature's optional extensions,
// walkthrough paths (plan.walkPaths) and per-plan camera defaults.

import type { Vec2 } from '../../core/geometry';
import { newId, registerMigration, registerNormalizer, type PlanData } from '../../core/model';
import type { SavedCamera, Vec3Like } from '../../core/shared';
import { cleanKey, type KeyFrame } from './keys';
import { sectionPlane, type SectionSpec } from './math';

/** How a saved camera was made (Chief Architect's camera tools). */
export type CameraView =
  | 'camera' // Full Camera: perspective at eye height on a floor
  | 'overview' // Perspective Full Overview
  | 'floor-overview' // Perspective Floor Overview (one floor, no ceilings above)
  | 'ortho-overview' // Orthographic Full Overview
  | 'isometric'
  | 'elevation' // exterior elevation (auto elevations)
  | 'section' // Cross Section / Elevation tool
  | 'wall-elevation'; // interior elevation of one wall of a room

export type ElevationSide = 'front' | 'back' | 'left' | 'right';

/** A section/elevation cut: the line drawn in the plan and which side it looks toward. */
export interface SectionData extends SectionSpec {
  /** For wall elevations: the room and wall face it was made from. */
  roomId?: string;
}

declare module '../../core/shared' {
  interface SavedCamera {
    /** The camera tool that made it. Absent = 'camera' (perspective) or 'ortho-overview'. */
    view?: CameraView;
    /** The floor it belongs to (Full Cameras, Floor Overviews, Wall Elevations). */
    levelId?: string;
    /** Full Cameras: eye height above the floor of `levelId` (kept when floors change height). */
    eyeHeight?: number;
    /** Sections, elevations and wall elevations: the cut line. `clip` is derived from it. */
    section?: SectionData | null;
    /** Marker label (A, B... for sections). */
    label?: string;
    /** Re-frame the view to the model whenever it is opened (until the user saves a pan/zoom). */
    fit?: boolean;
    /** Floor overviews: include the floors below (Chief's "Show Lower Floors"). Default true. */
    showLowerFloors?: boolean;
    /** Auto elevations: which side. */
    auto?: ElevationSide;
    /** Isometric overviews: which corner (0 front-left, 1 front-right, 2 back-right, 3 back-left). */
    iso?: number;
    /** Back Clipped Cross Section tool (the spec dialog's title); the clip itself is section.backClip. */
    backClipped?: boolean;
    /** Show Shadows (absent = the tool's default: on, except in cut sections). */
    shadows?: boolean;
    /** Use Sunlight (absent = on). */
    sunlight?: boolean;
    /** Poché on cut surfaces (absent = on for floor overviews and sections). */
    poche?: boolean;
    /** Backdrop: generated sky, the plan/detail background colour, or a custom colour. */
    backdrop?: Backdrop;
    backdropColor?: string;
    /** Plan Display: show the symbol on every floor (absent = the view type's default). */
    allFloors?: boolean;
    /** Label panel: Suppress Label. */
    noLabel?: boolean;
    /** CAMERA panel › Hide Camera-Facing Exterior Walls (3D › Camera View Options). */
    hideFacing?: boolean;
    /** CAMERA panel › Clip Surfaces Within: nothing nearer the camera than this is drawn (inches; perspective views). */
    clipWithin?: number;
  }
}

/** Camera BACKDROP panel: sky (perspective views only), the plan background, or a custom colour. */
export type Backdrop = 'sky' | 'plan' | 'custom';

/** A walkthrough path point; a key frame sets the camera from there on (keys.ts). */
export type WalkPoint = Vec2 & { key?: KeyFrame };

/** A walkthrough path: the camera follows a smooth curve through the points at eye height. */
export interface WalkPath {
  id: string;
  levelId: string;
  name: string;
  points: WalkPoint[];
  /** Eye height above the floor, inches. */
  eyeHeight: number;
  /** Inches per second. */
  speed: number;
  /** Tilt in degrees (negative looks down). */
  pitch?: number;
  /** CAMERA panel › Field of View, degrees (absent = the Full Camera default). */
  fov?: number;
  /** Loop back to the start. */
  closed?: boolean;
  /**
   * Orbital walkthrough paths (3D › Walkthroughs › Create Orbital Walkthrough
   * Path): the camera looks at this plan point, at `focusHeight` above the
   * path's floor, instead of along the path.
   */
  focus?: Vec2;
  focusHeight?: number;
}

/**
 * Plan-wide Camera Tools defaults (Default Settings › Camera Tools): the 3D
 * View Defaults that affect every 3D view, then the initial attributes of
 * the views each camera tool makes [M p.1147–1150].
 */
export interface CameraDefaults {
  // 3D View Defaults (all 3D views)
  /** Camera Bumps Off Walls: Full Cameras and the walk-through stop at walls. */
  bumpWalls: boolean;
  /** Always Display Active Cameras: the open camera's plan symbol shows even with its layer off. */
  alwaysShowActive: boolean;
  // Full Camera Defaults
  /** Full Camera eye height (Chief: 60"). */
  eyeHeight: number;
  /** Vertical field of view, degrees (Chief: 55°). */
  fov: number;
  /** Tilt, degrees. */
  pitch: number;
  cameraShadows: boolean;
  // Perspective Floor Overview Defaults
  floorFov: number;
  floorLower: boolean;
  floorPoche: boolean;
  // Orthographic Full / Floor Overview Defaults
  orthoShadows: boolean;
  orthoFloorLower: boolean;
  orthoFloorPoche: boolean;
  // Cross Section/Elevation, Back Clipped Cross Section and Wall Elevation Defaults
  sectionPoche: boolean;
  /** New sections: back clip depth (0 = none) and side clipping. */
  sectionBackClip: number;
  sectionClipSides: boolean;
  sectionBackdrop: 'plan' | 'custom';
  sectionBackdropColor: string;
  backClippedPoche: boolean;
  wallPoche: boolean;
  wallBackdrop: 'plan' | 'custom';
  wallBackdropColor: string;
  // Walkthrough Path Defaults
  pathEyeHeight: number;
  /** Walkthrough speed, inches per second (3 ft/s). */
  pathSpeed: number;
}

export const CAMERA_DEFAULTS: CameraDefaults = {
  bumpWalls: true,
  alwaysShowActive: true,
  eyeHeight: 60,
  fov: 55,
  pitch: 0,
  cameraShadows: true,
  floorFov: 50,
  floorLower: true,
  floorPoche: true,
  orthoShadows: true,
  orthoFloorLower: true,
  orthoFloorPoche: true,
  sectionPoche: true,
  sectionBackClip: 0,
  sectionClipSides: false,
  sectionBackdrop: 'plan',
  sectionBackdropColor: '#ffffff',
  backClippedPoche: true,
  wallPoche: true,
  wallBackdrop: 'plan',
  wallBackdropColor: '#ffffff',
  pathEyeHeight: 60,
  pathSpeed: 36,
};

declare module '../../core/model' {
  interface PlanData {
    walkPaths?: WalkPath[];
  }
  interface PlanSettings {
    /** Camera tool defaults for this plan (see CameraDefaults). */
    cameraDefaults?: Partial<CameraDefaults>;
  }
}

export function cameraDefaults(d: PlanData): CameraDefaults {
  return { ...CAMERA_DEFAULTS, ...(d.settings.cameraDefaults ?? {}) };
}

export const SECTION_VIEWS: CameraView[] = ['section', 'elevation', 'wall-elevation'];

export function viewOf(c: SavedCamera): CameraView {
  return c.view ?? (c.kind === 'orthographic' ? 'ortho-overview' : 'camera');
}

export function isSectionView(c: SavedCamera): boolean {
  return SECTION_VIEWS.includes(viewOf(c)) && !!c.section;
}

export function viewLabel(v: CameraView): string {
  switch (v) {
    case 'camera':
      return 'Full Camera';
    case 'overview':
      return 'Perspective Overview';
    case 'floor-overview':
      return 'Floor Overview';
    case 'ortho-overview':
      return 'Orthographic Overview';
    case 'isometric':
      return 'Isometric Overview';
    case 'elevation':
      return 'Elevation';
    case 'section':
      return 'Cross Section';
    case 'wall-elevation':
      return 'Wall Elevation';
  }
}

/**
 * The Chief tool that made a camera, as its specification dialog and view tab
 * name it ("Full Camera Specification", "Cross Section/Elevation"...).
 */
export function toolLabel(c: Pick<SavedCamera, 'kind' | 'view' | 'backClipped'>): string {
  const v = viewOf(c as SavedCamera);
  switch (v) {
    case 'camera':
      return 'Full Camera';
    case 'overview':
      return 'Perspective Full Overview';
    case 'floor-overview':
      return c.kind === 'orthographic' ? 'Orthographic Floor Overview' : 'Perspective Floor Overview';
    case 'ortho-overview':
      return 'Orthographic Full Overview';
    case 'isometric':
      return 'Isometric Overview';
    case 'section':
      return c.backClipped ? 'Back Clipped Cross Section' : 'Cross Section/Elevation';
    case 'elevation':
      return 'Cross Section/Elevation';
    case 'wall-elevation':
      return 'Wall Elevation';
  }
}

/** Is the camera's plan symbol shown on every floor (Plan Display › Display on All Floors)? */
export function onAllFloors(c: SavedCamera): boolean {
  if (typeof c.allFloors === 'boolean') return c.allFloors;
  const v = viewOf(c);
  // Chief: Full Overviews and Cross Section/Elevation symbols show on all floors; Full Cameras,
  // Floor Overviews and Wall Elevations only on the floor they were made on [M p.1157].
  return !(v === 'camera' || v === 'floor-overview' || v === 'wall-elevation');
}

export function camerasOf(d: PlanData): SavedCamera[] {
  return Array.isArray(d.cameras) ? d.cameras : [];
}

export function findCamera(d: PlanData, id: string): SavedCamera | undefined {
  return camerasOf(d).find((c) => c.id === id);
}

export function pathsOf(d: PlanData): WalkPath[] {
  return Array.isArray(d.walkPaths) ? d.walkPaths : [];
}

export function findPath(d: PlanData, id: string): WalkPath | undefined {
  return pathsOf(d).find((p) => p.id === id);
}

export function newCameraId(): string {
  return newId('cam');
}

export function newPathId(): string {
  return newId('wp');
}

const num = (x: unknown, fallback: number): number => {
  const n = Number(x);
  return Number.isFinite(n) ? n : fallback;
};
const v3 = (p: unknown, fallback: Vec3Like): Vec3Like => {
  const q = (p ?? {}) as Partial<Vec3Like>;
  return { x: num(q.x, fallback.x), y: num(q.y, fallback.y), z: num(q.z, fallback.z) };
};
const v2 = (p: unknown): Vec2 => {
  const q = (p ?? {}) as Partial<Vec2>;
  return { x: num(q.x, 0), y: num(q.y, 0) };
};

/** A path point from a file: its position and, if it has one, a clean key frame. */
function walkPoint(p: unknown): WalkPoint {
  const out: WalkPoint = v2(p);
  const key = cleanKey((p as { key?: unknown } | null)?.key);
  if (key) out.key = key;
  return out;
}

/** Clip plane of a section camera, derived from its line. */
export function sectionClip(s: SectionData): SavedCamera['clip'] {
  const p = sectionPlane(s.a, s.b, s.look);
  return { normal: { ...p.normal }, constant: p.constant };
}

// ---------------------------------------------------------------------------
// Loading: sanitize whatever a file contains.

registerMigration((d) => {
  if (d.cameras !== undefined) {
    const list = Array.isArray(d.cameras) ? (d.cameras as unknown[]) : [];
    d.cameras = list
      .filter((c): c is Record<string, unknown> => !!c && typeof c === 'object')
      .map((raw, i) => {
        const c = raw as unknown as SavedCamera;
        const position = v3(c.position, { x: 0, y: 60, z: 0 });
        const target = v3(c.target, { x: position.x + 100, y: position.y, z: position.z });
        const kind: SavedCamera['kind'] = c.kind === 'orthographic' ? 'orthographic' : 'perspective';
        const out: SavedCamera = {
          ...c,
          id: String(c.id ?? `cam${i + 1}`),
          name: String(c.name ?? `Camera ${i + 1}`),
          kind,
          position,
          target,
          fov: num(c.fov, kind === 'perspective' ? CAMERA_DEFAULTS.fov : 480),
        };
        if (c.section) {
          const s = c.section;
          out.section = { ...s, a: v2(s.a), b: v2(s.b), look: s.look === -1 ? -1 : 1 };
        }
        return out;
      });
  }
  if (d.walkPaths !== undefined) {
    const list = Array.isArray(d.walkPaths) ? (d.walkPaths as unknown[]) : [];
    d.walkPaths = list
      .filter((p): p is Record<string, unknown> => !!p && typeof p === 'object')
      .map((raw, i) => {
        const p = raw as unknown as WalkPath;
        return {
          ...p,
          id: String(p.id ?? `wp${i + 1}`),
          levelId: String(p.levelId ?? d.levels[0]?.id ?? 'L1'),
          name: String(p.name ?? `Path ${i + 1}`),
          points: Array.isArray(p.points) ? p.points.map(walkPoint) : [],
          eyeHeight: num(p.eyeHeight, CAMERA_DEFAULTS.pathEyeHeight),
          speed: Math.max(1, num(p.speed, CAMERA_DEFAULTS.pathSpeed)),
        };
      });
  }
});

// ---------------------------------------------------------------------------
// After every edit: drop cameras and paths whose floor was deleted, keep
// Full Cameras at their eye height when floors change, and keep each
// section's clip plane in step with its line.

registerNormalizer((d) => {
  const levels = new Map(d.levels.map((l) => [l.id, l]));
  if (Array.isArray(d.cameras)) {
    d.cameras = d.cameras.filter((c) => !c.levelId || levels.has(c.levelId));
    for (const c of d.cameras) {
      const level = c.levelId ? levels.get(c.levelId) : undefined;
      if (viewOf(c) === 'camera' && level && typeof c.eyeHeight === 'number') {
        const y = level.elevation + c.eyeHeight;
        if (Math.abs(c.position.y - y) > 1e-6) {
          const rise = c.target.y - c.position.y;
          c.position = { ...c.position, y };
          c.target = { ...c.target, y: y + rise };
        }
      }
      if (c.section && SECTION_VIEWS.includes(viewOf(c))) {
        const clip = sectionClip(c.section);
        const cur = c.clip;
        if (
          !cur ||
          Math.abs(cur.constant - clip!.constant) > 1e-6 ||
          Math.abs(cur.normal.x - clip!.normal.x) > 1e-9 ||
          Math.abs(cur.normal.z - clip!.normal.z) > 1e-9 ||
          Math.abs(cur.normal.y - clip!.normal.y) > 1e-9
        )
          c.clip = clip;
      }
    }
  }
  if (Array.isArray(d.walkPaths)) {
    d.walkPaths = d.walkPaths.filter((p) => levels.has(p.levelId) && Array.isArray(p.points) && p.points.length >= 2);
  }
});
