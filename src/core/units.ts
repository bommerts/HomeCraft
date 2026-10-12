// All model lengths are stored in inches. These helpers convert to and from
// the text people type and read, following the user's unit preference
// (set with setUnitSystem, which core/prefs.ts calls on startup and change).
//
// parseLength always accepts imperial input with foot/inch marks (12'6,
// 12' 6 1/2", 150") and metric suffixes (3.2m, 320cm, 3200mm) whatever the
// current system is; bare numbers are in the current system's unit
// (inches for 'ft-in' and 'in').

import type { UnitSystem } from './app';

export type { UnitSystem };

let system: UnitSystem = 'ft-in';
let fractionSteps = 8; // display precision for imperial fractions

/** Set the display/parse unit system and imperial fraction precision (2, 4, 8, 16...). */
export function setUnitSystem(units: UnitSystem, fraction = fractionSteps): void {
  system = units;
  fractionSteps = Math.max(1, Math.round(fraction) || 8);
}

export function unitSystem(): UnitSystem {
  return system;
}

/** Current imperial fraction precision (2, 4, 8, 16...). */
export function fractionPrecision(): number {
  return fractionSteps;
}

let metricDecimalPlaces: number | null = null; // null = 0 for mm, 1 for cm, 3 for m

/**
 * Decimal places for metric lengths (the plan's Dimension Defaults >
 * Accuracy); null restores the per-unit default (mm 0, cm 1, m 3).
 */
export function setMetricDecimals(places: number | null): void {
  metricDecimalPlaces = places === null || !Number.isFinite(places) ? null : Math.max(0, Math.min(4, Math.round(places)));
}

export function metricDecimals(): number | null {
  return metricDecimalPlaces;
}

export function isMetric(units: UnitSystem = system): boolean {
  return units === 'mm' || units === 'cm' || units === 'm';
}

const MM_PER_INCH = 25.4;

function gcd(a: number, b: number): number {
  return b === 0 ? a : gcd(b, a % b);
}

/** Trim trailing zeros from a fixed-point number string. */
function trimZeros(s: string): string {
  return s.includes('.') ? s.replace(/\.?0+$/, '') : s;
}

function formatImperialInches(abs: number, withFeet: boolean): string {
  const steps = fractionSteps;
  let units = Math.round(abs * steps);
  const feet = withFeet ? Math.floor(units / (12 * steps)) : 0;
  units -= feet * 12 * steps;
  const wholeIn = Math.floor(units / steps);
  const frac = units - wholeIn * steps;
  let inchText = String(wholeIn);
  if (frac > 0) {
    const g = gcd(frac, steps);
    // Chief keeps the zero inch after feet: 46'-0 5/8", never 46' 5/8".
    inchText = wholeIn > 0 || feet > 0 ? `${wholeIn} ${frac / g}/${steps / g}` : `${frac / g}/${steps / g}`;
  }
  if (feet === 0) return `${inchText}"`;
  return `${feet}' ${inchText}"`;
}

/** 150.5 -> 12' 6 1/2" (ft-in), 150 1/2" (in), 3823 mm, 382.3 cm, 3.823 m. */
export function formatLength(inches: number, units: UnitSystem = system): string {
  if (!Number.isFinite(inches)) return '—';
  const sign = inches < 0 ? '-' : '';
  const abs = Math.abs(inches);
  switch (units) {
    case 'ft-in':
      return sign + formatImperialInches(abs, true);
    case 'in':
      return sign + formatImperialInches(abs, false);
    case 'mm': {
      if (metricDecimalPlaces) {
        const v = trimZeros((abs * MM_PER_INCH).toFixed(metricDecimalPlaces));
        return v === '0' ? '0 mm' : `${sign}${v} mm`;
      }
      const v = Math.round(abs * MM_PER_INCH);
      return v === 0 ? '0 mm' : `${sign}${v} mm`;
    }
    case 'cm': {
      const v = trimZeros((abs * 2.54).toFixed(metricDecimalPlaces ?? 1));
      return v === '0' ? '0 cm' : `${sign}${v} cm`;
    }
    case 'm': {
      const v = trimZeros((abs * 0.0254).toFixed(metricDecimalPlaces ?? 3));
      return v === '0' ? '0 m' : `${sign}${v} m`;
    }
  }
}

