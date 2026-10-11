// Stair data: the plan.stairs collection (straight, L, U, winder, spiral and
// curved stairs, ramps and landings), plan-wide stair defaults, railing
// fields on walls, and the riser/tread arithmetic. Pure: no DOM, no three.js.

import type { PlanData } from '../../core/model';

export type StairType = 'straight' | 'l' | 'u' | 'winder' | 'spiral' | 'curved' | 'ramp' | 'landing';
export type RailStyle = 'balusters' | 'solid' | 'glass' | 'cable';
export type StringerStyle = 'closed' | 'open' | 'center';
export type Turn = 'left' | 'right';

export interface Stair {
  id: string;
  levelId: string;
  type: StairType;
  /**
   * Reference point in plan inches. Straight, L, U, winder stairs and ramps:
   * the centre of the bottom edge (the first riser line). Spiral and curved
   * stairs: the centre of the arc. Landings: the centre of the platform.
   */
  x: number;
  y: number;
  /** Plan rotation of the "up" direction, radians clockwise on screen; 0 climbs toward the top of the screen. */
  rotation: number;
  /** Width of the stair (spiral/curved: tread length from the inner to the outer radius). Landings: size across. */
  width: number;
  /** Tread depth (run per tread, nosing excluded). Curved: measured on the walkline. */
  tread: number;
  /** Tread overhang past the riser. */
  nosing: number;
  treadThickness?: number;
  /** Fixed number of risers; absent = best fit for the total rise. */
  risers?: number;
  /** Custom total rise (landings: the platform height); absent = automatic. */
  rise?: number;
  /** L, U, winder, spiral and curved stairs: which way the stair turns going up. Default 'right'. */
  turn?: Turn;
  /** L, U and winder stairs: risers up to the landing (or to the first winder); absent = balanced. */
  split?: number;
  /** U stairs: clear gap between the two flights. */
  gap?: number;
  /** Spiral and curved stairs: inner radius (the centre column for a spiral). */
  innerRadius?: number;
  /** Spiral stairs: degrees of turn per tread. */
  treadAngle?: number;
  /** Ramps: run length. Landings: depth along the up direction. */
  length?: number;
  openRisers?: boolean;
  stringers?: StringerStyle;
  /** Railing on the climber's left / right side (landings: railings on open sides). */
  railLeft?: boolean;
  railRight?: boolean;
  railStyle?: RailStyle;
  /** Handrail height above the nosing line (guards on landings use the same height). */
  railHeight?: number;
  /** Show the upper part of the stair, with DN, on the floor above. Default true. */
  displayAbove?: boolean;
  /** Cut a stairwell in the floor above (with guard railings). Default true. */
  autoStairwell?: boolean;
  /** Draw a break line about 4' above the floor. Default true. */
  breakline?: boolean;
}

/** Plan-wide defaults for new stairs (Default Settings > Stairs and Ramps). */
export interface StairDefaults {
  width: number;
  tread: number;
  nosing: number;
  railHeight: number;
  railStyle: RailStyle;
  stringers: StringerStyle;
  /** Best fit: the riser height closest to this... */
  targetRiser: number;
  /** ...without exceeding this. */
  maxRiser: number;
  /** Headroom kept clear under the floor above when cutting stairwells. */
  headroom: number;
}

declare module '../../core/model' {
  interface PlanData {
    stairs?: Stair[];
  }
  interface PlanSettings {
    stairs?: StairDefaults;
  }
  interface Wall {
    /** Railing walls: infill style. Default 'balusters'. */
    railStyle?: RailStyle;
    /** Railing walls: baluster spacing on centre. Default 4". */
    balusterSpacing?: number;
    /** Railing walls: maximum spacing of intermediate newel posts; 0 = posts only at ends and corners. Default 72". */
    newelSpacing?: number;
  }
}

export const STAIR_DEFAULTS: StairDefaults = {
  width: 36,
  tread: 10.5,
  nosing: 1,
  railHeight: 36,
  railStyle: 'balusters',
  stringers: 'closed',
  targetRiser: 7,
  maxRiser: 7.75,
  headroom: 80,
};

/** Spiral stairs use steeper risers (codes allow up to 9 1/2"). */
export const SPIRAL_TARGET_RISER = 8.25;
export const SPIRAL_MAX_RISER = 9.5;
/** Ramps: 1:12 slope, 30" maximum rise for a single run. */
export const RAMP_SLOPE = 1 / 12;
export const RAMP_MAX_RISE = 30;
export const LANDING_SIZE = 39;
export const TREAD_THICKNESS = 1;

