// Colours for CAD exchange: the AutoCAD Color Index (ACI) table, nearest-ACI
// matching, and a small CSS colour parser for display-list colours.

export interface Rgba {
  r: number;
  g: number;
  b: number;
  /** 0..1 */
  a: number;
}

/** HSV (h in degrees, s 0..1, v 0..255) to 0..255 RGB, truncated like AutoCAD's table. */
function hsv(h: number, s: number, v: number): [number, number, number] {
  const c = v * s;
  const hp = (((h % 360) + 360) % 360) / 60;
  const x = c * (1 - Math.abs((hp % 2) - 1));
  let rgb: [number, number, number];
  if (hp < 1) rgb = [c, x, 0];
  else if (hp < 2) rgb = [x, c, 0];
  else if (hp < 3) rgb = [0, c, x];
  else if (hp < 4) rgb = [0, x, c];
  else if (hp < 5) rgb = [x, 0, c];
  else rgb = [c, 0, x];
  const m = v - c;
  return rgb.map((n) => Math.floor(n + m + 1e-6)) as [number, number, number];
}

/**
 * AutoCAD's 256-entry ACI table (index 0 = ByBlock and 256 = ByLayer are
 * not colours): 1–7 the primaries and white, 8 and 9 dark and light grey;
 * 10–249 cycle through 24 hues in 15° steps, each at brightness 255, 204,
 * 153, 127 and 76, full and half saturated (ACI 10 = 255,0,0, 11 =
 * 255,127,127, 12 = 204,0,0...); 250–255 six greys up to white.
 */
export const ACI_TABLE: [number, number, number][] = (() => {
  const t: [number, number, number][] = new Array(256);
  t[0] = [0, 0, 0];
  t[1] = [255, 0, 0];
  t[2] = [255, 255, 0];
  t[3] = [0, 255, 0];
  t[4] = [0, 255, 255];
  t[5] = [0, 0, 255];
  t[6] = [255, 0, 255];
  t[7] = [255, 255, 255];
  t[8] = [128, 128, 128];
  t[9] = [192, 192, 192];
  const levels = [255, 204, 153, 127, 76];
  for (let i = 10; i <= 249; i++) {
    const hue = Math.floor((i - 10) / 10) * 15;
    const k = (i - 10) % 10;
    t[i] = hsv(hue, k % 2 === 1 ? 0.5 : 1, levels[k >> 1]);
  }
  const grays = [51, 91, 132, 173, 214, 255];
  for (let i = 0; i < 6; i++) t[250 + i] = [grays[i], grays[i], grays[i]];
  return t;
})();

const hex2 = (n: number): string => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, '0');

export function rgbToHex(r: number, g: number, b: number): string {
  return `#${hex2(r)}${hex2(g)}${hex2(b)}`;
}

/**
 * The colour of ACI 7 (and ByBlock/ByLayer fallbacks) on a light plan:
 * AutoCAD draws ACI 7 white on a dark screen and black on paper, lines and
 * solid fills alike. True white (ACI 255, or true colour 255,255,255) stays
 * white, which is how CAD drawings mask what lies below a fill.
 */
export const FOREGROUND = '#1f1f1f';

/** Hex colour of an ACI index (7 = white/black is returned as near-black for paper). */
export function aciToHex(aci: number, paper = true): string {
  const i = Math.abs(Math.round(aci));
  if (i === 7 || i === 0 || i >= 256) return paper ? FOREGROUND : '#ffffff';
  const c = ACI_TABLE[i] ?? ACI_TABLE[7];
  return rgbToHex(c[0], c[1], c[2]);
}

/** A 24-bit true colour (DXF group 420) as hex. */
export function trueColorToHex(n: number): string {
  return rgbToHex((n >> 16) & 255, (n >> 8) & 255, n & 255);
}

/**
 * Nearest ACI colour (1..255). Following Chief Architect, black, white and
 * very dark neutral colours map to ACI 7, which AutoCAD shows black on paper
 * and white on a dark screen.
 *
 * Fills (`fill`) are different: a white fill is there to mask what lies below
 * it, and an ACI 7 solid hatch prints as a black block, so white fills map to
 * ACI 255 (pure white in every AutoCAD colour table).
 */
export function nearestAci(r: number, g: number, b: number, fill = false): number {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  if (max <= 72 && max - min <= 24) return 7;
  if (min >= 245) return fill ? 255 : 7;
  let best = 7;
  let bestD = Infinity;
  for (let i = 1; i < 256; i++) {
    if (i === 7) continue;
    const c = ACI_TABLE[i];
    // Weighted RGB distance (closer to perceived difference than plain RGB).
    const rm = (c[0] + r) / 2;
    const dr = c[0] - r;
    const dg = c[1] - g;
    const db = c[2] - b;
    const d = (2 + rm / 256) * dr * dr + 4 * dg * dg + (2 + (255 - rm) / 256) * db * db;
    if (d < bestD) {
      bestD = d;
      best = i;
    }
  }
  return best;
}

