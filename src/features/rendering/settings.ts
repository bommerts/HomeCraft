// Plan data owned by the rendering feature:
//   settings.sun  — the plan's location time zone and the date/time of the
//                   Generic Sun (undoable, like any plan setting)
//   rendering     — Rendering Technique Defaults: the initial settings of every
//                   new 3D view (saved with the plan, kept out of undo)
//   renderViews   — the settings of each saved camera view, by camera id
//                   (Chief Architect: "If a camera view is saved, its Rendering
//                   Technique settings are saved, as well"); unsaved views keep
//                   theirs in memory (viewstate.ts)
//
// Every 3D view (camera, overview, section, walk-through) has its own
// RenderSettings: technique, technique options, Camera View Options (shadows,
// sunlight, hidden walls, cross section slider...), backdrop and sunlight.

import type { App } from '../../core/app';
import type { PlanData } from '../../core/model';
import { registerHeavyKey, registerMigration, registerNormalizer } from '../../core/registry';
import { cityAt } from './cities';
import { clamp, formatDate, parseDate, utcOffsetForLongitude, type SunSettings } from './solar';

export type TechniqueId = 'standard' | 'lines' | 'pbr' | 'clay' | 'glass' | 'technical' | 'watercolor' | 'handdrawn' | 'duotone';
export type ToneMappingId = 'hable' | 'aces' | 'agx' | 'neutral';
/** Generic Sun position: from the plan's date and time, or a fixed tilt and direction. */
export type SunMode = 'time' | 'fixed';
export type BackdropKind = 'sky' | 'color' | 'image';

export interface RenderSettings {
  /** Rendering technique of the view. */
  technique: TechniqueId;

  // ------------------------------------------------ backdrop
  /** Generated (physical) sky (Chief: Use Generated Sky) when the backdrop is 'sky'. */
  sky: boolean;
  /** Backdrop: the generated sky, a plain colour, or an imported image. */
  backdrop: BackdropKind;
  /** Backdrop colour ('' = follows the time of day). */
  backgroundColor: string;
  /** Imported backdrop (an id in plan.renderBackdrops), '' for none. */
  backdropImage: string;
  /** Spherical (360° equirectangular) backdrop rather than a flat picture. */
  backdropSpherical: boolean;
  /** Spherical backdrop rotation in degrees (Rotate Spherical Backdrop). */
  backdropRotation: number;
  /** Cloud cover in the generated sky, 0..1. */
  clouds: number;

  // ------------------------------------------------ exposure
  exposure: number;
  /** Physically Based: Automatic Exposure (Chief's default) instead of Manual. */
  autoExposure: boolean;
  toneMapping: ToneMappingId;

  // ------------------------------------------------ effects
  /** Screen-space ambient occlusion (GTAO). */
  ao: boolean;
  aoIntensity: number;
  bloom: boolean;
  bloomStrength: number;
  /** Depth of Field (F-Stop, focus distance in inches; 0 = the focal point). */
  dof: boolean;
  fStop: number;
  focusDistance: number;

  // ------------------------------------------------ Standard
  /** Ambient light multipliers (Chief: Interior / Daytime / Nighttime Ambient). */
  interiorAmbient: number;
  daytimeAmbient: number;
  nighttimeAmbient: number;
  /** Opaque Window/Door Glass. */
  opaqueGlass: boolean;
  /** Hand Drawn Lines on Top (Standard, Clay, Watercolor, Duotone). */
  handDrawnOnTop: boolean;

  // ------------------------------------------------ Vector View
  shadowIntensity: number;
  shadingContrast: boolean;
  /** Surface edge line thickness in pixels (Vector View, Glass House, Technical Illustration). */
  lineWidth: number;

  // ------------------------------------------------ Glass House / Clay
  glassColor: string;
  glassOpacity: number;
  clayColor: string;
  /** Clay: Use Material Color (each material's own color, no textures) instead of one Custom Color. */
  clayUseMaterial: boolean;

  // ------------------------------------------------ Technical Illustration
  warmColor: string;
  coolColor: string;
  warmBlend: number;
  coolBlend: number;

  // ------------------------------------------------ Watercolor
  watercolorEdges: number;
  watercolorGrain: number;
  watercolorBleed: number;

