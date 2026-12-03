// Ties the rendering pieces together for one running app: the live view's
// settings (viewstate.ts), the sun, the technique, post-processing, the
// Physically Based path tracer, exposure / tone mapping, the Camera View
// Options that change the scene (shadows, hidden camera-facing walls, the
// Cross Section Slider, Depth Cue, interior light shadows) and the 3D view's
// renderOverride.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { pointInPolygon } from '../../core/geometry';
import { runtime } from '../cameras/runtime';
import { backdropTexture, clearBackdropCache, findBackdrop, onBackdropLoaded } from './backdrop';
import { toneMappingFor } from './exposure';
import { applyHidden, hiddenForCamera } from './facing';
import { isShown } from './meshdata';
import { PathTracer } from './pathtracer';
import { PostFX } from './postfx';
import { quietBenignShaderWarnings } from './quiet';
import { MirrorReflections } from './reflections';
import type { RenderSettings, TechniqueId } from './settings';
import { slicePlane, slicesOf } from './slider';
import { SunController } from './sun';
import { setMaterialLookup } from './sunangle';
import { TechniqueController, techniqueTraits } from './techniques';
import { ViewStates } from './viewstate';

type Override = NonNullable<App['view3d']['renderOverride']>;

/** Interior lights that cast shadows in Standard views at night (the strongest near the camera). */
const SHADOW_LIGHTS = 2;
const SCRATCH_LIGHT_POS = new THREE.Vector3();

const POCHE_COLOR = '#30343b';

export class RenderingController {
  readonly views: ViewStates;
  readonly sun: SunController;
  readonly techniques: TechniqueController;
  readonly postfx: PostFX;
  readonly pt: PathTracer;
  readonly mirrors: MirrorReflections;
  private prevOverride: Override | null = null;
  private readonly override: Override;
  private inOverride = false;
  private settingsSig = '';
  private ptSig = '';
  private listeners: (() => void)[] = [];
  /** Hide Camera-Facing Exterior Walls: the hidden set for the current camera. */
  private hiddenSig = '';
  private hiddenKeys = new Set<string>();
  /** Cross Section Slider planes added to the renderer's clipping planes. */
  private slicePlanes: THREE.Plane[] = [];
  private readonly pocheMat = new THREE.MeshBasicMaterial({
    color: POCHE_COLOR,
    side: THREE.BackSide,
    fog: false,
    toneMapped: false,
    polygonOffset: true,
    polygonOffsetFactor: -1,
    polygonOffsetUnits: -2,
  });
  /** The indoor fill light as others set it, and what we last wrote. */
  private fillBase = 0;
  private fillWritten = -1;
  private interiorSig = '';
  private shadowLights = new Set<THREE.Light>();
  private lightPos = new Map<THREE.Light, string>();
  private fogBase: { near: number; far: number } | null = null;
  private backdropSig = '';
  private lastOrtho = false;

  constructor(readonly app: App) {
    const v = app.view3d;
    quietBenignShaderWarnings();
    this.views = new ViewStates(app);
    const settings = (): RenderSettings => this.views.current();
    this.sun = new SunController(app, settings);
    this.techniques = new TechniqueController(app, this.sun, settings);
    this.postfx = new PostFX(v.renderer, v.scene);
    this.pt = new PathTracer(app, this.sun, settings);
    this.mirrors = new MirrorReflections(app);
    setMaterialLookup((mesh) => this.techniques.originalMaterial(mesh));
    // Hidden walls still cast the sun's shadow (the rooms stay lit as they are).
    v.sun.shadow.camera.layers.enable(1);
    this.override = (renderer, scene, camera) => this.render(renderer, scene, camera);
    this.installOverride();
    v.frameHooks.push(() => {
      // Another feature may have replaced the override: chain to it rather than lose ours.
      if (v.renderOverride !== this.override) this.installOverride();
      this.frame();
    });
    v.onRebuild.push(() => {
      this.hiddenSig = '';
      this.lightPos.clear();
      this.shadowLights.clear();
    });
    this.views.onChange(() => this.syncSettings());
    app.store.onChange(() => this.syncSettings());
    app.store.onLoad(() => {
      if (this.pt.active) this.pt.stop();
      clearBackdropCache();
      this.backdropSig = '';
      this.sun.backdropTexture = null;
      this.pt.backdropEnv = null;
      this.syncSettings();
    });
    onBackdropLoaded(() => {
      this.backdropSig = '';
      this.syncBackdrop();
    });
    this.syncSettings();
  }

