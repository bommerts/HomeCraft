// CSS colour strings (as used in the display list) to RGBA, for the SVG and
// PDF writers. Pure.

export interface Rgba {
  /** 0..255 */
  r: number;
  g: number;
  b: number;
  /** 0..1 */
  a: number;
}

export const BLACK: Rgba = { r: 0, g: 0, b: 0, a: 1 };
export const WHITE: Rgba = { r: 255, g: 255, b: 255, a: 1 };

const NAMED: Record<string, string> = {
  black: '#000000',
  white: '#ffffff',
  red: '#ff0000',
  green: '#008000',
  blue: '#0000ff',
  gray: '#808080',
  grey: '#808080',
  silver: '#c0c0c0',
  darkgray: '#a9a9a9',
  lightgray: '#d3d3d3',
  orange: '#ffa500',
  yellow: '#ffff00',
  brown: '#a52a2a',
  navy: '#000080',
  teal: '#008080',
  purple: '#800080',
};

const clamp255 = (n: number): number => Math.max(0, Math.min(255, Math.round(n)));
const clamp01 = (n: number): number => Math.max(0, Math.min(1, n));

/** Parse '#rgb', '#rgba', '#rrggbb', '#rrggbbaa', 'rgb()', 'rgba()', a few names. Null for none/transparent/unknown. */
export function parseColor(input: string | undefined | null): Rgba | null {
  if (!input) return null;
  let s = input.trim().toLowerCase();
  if (s === 'none' || s === 'transparent') return null;
  if (NAMED[s]) s = NAMED[s];
  if (s.startsWith('#')) {
    const hex = s.slice(1);
    if (/^[0-9a-f]{3,4}$/.test(hex)) {
      const v = hex.split('').map((c) => parseInt(c + c, 16));
      return { r: v[0], g: v[1], b: v[2], a: v.length === 4 ? v[3] / 255 : 1 };
    }
    if (/^[0-9a-f]{6}([0-9a-f]{2})?$/.test(hex)) {
      const v = [0, 2, 4, 6].filter((i) => i < hex.length).map((i) => parseInt(hex.slice(i, i + 2), 16));
      return { r: v[0], g: v[1], b: v[2], a: v.length === 4 ? v[3] / 255 : 1 };
    }
    return null;
  }
  const m = /^rgba?\(([^)]*)\)$/.exec(s);
  if (m) {
    const parts = m[1].split(/[\s,/]+/).filter(Boolean);
    if (parts.length < 3) return null;
    const ch = (p: string): number => (p.endsWith('%') ? (parseFloat(p) / 100) * 255 : parseFloat(p));
    const a = parts[3] === undefined ? 1 : parts[3].endsWith('%') ? parseFloat(parts[3]) / 100 : parseFloat(parts[3]);
    const out = { r: clamp255(ch(parts[0])), g: clamp255(ch(parts[1])), b: clamp255(ch(parts[2])), a: clamp01(Number.isFinite(a) ? a : 1) };
    return [out.r, out.g, out.b].every(Number.isFinite) ? out : null;
  }
  return null;
}

/** Parse with a fallback (for strokes and text, which must have a colour). */
export function colorOr(input: string | undefined | null, fallback: Rgba): Rgba {
  return parseColor(input) ?? fallback;
}

/** '#rrggbb' for an RGBA (alpha dropped). */
export function toHex(c: Rgba): string {
  const h = (n: number): string => clamp255(n).toString(16).padStart(2, '0');
  return `#${h(c.r)}${h(c.g)}${h(c.b)}`;
}

/** Relative luminance-ish lightness 0..255. */
export function lightness(c: Rgba): number {
  return 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
}

/** Grey with the same lightness (fills in black & white output). */
export function toGray(c: Rgba): Rgba {
  const l = clamp255(lightness(c));
  return { r: l, g: l, b: l, a: c.a };
}

/** Lines and text in black & white output: black unless the colour is (near) white. */
export function toInk(c: Rgba): Rgba {
  return lightness(c) > 235 ? { ...WHITE, a: c.a } : { r: 0, g: 0, b: 0, a: c.a };
}
