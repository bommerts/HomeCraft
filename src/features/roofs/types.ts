// Roof data: per-wall roof directives (Chief Architect's Wall Specification >
// Roof panel), plan-wide roof defaults (Build Roof dialog), skylights and
// dormers. Roof planes themselves are the shared RoofPlane shape from
// core/shared.ts (plan.roofPlanes), which framing, estimating, IFC and other
// features read.

import type { Vec2 } from '../../core/geometry';
import type { PlanData, PlanSettings } from '../../core/model';
import type { Field } from '../../core/registry';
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
  /** Knee Wall (interior walls): the wall rises to the roof above instead of the ceiling. */
  knee?: boolean;
  /** Extend Slope Downward: the roof plane behind continues down over this bump-out wall. */
  extendDown?: boolean;
  /** Include Frieze is unchecked: no frieze board along this wall. */
  noFrieze?: boolean;
  /** Auto Roof Return (Full Gable Walls). */
  roofReturn?: RoofReturn;
  /**
   * Bay/Box/Bow roof options for the walls of a bump-out [M p.429]: Use
   * Existing Roof (the main roof ignores the bump-out), Extend Existing Roof
   * Over (the main plane continues down over its footprint) or Rectangular
   * Roof Over (a hip roof over its bounding rectangle). Unset: the roof
   * follows the bump-out with hips.
   */
  bayRoof?: BayRoof;
}

export type BayRoof = 'existing' | 'extend' | 'rect';

/** Chief's Auto Roof Return on a gable wall [M p.429, p.875]. */
export interface RoofReturn {
  /** Horizontal length along the gable wall, from the wall corner. */
  length: number;
  /** Distance the return projects past the gable overhang. */
  extend: number;
  /** Gable (vertical end), Hip (hipped end) or Full (across the whole gable). */
  style: 'gable' | 'hip' | 'full';
  /** Sloping top (at the roof pitch) or Flat. */
  sloping: boolean;
  /** Include Shadow Boards / Ridge Caps on the return (default: as Build Roof). */
  shadowBoards?: boolean;
  ridgeCaps?: boolean;
  /** Include Gutters: the eave gutter wraps around onto the return (default off). */
  gutters?: boolean;
}

export const ROOF_RETURN_DEFAULTS: RoofReturn = { length: 24, extend: 0, style: 'hip', sloping: true };

export type SoffitStyle = 'boxed' | 'sloped';
export type SkylightShape = 'rect' | 'circle' | 'oval';

/** A skylight (or a plain roof hole) set into a roof plane, aligned with the plane. */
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
  /** Rectangle (default), circle or oval. */
  shape?: SkylightShape;
  /** Create Shaft to Room Below: drywall sides down to the ceiling of the room below. */
  shaft?: boolean;
  /** A Roof Hole: just the opening, no curb, frame or glass. */
  hole?: boolean;
}

/**
 * A Gable/Roof Line [M p.861]: drawn outside an exterior wall, parallel to
 * it; the automatic roof builds a gable over the wall along its length (a
 * cross gable reaching out to the line).
 */
export interface GableLine {
  id: string;
  levelId: string;
  a: Vec2;
  b: Vec2;
  /** Pitch of the gable's roof planes (default: the plan's pitch). */
  pitch?: number;
  /** Overhang at the gable end (default: the gable overhang). */
  overhang?: number;
  /** Set for a Gable Over Door/Window: the opening it was made for. */
  openingId?: string;
}

/** Chief's dormer roof types (a Barrel is built of planar strips; Curved Eave and Eyebrow are not available). */
export type DormerType = 'gable' | 'shed' | 'hip' | 'gambrel' | 'mansard' | 'barrel';

export const DORMER_TYPES: DormerType[] = ['hip', 'gable', 'shed', 'gambrel', 'mansard', 'barrel'];

/** True for the types with a Second Pitch (Gambrel, Mansard). */
export const twoPitchDormer = (t: DormerType): boolean => t === 'gambrel' || t === 'mansard';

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
  /** Pitch of the dormer roof (rise in 12); for Gambrel and Mansard, the lower (eave) planes. */
  pitch: number;
  /** Second Pitch: the upper planes of a Gambrel or Mansard dormer. */
  upperPitch?: number;
  /** In from Eave: horizontal distance from the lower planes' eave to where the upper pitch starts. */
  inFromEave?: number;
  overhang: number;
  /** Window in the front wall (width 0 = none). */
  windowWidth: number;
  windowHeight: number;
  /** Placed with Auto Floating Dormer (the walls stand on the roof). */
  floating?: boolean;
}

/** The Supply checkboxes of the Build Roof dialog's OPTIONS panel (Materials List lines). */
export interface RoofSupply {
  edgeFlashing: boolean;
  ridgeVent: boolean;
  dripEdgeEave: boolean;
  dripEdgeGable: boolean;
  valleyFlashing: boolean;
}