  /** Called when the technique, ray tracing or effects change (menus and toolbar refresh). Returns a function that stops it. */
  onChange(fn: () => void): () => void {
    this.listeners.push(fn);
    return () => {
      const i = this.listeners.indexOf(fn);
      if (i >= 0) this.listeners.splice(i, 1);
    };
  }

  private emit(): void {
    for (const fn of this.listeners) {
      try {
        fn();
      } catch (err) {
        console.error(err);
      }
    }
  }

  /** The live view's rendering settings. */
  get settings(): RenderSettings {
    return this.views.current();
  }

  /** Change the live view's settings (Camera View Options, Rendering Technique Options...). */
  set(patch: Partial<RenderSettings>): void {
    this.views.patch(patch);
    this.syncSettings();
  }

  private installOverride(): void {
    const v = this.app.view3d;
    const cur = v.renderOverride;
    if (cur === this.override) return;
    this.prevOverride = cur;
    v.renderOverride = this.override;
  }

  /** Physically Based rendering is only available in perspective views [M p.1225]. */
  pbrAllowed(): boolean {
    return !this.app.view3d.orthoCamera;
  }

  /** The technique the view shows now (Physically Based falls back to Standard in orthographic views). */
  get technique(): TechniqueId {
    return this.settings.technique;
  }

  /** Apply the live view's technique, exposure, tone mapping, ray tracing and effects. */
  syncSettings(): void {
    const r = this.settings;
    const ortho = !this.pbrAllowed();
    const sig = JSON.stringify([r, ortho, this.views.key]);
    if (sig === this.settingsSig) return;
    this.settingsSig = sig;
    const v = this.app.view3d;
    const wantPt = r.technique === 'pbr' && !ortho;
    const raster: TechniqueId = r.technique === 'pbr' ? 'standard' : r.technique;
    this.techniques.set(raster);
    this.techniques.settingsChanged();
    if (wantPt && !this.pt.active) void this.startPt();
    else if (!wantPt && this.pt.active) this.stopPt();
    this.applyToneMapping();
    if (!this.pt.active) v.renderer.toneMappingExposure = r.exposure * techniqueTraits(raster).exposure;
    (v.scene.userData as { renderTechnique?: string }).renderTechnique = wantPt ? 'physically-based' : raster;
    const ptSig = JSON.stringify([r.ptBounces, r.ptTransBounces, r.ptEnvironment, r.ptNightEnvironment, r.ptOnlyBackdrop, r.backdrop, r.backdropImage, r.backdropRotation, r.clouds, r.dof, r.fStop, r.focusDistance, r.sunlight, this.views.key]);
    if (ptSig !== this.ptSig) {
      this.ptSig = ptSig;
      this.pt.settingsChanged();
    }
    this.hiddenSig = '';
    this.syncBackdrop();
    this.sun.tick();
    this.emit();
  }

  private applyToneMapping(): void {
    const r = this.settings;
    const flat = !this.pt.active && techniqueTraits(r.technique === 'pbr' ? 'standard' : r.technique).flat;
    this.app.view3d.renderer.toneMapping = flat ? THREE.NoToneMapping : toneMappingFor(r.toneMapping);
  }

  /** The view's backdrop image (loads it on first use). */
  private syncBackdrop(): void {
    const r = this.settings;
    const asset = r.backdrop === 'image' ? findBackdrop(this.app, r.backdropImage) : undefined;
    const tex = backdropTexture(asset);
    const sig = `${asset?.id ?? ''}|${tex?.uuid ?? ''}|${asset?.spherical}`;
    if (sig === this.backdropSig) return;
    this.backdropSig = sig;
    this.sun.backdropTexture = tex;
    this.pt.backdropEnv = tex && asset?.spherical ? tex : null;
    this.sun.invalidate();
    if (this.pt.active) this.pt.settingsChanged();
  }