export const TYPE_LABELS: Record<StairType, string> = {
  straight: 'Straight Stair',
  l: 'L-Shaped Stair',
  u: 'U-Shaped Stair',
  winder: 'Winder Stair',
  spiral: 'Spiral Stair',
  curved: 'Curved Stair',
  ramp: 'Ramp',
  landing: 'Landing',
};

export const RAIL_STYLE_LABELS: Record<RailStyle, string> = {
  balusters: 'Balusters',
  solid: 'Solid half-wall',
  glass: 'Glass panels',
  cable: 'Cable rail',
};

/** The plan's stair defaults (filled with the built-in values). */
export function stairDefaults(d: Pick<PlanData, 'settings'>): StairDefaults {
  return { ...STAIR_DEFAULTS, ...(d.settings.stairs ?? {}) };
}

export const isStairType = (t: unknown): t is StairType =>
  t === 'straight' || t === 'l' || t === 'u' || t === 'winder' || t === 'spiral' || t === 'curved' || t === 'ramp' || t === 'landing';

/** Stairs with a flight of treads (not ramps or landings). */
export const hasTreads = (s: Pick<Stair, 'type'>): boolean => s.type !== 'ramp' && s.type !== 'landing';
export const isArc = (s: Pick<Stair, 'type'>): boolean => s.type === 'spiral' || s.type === 'curved';
export const isTurning = (s: Pick<Stair, 'type'>): boolean => s.type === 'l' || s.type === 'u' || s.type === 'winder' || isArc(s);

// ---------------------------------------------------------------------------
// Riser arithmetic

/**
 * Best-fit number of risers for a total rise: the count whose riser height is
 * closest to `target` without exceeding `max`.
 */
export function bestFitRisers(rise: number, target = STAIR_DEFAULTS.targetRiser, max = STAIR_DEFAULTS.maxRiser): number {
  if (!(rise > 0)) return 1;
  const nMin = Math.max(1, Math.ceil(rise / max - 1e-9));
  let best = nMin;
  let bestErr = Math.abs(rise / nMin - target);
  for (let n = nMin + 1; n <= nMin + 200; n++) {
    const err = Math.abs(rise / n - target);
    if (err < bestErr - 1e-9) {
      best = n;
      bestErr = err;
    } else if (rise / n < target) break;
  }
  return best;
}

/** Number of risers a stair uses for a total rise (its fixed count or the best fit). */
export function riserCount(s: Pick<Stair, 'type' | 'risers'>, rise: number, defaults: StairDefaults = STAIR_DEFAULTS): number {
  if (s.risers && s.risers >= 1) return Math.round(s.risers);
  if (s.type === 'spiral') return bestFitRisers(rise, SPIRAL_TARGET_RISER, SPIRAL_MAX_RISER);
  return bestFitRisers(rise, defaults.targetRiser, defaults.maxRiser);
}

/** Treads (excluding landings) for n risers: one fewer than the risers, less one per landing. */
export function treadCount(type: StairType, n: number): number {
  if (type === 'l' || type === 'u') return Math.max(0, n - 2);
  if (type === 'ramp' || type === 'landing') return 0;
  return Math.max(0, n - 1);
}

/** Minimum risers a stair type needs (two flights, or a flight around three winders). */
export function minRisers(type: StairType): number {
  if (type === 'l' || type === 'u') return 3;
  if (type === 'winder') return 5;
  return 1;
}

/** Risers before the landing / first winder (balanced unless set). */
export function splitOf(s: Pick<Stair, 'type' | 'split'>, n: number): number {
  const lo = 1;
  const hi = s.type === 'winder' ? n - 3 : n - 1;
  const want = s.split ?? (s.type === 'winder' ? Math.ceil((n - 2) / 2) : Math.round(n / 2));
  return Math.max(lo, Math.min(hi, Math.round(want)));
}

/** Default landing height for a level: the riser nearest the middle of a full-height stair. */
export function defaultLandingHeight(floorToFloor: number, defaults: StairDefaults = STAIR_DEFAULTS): number {
  const n = bestFitRisers(floorToFloor, defaults.targetRiser, defaults.maxRiser);
  return Math.round(n / 2) * (floorToFloor / n);
}