/** Per-plane overrides of the Build Roof options (Roof Plane Specification > Options...). */
export interface RoofPlaneOptions {
  soffit?: SoffitStyle;
  cut?: 'plumb' | 'square';
  flushEave?: boolean;
  gutters?: boolean;
  frieze?: boolean;
  shadowBoards?: boolean;
  rafterTails?: boolean;
  ridgeCaps?: boolean;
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
    // --- Build Roof dialog, Chief X18 [M p.828-834] (all optional; see ROOF_DEFAULTS)
    /** Pitch in Degrees: pitch fields and plan labels show degrees. */
    roofPitchDegrees?: boolean;
    roofRetainManual?: boolean;
    roofRetainEdited?: boolean;
    /** Raise Off Plate (rafters) / Heel Height (trusses), inches. */
    roofRaiseOffPlate?: number;
    roofHeelHeight?: number;
    /** Raise/Lower All Roof Planes, inches. */
    roofRaiseLower?: number;
    roofIgnoreTopFloor?: boolean;
    /** Same Roof Height at Exterior Walls (overhangs vary with pitch) vs Same Height Eaves (planes move). */
    roofSameHeight?: boolean;
    roofSameEaves?: boolean;
    roofMinAlcove?: number;
    roofCut?: 'plumb' | 'square';
    /** Flush Eave: boxed eaves stop at the gable walls instead of running out to the gable fascia. */
    roofFlushEave?: boolean;
    roofRidgeCaps?: boolean;
    roofGutterStyle?: 'k' | 'half-round';
    roofRafterTails?: boolean;
    roofRafterTailLength?: number;
    roofFrieze?: boolean;
    roofFriezeHeight?: number;
    roofShadowBoards?: boolean;
    roofShadowBoardHeight?: number;
    roofSupply?: Partial<RoofSupply>;
    roofFasciaMaterial?: string;
    /** Roofing for planes flatter than LOW_SLOPE_PITCH (shingles aren't allowed there). */
    roofLowSlopeMaterial?: string;
    roofSoffitMaterial?: string;
    roofGutterMaterial?: string;
    roofCeilingMaterial?: string;
    /** Dormer Defaults for new auto dormers. */
    roofDormerDefaults?: Partial<Omit<Dormer, 'id' | 'levelId' | 'planeId' | 'at'>>;
  }
  interface PlanData {
    skylights?: Skylight[];
    dormers?: Dormer[];
    gableLines?: GableLine[];
  }
}

declare module '../../core/shared' {
  interface RoofPlane {
    /** Set on the little roof planes that belong to a dormer (rebuilt from the dormer). */
    dormerId?: string;
    /** Permanent openings of a plane (e.g. a courtyard in a flat roof); `holes` adds skylights etc. */
    cutouts?: Vec2[][];
    /** Chief's Mark as Edited: an automatic plane the user changed (kept by Retain Edited Roof Planes). */
    edited?: boolean;
    /** Options that differ from the Build Roof defaults for this plane. */
    options?: RoofPlaneOptions;
    /** Exterior walls whose tops this plane cuts (a slope extended down over a bump-out). */
    clipWalls?: string[];
    /** The gable wall an automatic roof return belongs to. */
    returnOf?: string;
  }
}

export interface RoofSettings {
  roofPitch: number;
  eaveOverhang: number;
  gableOverhang: number;
  roofThickness: number;
  rafterDepth: number;
  roofFraming: 'rafters' | 'trusses';
  roofMaterial: string;
  fasciaHeight: number;
  soffit: SoffitStyle;
  gutters: boolean;
  autoRoof: boolean;
  pitchDegrees: boolean;
  retainManual: boolean;
  retainEdited: boolean;
  raiseOffPlate: number;
  heelHeight: number;
  raiseLower: number;
  ignoreTopFloor: boolean;
  sameHeight: boolean;
  sameEaves: boolean;
  minAlcove: number;
  cut: 'plumb' | 'square';
  flushEave: boolean;
  ridgeCaps: boolean;
  gutterStyle: 'k' | 'half-round';
  rafterTails: boolean;
  rafterTailLength: number;
  frieze: boolean;
  friezeHeight: number;
  shadowBoards: boolean;
  shadowBoardHeight: number;
  supply: RoofSupply;
  fasciaMaterial: string;
  lowSlopeMaterial: string;
  soffitMaterial: string;
  gutterMaterial: string;
  ceilingMaterial: string;
}

/** The roof defaults that plans store from the start (older keys; the rest are filled in by roofSettings). */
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

export const SUPPLY_DEFAULTS: RoofSupply = { edgeFlashing: true, ridgeVent: false, dripEdgeEave: true, dripEdgeGable: true, valleyFlashing: true };