  // ---------------------------------------------------------------- techniques

  setTechnique(id: TechniqueId): void {
    if (id === 'pbr' && !this.pbrAllowed()) {
      this.app.ui.toast('Physically Based rendering is not available in orthographic cross section, elevation and overview views.');
      return;
    }
    this.set({ technique: id });
  }

  // ---------------------------------------------------------------- ray tracing

  private async startPt(): Promise<void> {
    if (this.pt.active) return;
    this.techniques.suspend(true);
    this.techniques.setOverlaysVisible(false);
    this.applyToneMapping();
    const ok = await this.pt.start();
    if (!ok) {
      this.techniques.suspend(false);
      this.techniques.setOverlaysVisible(true);
      // Leave the view in Standard: the technique is unavailable here.
      if (this.settings.technique === 'pbr') this.views.patch({ technique: 'standard' });
    }
    this.applyToneMapping();
    this.emit();
  }

  private stopPt(): void {
    if (!this.pt.active) return;
    this.pt.stop();
    this.techniques.suspend(false);
    this.techniques.setOverlaysVisible(true);
    this.applyToneMapping();
    const r = this.settings;
    this.app.view3d.renderer.toneMappingExposure = r.exposure * techniqueTraits(r.technique === 'pbr' ? 'standard' : r.technique).exposure;
    this.emit();
  }

  // ---------------------------------------------------------------- per frame

  private frame(): void {
    const v = this.app.view3d;
    // Switching between perspective and orthographic changes what the view can show (Physically Based).
    const ortho = !this.pbrAllowed();
    if (ortho !== this.lastOrtho) {
      this.lastOrtho = ortho;
      this.syncSettings();
    }
    const r = this.settings;
    const traits = techniqueTraits(r.technique === 'pbr' ? 'standard' : r.technique);
    this.updateInterior();
    // Toggle Shadows: the view, the technique, the camera view (sections) and a Sun Angle all have a say.
    const spec = runtime()?.views.active?.spec;
    const angleCasts = (v.sun.userData as { castsShadows?: boolean }).castsShadows !== false;
    const sunShadow = r.shadows && traits.shadows && (spec ? spec.sunShadows : true) && angleCasts;
    if (v.sun.castShadow !== sunShadow) v.sun.castShadow = sunShadow;
    this.updateLightShadows(r, traits.shadows);
    this.updateIndoorFill(r);
    this.updateHiddenWalls(r);
    this.updateSlices(r);
    this.updateDepthCue(r);
    // Reflections in Mirrors: perspective views whose technique shows material textures [M p.1203].
    const persp = !!(v.camera as THREE.PerspectiveCamera).isPerspectiveCamera;
    const textured = r.technique === 'standard' || r.technique === 'watercolor' || r.technique === 'duotone';
    this.mirrors.update(r.reflections && textured && persp && !this.pt.active);
  }

  /** Is the camera inside a room (Interior Ambient, light shadows)? */
  private updateInterior(): void {
    const v = this.app.view3d;
    const p = v.camera.position;
    const sig = `${Math.round(p.x / 6)},${Math.round(p.y / 6)},${Math.round(p.z / 6)}|${this.app.store.revision}`;
    if (sig === this.interiorSig) return;
    this.interiorSig = sig;
    let inside = false;
    const store = this.app.store;
    for (const l of store.data.levels) {
      const e = store.elevation(l.id);
      if (p.y < e || p.y > e + l.height) continue;
      inside = store.rooms(l.id).some((room) => pointInPolygon({ x: p.x, y: p.z }, room.inner));
      if (inside) break;
    }
    if (inside !== this.sun.interior) {
      this.sun.interior = inside;
      this.sun.tick();
    }
  }