  // ------------------------------------------------ Hand Drawn Lines
  hdColor: string;
  hdThickness: number;
  /** Overshoot past the corners, inches. */
  hdExtend: number;
  /** Squiggle amplitude (inches) and frequency (squiggles per 10 feet). */
  hdAmplitude: number;
  hdFrequency: number;

  // ------------------------------------------------ Duotone
  duoLight: string;
  duoDark: string;
  duoDesaturation: number;
  duoTone: number;

  // ------------------------------------------------ Physically Based
  ptBounces: number;
  ptTransBounces: number;
  ptMaxSamples: number;
  /** Daytime / Nighttime Background Intensity. */
  ptEnvironment: number;
  ptNightEnvironment: number;
  /** Use Only Backdrop for Lighting (no direct sun). */
  ptOnlyBackdrop: boolean;
  ptDenoise: boolean;
  hue: number;
  saturation: number;
  brightness: number;

  // ------------------------------------------------ Camera View Options
  /** Toggle Shadows. */
  shadows: boolean;
  /** Toggle Reflections (mirrors in Standard, Watercolor and Duotone perspective views). */
  reflections: boolean;
  /** Toggle Sunlight (off = night: moon and interior lights only). */
  sunlight: boolean;
  /** Hide Camera-Facing Exterior Walls. */
  hideFacingWalls: boolean;
  /** Depth Cue: fog from Start to End (inches beyond the focal point / cut line). */
  depthCue: boolean;
  depthStart: number;
  depthEnd: number;
  depthOpacity: number;
  depthColor: string;
  /** Cross Section Slider: cutting planes and their positions (inches from the model edge cut first). */
  sliceX: boolean;
  sliceY: boolean;
  sliceZ: boolean;
  sliceXPos: number;
  sliceYPos: number;
  sliceZPos: number;
  /** Which end each plane cuts from (+1 = from the low side). */
  sliceXFrom: number;
  sliceYFrom: number;

  // ------------------------------------------------ sunlight (Adjust Sunlight)
  /** Use Generic Sun or Use Sun Angle. */
  sunSource: 'generic' | 'angle';
  sunAngleId: string;
  /** Generic Sun intensity (1 = 100%) and colour. */
  sunIntensity: number;
  sunColor: string;
  sunFollowsCamera: boolean;
  sunMode: SunMode;
  /** Fixed Generic Sun: Tilt (light direction against the horizon, -90 = straight down) and Direction (degrees CCW from screen right, the way the light points). */
  sunTilt: number;
  sunDirection: number;
  /** Moon position (Move Moon); azimuth < 0 = opposite the sun. */
  moonAzimuth: number;
  moonElevation: number;

  /** Switch interior lights on automatically when the sun is down (plan-wide). */
  nightLights: boolean;
}

export const DEFAULT_RENDER: RenderSettings = {
  technique: 'standard',
  sky: true,
  backdrop: 'sky',
  backgroundColor: '',
  backdropImage: '',
  backdropSpherical: false,
  backdropRotation: 0,
  clouds: 0.25,
  exposure: 1.05,
  autoExposure: true,
  toneMapping: 'aces',
  ao: false,
  aoIntensity: 1,
  bloom: false,
  bloomStrength: 0.35,
  dof: false,
  fStop: 4,
  focusDistance: 0,
  interiorAmbient: 1,
  daytimeAmbient: 1,
  nighttimeAmbient: 1,
  opaqueGlass: false,
  handDrawnOnTop: false,
  shadowIntensity: 0.55,
  shadingContrast: true,
  lineWidth: 1.25,
  glassColor: '#7fa6cf',
  glassOpacity: 0.22,
  clayColor: '#ebe8e2',
  clayUseMaterial: false,
  warmColor: '#ffd98a',
  coolColor: '#7896d2',
  warmBlend: 0.3,
  coolBlend: 0.35,
  watercolorEdges: 1,
  watercolorGrain: 1,
  watercolorBleed: 1,
  hdColor: '#2b2b2b',
  hdThickness: 1.5,
  hdExtend: 3,
  hdAmplitude: 0.6,
  hdFrequency: 1,
  duoLight: '#fff1d6',
  duoDark: '#3a2a1c',
  duoDesaturation: 1,
  duoTone: 0.6,
  ptBounces: 6,
  ptTransBounces: 8,
  ptMaxSamples: 500,
  ptEnvironment: 1,
  ptNightEnvironment: 1,
  ptOnlyBackdrop: false,
  ptDenoise: true,
  hue: 0,
  saturation: 1,
  brightness: 1,
  shadows: true,
  reflections: true,
  sunlight: true,
  hideFacingWalls: false,
  depthCue: false,
  depthStart: 0,
  depthEnd: 480,
  depthOpacity: 0.6,
  depthColor: '#ffffff',
  sliceX: false,
  sliceY: false,
  sliceZ: false,
  sliceXPos: 0,
  sliceYPos: 0,
  sliceZPos: 0,
  sliceXFrom: 1,
  sliceYFrom: 1,
  sunSource: 'generic',
  sunAngleId: '',
  sunIntensity: 1,
  sunColor: '#ffffff',
  sunFollowsCamera: false,
  sunMode: 'time',
  sunTilt: -45,
  sunDirection: 45,
  moonAzimuth: -1,
  moonElevation: 38,
  nightLights: true,
};

