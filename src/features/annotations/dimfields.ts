// Field builders shared by the Dimension Defaults dialog and the Dimension
// Line Specification dialog: number formats, locate settings, arrows.

import type { Field } from '../../core/registry';
import { formatDimNumber } from './dimgeom';
import { ARROW_OPTIONS } from './arrows';
import type { DimFormat, LocateSettings } from './types';

export const UNIT_OPTIONS: { value: DimFormat['units']; label: string }[] = [
  { value: 'default', label: 'Preferences (default)' },
  { value: 'ft-in', label: "Feet and Inches (12'-6\")" },
  { value: 'in', label: 'Inches (150")' },
  { value: 'ft', label: "Decimal Feet (12.5')" },
  { value: 'mm', label: 'Millimeters' },
  { value: 'cm', label: 'Centimeters' },
  { value: 'm', label: 'Meters' },
];

export const FRACTION_OPTIONS = [
  { value: '0', label: 'Preferences (default)' },
  { value: '1', label: '1"' },
  { value: '2', label: '1/2"' },
  { value: '4', label: '1/4"' },
  { value: '8', label: '1/8"' },
  { value: '16', label: '1/16"' },
  { value: '32', label: '1/32"' },
  { value: '64', label: '1/64"' },
];

/** Fields for a number format (Chief's PRIMARY / SECONDARY FORMAT panels). */
export function formatFields(f: DimFormat, set: (patch: Partial<DimFormat>) => void, opts: { angular?: boolean } = {}): Field[] {
  const metric = f.units === 'mm' || f.units === 'cm' || f.units === 'm' || f.units === 'ft';
  const fields: Field[] = [
    { kind: 'select', label: 'Units', value: f.units, options: UNIT_OPTIONS, set: (v) => set({ units: v as DimFormat['units'] }) },
    { kind: 'checkbox', label: 'Unit Indicators', value: f.indicators, set: (v) => set({ indicators: v }) },
    { kind: 'checkbox', label: 'Leading Zeros', value: f.leadingZeros, set: (v) => set({ leadingZeros: v }) },
    { kind: 'checkbox', label: 'Trailing Zeros', value: f.trailingZeros, set: (v) => set({ trailingZeros: v }) },
  ];
  if (f.units === 'default' || f.units === 'ft-in') {
    fields.push({ kind: 'checkbox', label: 'Display as Inches', value: f.asInches, set: (v) => set({ asInches: v }) });
    if (f.asInches) fields.push({ kind: 'length', label: 'Less Than or Equal To', value: f.asInchesBelow, min: 0, max: 600, set: (v) => set({ asInchesBelow: v }) });
  }
  if (metric) fields.push({ kind: 'number', label: 'Decimal Places', value: f.decimals, min: 0, max: 8, step: 1, set: (v) => set({ decimals: Math.round(v) }) });
  else fields.push({ kind: 'select', label: 'Smallest Fraction', value: String(f.fraction), options: FRACTION_OPTIONS, set: (v) => set({ fraction: Number(v) }) });
  if (opts.angular) fields.push({ kind: 'number', label: 'Angle Decimal Places', value: f.angleDecimals, min: 0, max: 4, step: 1, set: (v) => set({ angleDecimals: Math.round(v) }) });
  fields.push({ kind: 'info', label: 'Example', value: `${formatDimNumber(150.5, f)}  ·  ${formatDimNumber(6.375, f)}  ·  ${formatDimNumber(144, f)}` });
  return fields;
}

/** Fields for one Locate panel. */
export function locateFields(o: LocateSettings, set: (patch: Partial<LocateSettings>) => void): { title: string; fields: Field[] }[] {
  const cb = (label: string, key: keyof LocateSettings): Field => ({ kind: 'checkbox', label, value: !!o[key], set: (v) => set({ [key]: v } as Partial<LocateSettings>) });
  return [
    {
      title: 'Walls',
      fields: [
        {
          kind: 'select',
          label: 'Locate Walls At',
          value: o.walls,
          options: [
            { value: 'surfaces', label: 'Surfaces' },
            { value: 'none', label: 'None' },
          ],
          set: (v) => set({ walls: v as LocateSettings['walls'] }),
        },
        cb('Exterior: Primary Side (outside)', 'extPrimary'),
        cb('Exterior: Secondary Side (inside)', 'extSecondary'),
        cb('Interior: Primary Side', 'intPrimary'),
        cb('Interior: Secondary Side', 'intSecondary'),
        cb('Interior: Centers', 'intCenters'),
        cb('Display Wall Widths', 'wallWidths'),
      ],
    },
    {
      title: 'Locate Objects',
      fields: [
        cb('Openings', 'openings'),
        cb('Openings: Sides', 'openSides'),
        cb('Openings: Centers', 'openCenters'),
        cb('Openings: Rough Opening', 'openRough'),
        cb('Cabinets, Fixtures and Furniture', 'objects'),
        cb('Objects: Sides', 'objSides'),
        cb('Objects: Centers', 'objCenters'),
        cb('CAD Objects', 'cad'),
        cb('CAD: Lines/Sides', 'cadLines'),
        cb('CAD: Ends/Corners', 'cadEnds'),
      ],
    },
  ];
}

export function arrowSelect(value: string, set: (v: string) => void, withDefault?: string): Field {
  return {
    kind: 'select',
    label: 'Arrow Style',
    value,
    options: [...(withDefault ? [{ value: 'default', label: `Default (${withDefault})` }] : []), ...ARROW_OPTIONS],
    set,
  };
}
