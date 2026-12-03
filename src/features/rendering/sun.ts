// Drives the 3D view's sun (DirectionalLight + shadows), sky fill
// (HemisphereLight), background, fog and generated sky for the live view.
//
// Where the sunlight comes from is a per-view choice (Adjust Sunlight):
//   - the Generic Sun: from the plan's location, date and time (our default),
//     at a fixed Tilt and Direction, or following the camera; with the view's
//     Intensity and Color;
//   - a Sun Angle placed in the plan (its own date and time);
//   - nothing (Toggle Sunlight off): night, lit by the moon (Move Moon) and
//     the interior lights.
// Night brings a dim moonlight key light, a dark sky and (optionally) the
// interior lights.
//
// The plan's settings are the source of truth; dialogs preview changes with
// preview() and sun studies animate with setOverride() without touching the
// plan (so neither creates undo steps or marks the plan unsaved).

import * as THREE from 'three';
import type { App } from '../../core/app';
import { daylightFor, smoothstep, type Daylight } from './lighting';
import { renderOf, sunOf, type RenderSettings } from './settings';
import { SkyDome } from './sky';
import { anglePosition, findSunAngle, type SunAngle } from './sunangle';
import { clockSunTimes, sunDirection, sunPositionFor, type SunSettings, type SunTimes } from './solar';

const SCRATCH_DIR = new THREE.Vector3();

export interface SunPreview {
  latitude?: number;
  longitude?: number;
  northAngle?: number;
  sun?: Partial<SunSettings>;
  /** Unsaved Adjust Sunlight values for the live view. */
  view?: Partial<RenderSettings>;
}

export type SunSource = 'time' | 'fixed' | 'follow' | 'angle' | 'off';

export interface SunState {
  latitude: number;
  longitude: number;
  northAngle: number;
  sun: SunSettings;
  azimuth: number;
  elevation: number;
  light: Daylight;
  /** Sunrise / noon / sunset in local clock minutes. */
  times: SunTimes;
  /** Unit vector toward the sun (world). */
  direction: THREE.Vector3;
  /** Where the view's sunlight comes from. */
  source: SunSource;
  /** The Sun Angle in use (source 'angle'). */
  angle: SunAngle | null;
}

/** Azimuth (from north) and elevation of a world direction toward the sun. */
export function anglesOf(dir: THREE.Vector3, northAngle: number): { azimuth: number; elevation: number } {
  const el = (Math.asin(Math.max(-1, Math.min(1, dir.y))) * 180) / Math.PI;
  const h = (Math.atan2(dir.x, -dir.z) * 180) / Math.PI;
  return { azimuth: (((h - northAngle) % 360) + 360) % 360, elevation: el };
}

/**
 * Chief's Generic Sun angles: Tilt is the light's angle to the horizon
 * (-90 = straight down), Direction the way it points, counter-clockwise from
 * screen right. Returns the unit world vector TOWARD the sun.
 */
export function genericSunVector(tilt: number, direction: number): THREE.Vector3 {
  const t = (tilt * Math.PI) / 180;
  const d = (direction * Math.PI) / 180;
  // Light travels along (cos d, -sin d) on screen (y down) = world (cos d, ., -sin d).
  const lx = Math.cos(t) * Math.cos(d);
  const ly = Math.sin(t);
  const lz = -Math.cos(t) * Math.sin(d);
  return new THREE.Vector3(-lx, -ly, -lz).normalize();
}

/** The inverse of genericSunVector. */
export function genericSunAngles(toSun: THREE.Vector3): { tilt: number; direction: number } {
  const l = toSun.clone().negate().normalize();
  const tilt = (Math.asin(Math.max(-1, Math.min(1, l.y))) * 180) / Math.PI;
  const direction = (Math.atan2(-l.z, l.x) * 180) / Math.PI;
  return { tilt: Math.round(tilt * 10) / 10, direction: Math.round(direction * 10) / 10 };
}

export class SunController {
  readonly sky = new SkyDome();
  state: SunState | null = null;
  /** Set by the technique: replaces the background (e.g. white paper for line drawings). */
  forceBackground: string | null = null;
  /** Set by the technique: false hides the generated sky. */
  skyAllowed = true;
  /** Set by the technique: scales the sky fill (Clay keeps more contrast). */
  ambientScale = 1;
  /** Set by the renderer: the view's camera is inside a room (Interior Ambient). */
  interior = false;
  /** Shown instead of the generated sky / colour (an imported backdrop). */
  backdropTexture: THREE.Texture | null = null;
  private previewData: SunPreview | null = null;
  private override: Partial<SunSettings> | null = null;
  private signature = '';
  private listeners: ((s: SunState) => void)[] = [];
  /** Interior lights were switched on by nightfall; remember what to restore. */
  private nightLightsOn: { previous: boolean } | null = null;