/** Settings that belong to the plan, not to one view. */
export const PLAN_WIDE: (keyof RenderSettings)[] = ['nightLights'];

export interface TechniqueInfo {
  id: TechniqueId;
  label: string;
  /** Letter shown in the plan camera symbol (Chief: S, V, Ph, C, G, T, W, H, D). */
  letter: string;
}

/** In Chief Architect's menu order. */
export const TECHNIQUES: TechniqueInfo[] = [
  { id: 'standard', label: 'Standard', letter: 'S' },
  { id: 'lines', label: 'Vector View', letter: 'V' },
  { id: 'pbr', label: 'Physically Based', letter: 'Ph' },
  { id: 'clay', label: 'Clay', letter: 'C' },
  { id: 'glass', label: 'Glass House', letter: 'G' },
  { id: 'technical', label: 'Technical Illustration', letter: 'T' },
  { id: 'watercolor', label: 'Watercolor', letter: 'W' },
  { id: 'handdrawn', label: 'Hand Drawn Lines', letter: 'H' },
  { id: 'duotone', label: 'Duotone', letter: 'D' },
];

export function techniqueInfo(id: TechniqueId): TechniqueInfo {
  return TECHNIQUES.find((t) => t.id === id) ?? TECHNIQUES[0];
}

/** The next / previous technique (Next / Previous Rendering Technique), skipping unavailable ones. */
export function cycleTechnique(cur: TechniqueId, step: 1 | -1, available: (id: TechniqueId) => boolean = () => true): TechniqueId {
  const n = TECHNIQUES.length;
  let i = Math.max(0, TECHNIQUES.findIndex((t) => t.id === cur));
  for (let k = 0; k < n; k++) {
    i = (i + step + n) % n;
    if (available(TECHNIQUES[i].id)) return TECHNIQUES[i].id;
  }
  return cur;
}

/** View kinds that have their own default and Alternate technique (Chief's camera tool defaults). */
export type ViewClass = 'camera' | 'overview' | 'elevation';

export interface TechniqueDefaults {
  camera: TechniqueId;
  overview: TechniqueId;
  elevation: TechniqueId;
  cameraAlt: TechniqueId;
  overviewAlt: TechniqueId;
  elevationAlt: TechniqueId;
}

export const DEFAULT_TECHNIQUES: TechniqueDefaults = {
  camera: 'standard',
  overview: 'standard',
  elevation: 'standard',
  cameraAlt: 'pbr',
  overviewAlt: 'glass',
  elevationAlt: 'lines',
};

/** A backdrop image stored with the plan (File > Import > Import Backdrop). */
export interface BackdropAsset {
  id: string;
  name: string;
  /** data: URL (PNG/JPEG, or Radiance .hdr as application/octet-stream). */
  src: string;
  /** Equirectangular 360° image (spherical backdrop, lights Physically Based views). */
  spherical: boolean;
  hdr?: boolean;
}