  /** The indoor fill light (walk-through, interior views) follows the view's ambient settings and the night. */
  private updateIndoorFill(r: RenderSettings): void {
    const fill = this.app.view3d.indoorFill;
    if (Math.abs(fill.intensity - this.fillWritten) > 1e-6) this.fillBase = fill.intensity;
    const day = this.sun.state?.light.daylight ?? 1;
    // At night the fixtures light the room: little fill, so light pools and shadows show.
    const k = r.interiorAmbient * (r.sunlight ? 0.2 + 0.8 * Math.min(1, day * 1.4) : 0.2);
    const want = this.fillBase * k;
    fill.intensity = want;
    this.fillWritten = want;
  }

  /** Shadows from the strongest interior lights near the camera (Standard views at night). */
  private updateLightShadows(r: RenderSettings, techniqueShadows: boolean): void {
    const v = this.app.view3d;
    const day = this.sun.state?.light.daylight ?? 1;
    const want = r.shadows && techniqueShadows && v.interiorLights && !this.pt.active && (day < 0.35 || this.sun.interior || !r.sunlight);
    const chosen = new Set<THREE.Light>();
    if (want) {
      const cam = v.camera.position;
      const scored: { l: THREE.Light; s: number }[] = [];
      for (const b of v.lights) {
        const l = b.light;
        if (!(l as THREE.PointLight).isPointLight && !(l as THREE.SpotLight).isSpotLight) continue;
        if (l.intensity <= 0 || !isShown(l)) continue;
        const d = l.getWorldPosition(SCRATCH_LIGHT_POS).distanceTo(cam);
        scored.push({ l, s: l.intensity / (1 + (d * d) / (240 * 240)) });
      }
      scored.sort((a, b) => b.s - a.s);
      for (const x of scored.slice(0, SHADOW_LIGHTS)) chosen.add(x.l);
    }
    for (const b of v.lights) {
      const l = b.light;
      const on = chosen.has(l);
      if (l.castShadow !== on) {
        l.castShadow = on;
        if (on) {
          const s = (l as THREE.PointLight).shadow;
          s.mapSize.set(512, 512);
          s.bias = -0.002;
          s.normalBias = 0.6;
          s.radius = 3;
          const cam = s.camera as THREE.PerspectiveCamera;
          cam.near = 3;
          cam.far = Math.max(240, (l as THREE.PointLight).distance || 600);
          cam.updateProjectionMatrix();
          s.autoUpdate = false;
          s.needsUpdate = true;
        } else {
          (l as THREE.PointLight).shadow?.dispose();
          this.lightPos.delete(l);
        }
      }
      if (on) {
        // Static lights only need their shadow map again when they move (the electrical pool reassigns them).
        const p = l.getWorldPosition(SCRATCH_LIGHT_POS);
        const key = `${p.x.toFixed(1)},${p.y.toFixed(1)},${p.z.toFixed(1)}`;
        if (this.lightPos.get(l) !== key) {
          this.lightPos.set(l, key);
          (l as THREE.PointLight).shadow.needsUpdate = true;
        }
      }
    }
    this.shadowLights = chosen;
  }

  /** Hide Camera-Facing Exterior Walls. */
  private updateHiddenWalls(r: RenderSettings): void {
    const v = this.app.view3d;
    const on = r.hideFacingWalls && v.mode !== 'walk';
    const p = v.camera.position;
    const sig = on ? `${Math.round(p.x / 12)},${Math.round(p.y / 12)},${Math.round(p.z / 12)}|${v.root.uuid}|${this.app.store.revision}` : `off|${v.root.uuid}`;
    if (sig === this.hiddenSig) return;
    this.hiddenSig = sig;
    const keys = on ? hiddenForCamera(this.app, p) : new Set<string>();
    const same = keys.size === this.hiddenKeys.size && [...keys].every((k) => this.hiddenKeys.has(k));
    if (same && !on && !keys.size) {
      // Make sure nothing stays hidden after a rebuild or when switching off.
      if (applyHidden(v.root, keys)) this.afterHiddenChange();
      this.hiddenKeys = keys;
      return;
    }
    if (same) return;
    this.hiddenKeys = keys;
    if (applyHidden(v.root, keys)) this.afterHiddenChange();
  }

