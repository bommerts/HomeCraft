// Move Sun, Move Moon and Rotate Spherical Backdrop (Chief Architect, 3D >
// Lighting / Camera View Options [M p.1207]): drag in the 3D view to move the
// Generic Sun or the moon across the sky (Ctrl+click puts it where you click),
// or to turn a spherical backdrop. While a mode is on, the Sun/Moon Direction
// Indicator at the bottom left shows where the sun or moon is relative to the
// front of the building. Esc, or the command again, ends the mode.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { RenderingController } from './controller';
import type { RenderSettings } from './settings';
import { compassName } from './solar';
import { genericSunAngles, genericSunVector } from './sun';

export type DragMode = 'sun' | 'moon' | 'backdrop';

const HINTS: Record<DragMode, string> = {
  sun: 'Move Sun: drag in the view to move the sun (Ctrl+click puts it where you click). Esc ends.',
  moon: 'Move Moon: drag in the view to move the moon (Ctrl+click puts it where you click). Esc ends.',
  backdrop: 'Rotate Spherical Backdrop: drag left or right to turn the backdrop. Esc ends.',
};

export class DragModes {
  mode: DragMode | null = null;
  private drag: { x: number; y: number; start: Partial<RenderSettings>; patch: Partial<RenderSettings> | null } | null = null;
  private indicator: HTMLElement;
  private listeners: (() => void)[] = [];

  constructor(
    private app: App,
    private rc: RenderingController,
  ) {
    const canvas = app.view3d.renderer.domElement;
    const host = canvas.parentElement ?? document.body;
    this.indicator = document.createElement('div');
    this.indicator.className = 'rnd-sun-indicator';
    this.indicator.hidden = true;
    host.append(this.indicator);
    // Capture phase on the host: the orbit controls on the canvas never see the drag.
    host.addEventListener('pointerdown', (e) => this.down(e), true);
    window.addEventListener('pointermove', (e) => this.move(e));
    window.addEventListener('pointerup', () => this.up());
    window.addEventListener(
      'keydown',
      (e) => {
        if (this.mode && e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
          this.set(null);
        }
      },
      true,
    );
    // Leaving the 3D view (or loading a plan) ends the mode.
    app.views?.onChange(() => {
      const k = app.views.active.kind;
      if (this.mode && (k === 'plan' || k === 'layout' || k === 'materials-list' || k === 'workspace')) this.set(null);
    });
    app.store.onLoad(() => this.set(null));
    rc.sun.onChange(() => this.drawIndicator());
  }

  onChange(fn: () => void): void {
    this.listeners.push(fn);
  }

  set(mode: DragMode | null): void {
    if (mode === this.mode) return;
    if (mode === 'sun' && this.rc.settings.sunFollowsCamera) {
      this.app.ui.toast('Move Sun needs Sun Follows Camera off (3D > Lighting > Adjust Sunlight).');
      return;
    }
    if (mode === 'backdrop') {
      const r = this.rc.settings;
      if (r.backdrop !== 'image' || !r.backdropSpherical) {
        // A spherical backdrop is a 360° image: other backdrops cannot turn.
        const sph = this.app.store.data.renderBackdrops?.find((b) => b.id === r.backdropImage)?.spherical;
        if (!sph) {
          this.app.ui.toast('Rotate Spherical Backdrop needs a spherical backdrop image in this view.');
          return;
        }
      }
    }
    this.mode = mode;
    this.drag = null;
    this.app.view3d.renderer.domElement.style.cursor = mode ? (mode === 'backdrop' ? 'ew-resize' : 'crosshair') : '';
    if (mode) this.app.ui.setHint(HINTS[mode]);
    this.indicator.hidden = !mode || mode === 'backdrop';
    this.drawIndicator();
    for (const fn of this.listeners) fn();
  }

  toggle(mode: DragMode): void {
    this.set(this.mode === mode ? null : mode);
  }

  private down(e: PointerEvent): void {
    if (!this.mode || e.button !== 0 || e.target !== this.app.view3d.renderer.domElement) return;
    e.preventDefault();
    e.stopPropagation();
    const r = this.rc.settings;
    if (e.ctrlKey || e.metaKey) {
      this.placeAt(e);
      return;
    }
    this.drag = { x: e.clientX, y: e.clientY, start: { ...r }, patch: null };
  }

  /** The direction toward the sun / moon now (world). */
  private current(): THREE.Vector3 {
    const st = this.rc.sun.state;
    if (this.mode === 'moon' && st) {
      const az = (st.light.keyAzimuth * Math.PI) / 180 + ((st.northAngle ?? 0) * Math.PI) / 180;
      const el = (st.light.keyElevation * Math.PI) / 180;
      return new THREE.Vector3(Math.cos(el) * Math.sin(az), Math.sin(el), -Math.cos(el) * Math.cos(az));
    }
    return st?.direction.clone() ?? genericSunVector(-45, 45);
  }

