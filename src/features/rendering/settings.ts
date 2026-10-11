// Plan data owned by the rendering feature:
//   settings.sun  — sun date/time/time zone (undoable, like any plan setting)
//   rendering     — view settings: technique, sky, exposure, effects and ray
//                   tracing options (saved with the plan, kept out of undo
//                   like layer visibility: change them with setRender()).

import type { App } from '../../core/app';
import type { PlanData } from '../../core/model';
import { registerHeavyKey, registerMigration, registerNormalizer } from '../../core/registry';
import { cityAt } from './cities';
import { clamp, formatDate, parseDate, utcOffsetForLongitude, type SunSettings } from './solar';

export type TechniqueId = 'standard' | 'clay' | 'glass' | 'technical' | 'lines' | 'watercolor';
export type ToneMappingId = 'aces' | 'agx' | 'neutral';

export interface RenderSettings {
  /** Rendering technique of the 3D view (ray tracing is a mode on top of these). */
  technique: TechniqueId;
  /** Generated (physical) sky instead of a plain background colour. */
  sky: boolean;
  /** Cloud cover in the generated sky, 0..1. */
  clouds: number;
  exposure: number;
  toneMapping: ToneMappingId;
  /** Screen-space ambient occlusion (GTAO). */
  ao: boolean;
  aoIntensity: number;
  bloom: boolean;
  bloomStrength: number;
  /** Switch interior lights on automatically when the sun is down. */
  nightLights: boolean;
  /** Technique options. */
  lineWidth: number;
  glassColor: string;
  glassOpacity: number;
  clayColor: string;
  watercolorEdges: number;
  watercolorGrain: number;
  watercolorBleed: number;
  /** Ray tracing (Physically Based). */
  ptBounces: number;
  ptMaxSamples: number;
  ptEnvironment: number;
  ptDenoise: boolean;
}

export const DEFAULT_RENDER: RenderSettings = {
  technique: 'standard',
  sky: true,
  clouds: 0.25,
  exposure: 1.05,
  toneMapping: 'aces',
  ao: false,
  aoIntensity: 1,
  bloom: false,
  bloomStrength: 0.35,
  nightLights: true,
  lineWidth: 1.25,
  glassColor: '#7fa6cf',
  glassOpacity: 0.22,
  clayColor: '#ebe8e2',
  watercolorEdges: 1,
  watercolorGrain: 1,
  watercolorBleed: 1,
  ptBounces: 6,
  ptMaxSamples: 500,
  ptEnvironment: 1,
  ptDenoise: true,
};

export const TECHNIQUES: { id: TechniqueId; label: string }[] = [
  { id: 'standard', label: 'Standard' },
  { id: 'clay', label: 'Clay' },
  { id: 'glass', label: 'Glass House' },
  { id: 'technical', label: 'Technical Illustration' },
  { id: 'lines', label: 'Line Drawing' },
  { id: 'watercolor', label: 'Watercolor' },
];

declare module '../../core/model' {
  interface PlanSettings {
    /** Sun date, time and time zone (see SunSettings in features/rendering/solar.ts). */
    sun?: SunSettings;
  }
  interface PlanData {
    /** 3D view rendering settings (features/rendering). Not part of undo history. */
    rendering?: Partial<RenderSettings>;
  }
}

// View settings are saved with the plan but are not undoable (like layers3d).
registerHeavyKey('rendering');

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

/** The plan's rendering settings merged over the defaults. */
export function renderOf(plan: PlanData): RenderSettings {
  return sanitizeRender(plan.rendering);
}

export function sanitizeRender(r: Partial<RenderSettings> | undefined): RenderSettings {
  const src = (r && typeof r === 'object' ? r : {}) as Partial<RenderSettings>;
  const out: RenderSettings = { ...DEFAULT_RENDER };
  for (const k of Object.keys(DEFAULT_RENDER) as (keyof RenderSettings)[]) {
    const v = src[k];
    if (v !== undefined && typeof v === typeof DEFAULT_RENDER[k]) (out as unknown as Record<string, unknown>)[k] = v;
  }
  if (!TECHNIQUES.some((t) => t.id === out.technique)) out.technique = 'standard';
  if (!['aces', 'agx', 'neutral'].includes(out.toneMapping)) out.toneMapping = 'aces';
  out.clouds = clamp(out.clouds, 0, 1);
  out.exposure = clamp(out.exposure, 0.05, 8);
  out.aoIntensity = clamp(out.aoIntensity, 0, 2);
  out.bloomStrength = clamp(out.bloomStrength, 0, 3);
  out.lineWidth = clamp(out.lineWidth, 0.5, 6);
  out.glassOpacity = clamp(out.glassOpacity, 0, 1);
  out.ptBounces = Math.round(clamp(out.ptBounces, 1, 20));
  out.ptMaxSamples = Math.round(clamp(out.ptMaxSamples, 1, 100000));
  out.ptEnvironment = clamp(out.ptEnvironment, 0, 10);
  for (const k of ['glassColor', 'clayColor'] as const) if (!/^#[0-9a-f]{6}$/i.test(out[k])) out[k] = DEFAULT_RENDER[k];
  return out;
}

registerMigration((d) => {
  d.settings.sun = sanitizeSun(d.settings.sun, d.settings.latitude, d.settings.longitude);
  if (d.rendering !== undefined) d.rendering = sanitizeRender(d.rendering);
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
 * Change rendering settings (saved with the plan, not undoable). The 3D model
 * is kept (no rebuild): these settings never change geometry.
 */
export function setRender(app: App, patch: Partial<RenderSettings>): void {
  const before = app.store.revision;
  const cur = renderOf(app.store.data);
  const next = sanitizeRender({ ...cur, ...patch });
  if (JSON.stringify(cur) === JSON.stringify(next) && app.store.data.rendering) return;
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
