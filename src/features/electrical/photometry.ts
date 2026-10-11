// Pure lighting math: colour temperature to RGB, lumens to luminous
// intensity, the scale between photometric units and this scene (which is
// modelled in inches), and how the capped pool of real-time lights is split
// between point and spot lights. No three.js or DOM here, so it is unit-tested.

/** Common colour temperatures offered in the Light properties (Chief Architect uses Kelvin). */
export const KELVIN_PRESETS: { value: number; label: string }[] = [
  { value: 2200, label: '2200 K — candle / amber' },
  { value: 2700, label: '2700 K — warm white' },
  { value: 3000, label: '3000 K — soft white' },
  { value: 3500, label: '3500 K — neutral white' },
  { value: 4000, label: '4000 K — cool white' },
  { value: 5000, label: '5000 K — daylight' },
  { value: 6500, label: '6500 K — cool daylight' },
];

/** Typical bulb outputs (lumens) with their incandescent-equivalent names. */
export const LUMEN_PRESETS: { value: number; label: string }[] = [
  { value: 100, label: '100 lm (accent)' },
  { value: 300, label: '300 lm (25 W eq.)' },
  { value: 450, label: '450 lm (40 W eq.)' },
  { value: 650, label: '650 lm (LED downlight)' },
  { value: 800, label: '800 lm (60 W eq.)' },
  { value: 1100, label: '1100 lm (75 W eq.)' },
  { value: 1600, label: '1600 lm (100 W eq.)' },
  { value: 2600, label: '2600 lm (150 W eq.)' },
  { value: 3500, label: '3500 lm (LED panel)' },
];

const clamp255 = (v: number): number => Math.max(0, Math.min(255, v));

/**
 * The sRGB colour (0-255 per channel) of a black body at `kelvin`, after
 * Tanner Helland's fit of Mitchell Charity's black-body table (accurate to a
 * few percent between 1000 K and 40000 K).
 */
export function kelvinToRgb(kelvin: number): [number, number, number] {
  const t = Math.max(1000, Math.min(40000, kelvin)) / 100;
  let r: number;
  let g: number;
  let b: number;
  if (t <= 66) {
    r = 255;
    g = 99.4708025861 * Math.log(t) - 161.1195681661;
    b = t <= 19 ? 0 : 138.5177312231 * Math.log(t - 10) - 305.0447927307;
  } else {
    r = 329.698727446 * Math.pow(t - 60, -0.1332047592);
    g = 288.1221695283 * Math.pow(t - 60, -0.0755148492);
    b = 255;
  }
  return [Math.round(clamp255(r)), Math.round(clamp255(g)), Math.round(clamp255(b))];
}

/** '#rrggbb' for a colour temperature (for swatches and labels). */
export function kelvinToHex(kelvin: number): string {
  return `#${kelvinToRgb(kelvin)
    .map((c) => c.toString(16).padStart(2, '0'))
    .join('')}`;
}

const srgbToLinear = (c: number): number => (c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));

/**
 * Linear-RGB light colour for a colour temperature, as the eye sees it
 * indoors: the raw black-body colour is partly white-balanced (a 2700 K lamp
 * reads as warm white, not orange) and scaled to unit luminance so that the
 * lumen value alone sets the brightness.
 */
export function lightColor(kelvin: number, adaptation = 0.45): [number, number, number] {
  const rgb = kelvinToRgb(kelvin).map((c) => c / 255);
  const balanced = rgb.map((c) => c + (1 - c) * adaptation).map(srgbToLinear);
  const lum = 0.2126 * balanced[0] + 0.7152 * balanced[1] + 0.0722 * balanced[2];
  const k = lum > 1e-6 ? 1 / lum : 1;
  return [balanced[0] * k, balanced[1] * k, balanced[2] * k];
}

/**
 * Luminous intensity (candela) of a source emitting `lumens`: spread over the
 * whole sphere for a point light, or over the cone of a spot light with the
 * given half-angle (degrees).
 */
export function lumensToCandela(lumens: number, type: 'point' | 'spot', halfAngleDeg = 45): number {
  const lm = Math.max(0, lumens);
  if (type === 'spot') {
    const a = (Math.max(5, Math.min(89, halfAngleDeg)) * Math.PI) / 180;
    return lm / (2 * Math.PI * (1 - Math.cos(a)));
  }
  return lm / (4 * Math.PI);
}

/** Inches per metre. */
export const IN_PER_M = 39.37;

/**
 * Scene exposure: scene irradiance units per lux. three.js lights decay with
 * the square of the distance in world units; the world is in inches, so a
 * candela value is first scaled by 39.37² to keep illuminance correct, then
 * mapped to this scene's exposure (where the sun and sky are ~1-2 units).
 * About 30 lux - a softly lit room at night - renders as mid-grey.
 */
export const SCENE_UNITS_PER_LUX = 0.035;

/** three.js intensity (decay 2, inches) for a source of `candela`. */
export function sceneIntensity(candela: number, brightness = 1): number {
  return candela * IN_PER_M * IN_PER_M * SCENE_UNITS_PER_LUX * Math.max(0, brightness);
}

/**
 * Cut-off distance (inches) for a light: far enough to light the room it is
 * in (1.3 x the room's diagonal), never less than 10' or more than 40', so
 * light does not leak far through walls in a renderer without shadows.
 */
export function lightRange(roomDiagonal: number | null): number {
  if (!roomDiagonal || !Number.isFinite(roomDiagonal)) return 360;
  return Math.max(120, Math.min(480, roomDiagonal * 1.3));
}

/**
 * Split a budget of `cap` real-time lights between point and spot sources:
 * each kind is guaranteed up to a quarter of the budget, the rest is shared
 * in proportion to what is left of each, and nothing is wasted.
 */
export function poolSizes(nPoint: number, nSpot: number, cap: number): { point: number; spot: number } {
  const P = Math.max(0, Math.floor(nPoint));
  const S = Math.max(0, Math.floor(nSpot));
  const C = Math.max(0, Math.floor(cap));
  if (P + S <= C) return { point: P, spot: S };
  const q = Math.floor(C / 4);
  let point = Math.min(P, q);
  let spot = Math.min(S, q);
  let rest = C - point - spot;
  const needP = P - point;
  const needS = S - spot;
  const addP = Math.min(needP, Math.round((rest * needP) / Math.max(1, needP + needS)));
  point += addP;
  rest -= addP;
  const addS = Math.min(needS, rest);
  spot += addS;
  rest -= addS;
  point += Math.min(P - point, rest);
  return { point, spot };
}

/** The `n` items with the highest positive scores, best first (ties keep input order). */
export function topN<T>(items: T[], n: number, score: (t: T) => number): T[] {
  if (n <= 0) return [];
  const scored: { t: T; s: number; i: number }[] = [];
  items.forEach((t, i) => {
    const s = score(t);
    if (s > 0 && Number.isFinite(s)) scored.push({ t, s, i });
  });
  scored.sort((a, b) => b.s - a.s || a.i - b.i);
  return scored.slice(0, n).map((x) => x.t);
}