/** Chief's Build Roof defaults for the newer settings. */
export const ROOF_OPTION_DEFAULTS = {
  pitchDegrees: false,
  retainManual: true,
  retainEdited: true,
  raiseOffPlate: 0,
  heelHeight: 0,
  raiseLower: 0,
  ignoreTopFloor: false,
  sameHeight: true,
  sameEaves: false,
  minAlcove: 24,
  cut: 'plumb' as 'plumb' | 'square',
  flushEave: false,
  ridgeCaps: true,
  gutterStyle: 'k' as 'k' | 'half-round',
  rafterTails: false,
  rafterTailLength: 8,
  frieze: false,
  friezeHeight: 7.25,
  shadowBoards: false,
  shadowBoardHeight: 3.5,
  fasciaMaterial: 'trim-white',
  lowSlopeMaterial: 'roof-membrane-white',
  soffitMaterial: 'trim-white',
  gutterMaterial: 'trim-white',
  ceilingMaterial: 'paint-ceiling',
};

/** The plan's roof settings with defaults filled in. */
export function roofSettings(s: Partial<PlanSettings> | undefined): RoofSettings {
  const src = (s ?? {}) as Partial<PlanSettings>;
  const num = (v: unknown, def: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : def);
  const str = (v: unknown, def: string): string => (typeof v === 'string' && v ? v : def);
  const D = ROOF_OPTION_DEFAULTS;
  const supply = (src.roofSupply ?? {}) as Partial<RoofSupply>;
  const sameEaves = src.roofSameEaves === true;
  return {
    roofPitch: Math.max(0, num(src.roofPitch, ROOF_DEFAULTS.roofPitch)),
    eaveOverhang: Math.max(0, num(src.eaveOverhang, ROOF_DEFAULTS.eaveOverhang)),
    gableOverhang: Math.max(0, num(src.gableOverhang, ROOF_DEFAULTS.gableOverhang)),
    roofThickness: Math.max(0.5, num(src.roofThickness, ROOF_DEFAULTS.roofThickness)),
    rafterDepth: Math.max(1, num(src.rafterDepth, ROOF_DEFAULTS.rafterDepth)),
    roofFraming: src.roofFraming === 'trusses' ? 'trusses' : 'rafters',
    roofMaterial: str(src.roofMaterial, ROOF_DEFAULTS.roofMaterial),
    fasciaHeight: Math.max(1, num(src.fasciaHeight, ROOF_DEFAULTS.fasciaHeight)),
    soffit: src.soffit === 'sloped' ? 'sloped' : 'boxed',
    gutters: src.gutters !== false,
    autoRoof: src.autoRoof === true,
    pitchDegrees: src.roofPitchDegrees === true,
    retainManual: src.roofRetainManual !== false,
    retainEdited: src.roofRetainEdited !== false,
    raiseOffPlate: Math.max(-24, Math.min(240, num(src.roofRaiseOffPlate, D.raiseOffPlate))),
    heelHeight: Math.max(0, Math.min(240, num(src.roofHeelHeight, D.heelHeight))),
    raiseLower: Math.max(-240, Math.min(480, num(src.roofRaiseLower, D.raiseLower))),
    ignoreTopFloor: src.roofIgnoreTopFloor === true,
    // The two eave rules are exclusive (Same Height Eaves wins).
    sameHeight: !sameEaves && src.roofSameHeight !== false,
    sameEaves,
    minAlcove: Math.max(0, num(src.roofMinAlcove, D.minAlcove)),
    cut: src.roofCut === 'square' ? 'square' : 'plumb',
    flushEave: src.roofFlushEave === true,
    ridgeCaps: src.roofRidgeCaps !== false,
    gutterStyle: src.roofGutterStyle === 'half-round' ? 'half-round' : 'k',
    rafterTails: src.roofRafterTails === true,
    rafterTailLength: Math.max(1, Math.min(48, num(src.roofRafterTailLength, D.rafterTailLength))),
    frieze: src.roofFrieze === true,
    friezeHeight: Math.max(1, Math.min(48, num(src.roofFriezeHeight, D.friezeHeight))),
    shadowBoards: src.roofShadowBoards === true,
    shadowBoardHeight: Math.max(1, Math.min(24, num(src.roofShadowBoardHeight, D.shadowBoardHeight))),
    supply: {
      edgeFlashing: supply.edgeFlashing ?? SUPPLY_DEFAULTS.edgeFlashing,
      ridgeVent: supply.ridgeVent ?? SUPPLY_DEFAULTS.ridgeVent,
      dripEdgeEave: supply.dripEdgeEave ?? SUPPLY_DEFAULTS.dripEdgeEave,
      dripEdgeGable: supply.dripEdgeGable ?? SUPPLY_DEFAULTS.dripEdgeGable,
      valleyFlashing: supply.valleyFlashing ?? SUPPLY_DEFAULTS.valleyFlashing,
    },
    fasciaMaterial: str(src.roofFasciaMaterial, D.fasciaMaterial),
    lowSlopeMaterial: str(src.roofLowSlopeMaterial, D.lowSlopeMaterial),
    soffitMaterial: str(src.roofSoffitMaterial, D.soffitMaterial),
    gutterMaterial: str(src.roofGutterMaterial, D.gutterMaterial),
    ceilingMaterial: str(src.roofCeilingMaterial, D.ceilingMaterial),
  };
}

