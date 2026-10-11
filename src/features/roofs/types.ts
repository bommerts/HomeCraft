// Roof data: per-wall roof directives (Chief Architect's Wall Specification >
// Roof panel), plan-wide roof defaults (Build Roof dialog), skylights and
// dormers. Roof planes themselves are the shared RoofPlane shape from
// core/shared.ts (plan.roofPlanes), which framing, estimating, IFC and other
// features read.

import type { Vec2 } from '../../core/geometry';
import type { PlanData, PlanSettings } from '../../core/model';
import type { RoofPlane } from '../../core/shared';

/** How an exterior wall shapes the automatic roof above it. */
export interface WallRoofDirectives {
  /** Full Gable Wall: a vertical gable end over the wall instead of a hip. */
  gable?: boolean;
  /** Dutch Gable Wall: hip up to `upperStart`, then a small gable. */
  dutch?: boolean;
  /** High Shed/Gable Wall: the wall under the high side of a shed roof. */
  shedHigh?: boolean;
  /** Pitch (rise in 12) of the plane bearing on this wall; default = plan roof pitch. */
  pitch?: number;
  /** Horizontal overhang beyond the wall's outer face; default = eave (or gable) overhang. */
  overhang?: number;
  /** Second, upper pitch (gambrel, mansard; on a gable wall: half hip). */
  upperPitch?: number;
  /** Height above the floor where the upper pitch (or Dutch gable) starts (top of roof). */
  upperStart?: number;
}

export type SoffitStyle = 'boxed' | 'sloped';

/** A skylight set into a roof plane (rectangle aligned with the plane). */
export interface Skylight {
  id: string;
  levelId: string;
  /** Host roof plane (re-found by position when the roof is rebuilt). */
  planeId: string;
  /** Plan position of the skylight's centre. */
  center: Vec2;
  /** Size across the slope (along the eave). */
  width: number;
  /** Size up the slope, measured along the roof surface. */
  length: number;
  /** Curb + frame height above the roof surface. */
  curb?: number;
}

export type DormerType = 'gable' | 'shed' | 'hip';

/** A dormer standing on a roof plane. */
export interface Dormer {
  id: string;
  levelId: string;
  planeId: string;
  /** Plan point at the middle of the dormer's front wall (outer face). */
  at: Vec2;
  type: DormerType;
  /** Width between the outer faces of the cheek walls. */
  width: number;
  /** Height of the front wall from the main roof surface to the dormer's top plate. */
  wallHeight: number;
  /** Pitch of the dormer roof (rise in 12). */
  pitch: number;
  overhang: number;
  /** Window in the front wall (width 0 = none). */
  windowWidth: number;
  windowHeight: number;
}

declare module '../../core/model' {
  interface Wall {
    /** Roof directives for automatic roofs (exterior walls). */
    roof?: WallRoofDirectives;
  }
  interface PlanSettings {
    /** Default roof pitch, rise in 12. */
    roofPitch?: number;
    eaveOverhang?: number;
    gableOverhang?: number;
    /** Roof assembly thickness (rafter + sheathing + roofing) measured square to the slope. */
    roofThickness?: number;
    /** Rafter depth (2x8 = 7.25") for framing. */
    rafterDepth?: number;
    roofFraming?: 'rafters' | 'trusses';
    roofMaterial?: string;
    fasciaHeight?: number;
    soffit?: SoffitStyle;
    gutters?: boolean;
    /** Rebuild the automatic roof whenever exterior walls or their roof directives change. */
    autoRoof?: boolean;
  }
  interface PlanData {
    skylights?: Skylight[];
    dormers?: Dormer[];
  }
}

declare module '../../core/shared' {
  interface RoofPlane {
    /** Set on the little roof planes that belong to a dormer (rebuilt from the dormer). */
    dormerId?: string;
    /** Permanent openings of a plane (e.g. a courtyard in a flat roof); `holes` adds skylights etc. */
    cutouts?: Vec2[][];
  }
}

export const ROOF_DEFAULTS = {
  roofPitch: 6,
  eaveOverhang: 18,
  gableOverhang: 12,
  roofThickness: 8.75,
  rafterDepth: 7.25,
  roofFraming: 'rafters' as 'rafters' | 'trusses',
  roofMaterial: 'roof-shingle-charcoal',
  fasciaHeight: 7.25,
  soffit: 'boxed' as SoffitStyle,
  gutters: true,
  autoRoof: false,
};

export type RoofSettings = typeof ROOF_DEFAULTS;

/** The plan's roof settings with defaults filled in. */
export function roofSettings(s: Partial<PlanSettings> | undefined): RoofSettings {
  const src = (s ?? {}) as Partial<RoofSettings>;
  const num = (v: unknown, def: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : def);
  return {
    roofPitch: Math.max(0, num(src.roofPitch, ROOF_DEFAULTS.roofPitch)),
    eaveOverhang: Math.max(0, num(src.eaveOverhang, ROOF_DEFAULTS.eaveOverhang)),
    gableOverhang: Math.max(0, num(src.gableOverhang, ROOF_DEFAULTS.gableOverhang)),
    roofThickness: Math.max(0.5, num(src.roofThickness, ROOF_DEFAULTS.roofThickness)),
    rafterDepth: Math.max(1, num(src.rafterDepth, ROOF_DEFAULTS.rafterDepth)),
    roofFraming: src.roofFraming === 'trusses' ? 'trusses' : 'rafters',
    roofMaterial: typeof src.roofMaterial === 'string' && src.roofMaterial ? src.roofMaterial : ROOF_DEFAULTS.roofMaterial,
    fasciaHeight: Math.max(1, num(src.fasciaHeight, ROOF_DEFAULTS.fasciaHeight)),
    soffit: src.soffit === 'sloped' ? 'sloped' : 'boxed',
    gutters: src.gutters !== false,
    autoRoof: src.autoRoof === true,
  };
}

/** Vertical thickness of a roof assembly of square thickness `t` at a pitch. */
export function verticalThickness(t: number, pitch: number): number {
  return t * Math.sqrt(1 + (pitch / 12) * (pitch / 12));
}

/** "6/12", "4 1/2/12" style pitch text (or "Flat"). */
export function pitchText(pitch: number): string {
  if (pitch < 0.01) return 'Flat';
  const q = Math.round(pitch * 4) / 4;
  const whole = Math.floor(q);
  const frac = q - whole;
  const fracText = frac === 0 ? '' : frac === 0.5 ? '½' : frac === 0.25 ? '¼' : '¾';
  return `${whole || !fracText ? whole : ''}${fracText}/12`;
}

export const roofPlanesOf = (d: PlanData): RoofPlane[] => d.roofPlanes ?? [];
export const skylightsOf = (d: PlanData): Skylight[] => d.skylights ?? [];
export const dormersOf = (d: PlanData): Dormer[] => d.dormers ?? [];
