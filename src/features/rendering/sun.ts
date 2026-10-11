// Drives the 3D view's sun (DirectionalLight + shadows), sky fill
// (HemisphereLight), background, fog and generated sky from the plan's
// location, north angle, date and time. Night brings a dim moonlight key
// light, a dark sky and (optionally) the interior lights.
//
// The plan's settings are the source of truth; dialogs preview changes with
// preview() and sun studies animate with setOverride() without touching the
// plan (so neither creates undo steps or marks the plan unsaved).

import * as THREE from 'three';
import type { App } from '../../core/app';
import { daylightFor, type Daylight } from './lighting';
import { renderOf, sunOf } from './settings';
import { SkyDome } from './sky';
import { clockSunTimes, sunDirection, sunPositionFor, type SunSettings, type SunTimes } from './solar';

export interface SunPreview {
  latitude?: number;
  longitude?: number;
  northAngle?: number;
  sun?: Partial<SunSettings>;
}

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
}

export class SunController {
  readonly sky = new SkyDome();
  state: SunState | null = null;
  /** Set by the technique: replaces the background (e.g. white paper for line drawings). */
  forceBackground: string | null = null;
  /** Set by the technique: false hides the generated sky. */
  skyAllowed = true;
  private previewData: SunPreview | null = null;
  private override: Partial<SunSettings> | null = null;
  private signature = '';
  private listeners: ((s: SunState) => void)[] = [];
  /** Interior lights were switched on by nightfall; remember what to restore. */
  private nightLightsOn: { previous: boolean } | null = null;

  constructor(private app: App) {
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

  /** The location and sun settings in effect (plan + preview + override). */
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

  /** Re-apply now if anything that affects the sun changed. */
  tick(): void {
    const e = this.effective();
    const r = renderOf(this.app.store.data);
    const cam = this.app.view3d.camera as THREE.OrthographicCamera;
    const sig = JSON.stringify([e, r.sky, r.clouds, r.nightLights, this.forceBackground, this.skyAllowed, !!cam.isOrthographicCamera]);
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

  private apply(): void {
    const app = this.app;
    const v = app.view3d;
    const e = this.effective();
    const render = renderOf(app.store.data);
    const pos = sunPositionFor(e.sun, e);
    const light = daylightFor(pos.azimuth, pos.elevation);
    const d = sunDirection(pos.azimuth, pos.elevation, e.northAngle);
    const direction = new THREE.Vector3(d.x, d.y, d.z);
    const times = clockSunTimes(e.sun, e);

    // Key light (sun or moon) and its shadow camera.
    const k = sunDirection(light.keyAzimuth, light.keyElevation, e.northAngle);
    const keyDir = new THREE.Vector3(k.x, k.y, k.z);
    const sun = v.sun;
    sun.color.setRGB(light.keyColor[0], light.keyColor[1], light.keyColor[2]);
    sun.intensity = light.keyIntensity;
    sun.visible = light.keyIntensity > 0.002;
    this.placeLight(keyDir, light.keyElevation);

    // Sky fill.
    v.hemi.color.setRGB(light.skyColor[0], light.skyColor[1], light.skyColor[2], THREE.SRGBColorSpace);
    v.hemi.groundColor.setRGB(light.groundColor[0], light.groundColor[1], light.groundColor[2], THREE.SRGBColorSpace);
    v.hemi.intensity = light.hemiIntensity;

    // Background, fog and the generated sky (not in orthographic views: elevations use a plain backdrop).
    const ortho = !!(v.camera as THREE.OrthographicCamera).isOrthographicCamera;
    const showSky = render.sky && this.skyAllowed && !ortho && !this.forceBackground;
    const bg = this.forceBackground ?? light.horizon;
    if (v.scene.background instanceof THREE.Color) v.scene.background.set(bg);
    else v.scene.background = new THREE.Color(bg);
    const fog = v.scene.fog as THREE.Fog | null;
    if (fog) {
      fog.color.set(this.forceBackground ?? light.horizon);
    }
    this.sky.mesh.visible = showSky;
    this.sky.update({ sunDir: direction, elevation: pos.elevation, clouds: render.clouds });
    if (showSky) this.sky.follow(v.camera);

    // Interior lights at night.
    const night = light.daylight < 0.12;
    if (render.nightLights && night && !this.nightLightsOn) {
      this.nightLightsOn = { previous: v.interiorLights };
      if (!v.interiorLights) v.interiorLights = true;
    } else if ((!night || !render.nightLights) && this.nightLightsOn) {
      const prev = this.nightLightsOn.previous;
      this.nightLightsOn = null;
      if (v.interiorLights !== prev) v.interiorLights = prev;
    }

    this.state = { ...e, azimuth: pos.azimuth, elevation: pos.elevation, light, times, direction };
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
