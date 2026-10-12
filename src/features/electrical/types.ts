// Data owned by the Electrical feature: wiring connections between devices
// (plan.wires), the plan's electrical defaults (settings.electrical: Chief's
// Electrical Defaults and Electrical Connection Defaults dialogs), light sets
// (plan.lightSets, Chief's Adjust Lights dialog) and the wall a wall-mounted
// device hangs on (PlacedObject.elecWall). Devices themselves (outlets,
// switches, light fixtures...) are ordinary library objects (PlacedObject)
// whose catalog ids are listed in ids.ts.

import { ID } from './ids';

/**
 * An electrical connection drawn with the Electrical Connection tool: a
 * switch leg, a traveler between switches, or a daisy-chain link between
 * loads. `from` and `to` are PlacedObject ids on the same level.
 */
export interface Wire {
  id: string;
  levelId: string;
  from: string;
  to: string;
  /** Curvature: how far the arc's middle bows off the straight line, as a fraction of its length (signed). Default: the Connection Defaults ratio. */
  bow?: number;
  /** Label text shown at the middle of the connection (Label panel). */
  label?: string;
}

/** Chief's Default Library Objects: the object each Electrical tool places, by tool and placement [M p.691]. */
export interface ElectricalLibrary {
  /** 110V Outlet tool on a wall. */
  outlet110: string;
  /** GFCI Outlet tool (and 110V outlets over counters / in wet rooms). */
  outletGfci: string;
  /** 220V Outlet tool. */
  outlet220: string;
  /** Outlets clicked in the middle of a room. */
  outletFloor: string;
  /** Outlets outside or in exterior rooms. */
  outletExterior: string;
  /** Switch tool. */
  switch: string;
  /** Switches outside or in exterior rooms. */
  switchExterior: string;
  /** Light tool away from walls. */
  lightCeiling: string;
  /** Light tool near a wall. */
  lightWall: string;
  /** Light tool on an exterior wall. */
  lightExterior: string;
  /** Light tool outside, away from walls. */
  lightPath: string;
  /** The light Auto Place Outlets puts above each sink. */
  lightSink: string;
}

export type LibrarySlot = keyof ElectricalLibrary;

/** Line style of Electrical Connection splines (Electrical Connection Defaults > Line Style). */
export type WireLineStyle = 'dashed' | 'dotted' | 'solid';

/** Plan defaults for the electrical tools (Edit > Default Settings > Electrical). */
export interface ElectricalSettings {
  /** Use Default Heights: tools place wall devices at these heights (else at their symbol's own height). */
  useDefaultHeights: boolean;
  /** Height of outlets and jacks to their centre above the floor. */
  outletHeight: number;
  /** Height of switches, thermostats and doorbells to their centre. */
  switchHeight: number;
  /** Outlets and switches above base cabinets: centre height above the countertop. */
  aboveCabinet: number;
  /** Outlets and switches on the side of a cabinet: centre height above the cabinet's bottom. */
  cabinetSide: number;
  /** Height to centre of garage outlets placed by Auto Place Outlets. */
  garageHeight: number;
  /** Auto Place Lights also adds a switch by each door and wires it. */
  autoSwitches: boolean;
  /** Default Library Objects. */
  library: ElectricalLibrary;
  /** Settings of each default object (Edit… / Set as Default): light output, switch auto type... applied to new objects. */
  libraryProps: Partial<Record<LibrarySlot, Record<string, unknown>>>;
  /** Electrical Connection Defaults: curvature ratio of new connections (Spline panel). */
  curvature: number;
  /** Electrical Connection Defaults: Line Style panel. */
  lineStyle: WireLineStyle;
  lineColor: string;
  /** Electrical Connection Defaults: Label panel (show connection labels). */
  showLabels: boolean;
  /** Lighting mode of 3D views: automatic (closest/brightest lights) or a Light Set id. */
  lightSet: string | null;
}

export const DEFAULT_LIBRARY: ElectricalLibrary = {
  outlet110: ID.outletDuplex,
  outletGfci: ID.outletGfci,
  outlet220: ID.outletRange,
  outletFloor: ID.outletFloor,
  outletExterior: ID.outletWp,
  switch: ID.switch1,
  switchExterior: ID.switchWp,
  lightCeiling: ID.flush,
  lightWall: ID.sconce,
  lightExterior: ID.lantern,
  lightPath: ID.pathLight,
  lightSink: ID.recessed4,
};

export const ELECTRICAL_DEFAULTS: ElectricalSettings = {
  useDefaultHeights: true,
  outletHeight: 14,
  switchHeight: 48,
  aboveCabinet: 6,
  cabinetSide: 32,
  garageHeight: 48,
  autoSwitches: true,
  library: DEFAULT_LIBRARY,
  libraryProps: {},
  curvature: 0.2,
  lineStyle: 'dashed',
  lineColor: '#3a3732',
  showLabels: true,
  lightSet: null,
};