  private afterHiddenChange(): void {
    this.techniques.refreshEdges();
    this.app.view3d.updateHighlight();
    if (this.pt.active) this.pt.markScene();
  }

  /** Cross Section Slider planes on the renderer (after the view's own section planes). */
  private updateSlices(r: RenderSettings): void {
    const v = this.app.view3d;
    const renderer = v.renderer;
    const specs = slicesOf(r);
    const box = v.bounds;
    const next = specs.map((s) => slicePlane(s, box));
    const cur = renderer.clippingPlanes;
    const others = cur.filter((p) => !this.slicePlanes.includes(p));
    // Update in place when only the positions changed (no shader recompile).
    if (next.length === this.slicePlanes.length && this.slicePlanes.every((p) => cur.includes(p))) {
      next.forEach((n, i) => this.slicePlanes[i].copy(n));
      return;
    }
    this.slicePlanes = next;
    renderer.clippingPlanes = [...others, ...next];
    if (this.pt.active && next.length) this.pt.markScene();
  }

  /** Depth Cue: fog from the focal point (or cut line) outward. */
  private updateDepthCue(r: RenderSettings): void {
    const v = this.app.view3d;
    const fog = v.scene.fog as THREE.Fog | null;
    if (!fog || !(fog as THREE.Fog).isFog) return;
    this.fogBase ??= { near: fog.near, far: fog.far };
    if (!r.depthCue) {
      if (fog.near !== this.fogBase.near || fog.far !== this.fogBase.far) {
        fog.near = this.fogBase.near;
        fog.far = this.fogBase.far;
        this.sun.invalidate();
      }
      return;
    }
    const d0 = v.camera.position.distanceTo(v.orbit.target);
    const near = d0 + r.depthStart;
    // three.js fog reaches full strength at `far`: stretch it so the End distance gets the chosen opacity.
    const span = Math.max(1, r.depthEnd - r.depthStart);
    fog.near = near;
    fog.far = near + span / Math.max(0.05, r.depthOpacity);
    fog.color.set(r.depthColor);
  }

  // ---------------------------------------------------------------- rendering

  /** Effects in use by the rasteriser right now. */
  effects(): { ao: boolean; bloom: boolean; watercolor: boolean; duotone: boolean; dof: boolean } {
    const r = this.settings;
    const tech = r.technique === 'pbr' ? 'standard' : r.technique;
    const t = techniqueTraits(tech);
    const persp = !!(this.app.view3d.camera as THREE.PerspectiveCamera).isPerspectiveCamera;
    return { ao: r.ao || t.ao, bloom: r.bloom, watercolor: tech === 'watercolor', duotone: tech === 'duotone', dof: r.dof && persp };
  }

  /** Fill the cut faces of the Cross Section Slider (when the view itself has no poché pass). */
  private pochePass(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera): void {
    const root = this.app.view3d.root;
    const hidden: THREE.Object3D[] = [];
    for (const c of scene.children) {
      if (c !== root && c.visible) {
        c.visible = false;
        hidden.push(c);
      }
    }
    root.traverse((o) => {
      const m = o as THREE.Mesh;
      if (!o.visible || o === root) return;
      if ((o as THREE.Line).isLine || (o as THREE.Points).isPoints || (o as THREE.Sprite).isSprite) {
        o.visible = false;
        hidden.push(o);
        return;
      }
      if (!m.isMesh) return;
      const mats = Array.isArray(m.material) ? m.material : [m.material];
      if (mats.some((x) => !x || x.transparent || x.side !== THREE.FrontSide)) {
        o.visible = false;
        hidden.push(o);
      }
    });
    const bg = scene.background;
    const fog = scene.fog;
    const autoClear = renderer.autoClear;
    const shadowAuto = renderer.shadowMap.autoUpdate;
    const override = scene.overrideMaterial;
    scene.background = null;
    scene.fog = null;
    scene.overrideMaterial = this.pocheMat;
    renderer.autoClear = false;
    renderer.shadowMap.autoUpdate = false;
    try {
      renderer.render(scene, camera);
    } finally {
      scene.background = bg;
      scene.fog = fog;
      scene.overrideMaterial = override;
      renderer.autoClear = autoClear;
      renderer.shadowMap.autoUpdate = shadowAuto;
      for (const o of hidden) o.visible = true;
    }
  }

