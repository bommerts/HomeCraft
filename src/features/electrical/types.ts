// Data owned by the Electrical feature: wiring connections between devices
// (plan.wires) and the plan's electrical defaults (settings.electrical).
// Devices themselves (outlets, switches, light fixtures...) are ordinary
// library objects (PlacedObject) whose catalog ids are listed in items.ts.

/**
 * An electrical connection drawn with the Wire tool: a switch leg, a
 * traveler between switches, or a daisy-chain link between loads. `from` and
 * `to` are PlacedObject ids on the same level.
 */
export interface Wire {
  id: string;
  levelId: string;
  from: string;
  to: string;
}

/** Plan defaults for the electrical tools (Edit > Default Settings > Electrical). */
export interface ElectricalSettings {
  /** Height of outlets and jacks to their centre above the floor. */
  outletHeight: number;
  /** Height of switches, thermostats and doorbells to their centre. */
  switchHeight: number;
  /** Height to centre of outlets placed over base cabinets / vanities. */
  counterHeight: number;
  /** Height to centre of garage outlets placed by Auto Place Outlets. */
  garageHeight: number;
  /** Auto Place Lights also adds a switch by each door and wires it. */
  autoSwitches: boolean;
}

export const ELECTRICAL_DEFAULTS: ElectricalSettings = {
  outletHeight: 14,
  switchHeight: 48,
  counterHeight: 42,
  garageHeight: 48,
  autoSwitches: true,
};

declare module '../../core/model' {
  interface PlanData {
    /** Electrical connections (see features/electrical/types.ts). */
    wires?: Wire[];
  }
  interface PlanSettings {
    /** Electrical tool defaults (see features/electrical/types.ts). */
    electrical?: Partial<ElectricalSettings>;
  }
}

const num = (v: unknown, fallback: number, min: number, max: number): number => {
  const n = Number(v);
  return Number.isFinite(n) ? Math.max(min, Math.min(max, n)) : fallback;
};

/** The plan's electrical defaults with every field filled in and sane. */
export function electricalSettings(settings: { electrical?: Partial<ElectricalSettings> }): ElectricalSettings {
  const e = settings.electrical ?? {};
  const D = ELECTRICAL_DEFAULTS;
  return {
    outletHeight: num(e.outletHeight, D.outletHeight, 2, 120),
    switchHeight: num(e.switchHeight, D.switchHeight, 2, 120),
    counterHeight: num(e.counterHeight, D.counterHeight, 2, 120),
    garageHeight: num(e.garageHeight, D.garageHeight, 2, 120),
    autoSwitches: e.autoSwitches === undefined ? D.autoSwitches : !!e.autoSwitches,
  };
}
