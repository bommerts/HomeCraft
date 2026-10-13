// Chief Architect's *View Colors* and *Edit* display preferences (Preferences >
// Colors and Preferences > Edit in Chief X18): plan background, selection
// line and fill, edit handle fills, reference grid, snap indicators,
// crosshairs and the size of edit handles. They are independent of the
// interface theme (light/dark chrome), exactly as in Chief: the plan stays
// white in dark mode unless the user picks a dark plan background.
//
// Everything here is pure (no DOM) so it can be unit-tested. Colours on a
// dark plan background are adapted by `planInk` (black lines draw light).

import type { Prefs } from './app';

export interface ViewColors {
  /** Plan/Detail Background. */
  planBackground: string;
  /** Selection Line colour and opacity (0..1). */
  selectionLine: string;
  selectionLineOpacity: number;
  /** Selection Fill colour and opacity (0..1). */
  selectionFill: string;
  selectionFillOpacity: number;
  /** Handle Fill (edit handles; their border is the selection line colour). */
  handleFill: string;
  /** Secondary Handle Fill (special handles, e.g. a door's Change Swing/Hinge handle). */
  secondaryHandleFill: string;
  /** Selected Edge Handle Fill. */
  selectedEdgeHandleFill: string;
  /** Reference grid lines and every fourth (major) line. */
  referenceGrid: string;
  referenceGridMajor: string;
  /** Object snap indicators. */
  snap: string;
  /** Extension anchors and extension lines (angle snaps). */
  extension: string;
  /** Crosshairs at the pointer. */
  crosshair: string;
  /** Reference Display: the other floor drawn for reference. */
  reference: string;
}

export const DEFAULT_VIEW_COLORS: ViewColors = {
  planBackground: '#ffffff',
  selectionLine: '#0a64ff',
  selectionLineOpacity: 1,
  selectionFill: '#0a64ff',
  selectionFillOpacity: 0.12,
  handleFill: '#ffffff',
  secondaryHandleFill: '#00b050',
  selectedEdgeHandleFill: '#ff8c00',
  referenceGrid: '#e6e6e6',
  referenceGridMajor: '#d0d0d0',
  snap: '#ff00ff',
  extension: '#1e78ff',
  crosshair: '#3c78ff',
  reference: '#e05050',
};

/** The "Dark plan background" preset (OURS convenience; Chief edits Plan/Detail Background). */
export const DARK_PLAN_COLORS: Partial<ViewColors> = {
  planBackground: '#1e1e1e',
  referenceGrid: '#2c2c2c',
  referenceGridMajor: '#3a3a3a',
  handleFill: '#1e1e1e',
  selectionLine: '#4c9bff',
  selectionFill: '#4c9bff',
  selectionFillOpacity: 0.18,
  crosshair: '#5a8cff',
};

export interface EditPrefs {
  /** Edit Handle Size n: handles are 2n+1 screen pixels square. Chief default 4 (9 px). */
  handleSize: number;
  /** Show Start and End Indicators ("S" / "E") on a selected wall or line. */
  startEndIndicators: boolean;
  /** View > Crosshairs in plan views. */
  crosshairs: boolean;
  /** Crosshair size in percent of the view (100 = full window). */
  crosshairSize: number;
  /** Walls: 'none' = Chief's default (layer lines on white), 'solid' = a dark poché fill. */
  wallFill: 'none' | 'solid';
  /** View > Color: off draws the plan in grayscale. */
  color: boolean;
  /** Marquee Select (Preferences > Edit): objects entirely inside, touched, or whose centre is inside. Chief default: contained. */
  marquee: 'contained' | 'intersected' | 'center';
  /** View > Coordinate System Indicator: Floating (lower-left axes), Fixed (axes at the origin), Origin (crosshair). */
  axesFloating: boolean;
  axesFixed: boolean;
  axesOrigin: boolean;
  /** Snap Distance (Preferences > Snap Properties): screen pixels within which a click selects and snaps take hold. Chief default 12. */
  snapDistance: number;
}