declare module '../../core/model' {
  interface PlanSettings {
    /** Sun date, time and time zone (see SunSettings in features/rendering/solar.ts). */
    sun?: SunSettings;
  }
  interface PlanData {
    /** Rendering Technique Defaults for new 3D views (features/rendering). Not part of undo history. */
    rendering?: Partial<RenderSettings> & { techniques?: Partial<TechniqueDefaults> };
    /** Rendering settings of saved camera views, by camera id. Not part of undo history. */
    renderViews?: Record<string, Partial<RenderSettings>>;
    /** Imported backdrop images. Not part of undo history. */
    renderBackdrops?: BackdropAsset[];
  }
}

// View settings are saved with the plan but are not undoable (like layers3d).
registerHeavyKey('rendering');
registerHeavyKey('renderViews');
registerHeavyKey('renderBackdrops');

/** Today's local date as YYYY-MM-DD. */
export function today(): string {
  const now = new Date();
  return formatDate({ y: now.getFullYear(), m: now.getMonth() + 1, d: now.getDate() });
}

/** Sun settings for a plan location (used for plans that have none yet). */
export function defaultSun(latitude: number, longitude: number): SunSettings {
  const city = cityAt(latitude, longitude);
  return {
    date: today(),
    minutes: 14 * 60,
    utcOffset: city?.utcOffset ?? utcOffsetForLongitude(longitude),
    dst: city?.dst ?? true,
    auto: true,
    azimuth: 225,
    elevation: 45,
    ...(city ? { city: city.name } : {}),
  };
}

/** Make sun settings valid in place (missing / out-of-range values get defaults). */
export function sanitizeSun(sun: Partial<SunSettings> | undefined, latitude: number, longitude: number): SunSettings {
  const def = defaultSun(latitude, longitude);
  if (!sun || typeof sun !== 'object') return def;
  const s = sun;
  const num = (v: unknown, fallback: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : fallback);
  const date = typeof s.date === 'string' && parseDate(s.date) ? formatDate(parseDate(s.date)!) : def.date;
  const out: SunSettings = {
    ...s,
    date,
    minutes: Math.round(clamp(num(s.minutes, def.minutes), 0, 1439)),
    utcOffset: clamp(Math.round(num(s.utcOffset, def.utcOffset) * 4) / 4, -12, 14),
    dst: typeof s.dst === 'boolean' ? s.dst : def.dst,
    auto: typeof s.auto === 'boolean' ? s.auto : true,
    azimuth: ((num(s.azimuth, 225) % 360) + 360) % 360,
    elevation: clamp(num(s.elevation, 45), -90, 90),
  };
  if (typeof out.city !== 'string' || !out.city) delete out.city;
  return out;
}

/** The plan's sun settings (with defaults). */
export function sunOf(plan: PlanData): SunSettings {
  const s = plan.settings;
  return s.sun ?? defaultSun(s.latitude, s.longitude);
}

/** The plan's Rendering Technique Defaults merged over the built-in defaults. */
export function renderOf(plan: PlanData): RenderSettings {
  return sanitizeRender(plan.rendering);
}

/** The default and Alternate technique of each kind of view. */
export function techniqueDefaultsOf(plan: PlanData): TechniqueDefaults {
  const src = plan.rendering?.techniques ?? {};
  const out = { ...DEFAULT_TECHNIQUES };
  for (const k of Object.keys(out) as (keyof TechniqueDefaults)[]) {
    const v = src[k];
    if (v && isTechnique(v)) out[k] = v;
  }
  return out;
}

export function isTechnique(v: unknown): v is TechniqueId {
  return typeof v === 'string' && TECHNIQUES.some((t) => t.id === v);
}

const HEX = /^#[0-9a-f]{6}$/i;
const COLOR_KEYS: (keyof RenderSettings)[] = [
  'glassColor',
  'clayColor',
  'warmColor',
  'coolColor',
  'hdColor',
  'duoLight',
  'duoDark',
  'depthColor',
  'sunColor',
];