  private patchFor(dir: THREE.Vector3): Partial<RenderSettings> {
    const d = dir.clone();
    // Keep it in the sky.
    d.y = Math.max(d.y, Math.sin((2 * Math.PI) / 180));
    d.normalize();
    if (this.mode === 'moon') {
      const north = this.app.store.data.settings.northAngle ?? 0;
      const az = ((((Math.atan2(d.x, -d.z) * 180) / Math.PI - north) % 360) + 360) % 360;
      return { moonAzimuth: Math.round(az * 10) / 10, moonElevation: Math.round((Math.asin(d.y) * 1800) / Math.PI) / 10 };
    }
    const g = genericSunAngles(d);
    return { sunSource: 'generic', sunMode: 'fixed', sunFollowsCamera: false, sunTilt: g.tilt, sunDirection: g.direction };
  }

  /** Ctrl+click: put the sun (or moon) where the click is in the sky. */
  private placeAt(e: PointerEvent): void {
    const canvas = this.app.view3d.renderer.domElement;
    const rect = canvas.getBoundingClientRect();
    const ndc = new THREE.Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, this.app.view3d.camera);
    if (this.mode === 'backdrop') return;
    this.rc.set(this.patchFor(ray.ray.direction.clone()));
  }

  private move(e: PointerEvent): void {
    const d = this.drag;
    if (!d || !this.mode) return;
    const dx = e.clientX - d.x;
    const dy = e.clientY - d.y;
    let patch: Partial<RenderSettings>;
    if (this.mode === 'backdrop') {
      patch = { backdropRotation: ((((d.start.backdropRotation ?? 0) - dx * 0.25) % 360) + 360) % 360 };
    } else {
      // Rotate about the vertical (left/right) and tilt (up/down) from where the drag began.
      if (!d.patch) (d as { base?: THREE.Vector3 }).base = this.current();
      const base = ((d as { base?: THREE.Vector3 }).base ?? this.current()).clone();
      base.applyAxisAngle(new THREE.Vector3(0, 1, 0), -dx * 0.006);
      const el = Math.asin(Math.max(-1, Math.min(1, base.y))) - dy * 0.005;
      const h = Math.hypot(base.x, base.z) || 1;
      const elc = Math.max((2 * Math.PI) / 180, Math.min((89 * Math.PI) / 180, el));
      const dir = new THREE.Vector3((base.x / h) * Math.cos(elc), Math.sin(elc), (base.z / h) * Math.cos(elc));
      patch = this.patchFor(dir);
    }
    d.patch = patch;
    this.rc.sun.preview({ view: patch });
    if (this.mode === 'backdrop') this.rc.set(patch);
    this.drawIndicator();
  }

  private up(): void {
    const d = this.drag;
    this.drag = null;
    if (!d?.patch) return;
    this.rc.sun.preview(null);
    this.rc.set(d.patch);
  }

  /** The Sun/Moon Direction Indicator: a top view with the building's front at the bottom. */
  private drawIndicator(): void {
    if (this.indicator.hidden) return;
    const st = this.rc.sun.state;
    if (!st) return;
    const moon = this.mode === 'moon';
    const az = moon ? st.light.keyAzimuth : st.azimuth;
    const el = moon ? st.light.keyElevation : st.elevation;
    // Plan direction of the azimuth (north angle applied), drawn with plan "up" at the top.
    const h = (((st.northAngle ?? 0) + az) * Math.PI) / 180;
    const r = 34 * (1 - Math.max(0, Math.min(90, el)) / 90) + 4;
    const x = 44 + Math.sin(h) * r;
    const y = 44 - Math.cos(h) * r;
    const body = moon
      ? `<path d="M${x + 4} ${y - 5}a6 6 0 1 0 0 10a5 5 0 0 1 0-10z" fill="#c9d4ee" stroke="#4a5d8c"/>`
      : `<circle cx="${x}" cy="${y}" r="5.5" fill="#f5c542" stroke="#c77d0a"/>`;
    this.indicator.innerHTML =
      `<svg viewBox="0 0 88 88" width="88" height="88" aria-hidden="true">` +
      `<circle cx="44" cy="44" r="38" fill="var(--hud-bg, rgba(255,255,255,.85))" stroke="var(--chrome-border, #aaa)"/>` +
      `<circle cx="44" cy="44" r="19" fill="none" stroke="var(--chrome-border, #aaa)" stroke-dasharray="2 3"/>` +
      `<rect x="36" y="38" width="16" height="12" fill="none" stroke="var(--hud-text, #333)" stroke-width="1.2"/>` +
      `<path d="M36 50h16" stroke="var(--accent, #2f7de1)" stroke-width="2.2"/>` +
      `<text x="44" y="12" text-anchor="middle" font-size="8" fill="var(--hud-text, #333)">${north(st.northAngle ?? 0)}</text>` +
      body +
      `</svg><div class="rnd-sun-indicator-text">${moon ? 'Moon' : 'Sun'} ${Math.round(el)}° ${compassName(az)}</div>`;
  }
}

/** Which compass point is at the top of the plan. */
function north(northAngle: number): string {
  return compassName(((360 - northAngle) % 360 + 360) % 360);
}