/** Square inches -> "123 sq ft" or "11.4 m²". */
export function formatArea(squareInches: number, units: UnitSystem = system): string {
  if (isMetric(units)) {
    const m2 = squareInches * 0.0254 * 0.0254;
    return `${(Math.round(m2 * 10) / 10).toLocaleString(undefined, { maximumFractionDigits: 1 })} m²`;
  }
  return `${Math.round(squareInches / 144).toLocaleString()} sq ft`;
}

/** Degrees -> "45°" (up to two decimals). */
export function formatAngle(degrees: number): string {
  const v = Math.round(degrees * 100) / 100;
  return `${Object.is(v, -0) ? 0 : v}°`;
}

/** Parse "45", "45°", "-12.5 deg" into degrees. */
export function parseAngle(text: string): number | null {
  const t = text.trim().replace(/°|deg(rees)?$/i, '').trim();
  if (t === '') return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

/** "6 1/2", "1/2", "6.5", "6" -> number; "" -> 0. */
function parseNumberWithFraction(text: string): number | null {
  const t = text.trim();
  if (t === '') return 0;
  const mixed = /^(\d+(?:\.\d*)?|\.\d+)?\s*(?:(\d+)\/(\d+))?$/.exec(t);
  if (!mixed || (mixed[1] === undefined && mixed[2] === undefined)) return null;
  let value = mixed[1] !== undefined ? parseFloat(mixed[1]) : 0;
  if (mixed[2] !== undefined) {
    const den = parseInt(mixed[3], 10);
    if (den === 0) return null;
    value += parseInt(mixed[2], 10) / den;
  }
  return value;
}

/** Inches per bare-number unit of a system. */
function bareUnitInches(units: UnitSystem): number {
  switch (units) {
    case 'mm':
      return 1 / MM_PER_INCH;
    case 'cm':
      return 1 / 2.54;
    case 'm':
      return 1 / 0.0254;
    default:
      return 1;
  }
}

/**
 * Parse a typed length into inches, or null if it can't be read.
 * Accepts: 12'  12'6  12' 6"  12'-6 1/2"  12.5'  150"  6 1/2  3.2m  320 cm  3200mm
 * and bare numbers in the current system's unit.
 */
export function parseLength(text: string, units: UnitSystem = system): number | null {
  let t = text.trim().replace(/[”″]/g, '"').replace(/[’′]/g, "'").replace(/,/g, '');
  if (t === '') return null;
  let sign = 1;
  if (t.startsWith('-')) {
    sign = -1;
    t = t.slice(1).trim();
  } else if (t.startsWith('+')) t = t.slice(1).trim();

  const metric = /^(\d+(?:\.\d*)?|\.\d+)\s*(mm|cm|m)$/i.exec(t);
  if (metric) {
    const n = parseFloat(metric[1]);
    const unit = metric[2].toLowerCase();
    const inches = unit === 'mm' ? n / MM_PER_INCH : unit === 'cm' ? n / 2.54 : n / 0.0254;
    return sign * inches;
  }
  const inchSuffix = /^(.*?)\s*(in|inch|inches)$/i.exec(t);
  if (inchSuffix && !t.includes("'")) t = `${inchSuffix[1]}"`;
  const ftSuffix = /^(.*?)\s*(ft|feet|foot)\s*(.*)$/i.exec(t);
  if (ftSuffix && !t.includes("'")) t = `${ftSuffix[1]}'${ftSuffix[3]}`;

  const feetIdx = t.indexOf("'");
  if (feetIdx >= 0) {
    const feet = parseNumberWithFraction(t.slice(0, feetIdx));
    const rest = t
      .slice(feetIdx + 1)
      .replace(/"/g, '')
      .trim()
      .replace(/^-\s*/, '');
    const inches = parseNumberWithFraction(rest);
    if (feet === null || inches === null) return null;
    if (t.slice(0, feetIdx).trim() === '' && rest === '') return null;
    return sign * (feet * 12 + inches);
  }
  if (t.includes('"')) {
    const inches = parseNumberWithFraction(t.replace(/"/g, ''));
    return inches === null ? null : sign * inches;
  }
  const n = parseNumberWithFraction(t);
  return n === null ? null : sign * n * bareUnitInches(units);
}