  constructor(
    private app: App,
    private viewSettings: () => RenderSettings,
  ) {
    const v = app.view3d;
    v.scene.add(this.sky.mesh);
    this.sky.mesh.visible = false;
    v.onRebuild.push(() => {
      this.signature = '';
      this.apply();
    });
    v.frameHooks.push(() => this.tick());
    app.store.onChange(() => this.tick());
    app.store.onLoad(() => {
      this.previewData = null;
      this.override = null;
      this.tick();
    });
  }

  onChange(fn: (s: SunState) => void): void {
    this.listeners.push(fn);
  }

  /** Show unsaved dialog values (null to drop them). */
  preview(p: SunPreview | null): void {
    this.previewData = p;
    this.tick();
  }

  /** Animate date/time without changing the plan (sun studies); null restores the plan's time. */
  setOverride(o: Partial<SunSettings> | null): void {
    this.override = o;
    this.tick();
  }

  get overriding(): boolean {
    return this.override !== null;
  }

  /** The location and Generic Sun date/time in effect (plan + preview + override). */
  effective(): { latitude: number; longitude: number; northAngle: number; sun: SunSettings } {
    const s = this.app.store.data.settings;
    const p = this.previewData;
    const sun: SunSettings = { ...sunOf(this.app.store.data), ...(p?.sun ?? {}) };
    if (this.override) Object.assign(sun, this.override, { auto: true });
    return {
      latitude: p?.latitude ?? s.latitude,
      longitude: p?.longitude ?? s.longitude,
      northAngle: p?.northAngle ?? s.northAngle,
      sun,
    };
  }

  /** The live view's settings with any unsaved Adjust Sunlight values. */
  private view(): RenderSettings {
    const v = this.viewSettings();
    return this.previewData?.view ? { ...v, ...this.previewData.view } : v;
  }

  /** Re-apply now if anything that affects the sun changed. */
  tick(): void {
    const e = this.effective();
    const r = this.view();
    const plan = this.app.store.data;
    const cam = this.app.view3d.camera as THREE.OrthographicCamera;
    const angle = r.sunSource === 'angle' ? findSunAngle(plan, r.sunAngleId) ?? null : null;
    // Sun Follows Camera: the sun moves with the camera's heading.
    let follow = '';
    if (r.sunFollowsCamera && r.sunSource === 'generic') {
      const dir = this.app.view3d.camera.getWorldDirection(SCRATCH_DIR);
      follow = String(Math.round((Math.atan2(dir.x, dir.z) * 180) / Math.PI / 2));
    }
    const sun = e.sun;
    const angleSig = angle
      ? `${angle.id}|${angle.date}|${angle.minutes}|${angle.utcOffset}|${angle.dst}|${angle.intensity}|${angle.color}|${angle.castsShadows}`
      : '';
    const sig = `${e.latitude}|${e.longitude}|${e.northAngle}|${sun.auto}|${sun.date}|${sun.minutes}|${sun.utcOffset}|${sun.dst}|${sun.azimuth}|${sun.elevation}|${r.sky}|${r.backdrop}|${r.backdropRotation}|${r.backgroundColor}|${r.clouds}|${renderOf(plan).nightLights}|${r.sunlight}|${r.sunSource}|${angleSig}|${r.sunIntensity}|${r.sunColor}|${r.sunMode}|${r.sunTilt}|${r.sunDirection}|${follow}|${r.moonAzimuth}|${r.moonElevation}|${r.interiorAmbient}|${r.daytimeAmbient}|${r.nighttimeAmbient}|${this.interior}|${this.ambientScale}|${this.forceBackground}|${this.skyAllowed}|${this.backdropTexture?.uuid ?? ''}|${!!cam.isOrthographicCamera}`;
    if (sig !== this.signature) {
      this.signature = sig;
      this.apply();
    }
    if (this.sky.mesh.visible) this.sky.follow(this.app.view3d.camera);
  }

  /** Force a full re-apply (e.g. after another feature touched the lights). */
  invalidate(): void {
    this.signature = '';
    this.tick();
  }

