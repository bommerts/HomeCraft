// Daylight model: how bright and what colour the sun, the sky fill
// (hemisphere light) and the background are for a sun elevation. Pure maths
// (no three.js objects) so it can be unit tested.

export type RGB = [number, number, number];

export interface Daylight {
  /** 0 at night .. 1 in full daylight (civil twilight in between). */
  daylight: number;
  /** True when the key light is the moon (sun well below the horizon). */
  moon: boolean;
  /** Direction of the key light (sun or moon): azimuth / elevation in degrees. */
  keyAzimuth: number;
  keyElevation: number;
  /** Linear RGB, brightest channel 1. */
  keyColor: RGB;
  keyIntensity: number;
  /** Hemisphere (sky fill) light colours, sRGB. */
  skyColor: RGB;
  groundColor: RGB;
  hemiIntensity: number;
  /** Plain background / fog colours (sRGB hex) at the zenith and horizon. */
  zenith: string;
  horizon: string;
}

/** Base intensities, matched to the core 3D view's defaults. */
export const SUN_INTENSITY = 2.6;
export const HEMI_INTENSITY = 1.45;
// Moonlight is dim (the electrical feature also treats a key light under 0.15 as "the sun is
// down" and switches the interior lights on).
const MOON_INTENSITY = 0.14;
const NIGHT_HEMI = 0.4;

export function smoothstep(a: number, b: number, x: number): number {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
}

const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;
const lerp3 = (a: RGB, b: RGB, t: number): RGB => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];

/** Relative optical air mass (Kasten & Young 1989) for an elevation in degrees. */
export function airMass(elevation: number): number {
  const e = Math.max(elevation, -0.5);
  return 1 / (Math.sin((e * Math.PI) / 180) + 0.50572 * Math.pow(e + 6.07995, -1.6364));
}

/**
 * Colour of direct sunlight after passing through the atmosphere, normalised
 * so the brightest channel is 1 (white-ish at the zenith, orange-red at the
 * horizon), and the overall transmittance (0..1).
 */
export function sunlightColor(elevation: number): { color: RGB; transmittance: number } {
  const m = airMass(elevation);
  // Rough extinction per channel (red, green, blue): Rayleigh scattering grows toward blue.
  const k: RGB = [0.055, 0.105, 0.22];
  const t: RGB = [Math.exp(-k[0] * (m - 1)), Math.exp(-k[1] * (m - 1)), Math.exp(-k[2] * (m - 1))];
  const max = Math.max(...t, 1e-6);
  // A touch of warmth even at noon (the core default sun is #fff3e0).
  const warm: RGB = [1, 0.96, 0.9];
  const color: RGB = [(t[0] / max) * warm[0], (t[1] / max) * warm[1], (t[2] / max) * warm[2]];
  return { color, transmittance: (t[0] + t[1] + t[2]) / 3 };
}

function hex(c: RGB): string {
  const to = (v: number): string =>
    Math.round(Math.max(0, Math.min(1, v)) * 255)
      .toString(16)
      .padStart(2, '0');
  return `#${to(c[0])}${to(c[1])}${to(c[2])}`;
}

// sRGB palette for the plain background.
const DAY_ZENITH: RGB = [0.53, 0.7, 0.88];
const DAY_HORIZON: RGB = [0.78, 0.86, 0.93];
const DUSK_ZENITH: RGB = [0.29, 0.36, 0.55];
const DUSK_HORIZON: RGB = [0.93, 0.66, 0.45];
const NIGHT_ZENITH: RGB = [0.03, 0.045, 0.09];
const NIGHT_HORIZON: RGB = [0.07, 0.09, 0.15];

/** Lighting for a sun position (degrees). */
export function daylightFor(azimuth: number, elevation: number): Daylight {
  const daylight = smoothstep(-6, 8, elevation);
  const sunUp = smoothstep(-1.5, 5, elevation);
  const { color, transmittance } = sunlightColor(elevation);
  const sunI = SUN_INTENSITY * sunUp * (0.45 + 0.55 * transmittance);
  // Moonlight: a dim, cool key light from high in the opposite sky once the sun is well down.
  const moonUp = 1 - smoothstep(-8, -3, elevation);
  const moonI = MOON_INTENSITY * moonUp;
  const moon = moonI > sunI;
  // Sky fill (sRGB): bluish daylight (the core view's #eaf4ff / #a39d8a), warmer at
  // sunrise/sunset, deep blue at night.
  const golden = smoothstep(18, 2, elevation) * smoothstep(-5, 1, elevation);
  const skyDay: RGB = [0.918, 0.957, 1];
  const skyGold: RGB = [1, 0.86, 0.74];
  const skyNight: RGB = [0.36, 0.42, 0.56];
  const sky = lerp3(lerp3(skyNight, skyDay, daylight), skyGold, golden * 0.6);
  const groundDay: RGB = [0.639, 0.616, 0.541];
  const groundNight: RGB = [0.14, 0.15, 0.18];
  const ground = lerp3(groundNight, groundDay, daylight);
  const hemiIntensity = lerp(NIGHT_HEMI, HEMI_INTENSITY, daylight);
  // Background gradient: day -> dusk (around the horizon) -> night.
  const dusk = smoothstep(10, 0, elevation);
  let zenith = lerp3(DAY_ZENITH, DUSK_ZENITH, dusk);
  let horizon = lerp3(DAY_HORIZON, DUSK_HORIZON, dusk * smoothstep(-7, -1, elevation));
  const night = 1 - smoothstep(-10, -2, elevation);
  zenith = lerp3(zenith, NIGHT_ZENITH, night);
  horizon = lerp3(horizon, NIGHT_HORIZON, night);
  return {
    daylight,
    moon,
    keyAzimuth: moon ? (azimuth + 180) % 360 : azimuth,
    keyElevation: moon ? 38 : Math.max(elevation, 0.5),
    keyColor: moon ? [0.72, 0.78, 0.92] : color,
    keyIntensity: moon ? moonI : sunI,
    skyColor: sky,
    groundColor: ground,
    hemiIntensity,
    zenith: hex(zenith),
    horizon: hex(horizon),
  };
}