/** A new stair of a type with the plan's defaults. */
export function makeStair(d: Pick<PlanData, 'settings'>, type: StairType, id: string, levelId: string, x: number, y: number, rotation = 0): Stair {
  const def = stairDefaults(d);
  const s: Stair = {
    id,
    levelId,
    type,
    x,
    y,
    rotation,
    width: def.width,
    tread: def.tread,
    nosing: def.nosing,
    railLeft: true,
    railRight: true,
    railStyle: def.railStyle,
    railHeight: def.railHeight,
    stringers: def.stringers,
  };
  switch (type) {
    case 'spiral':
      s.innerRadius = 2.25;
      s.width = 27.75;
      s.treadAngle = 30;
      s.turn = 'right';
      // A spiral has one (outer) rail; the centre column takes the inner side.
      // Spiral kits have open risers.
      s.nosing = 0;
      s.openRisers = true;
      break;
    case 'curved':
      s.innerRadius = 48;
      s.turn = 'right';
      break;
    case 'l':
    case 'winder':
    case 'u':
      s.turn = 'right';
      if (type === 'u') s.gap = 4;
      break;
    case 'ramp':
      s.length = RAMP_MAX_RISE / RAMP_SLOPE;
      s.width = 42;
      s.tread = 0;
      s.nosing = 0;
      break;
    case 'landing':
      s.width = LANDING_SIZE;
      s.length = LANDING_SIZE;
      s.tread = 0;
      s.nosing = 0;
      s.railLeft = false;
      s.railRight = false;
      break;
    default:
      break;
  }
  return s;
}

/** Fill missing or invalid fields of a loaded stair (returns null when unusable). */
export function sanitizeStair(raw: unknown, levelIds: Set<string>, fallbackLevel: string): Stair | null {
  if (!raw || typeof raw !== 'object') return null;
  const s = raw as Partial<Stair> & Record<string, unknown>;
  const num = (v: unknown, f: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : f);
  const type: StairType = isStairType(s.type) ? s.type : 'straight';
  const out = { ...s } as Stair;
  out.id = String(s.id ?? '');
  if (!out.id) return null;
  out.type = type;
  out.levelId = s.levelId && levelIds.has(String(s.levelId)) ? String(s.levelId) : fallbackLevel;
  out.x = num(s.x, 0);
  out.y = num(s.y, 0);
  out.rotation = num(s.rotation, 0);
  out.width = Math.max(6, num(s.width, type === 'landing' ? LANDING_SIZE : STAIR_DEFAULTS.width));
  out.tread = Math.max(0, num(s.tread, hasTreads({ type }) ? STAIR_DEFAULTS.tread : 0));
  out.nosing = Math.max(0, num(s.nosing, hasTreads({ type }) ? STAIR_DEFAULTS.nosing : 0));
  if (s.turn !== 'left' && s.turn !== 'right') delete out.turn;
  for (const k of ['risers', 'rise', 'split', 'gap', 'innerRadius', 'treadAngle', 'length', 'railHeight', 'treadThickness'] as const) {
    if (out[k] !== undefined && !(typeof out[k] === 'number' && Number.isFinite(out[k] as number))) delete out[k];
  }
  if (out.railStyle && !(out.railStyle in RAIL_STYLE_LABELS)) delete out.railStyle;
  if (out.stringers && out.stringers !== 'closed' && out.stringers !== 'open' && out.stringers !== 'center') delete out.stringers;
  return out;
}

/** Clamp a stair's values to buildable ranges (in place). */
export function clampStair(s: Stair): void {
  s.width = Math.min(240, Math.max(12, s.width));
  if (hasTreads(s)) {
    s.tread = Math.min(30, Math.max(4, s.tread || STAIR_DEFAULTS.tread));
    s.nosing = Math.min(3, Math.max(0, s.nosing));
  }
  if (s.risers !== undefined) s.risers = Math.min(80, Math.max(minRisers(s.type), Math.round(s.risers)));
  if (s.rise !== undefined) s.rise = Math.min(600, Math.max(1, s.rise));
  if (s.split !== undefined) s.split = Math.max(1, Math.round(s.split));
  if (s.gap !== undefined) s.gap = Math.min(120, Math.max(0, s.gap));
  if (s.innerRadius !== undefined) s.innerRadius = Math.min(600, Math.max(s.type === 'spiral' ? 1 : 6, s.innerRadius));
  if (s.treadAngle !== undefined) s.treadAngle = Math.min(60, Math.max(10, s.treadAngle));
  if (s.length !== undefined) s.length = Math.min(1200, Math.max(12, s.length));
  if (s.railHeight !== undefined) s.railHeight = Math.min(60, Math.max(24, s.railHeight));
  if (s.treadThickness !== undefined) s.treadThickness = Math.min(4, Math.max(0.5, s.treadThickness));
}