/** Fill missing values from the defaults and clamp everything into range. */
export function sanitizeRender(r: Partial<RenderSettings> | undefined): RenderSettings {
  const src = (r && typeof r === 'object' ? r : {}) as Partial<RenderSettings>;
  const out: RenderSettings = { ...DEFAULT_RENDER };
  const rec = out as unknown as Record<string, unknown>;
  for (const k of Object.keys(DEFAULT_RENDER) as (keyof RenderSettings)[]) {
    const v = src[k];
    if (v !== undefined && typeof v === typeof DEFAULT_RENDER[k] && (typeof v !== 'number' || Number.isFinite(v))) rec[k] = v;
  }
  if (!isTechnique(out.technique)) out.technique = 'standard';
  if (!['hable', 'aces', 'agx', 'neutral'].includes(out.toneMapping)) out.toneMapping = 'aces';
  if (!['sky', 'color', 'image'].includes(out.backdrop)) out.backdrop = 'sky';
  // Older plans only had "sky" on/off; `sky` is derived from the backdrop.
  if (src.backdrop === undefined && src.sky === false) out.backdrop = 'color';
  out.sky = out.backdrop === 'sky';
  if (out.sunSource !== 'generic' && out.sunSource !== 'angle') out.sunSource = 'generic';
  if (out.sunMode !== 'time' && out.sunMode !== 'fixed') out.sunMode = 'time';
  out.clouds = clamp(out.clouds, 0, 1);
  out.exposure = clamp(out.exposure, 0.05, 8);
  out.aoIntensity = clamp(out.aoIntensity, 0, 2);
  out.bloomStrength = clamp(out.bloomStrength, 0, 3);
  out.fStop = clamp(out.fStop, 0.5, 64);
  out.focusDistance = clamp(out.focusDistance, 0, 100000);
  for (const k of ['interiorAmbient', 'daytimeAmbient', 'nighttimeAmbient'] as const) out[k] = clamp(out[k], 0, 3);
  out.shadowIntensity = clamp(out.shadowIntensity, 0, 1);
  out.lineWidth = clamp(out.lineWidth, 0.5, 6);
  out.glassOpacity = clamp(out.glassOpacity, 0, 1);
  out.warmBlend = clamp(out.warmBlend, 0, 1);
  out.coolBlend = clamp(out.coolBlend, 0, 1);
  out.hdThickness = clamp(out.hdThickness, 0.5, 6);
  out.hdExtend = clamp(out.hdExtend, 0, 48);
  out.hdAmplitude = clamp(out.hdAmplitude, 0, 6);
  out.hdFrequency = clamp(out.hdFrequency, 0, 6);
  out.duoDesaturation = clamp(out.duoDesaturation, 0, 1);
  out.duoTone = clamp(out.duoTone, 0, 1);
  out.ptBounces = Math.round(clamp(out.ptBounces, 1, 20));
  out.ptTransBounces = Math.round(clamp(out.ptTransBounces, 1, 30));
  out.ptMaxSamples = Math.round(clamp(out.ptMaxSamples, 1, 100000));
  out.ptEnvironment = clamp(out.ptEnvironment, 0, 10);
  out.ptNightEnvironment = clamp(out.ptNightEnvironment, 0, 10);
  out.hue = clamp(out.hue, -180, 180);
  out.saturation = clamp(out.saturation, 0, 2);
  out.brightness = clamp(out.brightness, 0, 2);
  out.depthStart = clamp(out.depthStart, 0, 100000);
  out.depthEnd = clamp(out.depthEnd, out.depthStart, 100000);
  out.depthOpacity = clamp(out.depthOpacity, 0, 1);
  for (const k of ['sliceXPos', 'sliceYPos', 'sliceZPos'] as const) out[k] = clamp(out[k], 0, 1e6);
  out.sliceXFrom = out.sliceXFrom < 0 ? -1 : 1;
  out.sliceYFrom = out.sliceYFrom < 0 ? -1 : 1;
  out.sunIntensity = clamp(out.sunIntensity, 0, 4);
  out.sunTilt = clamp(out.sunTilt, -90, 90);
  out.sunDirection = ((((out.sunDirection + 180) % 360) + 360) % 360) - 180;
  out.moonAzimuth = out.moonAzimuth < 0 ? -1 : out.moonAzimuth % 360;
  out.moonElevation = clamp(out.moonElevation, 1, 90);
  out.backdropRotation = ((out.backdropRotation % 360) + 360) % 360;
  for (const k of COLOR_KEYS) if (!HEX.test(rec[k] as string)) rec[k] = DEFAULT_RENDER[k];
  if (out.backgroundColor && !HEX.test(out.backgroundColor)) out.backgroundColor = '';
  return out;
}