export const DEFAULT_EDIT_PREFS: EditPrefs = {
  handleSize: 4,
  startEndIndicators: true,
  crosshairs: true,
  crosshairSize: 100,
  wallFill: 'none',
  color: true,
  marquee: 'contained',
  axesFloating: true,
  axesFixed: false,
  axesOrigin: false,
  snapDistance: 12,
};

export const VIEW_COLORS_KEY = 'viewColors';
export const EDIT_PREFS_KEY = 'editDisplay';

const isHex = (s: unknown): s is string => typeof s === 'string' && /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.test(s);
const clamp01 = (n: unknown, d: number): number => (typeof n === 'number' && Number.isFinite(n) ? Math.max(0, Math.min(1, n)) : d);

/** View colours from stored (possibly partial or stale) preference data. */
export function resolveViewColors(stored: unknown): ViewColors {
  const s = (stored && typeof stored === 'object' ? stored : {}) as Record<string, unknown>;
  const out = { ...DEFAULT_VIEW_COLORS };
  for (const k of Object.keys(out) as (keyof ViewColors)[]) {
    const v = s[k];
    if (k === 'selectionLineOpacity' || k === 'selectionFillOpacity') out[k] = clamp01(v, DEFAULT_VIEW_COLORS[k]);
    else if (isHex(v)) (out as Record<string, unknown>)[k] = v.toLowerCase();
  }
  return out;
}

/** Edit display preferences from stored data. */
export function resolveEditPrefs(stored: unknown): EditPrefs {
  const s = (stored && typeof stored === 'object' ? stored : {}) as Partial<EditPrefs>;
  const size = Number(s.handleSize);
  const ch = Number(s.crosshairSize);
  const snap = Number(s.snapDistance);
  return {
    handleSize: Number.isFinite(size) ? Math.max(1, Math.min(12, Math.round(size))) : DEFAULT_EDIT_PREFS.handleSize,
    startEndIndicators: typeof s.startEndIndicators === 'boolean' ? s.startEndIndicators : DEFAULT_EDIT_PREFS.startEndIndicators,
    crosshairs: typeof s.crosshairs === 'boolean' ? s.crosshairs : DEFAULT_EDIT_PREFS.crosshairs,
    crosshairSize: Number.isFinite(ch) ? Math.max(1, Math.min(100, Math.round(ch))) : DEFAULT_EDIT_PREFS.crosshairSize,
    wallFill: s.wallFill === 'solid' ? 'solid' : 'none',
    color: typeof s.color === 'boolean' ? s.color : true,
    marquee: s.marquee === 'intersected' || s.marquee === 'center' ? s.marquee : 'contained',
    axesFloating: typeof s.axesFloating === 'boolean' ? s.axesFloating : true,
    axesFixed: s.axesFixed === true,
    axesOrigin: s.axesOrigin === true,
    snapDistance: Number.isFinite(snap) && snap > 0 ? Math.max(1, Math.min(50, Math.round(snap))) : DEFAULT_EDIT_PREFS.snapDistance,
  };
}

export function viewColors(prefs: Prefs): ViewColors {
  return resolveViewColors(prefs.get(VIEW_COLORS_KEY));
}

export function editPrefs(prefs: Prefs): EditPrefs {
  return resolveEditPrefs(prefs.get(EDIT_PREFS_KEY));
}

/** Edge length of an edit handle in screen pixels (Chief: 2n + 1). */
export function handlePixels(n: number): number {
  return 2 * Math.max(1, Math.round(n)) + 1;
}

// ---------------------------------------------------------------------------
// Colour helpers

export interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

const NAMED: Record<string, Rgba> = {
  black: { r: 0, g: 0, b: 0, a: 1 },
  white: { r: 255, g: 255, b: 255, a: 1 },
  transparent: { r: 0, g: 0, b: 0, a: 0 },
};

