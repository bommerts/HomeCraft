// Ties the rendering pieces together for one running app: the sun, the
// technique, post-processing, ray tracing, exposure / tone mapping, and the
// 3D view's renderOverride.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { PathTracer } from './pathtracer';
import { PostFX } from './postfx';
import { renderOf, setRender, type RenderSettings, type TechniqueId } from './settings';
import { SunController } from './sun';
import { TechniqueController, techniqueTraits } from './techniques';

const TONE: Record<RenderSettings['toneMapping'], THREE.ToneMapping> = {
  aces: THREE.ACESFilmicToneMapping,
  agx: THREE.AgXToneMapping,
  neutral: THREE.NeutralToneMapping,
};

type Override = NonNullable<App['view3d']['renderOverride']>;

export class RenderingController {
  readonly sun: SunController;
  readonly techniques: TechniqueController;
  readonly postfx: PostFX;
  readonly pt: PathTracer;
  private prevOverride: Override | null = null;
  private readonly override: Override;
  private inOverride = false;
  private settingsSig = '';
  private ptSig = '';
  private listeners: (() => void)[] = [];

  constructor(readonly app: App) {
    const v = app.view3d;
    this.sun = new SunController(app);
    this.techniques = new TechniqueController(app, this.sun);
    this.postfx = new PostFX(v.renderer, v.scene);
    this.pt = new PathTracer(app, this.sun);
    this.override = (renderer, scene, camera) => this.render(renderer, scene, camera);
    this.installOverride();
    v.frameHooks.push(() => {
      // Another feature may have replaced the override: chain to it rather than lose ours.
      if (v.renderOverride !== this.override) this.installOverride();
    });
    app.store.onChange(() => this.syncSettings());
    app.store.onLoad(() => {
      if (this.pt.active) this.stopRayTrace();
      this.syncSettings();
    });
    this.syncSettings();
  }

  /** Called when the technique, ray tracing or effects change (menus and toolbar refresh). */
  onChange(fn: () => void): void {
    this.listeners.push(fn);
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

  get settings(): RenderSettings {
    return renderOf(this.app.store.data);
  }

  private installOverride(): void {
    const v = this.app.view3d;
    const cur = v.renderOverride;
    if (cur === this.override) return;
    this.prevOverride = cur;
    v.renderOverride = this.override;
  }

  /** Apply exposure, tone mapping, technique and ray tracing options from the plan. */
  private syncSettings(): void {
    const r = this.settings;
    const sig = JSON.stringify(r);
    if (sig === this.settingsSig) return;
    this.settingsSig = sig;
    const v = this.app.view3d;
    if (r.technique !== this.techniques.current) this.techniques.set(r.technique);
    this.applyToneMapping();
    v.renderer.toneMappingExposure = r.exposure;
    (v.scene.userData as { renderTechnique?: string }).renderTechnique = this.pt.active ? 'physically-based' : r.technique;
    const ptSig = JSON.stringify([r.ptBounces, r.ptEnvironment, r.sky, r.clouds, r.ptDenoise]);
    if (ptSig !== this.ptSig) {
      this.ptSig = ptSig;
      this.pt.settingsChanged();
    }
    this.emit();
  }

  private applyToneMapping(): void {
    const r = this.settings;
    const flat = !this.pt.active && techniqueTraits(r.technique).flat;
    this.app.view3d.renderer.toneMapping = flat ? THREE.NoToneMapping : TONE[r.toneMapping];
  }

  // ---------------------------------------------------------------- techniques

  get technique(): TechniqueId {
    return this.settings.technique;
  }

  setTechnique(id: TechniqueId): void {
    if (this.pt.active) this.stopRayTrace();
    setRender(this.app, { technique: id });
    this.syncSettings();
  }

  // ---------------------------------------------------------------- ray tracing

  async startRayTrace(): Promise<void> {
    if (this.pt.active) return;
    if (this.app.layout === 'plan') this.app.setLayout('split');
    // Clay is traced as clay (as in Chief Architect); other techniques trace the real materials.
    this.techniques.suspend(this.technique !== 'clay');
    this.applyToneMapping();
    const ok = await this.pt.start();
    if (!ok) this.techniques.suspend(false);
    (this.app.view3d.scene.userData as { renderTechnique?: string }).renderTechnique = ok ? 'physically-based' : this.technique;
    this.applyToneMapping();
    this.emit();
  }

  stopRayTrace(): void {
    if (!this.pt.active) return;
    this.pt.stop();
    this.techniques.suspend(false);
    (this.app.view3d.scene.userData as { renderTechnique?: string }).renderTechnique = this.technique;
    this.applyToneMapping();
    this.emit();
  }

  toggleRayTrace(): void {
    if (this.pt.active) this.stopRayTrace();
    else void this.startRayTrace();
  }

  // ---------------------------------------------------------------- rendering

  /** Effects in use by the rasteriser right now. */
  effects(): { ao: boolean; bloom: boolean; watercolor: boolean } {
    const r = this.settings;
    const t = techniqueTraits(r.technique);
    return { ao: r.ao || t.ao, bloom: r.bloom, watercolor: r.technique === 'watercolor' };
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
        this.postfx.render(camera, {
          ...fx,
          aoIntensity: r.aoIntensity,
          bloomStrength: r.bloomStrength,
          watercolorEdges: r.watercolorEdges,
          watercolorGrain: r.watercolorGrain,
          watercolorBleed: r.watercolorBleed,
          pixelScale: Math.max(1, buf.y / Math.max(1, cssH)),
        });
        return true;
      }
      return this.prevOverride ? this.prevOverride(renderer, scene, camera) : false;
    } finally {
      this.inOverride = false;
    }
  }

  // ---------------------------------------------------------------- images

  /** Render the current view as a PNG at a size (ray traced views are traced with `samples`). */
  async capture(width: number, height: number, opts: { samples?: number; progress?: (f: number) => void; cancelled?: () => boolean } = {}): Promise<Blob | null> {
    const v = this.app.view3d;
    if (this.pt.active) {
      const cur = v.renderer.getDrawingBufferSize(new THREE.Vector2());
      if (width === cur.x && height === cur.y && !opts.samples) return this.pt.captureCurrent();
      return this.pt.renderImage(width, height, opts.samples ?? this.settings.ptMaxSamples, opts.progress ?? (() => {}), opts.cancelled ?? (() => false));
    }
    v.ensureBuilt();
    this.sun.tick();
    return v.captureImage(width, height);
  }
}

let current: RenderingController | null = null;

export function setController(c: RenderingController): void {
  current = c;
}

/** The running rendering controller (after the feature's init). */
export function controller(): RenderingController | null {
  return current;
}
