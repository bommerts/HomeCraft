// Pure helpers behind the dialog fields (no DOM): Chief-style math in
// fields, the "No Change" multi-value state, and the Dialog Number/Angle
// Style (how distances and angles show in dialogs).
//
// Math [Chief X18 Reference Manual p.20]: a field accepts one operation at a
// time: "+" and "-" add or subtract an amount (a unit is optional), "*"
// multiplies (only one side may carry a unit) and " /" divides (there must
// be a space before the slash, otherwise "1/2" is a fraction; the divisor
// has no unit).

import { formatLength, parseLength, type UnitSystem } from '../units';

export type Parse = (text: string) => number | null;

/** Parse a plain factor ("2", "1.5", "-3"), no units. */
export function parseFactor(text: string): number | null {
  const t = text.trim();
  if (!/^[+-]?(\d+(\.\d*)?|\.\d+)$/.test(t)) return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

/** Positions of possible operators in a typed value (never the leading sign). */
function operatorPositions(t: string): { i: number; op: '+' | '-' | '*' | '/' }[] {
  const out: { i: number; op: '+' | '-' | '*' | '/' }[] = [];
  for (let i = 1; i < t.length; i++) {
    const c = t[i];
    if (c === '+' || c === '*') out.push({ i, op: c });
    else if (c === '-') {
      // "12'-6" is a feet-inches separator, not a subtraction.
      const prev = t.slice(0, i).trimEnd().slice(-1);
      if (prev !== "'" && prev !== '') out.push({ i, op: '-' });
    } else if (c === '/' && /\s/.test(t[i - 1])) out.push({ i, op: '/' });
  }
  return out;
}

/**
 * Evaluate what was typed in a value field: a plain value, or one Chief-style
 * operation. Returns null when it can't be read.
 */
export function evalFieldText(text: string, parse: Parse): number | null {
  const t = text.trim();
  if (t === '') return null;
  const direct = parse(t);
  if (direct !== null && Number.isFinite(direct)) return direct;
  const ops = operatorPositions(t);
  // Try the right-most operator first: "12' 6 + 3" splits at "+".
  for (let k = ops.length - 1; k >= 0; k--) {
    const { i, op } = ops[k];
    const left = t.slice(0, i).trim();
    const right = t.slice(i + 1).trim();
    if (!left || !right) continue;
    let v: number | null = null;
    if (op === '+' || op === '-') {
      const a = parse(left);
      const b = parse(right);
      if (a !== null && b !== null) v = op === '+' ? a + b : a - b;
    } else if (op === '*') {
      const fb = parseFactor(right);
      const a = parse(left);
      if (a !== null && fb !== null) v = a * fb;
      else {
        const fa = parseFactor(left);
        const b = parse(right);
        if (fa !== null && b !== null) v = fa * b;
      }
    } else {
      const a = parse(left);
      const f = parseFactor(right);
      if (a !== null && f !== null && f !== 0) v = a / f;
    }
    if (v !== null && Number.isFinite(v)) return v;
  }
  return null;
}

// ---------------------------------------------------------------------------
// "No Change" (multi-selection) [M p.22]

export const NO_CHANGE = 'No Change';

/** Typing N (or "No Change") into a multi-value field restores No Change. */
export function isNoChangeText(text: string): boolean {
  const t = text.trim().toLowerCase();
  return t === 'n' || t === 'no change';
}

/** The value shared by every item, or MIXED when they differ. */
export const MIXED: unique symbol = Symbol('mixed');
export function commonValue<T>(values: T[]): T | typeof MIXED {
  if (!values.length) return MIXED;
  const first = JSON.stringify(values[0]);
  return values.every((v) => JSON.stringify(v) === first) ? values[0] : MIXED;
}

// ---------------------------------------------------------------------------
// Dialog Number/Angle Style [M p.156]: session-only, affects dialog fields.

export type AngleStyle = 'decimal' | 'dms';

export interface NumberStyle {
  /** null = follow Preferences (the plan's units). */
  units: UnitSystem | null;
  /** Imperial fraction precision; null = follow Preferences. */
  fraction: number | null;
  angle: AngleStyle;
}

export const DEFAULT_NUMBER_STYLE: NumberStyle = { units: null, fraction: null, angle: 'decimal' };

/** Degrees as 12°30'15" (seconds rounded; zero parts kept short). */
export function formatDMS(degrees: number): string {
  if (!Number.isFinite(degrees)) return '—';
  const sign = degrees < 0 ? '-' : '';
  let total = Math.round(Math.abs(degrees) * 3600);
  const d = Math.floor(total / 3600);
  total -= d * 3600;
  const m = Math.floor(total / 60);
  const s = total - m * 60;
  if (!m && !s) return `${sign}${d}°`;
  if (!s) return `${sign}${d}°${m}'`;
  return `${sign}${d}°${m}'${s}"`;
}

/** Parse 12°30'15", 12d30m, 12 30 15 or a plain/decimal angle into degrees. */
export function parseDMS(text: string): number | null {
  const t = text.trim();
  if (!t) return null;
  const plain = /^([+-]?(?:\d+(?:\.\d*)?|\.\d+))\s*(?:°|deg|degrees)?$/i.exec(t);
  if (plain) return Number(plain[1]);
  const m = /^([+-])?\s*(\d+(?:\.\d+)?)\s*(?:°|d|\s)\s*(?:(\d+(?:\.\d+)?)\s*(?:'|m|′|\s)?\s*)?(?:(\d+(?:\.\d+)?)\s*(?:"|s|″)?)?$/i.exec(t);
  if (!m) return null;
  const v = Number(m[2]) + (m[3] ? Number(m[3]) / 60 : 0) + (m[4] ? Number(m[4]) / 3600 : 0);
  if (!Number.isFinite(v)) return null;
  return m[1] === '-' ? -v : v;
}

/** Format a length in a number style (units null = the current system). */
export function formatLengthIn(inches: number, units: UnitSystem | null): string {
  return units ? formatLength(inches, units) : formatLength(inches);
}

/** Parse a length typed in a number style, with math. */
export function parseLengthIn(text: string, units: UnitSystem | null): number | null {
  return evalFieldText(text, (s) => (units ? parseLength(s, units) : parseLength(s)));
}