const NAMED: Record<string, string> = {
  black: '#000000',
  white: '#ffffff',
  red: '#ff0000',
  green: '#008000',
  lime: '#00ff00',
  blue: '#0000ff',
  yellow: '#ffff00',
  cyan: '#00ffff',
  aqua: '#00ffff',
  magenta: '#ff00ff',
  fuchsia: '#ff00ff',
  gray: '#808080',
  grey: '#808080',
  silver: '#c0c0c0',
  maroon: '#800000',
  navy: '#000080',
  olive: '#808000',
  orange: '#ffa500',
  purple: '#800080',
  teal: '#008080',
  brown: '#a52a2a',
};

/** Parse a CSS colour (#rgb, #rgba, #rrggbb, #rrggbbaa, rgb(), rgba(), a few names). */
export function parseCssColor(input: string | undefined | null): Rgba | null {
  if (!input) return null;
  let s = input.trim().toLowerCase();
  if (s === 'transparent' || s === 'none') return { r: 0, g: 0, b: 0, a: 0 };
  if (NAMED[s]) s = NAMED[s];
  if (s.startsWith('#')) {
    const h = s.slice(1);
    if (!/^[0-9a-f]+$/.test(h)) return null;
    if (h.length === 3 || h.length === 4) {
      const v = [...h].map((c) => parseInt(c + c, 16));
      return { r: v[0], g: v[1], b: v[2], a: h.length === 4 ? v[3] / 255 : 1 };
    }
    if (h.length === 6 || h.length === 8) {
      const v = [0, 2, 4, 6].map((i) => parseInt(h.slice(i, i + 2), 16));
      return { r: v[0], g: v[1], b: v[2], a: h.length === 8 ? v[3] / 255 : 1 };
    }
    return null;
  }
  const m = /^rgba?\(([^)]*)\)$/.exec(s);
  if (m) {
    const parts = m[1].split(/[\s,/]+/).filter(Boolean);
    if (parts.length < 3) return null;
    const ch = (p: string): number => (p.endsWith('%') ? (parseFloat(p) * 255) / 100 : parseFloat(p));
    const a = parts[3] !== undefined ? (parts[3].endsWith('%') ? parseFloat(parts[3]) / 100 : parseFloat(parts[3])) : 1;
    const v = [ch(parts[0]), ch(parts[1]), ch(parts[2])];
    if (v.some((x) => !Number.isFinite(x)) || !Number.isFinite(a)) return null;
    return { r: v[0], g: v[1], b: v[2], a };
  }
  return null;
}

/** Relative luminance 0..1 of an sRGB colour. */
export function luminance(r: number, g: number, b: number): number {
  const f = (c: number): number => {
    const x = c / 255;
    return x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

/**
 * The colour of an imported fill (solid hatch, SOLID, filled circle) on the
 * plan: exactly as defined. Unlike lines, fills are never darkened: a white
 * or light grey fill masks or tones the area below it.
 */
export function fillColor(hex: string): string {
  const c = parseCssColor(hex);
  return c ? rgbToHex(c.r, c.g, c.b) : FOREGROUND;
}

/** A fill in monochrome: the grey of the same lightness (white stays white). */
export function monoFill(hex: string): string {
  const c = parseCssColor(hex);
  if (!c) return FOREGROUND;
  const y = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
  return rgbToHex(y, y, y);
}

/**
 * A colour readable on the light plan background: very light colours
 * (yellow, cyan, white lines from a dark-screen CAD drawing) are darkened.
 * For lines and text only; see fillColor for fills.
 */
export function paperSafe(hex: string): string {
  const c = parseCssColor(hex);
  if (!c) return '#333333';
  const L = luminance(c.r, c.g, c.b);
  if (L <= 0.45) return rgbToHex(c.r, c.g, c.b);
  // White and light greys (ACI 7 and friends, drawn for a dark CAD screen) print black.
  if (Math.max(c.r, c.g, c.b) - Math.min(c.r, c.g, c.b) < 24) return L > 0.75 ? '#262626' : '#5a5a5a';
  // Scale towards black until the luminance is acceptable.
  let k = 1;
  for (let i = 0; i < 12 && luminance(c.r * k, c.g * k, c.b * k) > 0.45; i++) k *= 0.85;
  return rgbToHex(c.r * k, c.g * k, c.b * k);
}
