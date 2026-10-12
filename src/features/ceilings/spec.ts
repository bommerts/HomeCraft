// Ceiling settings stored on a room's tag (RoomTag.ceiling), their defaults
// and validation. A room without settings has a flat ceiling at the height of
// its lowest wall (the core default).

import type { PlanData } from '../../core/model';

export type CeilingType = 'flat' | 'vaulted' | 'cathedral' | 'tray' | 'coffered' | 'none';
export type CeilingDirection = 'auto' | 'x' | 'y';
export type TraySides = 'vertical' | 'sloped';

/** A room's ceiling (Chief Architect's Room Specification > Structure ceiling settings). */
export interface CeilingSpec {
  type: CeilingType;
  /**
   * Finished ceiling height above the room's floor (vaulted/cathedral: the
   * height where the ceiling meets the low walls). Absent = the height of the
   * room's lowest wall.
   */
  height?: number;
  /** Vaulted (shed) / cathedral slope: inches of rise per 12" of run. */
  pitch?: number;
  /**
   * Cathedral: the axis the ridge runs along. Vaulted: the axis the low wall
   * runs along. 'auto' = the room's long side; 'x' / 'y' = the room's
   * horizontal / vertical axis.
   */
  direction?: CeilingDirection;
  /** Vaulted: put the low side on the opposite wall. */
  flip?: boolean;
  /**
   * Cathedral: follow the underside of the roof planes over the room when
   * there are any (Chief: Flat Ceiling Over This Room unchecked). Default
   * true; false uses the cathedral's own pitch (still kept under the roof).
   */
  followRoof?: boolean;
  /** Tray: width of the flat perimeter band, from the walls to the tray. */
  trayInset?: number;
  /** Tray: vertical distance between the perimeter band and the raised centre. */
  trayRise?: number;
  /** Tray: vertical sides, or 45° sloped sides. */
  traySides?: TraySides;
  /**
   * Tray: raise the centre into the ceiling platform (true, the default), or
   * keep the centre at the ceiling height and drop the perimeter band.
   */
  trayRecess?: boolean;
  /** Tray (vertical sides): crown molding around the top of the tray. */
  trayCrown?: boolean;
  /** Coffered: beam spacing on centre. */
  cofferSpacing?: number;
  /** Coffered: beam width and how far the beams hang below the ceiling. */
  beamWidth?: number;
  beamDepth?: number;
  /** Changing the ceiling height raises/lowers the walls around the room. Default true. */
  adjustWalls?: boolean;
}

declare module '../../core/model' {
  interface RoomTag {
    ceiling?: CeilingSpec;
  }
}

export const CEILING_TYPES: { value: CeilingType; label: string }[] = [
  { value: 'flat', label: 'Flat' },
  { value: 'vaulted', label: 'Vaulted (shed)' },
  { value: 'cathedral', label: 'Cathedral' },
  { value: 'tray', label: 'Tray' },
  { value: 'coffered', label: 'Coffered' },
  { value: 'none', label: 'None (open to above)' },
];

/** Default values of the optional settings (Chief-like). */
export const CEILING_DEFAULTS = {
  pitch: 6,
  direction: 'auto' as CeilingDirection,
  flip: false,
  followRoof: true,
  trayInset: 18,
  trayRise: 12,
  traySides: 'vertical' as TraySides,
  trayRecess: true,
  trayCrown: false,
  cofferSpacing: 48,
  beamWidth: 6,
  beamDepth: 6,
  adjustWalls: true,
};

/** Crown molding size (leg on the side and on the top) for tray ceilings. */
export const TRAY_CROWN = 3.5;

/** Every setting resolved (height stays optional: it depends on the walls). */
export type FullCeilingSpec = Required<Omit<CeilingSpec, 'height'>> & { height?: number };

const TYPES = new Set<CeilingType>(['flat', 'vaulted', 'cathedral', 'tray', 'coffered', 'none']);

const finite = (x: unknown): x is number => typeof x === 'number' && Number.isFinite(x);
const clamp = (x: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, x));

/** A spec with every default filled in. */
export function fullSpec(spec: CeilingSpec | undefined): FullCeilingSpec {
  const s = spec ?? { type: 'flat' };
  return {
    type: TYPES.has(s.type) ? s.type : 'flat',
    height: finite(s.height) ? s.height : undefined,
    pitch: finite(s.pitch) ? s.pitch : CEILING_DEFAULTS.pitch,
    direction: s.direction === 'x' || s.direction === 'y' ? s.direction : 'auto',
    flip: !!s.flip,
    followRoof: s.followRoof !== false,
    trayInset: finite(s.trayInset) ? s.trayInset : CEILING_DEFAULTS.trayInset,
    trayRise: finite(s.trayRise) ? s.trayRise : CEILING_DEFAULTS.trayRise,
    traySides: s.traySides === 'sloped' ? 'sloped' : 'vertical',
    trayRecess: s.trayRecess !== false,
    trayCrown: !!s.trayCrown,
    cofferSpacing: finite(s.cofferSpacing) ? s.cofferSpacing : CEILING_DEFAULTS.cofferSpacing,
    beamWidth: finite(s.beamWidth) ? s.beamWidth : CEILING_DEFAULTS.beamWidth,
    beamDepth: finite(s.beamDepth) ? s.beamDepth : CEILING_DEFAULTS.beamDepth,
    adjustWalls: s.adjustWalls !== false,
  };
}

/**
 * Make a stored spec valid in place: a known type, numbers in sane ranges and
 * the defaults filled in (so saved plans show every setting explicitly).
 */
export function sanitizeSpec(s: CeilingSpec): void {
  const f = fullSpec(s);
  s.type = f.type;
  if (f.height === undefined) delete s.height;
  else s.height = clamp(f.height, 24, 600);
  s.pitch = clamp(f.pitch, 0, 24);
  s.direction = f.direction;
  s.trayInset = clamp(f.trayInset, 1, 240);
  s.trayRise = clamp(f.trayRise, 1, 72);
  s.traySides = f.traySides;
  s.cofferSpacing = clamp(f.cofferSpacing, 12, 240);
  s.beamWidth = clamp(f.beamWidth, 1, 24);
  s.beamDepth = clamp(f.beamDepth, 1, 36);
  // Booleans are kept only when they differ from the default.
  if (!s.flip) delete s.flip;
  if (s.followRoof !== false) delete s.followRoof;
  if (s.trayRecess !== false) delete s.trayRecess;
  if (!s.trayCrown) delete s.trayCrown;
  if (s.adjustWalls !== false) delete s.adjustWalls;
}

/** Migration / normalizer: validate every room tag's ceiling settings. */
export function sanitizePlanCeilings(d: PlanData): void {
  for (const t of d.roomTags ?? []) {
    const c = t.ceiling;
    if (c === undefined) continue;
    if (!c || typeof c !== 'object') {
      delete t.ceiling;
      continue;
    }
    sanitizeSpec(c);
  }
}

/** "6/12" style pitch text. */
export function pitchText(pitch: number): string {
  const v = Math.round(pitch * 100) / 100;
  return `${v}/12`;
}