/** Countertop height assumed when a cabinet's own height is unknown. */
export const COUNTER_TOP = 36;

/** A Light Set (Adjust Lights): which fixtures are on, and their brightness, when the set is in use. */
export interface LightSet {
  id: string;
  name: string;
  /** Object id -> on. Fixtures not listed are off. */
  on: Record<string, boolean>;
  /** Object id -> brightness in percent (default 100). */
  brightness?: Record<string, number>;
}

/** The wall a wall-mounted device hangs on, and that wall's geometry when the device was last placed on it. */
export interface WallAttachment {
  wall: string;
  /** Wall ends and thickness the device was positioned against. */
  a: { x: number; y: number };
  b: { x: number; y: number };
  t: number;
}

declare module '../../core/model' {
  interface PlanData {
    /** Electrical connections (see features/electrical/types.ts). */
    wires?: Wire[];
    /** Light Sets (Adjust Lights, see features/electrical/types.ts). */
    lightSets?: LightSet[];
  }
  interface PlanSettings {
    /** Electrical tool defaults (see features/electrical/types.ts). */
    electrical?: Partial<ElectricalSettings> & { counterHeight?: number };
  }
  interface PlacedObject {
    /** Wall-mounted electrical devices: the wall they hang on (features/electrical/wallattach.ts). */
    elecWall?: WallAttachment;
  }
}

const num = (v: unknown, fallback: number, min: number, max: number): number => {
  const n = Number(v);
  return Number.isFinite(n) && v !== null && v !== '' ? Math.max(min, Math.min(max, n)) : fallback;
};

const str = (v: unknown, fallback: string): string => (typeof v === 'string' && v ? v : fallback);

/** The plan's electrical defaults with every field filled in and sane. */
export function electricalSettings(settings: { electrical?: Partial<ElectricalSettings> & { counterHeight?: number } }): ElectricalSettings {
  const e = settings.electrical ?? {};
  const D = ELECTRICAL_DEFAULTS;
  const lib = (e.library ?? {}) as Partial<ElectricalLibrary>;
  const library = {} as ElectricalLibrary;
  for (const k of Object.keys(DEFAULT_LIBRARY) as LibrarySlot[]) library[k] = str(lib[k], DEFAULT_LIBRARY[k]);
  // Older plans stored the counter outlet height from the floor (counterHeight).
  const legacyAbove = Number.isFinite(Number(e.counterHeight)) && e.counterHeight !== undefined ? Number(e.counterHeight) - COUNTER_TOP : undefined;
  const style = e.lineStyle === 'solid' || e.lineStyle === 'dotted' || e.lineStyle === 'dashed' ? e.lineStyle : D.lineStyle;
  return {
    useDefaultHeights: e.useDefaultHeights === undefined ? D.useDefaultHeights : !!e.useDefaultHeights,
    outletHeight: num(e.outletHeight, D.outletHeight, 2, 120),
    switchHeight: num(e.switchHeight, D.switchHeight, 2, 120),
    aboveCabinet: num(e.aboveCabinet ?? legacyAbove, D.aboveCabinet, 0, 60),
    cabinetSide: num(e.cabinetSide, D.cabinetSide, 2, 96),
    garageHeight: num(e.garageHeight, D.garageHeight, 2, 120),
    autoSwitches: e.autoSwitches === undefined ? D.autoSwitches : !!e.autoSwitches,
    library,
    libraryProps: libraryProps(e.libraryProps),
    curvature: num(e.curvature, D.curvature, 0, 1),
    lineStyle: style,
    lineColor: /^#[0-9a-f]{3,8}$/i.test(String(e.lineColor ?? '')) ? String(e.lineColor) : D.lineColor,
    showLabels: e.showLabels === undefined ? D.showLabels : !!e.showLabels,
    lightSet: typeof e.lightSet === 'string' && e.lightSet ? e.lightSet : null,
  };
}

function libraryProps(v: unknown): Partial<Record<LibrarySlot, Record<string, unknown>>> {
  const out: Partial<Record<LibrarySlot, Record<string, unknown>>> = {};
  if (!v || typeof v !== 'object') return out;
  for (const k of Object.keys(DEFAULT_LIBRARY) as LibrarySlot[]) {
    const p = (v as Record<string, unknown>)[k];
    if (p && typeof p === 'object' && !Array.isArray(p)) out[k] = { ...(p as Record<string, unknown>) };
  }
  return out;
}

/** Height to centre of an outlet over a base cabinet whose countertop is at `top`. */
export function counterOutletHeight(s: ElectricalSettings, top = COUNTER_TOP): number {
  return top + s.aboveCabinet;
}

/** Dash pattern of a connection line style (screen px at 1:1). */
export function wireDash(style: WireLineStyle): number[] | undefined {
  return style === 'solid' ? undefined : style === 'dotted' ? [1.2, 2.4] : [5, 3];
}