  /** Where the sun is for the view: position, source and the Sun Angle used. */
  private position(e: ReturnType<SunController['effective']>, r: RenderSettings): { azimuth: number; elevation: number; dir: THREE.Vector3; source: SunSource; angle: SunAngle | null } {
    const plan = this.app.store.data;
    const fromAngles = (azimuth: number, elevation: number): THREE.Vector3 => {
      const d = sunDirection(azimuth, elevation, e.northAngle);
      return new THREE.Vector3(d.x, d.y, d.z);
    };
    if (r.sunSource === 'angle') {
      const a = findSunAngle(plan, r.sunAngleId);
      if (a) {
        const p = anglePosition({ ...plan, settings: { ...plan.settings, latitude: e.latitude, longitude: e.longitude } }, a);
        return { ...p, dir: fromAngles(p.azimuth, p.elevation), source: 'angle', angle: a };
      }
    }
    if (r.sunFollowsCamera) {
      // Behind the camera and a little to its left, 40° up: surfaces in view are always lit.
      const f = new THREE.Vector3();
      this.app.view3d.camera.getWorldDirection(f);
      f.y = 0;
      if (f.lengthSq() < 1e-6) f.set(0, 0, -1);
      f.normalize();
      const back = f.clone().negate().applyAxisAngle(new THREE.Vector3(0, 1, 0), 0.5);
      const dir = new THREE.Vector3(back.x * Math.cos(0.7), Math.sin(0.7), back.z * Math.cos(0.7)).normalize();
      return { ...anglesOf(dir, e.northAngle), dir, source: 'follow', angle: null };
    }
    if (r.sunMode === 'fixed') {
      const dir = genericSunVector(r.sunTilt, r.sunDirection);
      return { ...anglesOf(dir, e.northAngle), dir, source: 'fixed', angle: null };
    }
    // From the plan's date and time (or the plan's legacy fixed azimuth/elevation).
    const pos = sunPositionFor(e.sun, e);
    return { ...pos, dir: fromAngles(pos.azimuth, pos.elevation), source: e.sun.auto ? 'time' : 'fixed', angle: null };
  }