/**
 * Below this pitch (rise in 12) a roof gets low-slope roofing: asphalt
 * shingles need at least 2/12, so flat and near-flat roofs are membrane,
 * rolled or built-up roofing instead.
 */
export const LOW_SLOPE_PITCH = 2;

/** The roofing a new plane of this pitch gets: the low-slope material below 2/12. */
export function roofingFor(rs: RoofSettings, pitch: number): string {
  return pitch < LOW_SLOPE_PITCH ? rs.lowSlopeMaterial : rs.roofMaterial;
}

/** The settings that apply to one plane: the plan's, with the plane's own Options on top. */
export function planeSettings(rs: RoofSettings, plane: { options?: RoofPlaneOptions }): RoofSettings {
  const o = plane.options;
  if (!o) return rs;
  return {
    ...rs,
    soffit: o.soffit ?? rs.soffit,
    cut: o.cut ?? rs.cut,
    flushEave: o.flushEave ?? rs.flushEave,
    gutters: o.gutters ?? rs.gutters,
    frieze: o.frieze ?? rs.frieze,
    shadowBoards: o.shadowBoards ?? rs.shadowBoards,
    rafterTails: o.rafterTails ?? rs.rafterTails,
    ridgeCaps: o.ridgeCaps ?? rs.ridgeCaps,
  };
}

/** How far the roof sits above the wall top plates (Raise Off Plate or Heel Height, plus Raise/Lower All). */
export function roofRaise(rs: RoofSettings): number {
  return rs.raiseLower + (rs.roofFraming === 'trusses' ? rs.heelHeight : rs.raiseOffPlate);
}

/** Vertical thickness of a roof assembly of square thickness `t` at a pitch. */
export function verticalThickness(t: number, pitch: number): number {
  return t * Math.sqrt(1 + (pitch / 12) * (pitch / 12));
}

/** Pitch (rise in 12) as an angle in degrees, and back. */
export const pitchToDegrees = (pitch: number): number => (Math.atan(pitch / 12) * 180) / Math.PI;
export const degreesToPitch = (deg: number): number => 12 * Math.tan((Math.max(-89, Math.min(89, deg)) * Math.PI) / 180);

/** "6/12", "4 1/2/12" style pitch text (or "Flat"); with `degrees`, "26.57°". */
export function pitchText(pitch: number, degrees = false): string {
  if (pitch < 0.01) return 'Flat';
  if (degrees) return `${(Math.round(pitchToDegrees(pitch) * 100) / 100).toString()}°`;
  const q = Math.round(pitch * 4) / 4;
  const whole = Math.floor(q);
  const frac = q - whole;
  const fracText = frac === 0 ? '' : frac === 0.5 ? '½' : frac === 0.25 ? '¼' : '¾';
  return `${whole || !fracText ? whole : ''}${fracText}/12`;
}

/**
 * A pitch field as Chief shows it: "x in 12" or, with Pitch in Degrees, an
 * angle. `set` always receives rise in 12.
 */
export function pitchField(label: string, pitch: number, degrees: boolean, set: (pitch: number) => void, opts: { min?: number; max?: number } = {}): Field {
  const min = opts.min ?? 0;
  const max = opts.max ?? 48;
  if (degrees) {
    return {
      kind: 'number',
      label,
      value: Math.round(pitchToDegrees(pitch) * 100) / 100,
      min: Math.round(pitchToDegrees(min) * 100) / 100,
      max: Math.round(pitchToDegrees(max) * 100) / 100,
      step: 0.5,
      unit: '°',
      set: (v) => set(Math.round(degreesToPitch(v) * 1e6) / 1e6),
    };
  }
  return { kind: 'number', label, value: Math.round(pitch * 1000) / 1000, min, max, step: 0.5, unit: '/12', set };
}

export const roofPlanesOf = (d: PlanData): RoofPlane[] => d.roofPlanes ?? [];
export const skylightsOf = (d: PlanData): Skylight[] => d.skylights ?? [];
export const dormersOf = (d: PlanData): Dormer[] => d.dormers ?? [];
export const gableLinesOf = (d: PlanData): GableLine[] => d.gableLines ?? [];
