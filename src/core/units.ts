// All model lengths are stored in inches. These helpers convert to and from
// the feet-and-inches text people type and read.

const FRACTION_STEPS = 8; // display precision: 1/8"

function gcd(a: number, b: number): number {
  return b === 0 ? a : gcd(b, a % b);
}

/** 150.5 -> 12' 6 1/2" */
export function formatLength(inches: number): string {
  const sign = inches < 0 ? '-' : '';
  let eighths = Math.round(Math.abs(inches) * FRACTION_STEPS);
  const feet = Math.floor(eighths / (12 * FRACTION_STEPS));
  eighths -= feet * 12 * FRACTION_STEPS;
  const wholeIn = Math.floor(eighths / FRACTION_STEPS);
  const frac = eighths - wholeIn * FRACTION_STEPS;
  let inchText = String(wholeIn);
  if (frac > 0) {
    const g = gcd(frac, FRACTION_STEPS);
    inchText += ` ${frac / g}/${FRACTION_STEPS / g}`;
  }
  if (feet === 0) return `${sign}${inchText}"`;
  return `${sign}${feet}' ${inchText}"`;
}

/** Square inches -> "123 sq ft" */
export function formatArea(squareInches: number): string {
  return `${Math.round(squareInches / 144).toLocaleString()} sq ft`;
}

function parseNumberWithFraction(text: string): number | null {
  const t = text.trim();
  if (t === '') return 0;
  // "6 1/2", "1/2", "6.5", "6"
  const mixed = /^(\d+(?:\.\d+)?)?\s*(?:(\d+)\/(\d+))?$/.exec(t);
  if (!mixed || (mixed[1] === undefined && mixed[2] === undefined)) return null;
  let value = mixed[1] !== undefined ? parseFloat(mixed[1]) : 0;
  if (mixed[2] !== undefined) {
    const den = parseInt(mixed[3], 10);
    if (den === 0) return null;
    value += parseInt(mixed[2], 10) / den;
  }
  return value;
}

/**
 * Parse typed lengths. Bare numbers are inches.
 * Accepts: 12'  12'6  12' 6"  12'6 1/2"  12.5'  150  150"  6 1/2
 */
export function parseLength(text: string): number | null {
  const t = text.trim().replace(/[”″]/g, '"').replace(/[’′]/g, "'");
  if (t === '') return null;
  const feetIdx = t.indexOf("'");
  if (feetIdx >= 0) {
    const feet = parseNumberWithFraction(t.slice(0, feetIdx));
    const rest = t.slice(feetIdx + 1).replace(/"/g, '').replace(/^-/, '');
    const inches = parseNumberWithFraction(rest);
    if (feet === null || inches === null) return null;
    return feet * 12 + inches;
  }
  const inches = parseNumberWithFraction(t.replace(/"/g, ''));
  return inches;
}