/** Parse #rgb, #rgba, #rrggbb, #rrggbbaa, rgb() / rgba() and a few names. Null if unknown. */
export function parseColor(c: string): Rgba | null {
  const s = c.trim().toLowerCase();
  if (NAMED[s]) return { ...NAMED[s] };
  let m = /^#([0-9a-f]{3,8})$/.exec(s);
  if (m) {
    const h = m[1];
    if (h.length === 3 || h.length === 4) {
      const v = h.split('').map((x) => parseInt(x + x, 16));
      return { r: v[0], g: v[1], b: v[2], a: h.length === 4 ? v[3] / 255 : 1 };
    }
    if (h.length === 6 || h.length === 8) {
      const v = [0, 2, 4, 6].map((i) => parseInt(h.slice(i, i + 2), 16));
      return { r: v[0], g: v[1], b: v[2], a: h.length === 8 ? v[3] / 255 : 1 };
    }
    return null;
  }
  m = /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:[\s,/]+([\d.]+%?))?\s*\)$/.exec(s);
  if (m) {
    let a = 1;
    if (m[4] !== undefined) a = m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    return { r: +m[1], g: +m[2], b: +m[3], a };
  }
  return null;
}

export function formatColor(c: Rgba): string {
  const r = Math.round(Math.max(0, Math.min(255, c.r)));
  const g = Math.round(Math.max(0, Math.min(255, c.g)));
  const b = Math.round(Math.max(0, Math.min(255, c.b)));
  if (c.a >= 1) return `#${[r, g, b].map((x) => x.toString(16).padStart(2, '0')).join('')}`;
  return `rgba(${r}, ${g}, ${b}, ${Math.round(c.a * 1000) / 1000})`;
}

/** Relative luminance 0..1 (sRGB). */
export function luminance(c: Rgba): number {
  const f = (v: number): number => {
    const x = v / 255;
    return x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
}

export function isDarkColor(c: string): boolean {
  const p = parseColor(c);
  return !!p && luminance(p) < 0.18;
}

/** `color` with its alpha multiplied by `alpha`. */
export function withAlpha(color: string, alpha: number): string {
  const p = parseColor(color);
  if (!p) return color;
  return formatColor({ ...p, a: p.a * alpha });
}

function toHsl(c: Rgba): { h: number; s: number; l: number } {
  const r = c.r / 255;
  const g = c.g / 255;
  const b = c.b / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return { h: 0, s: 0, l };
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  h /= 6;
  return { h, s, l };
}

function fromHsl(h: number, s: number, l: number, a: number): Rgba {
  if (s === 0) return { r: l * 255, g: l * 255, b: l * 255, a };
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const hue = (t: number): number => {
    let x = t;
    if (x < 0) x += 1;
    if (x > 1) x -= 1;
    if (x < 1 / 6) return p + (q - p) * 6 * x;
    if (x < 1 / 2) return q;
    if (x < 2 / 3) return p + (q - p) * (2 / 3 - x) * 6;
    return p;
  };
  return { r: hue(h + 1 / 3) * 255, g: hue(h) * 255, b: hue(h - 1 / 3) * 255, a };
}

/**
 * A plan colour as drawn on a dark plan background: greys and near-greys
 * invert their lightness (black lines draw light, white "paper" fills draw
 * as the background), saturated colours are lifted so they stay readable.
 * On a light background colours are returned unchanged.
 */
export function planInk(color: string, background: string): string {
  if (!isDarkColor(background)) return color;
  const p = parseColor(color);
  if (!p) return color;
  const { h, s, l } = toHsl(p);
  if (s < 0.22) {
    // Paper white becomes the background itself so covering fills stay invisible.
    if (l > 0.97) {
      const bg = parseColor(background)!;
      return formatColor({ ...bg, a: p.a });
    }
    return formatColor(fromHsl(h, s, 1 - l * 0.92, p.a));
  }
  const l2 = l < 0.5 ? Math.min(0.78, 1 - l * 0.85) : Math.max(l, 0.55);
  return formatColor(fromHsl(h, s, l2, p.a));
}

/** A colour in grayscale (View > Color off), keeping its alpha. */
export function grayscale(color: string): string {
  const p = parseColor(color);
  if (!p) return color;
  const y = 0.299 * p.r + 0.587 * p.g + 0.114 * p.b;
  return formatColor({ r: y, g: y, b: y, a: p.a });
}