/** The known keys of a stored partial, each made valid (what a view stores: the values set in that view). */
export function sanitizePartial(v: Partial<RenderSettings> | undefined): Partial<RenderSettings> {
  if (!v || typeof v !== 'object') return {};
  const merged = sanitizeRender(v);
  const out: Partial<RenderSettings> = {};
  const rec = out as Record<string, unknown>;
  for (const k of Object.keys(v)) if (k in DEFAULT_RENDER && !PLAN_WIDE.includes(k as keyof RenderSettings)) rec[k] = merged[k as keyof RenderSettings];
  return out;
}

registerMigration((d) => {
  d.settings.sun = sanitizeSun(d.settings.sun, d.settings.latitude, d.settings.longitude);
  if (d.rendering !== undefined) {
    let techniques = d.rendering.techniques;
    // Older plans stored one plan-wide technique: it becomes the default of every kind of view.
    const old = d.rendering.technique;
    if (!techniques && old && isTechnique(old) && old !== 'standard') techniques = { camera: old, overview: old, elevation: old };
    d.rendering = { ...sanitizeRender(d.rendering), ...(techniques ? { techniques } : {}) };
  }
  if (d.renderViews && typeof d.renderViews === 'object') {
    const ids = new Set((d.cameras ?? []).map((c) => c.id));
    const out: Record<string, Partial<RenderSettings>> = {};
    for (const [id, v] of Object.entries(d.renderViews)) if (ids.has(id)) out[id] = sanitizePartial(v);
    d.renderViews = out;
  } else delete d.renderViews;
  if (!Array.isArray(d.renderBackdrops)) delete d.renderBackdrops;
  else d.renderBackdrops = d.renderBackdrops.filter((b) => b && typeof b.id === 'string' && typeof b.src === 'string');
});

registerNormalizer((d) => {
  const s = d.settings;
  if (!s.sun) return;
  // Cheap checks only: this runs after every edit.
  const sun = s.sun;
  if (
    typeof sun.date !== 'string' ||
    !parseDate(sun.date) ||
    !Number.isFinite(sun.minutes) ||
    sun.minutes < 0 ||
    sun.minutes > 1439 ||
    !Number.isFinite(sun.utcOffset)
  )
    s.sun = sanitizeSun(sun, s.latitude, s.longitude);
});

/**
 * Change the Rendering Technique Defaults (saved with the plan, not undoable).
 * The 3D model is kept (no rebuild): these settings never change geometry.
 */
export function setRenderDefaults(app: App, patch: Partial<RenderSettings> & { techniques?: Partial<TechniqueDefaults> }): void {
  const before = app.store.revision;
  const cur = app.store.data.rendering ?? {};
  const { techniques, ...rest } = patch;
  const next = { ...sanitizeRender({ ...renderOf(app.store.data), ...rest }), techniques: { ...techniqueDefaultsOf(app.store.data), ...(techniques ?? {}) } };
  if (JSON.stringify(cur) === JSON.stringify(next)) return;
  app.store.mutateWithoutHistory((d) => {
    d.rendering = next;
  });
  app.view3d.acceptRevision(before);
}

/**
 * Commit a sun / location change as one undo step without rebuilding the
 * 3D model (the sun never changes geometry).
 */
export function commitSun(app: App, edit: (d: PlanData) => void): void {
  const before = app.store.revision;
  app.store.commit((d) => {
    edit(d);
    d.settings.sun = sanitizeSun(d.settings.sun, d.settings.latitude, d.settings.longitude);
  });
  if (app.store.revision !== before) app.view3d.acceptRevision(before);
}

/**
 * The local date and clock time "now" at the plan's location: the current
 * instant converted to the plan's time zone (plus daylight saving time when
 * it is in effect there), not the computer's own clock.
 */
export function nowInZone(utcOffset: number, dst: boolean, isDst: (date: string) => boolean, nowMs = Date.now()): { date: string; minutes: number } {
  const at = (offsetHours: number): { date: string; minutes: number } => {
    const t = new Date(nowMs + offsetHours * 3600000);
    return {
      date: formatDate({ y: t.getUTCFullYear(), m: t.getUTCMonth() + 1, d: t.getUTCDate() }),
      minutes: t.getUTCHours() * 60 + t.getUTCMinutes(),
    };
  };
  const std = at(utcOffset);
  if (!dst || !isDst(std.date)) return std;
  return at(utcOffset + 1);
}