  private render(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera): boolean {
    if (this.inOverride) return false;
    this.inOverride = true;
    try {
      if (this.pt.active) return this.pt.render(renderer, scene, camera);
      this.techniques.beforeRender(renderer);
      const fx = this.effects();
      if (PostFX.needed(fx)) {
        const r = this.settings;
        const host = renderer.domElement.parentElement;
        const buf = renderer.getDrawingBufferSize(new THREE.Vector2());
        const cssH = host?.clientHeight || buf.y;
        const focus = r.focusDistance > 0 ? r.focusDistance : camera.position.distanceTo(this.app.view3d.orbit.target);
        this.postfx.render(camera, {
          ...fx,
          // Clay leans on its ambient occlusion (contact shadows where surfaces meet).
          aoIntensity: r.technique === 'clay' ? Math.min(2, r.aoIntensity * 1.5) : r.aoIntensity,
          bloomStrength: r.bloomStrength,
          watercolorEdges: r.watercolorEdges,
          watercolorGrain: r.watercolorGrain,
          watercolorBleed: r.watercolorBleed,
          duoLight: r.duoLight,
          duoDark: r.duoDark,
          duoDesaturation: r.duoDesaturation,
          duoTone: r.duoTone,
          focus,
          fStop: r.fStop,
          pixelScale: Math.max(1, buf.y / Math.max(1, cssH)),
        });
        if (this.slicePlanes.length) this.pochePass(renderer, scene, camera);
        this.app.view3d.axesGizmo.render(renderer, camera);
        return true;
      }
      this.postfx.dispose();
      if (this.prevOverride && this.prevOverride(renderer, scene, camera)) return true;
      if (!this.slicePlanes.length) return false;
      // The Cross Section Slider in a view without its own poché pass: draw the view and fill the cuts.
      renderer.render(scene, camera);
      this.pochePass(renderer, scene, camera);
      this.app.view3d.axesGizmo.render(renderer, camera);
      return true;
    } finally {
      this.inOverride = false;
    }
  }

  // ---------------------------------------------------------------- images

  /** Render the current view as an image at a size (ray traced views are traced with `samples`). */
  async capture(
    width: number,
    height: number,
    opts: { samples?: number; progress?: (f: number) => void; cancelled?: () => boolean; type?: string; quality?: number } = {},
  ): Promise<Blob | null> {
    const v = this.app.view3d;
    const type = opts.type ?? 'image/png';
    if (this.pt.active) {
      const cur = v.renderer.getDrawingBufferSize(new THREE.Vector2());
      if (width === cur.x && height === cur.y && !opts.samples) return this.pt.captureCurrent(type, opts.quality);
      return this.pt.renderImage(width, height, opts.samples ?? this.settings.ptMaxSamples, opts.progress ?? (() => {}), opts.cancelled ?? (() => false), type, opts.quality);
    }
    v.ensureBuilt();
    this.sun.tick();
    const png = await v.captureImage(width, height);
    if (type === 'image/png') return png;
    return convertImage(png, type, opts.quality);
  }
}

/** Re-encode a PNG as JPEG / WebP (white behind any transparency). */
export async function convertImage(png: Blob, type: string, quality = 0.92): Promise<Blob> {
  const bmp = await createImageBitmap(png);
  const c = document.createElement('canvas');
  c.width = bmp.width;
  c.height = bmp.height;
  const g = c.getContext('2d')!;
  g.fillStyle = '#ffffff';
  g.fillRect(0, 0, c.width, c.height);
  g.drawImage(bmp, 0, 0);
  bmp.close();
  return new Promise((resolve, reject) => c.toBlob((b) => (b ? resolve(b) : reject(new Error('Could not encode the image'))), type, quality));
}

let current: RenderingController | null = null;

export function setController(c: RenderingController): void {
  current = c;
}

/** The running rendering controller (after the feature's init). */
export function controller(): RenderingController | null {
  return current;
}