  private apply(): void {
    const app = this.app;
    const v = app.view3d;
    const e = this.effective();
    const render = this.view();
    const plan = app.store.data;
    const pos = this.position(e, render);
    const off = !render.sunlight;
    // Toggle Sunlight off: night lighting whatever the time.
    const lightEl = off ? Math.min(pos.elevation, -20) : pos.elevation;
    const light = daylightFor(pos.azimuth, lightEl);
    // Move Moon: the view's own moon position.
    if (light.moon && render.moonAzimuth >= 0) {
      light.keyAzimuth = render.moonAzimuth;
      light.keyElevation = render.moonElevation;
    }
    const direction = off ? new THREE.Vector3(0, -1, 0) : pos.dir.clone();
    const times = clockSunTimes(pos.angle ? { date: pos.angle.date, utcOffset: pos.angle.utcOffset, dst: pos.angle.dst } : e.sun, e);

    // Key light (sun or moon) and its shadow camera.
    const keyDir =
      light.moon || off
        ? (() => {
            const k = sunDirection(light.keyAzimuth, light.keyElevation, e.northAngle);
            return new THREE.Vector3(k.x, k.y, k.z);
          })()
        : pos.dir.clone().setY(Math.max(pos.dir.y, Math.sin((0.5 * Math.PI) / 180))).normalize();
    const sun = v.sun;
    let intensity = light.keyIntensity;
    const tint = new THREE.Color(1, 1, 1);
    if (!light.moon && !off) {
      if (pos.angle) {
        intensity *= pos.angle.intensity;
        tint.set(pos.angle.color);
      } else {
        intensity *= render.sunIntensity;
        tint.set(render.sunColor);
      }
    }
    sun.color.setRGB(light.keyColor[0] * tint.r, light.keyColor[1] * tint.g, light.keyColor[2] * tint.b);
    sun.intensity = intensity;
    sun.visible = intensity > 0.002;
    (sun.userData as { castsShadows?: boolean }).castsShadows = pos.angle ? pos.angle.castsShadows : true;
    this.placeLight(keyDir, light.keyElevation);

    // Sky fill, scaled by the view's ambient settings (Interior / Daytime / Nighttime Ambient).
    const dayAmb = this.interior ? render.interiorAmbient : render.daytimeAmbient;
    const nightAmb = this.interior ? render.interiorAmbient * 0.45 : render.nighttimeAmbient;
    const amb = (nightAmb + (dayAmb - nightAmb) * smoothstep(0, 1, light.daylight)) * this.ambientScale;
    v.hemi.color.setRGB(light.skyColor[0], light.skyColor[1], light.skyColor[2], THREE.SRGBColorSpace);
    v.hemi.groundColor.setRGB(light.groundColor[0], light.groundColor[1], light.groundColor[2], THREE.SRGBColorSpace);
    v.hemi.intensity = light.hemiIntensity * amb;

    // Background, fog and the generated sky (not in orthographic views: elevations use a plain backdrop).
    const ortho = !!(v.camera as THREE.OrthographicCamera).isOrthographicCamera;
    // A technique's own background (white paper for Vector View...) replaces the generated sky; a
    // backdrop the user chose for the view (an image, a custom color) still shows.
    const image = this.backdropTexture;
    const showSky = !image && render.backdrop === 'sky' && this.skyAllowed && !ortho && !this.forceBackground;
    const custom = render.backdrop !== 'sky' && render.backgroundColor ? render.backgroundColor : null;
    const bg = custom ?? this.forceBackground ?? light.horizon;
    if (image) {
      if (v.scene.background !== image) v.scene.background = image;
      (v.scene as THREE.Scene & { backgroundRotation?: THREE.Euler }).backgroundRotation?.set(0, (render.backdropRotation * Math.PI) / 180, 0);
    } else if (v.scene.background instanceof THREE.Color) v.scene.background.set(bg);
    else v.scene.background = new THREE.Color(bg);
    const fog = v.scene.fog as THREE.Fog | null;
    if (fog) fog.color.set(bg);
    this.sky.mesh.visible = showSky;
    this.sky.update({ sunDir: off ? new THREE.Vector3(0, -0.5, 1).normalize() : direction, elevation: lightEl, clouds: render.clouds });
    if (showSky) this.sky.follow(v.camera);

    // Interior lights at night.
    const night = light.daylight < 0.12;
    const nightLights = renderOf(plan).nightLights;
    if (nightLights && night && !this.nightLightsOn) {
      this.nightLightsOn = { previous: v.interiorLights };
      if (!v.interiorLights) v.interiorLights = true;
    } else if ((!night || !nightLights) && this.nightLightsOn) {
      const prev = this.nightLightsOn.previous;
      this.nightLightsOn = null;
      if (v.interiorLights !== prev) v.interiorLights = prev;
    }

    this.state = {
      ...e,
      sun: pos.angle ? { ...e.sun, date: pos.angle.date, minutes: pos.angle.minutes, utcOffset: pos.angle.utcOffset, dst: pos.angle.dst, auto: true } : e.sun,
      azimuth: pos.azimuth,
      elevation: off ? -90 : pos.elevation,
      light,
      times,
      direction,
      source: off ? 'off' : pos.source,
      angle: pos.angle,
    };
    for (const fn of this.listeners) {
      try {
        fn(this.state);
      } catch (err) {
        console.error(err);
      }
    }
  }

  /** Put the directional light along `dir` from the house and fit its shadow camera. */
  private placeLight(dir: THREE.Vector3, elevation: number): void {
    const v = this.app.view3d;
    const sun = v.sun;
    const box = v.bounds;
    const center = new THREE.Vector3();
    let r = 600;
    if (!box.isEmpty()) {
      const sphere = box.getBoundingSphere(new THREE.Sphere());
      center.copy(sphere.center);
      r = Math.max(sphere.radius, 120);
    }
    const dist = r * 3 + 2000;
    sun.position.copy(center).addScaledVector(dir, dist);
    sun.target.position.copy(center);
    sun.target.updateMatrixWorld();
    sun.updateMatrixWorld();
    const cam = sun.shadow.camera;
    const half = r * 1.05 + 60;
    cam.left = -half;
    cam.right = half;
    cam.top = half;
    cam.bottom = -half;
    // Low sun: shadows fall far from the house, so look further along the light.
    const reach = Math.min(60000, (2 * r) / Math.sin(Math.max(elevation, 2) * (Math.PI / 180)));
    cam.near = Math.max(1, dist - r * 1.3 - 100);
    cam.far = dist + r * 1.3 + reach;
    cam.updateProjectionMatrix();
    sun.shadow.needsUpdate = true;
  }
}
