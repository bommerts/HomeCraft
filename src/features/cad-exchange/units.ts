// Drawing units for DXF exchange ($INSUNITS) and conversion to inches.

export type CadUnit = 'in' | 'ft' | 'mm' | 'cm' | 'm' | 'yd';

export const CAD_UNITS: { id: CadUnit; label: string; inches: number; insunits: number }[] = [
  { id: 'in', label: 'Inches', inches: 1, insunits: 1 },
  { id: 'ft', label: 'Feet', inches: 12, insunits: 2 },
  { id: 'mm', label: 'Millimetres', inches: 1 / 25.4, insunits: 4 },
  { id: 'cm', label: 'Centimetres', inches: 1 / 2.54, insunits: 5 },
  { id: 'm', label: 'Metres', inches: 1 / 0.0254, insunits: 6 },
  { id: 'yd', label: 'Yards', inches: 36, insunits: 10 },
];

/** Inches per drawing unit. */
export function inchesPer(unit: CadUnit): number {
  return CAD_UNITS.find((u) => u.id === unit)?.inches ?? 1;
}

export function unitLabel(unit: CadUnit): string {
  return CAD_UNITS.find((u) => u.id === unit)?.label ?? unit;
}

/** $INSUNITS code for a unit. */
export function insunitsOf(unit: CadUnit): number {
  return CAD_UNITS.find((u) => u.id === unit)?.insunits ?? 1;
}

/** The unit an $INSUNITS code names, or null when unitless/unsupported. */
export function unitFromInsunits(code: number): CadUnit | null {
  return CAD_UNITS.find((u) => u.insunits === code)?.id ?? null;
}

/**
 * Units to assume for a drawing: $INSUNITS when set, else a guess from the
 * drawing's size and $MEASUREMENT (0 imperial, 1 metric). A house is roughly
 * 40–80 ft, 500–1000 in, 12–25 m or 12 000–25 000 mm across.
 */
export function detectUnits(insunits: number, measurement: number, extentSize: number): CadUnit {
  const named = unitFromInsunits(insunits);
  if (named) return named;
  if (!(extentSize > 0)) return measurement === 1 ? 'mm' : 'in';
  if (measurement === 1) return extentSize < 200 ? 'm' : extentSize < 5000 ? 'cm' : 'mm';
  return extentSize < 200 ? 'ft' : extentSize < 5000 ? 'in' : 'mm';
}
