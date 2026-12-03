// Physically Based rendering: progressive GPU path tracing with
// three-gpu-pathtracer (WebGLPathTracer), driven through the 3D view's
// renderOverride. The library is loaded on first use. Physically Based is a
// rendering technique of a view like any other: it accumulates samples while
// the view is still and starts again when the camera, model or lights change.
//
// The tracer gets its own "trace scene" mirroring what the 3D view shows:
//   - one proxy mesh per visible mesh, and per material group of
//     multi-material meshes (walls carry one group per face: the library's
//     scene merger assumes one material per mesh);
//   - window glass as thin transmissive glass; emissive materials glow;
//   - copies of the sun / moon and the visible interior lights;
//   - sky light matched to the rasteriser's hemisphere light, and the
//     generated sky (or plain backdrop, or a spherical backdrop image that
//     also lights the scene) as the visible background.
// Per sample radiance is clamped (fewer fireflies), the image is measured for
// Automatic Exposure, and the display is denoised (denoise.ts). Images can be
// saved at the view size or traced off-screen at any resolution with a set
// number of samples.

import * as THREE from 'three';
import type { WebGLPathTracer } from 'three-gpu-pathtracer';
import type { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js';
import type { App } from '../../core/app';
import { TraceDenoiser } from './denoise';
import { ExposureMeter, exposureFor } from './exposure';
import { isHiddenByView, isShown } from './meshdata';
import type { RenderSettings } from './settings';
import type { SunController } from './sun';

type PTModule = typeof import('three-gpu-pathtracer');

export type TraceStatus = 'off' | 'loading' | 'preparing' | 'compiling' | 'tracing' | 'paused' | 'done' | 'error';

export interface TraceInfo {
  status: TraceStatus;
  samples: number;
  maxSamples: number;
  /** Seconds since the current accumulation started. */
  elapsed: number;
  message?: string;
  /** Exposure in use (automatic or manual). */
  exposure: number;
}

/** Instanced meshes with more instances than this are left out of the traced scene. */
const MAX_INSTANCES = 4000;

function isCompiling(t: WebGLPathTracer): boolean {
  return Boolean((t as unknown as { isCompiling?: boolean }).isCompiling);
}

function isGlassy(m: THREE.Material): boolean {
  return m.transparent && m.opacity < 0.95 && !(m as THREE.MeshStandardMaterial).map;
}

/** The part of a geometry covered by one draw group, sharing data where possible. */
function groupGeometry(geo: THREE.BufferGeometry, start: number, count: number): THREE.BufferGeometry {
  const out = new THREE.BufferGeometry();
  const index = geo.getIndex();
  if (index) {
    for (const [name, attr] of Object.entries(geo.attributes)) out.setAttribute(name, attr);
    const end = Math.min(index.count, start + count);
    out.setIndex(new THREE.BufferAttribute(index.array.slice(start, end), 1));
    return out;
  }
  for (const [name, attr] of Object.entries(geo.attributes)) {
    const a = attr as THREE.BufferAttribute;
    const end = Math.min(a.count, start + count);
    const Ctor = a.array.constructor as new (arr: ArrayLike<number>) => THREE.TypedArray;
    out.setAttribute(name, new THREE.BufferAttribute(new Ctor(a.array.slice(start * a.itemSize, end * a.itemSize)), a.itemSize, a.normalized));
  }
  return out;
}

/** Radiance clamp per sample (luminance), a firefly guard: adapted to the scene's brightness. */
export function clampFor(logAvg: number | null): number {
  if (logAvg === null) return 8;
  return Math.min(16, Math.max(0.6, 12 * Math.exp(logAvg)));
}

export class PathTracer {
  active = false;
  paused = false;
  private mod: PTModule | null = null;
  private tracer: WebGLPathTracer | null = null;
  private status: TraceStatus = 'off';
  private message = '';
  /** What the tracer renders: proxies of the visible model, lights and sky. */
  private readonly traceScene = new THREE.Scene();
  private readonly meshLayer = new THREE.Group();
  private readonly lightLayer = new THREE.Group();
  /** Proxies per source mesh (rebuilt with the model). */
  private proxies = new Map<THREE.Mesh, THREE.Mesh[]>();
  /** Geometries created for proxies (split groups), disposed with them. */
  private ownedGeometry: THREE.BufferGeometry[] = [];
  private glassCache = new Map<string, THREE.MeshPhysicalMaterial>();
  private sceneDirty = true;
  private lightsDirty = true;
  private envDirty = true;
  private lastChange = 0;
  private camSig = new Float64Array(32);
  private camObj: THREE.Camera | null = null;
  private visSig = '';
  private lightSig = '';
  private envTarget: THREE.WebGLCubeRenderTarget | null = null;
  private envTexture: THREE.Texture | null = null;
  private startedAt = performance.now();
  private exporting = false;
  private listeners: ((i: TraceInfo) => void)[] = [];
  private lastNotify = 0;
  /** Samples (tiles) rendered per frame, adapted to keep the view responsive. */
  private perFrame = 1;
  private lastFrame = 0;
  private meter: ExposureMeter | null = null;
  private readonly denoiser = new TraceDenoiser();
  /** Automatic exposure: last measured log-average luminance and the exposure in use. */
  private logAvg: number | null = null;
  private autoExposure = 1;
  private lastMeter = -1;
  private sceneKey = 0;
  /** A camera with depth of field (copied from the view's camera each frame). */
  private physCam: THREE.PerspectiveCamera | null = null;
  private clampUniform = { value: 8 };
  /** Backdrop image used as the environment (spherical backdrops), set by the controller. */
  backdropEnv: THREE.Texture | null = null;

  constructor(
    private app: App,
    private sun: SunController,
    private settings: () => RenderSettings,
  ) {
    this.traceScene.name = 'trace-scene';
    this.traceScene.add(this.meshLayer, this.lightLayer);
    app.view3d.onRebuild.push(() => {
      this.disposeProxies();
      this.markScene();
    });
    sun.onChange(() => {
      if (!this.active) return;
      this.envDirty = true;
      this.lightsDirty = true;
    });
  }

  onInfo(fn: (i: TraceInfo) => void): void {
    this.listeners.push(fn);
  }

  info(): TraceInfo {
    const r = this.settings();
    return {
      status: this.status,
      samples: this.tracer ? Math.floor(this.tracer.samples) : 0,
      maxSamples: r.ptMaxSamples,
      elapsed: (performance.now() - this.startedAt) / 1000,
      message: this.message,
      exposure: r.autoExposure ? this.autoExposure : r.exposure,
    };
  }

  private notify(force = false): void {
    const now = performance.now();
    if (!force && now - this.lastNotify < 120) return;
    this.lastNotify = now;
    const i = this.info();
    for (const fn of this.listeners) fn(i);
  }

  private setStatus(s: TraceStatus, message = ''): void {
    this.status = s;
    this.message = message;
    this.notify(true);
  }

  markScene(): void {
    this.sceneDirty = true;
    this.lastChange = performance.now();
  }

  /** Re-read settings (bounces, environment intensity, sky) and restart. */
  settingsChanged(): void {
    if (!this.active || !this.tracer) return;
    this.configure();
    this.envDirty = true;
    this.lightsDirty = true;
    this.restartAccumulation();
  }

  private restartAccumulation(): void {
    this.tracer?.reset();
    this.startedAt = performance.now();
    this.lastMeter = -1;
  }

  // ---------------------------------------------------------------- start / stop

  async start(): Promise<boolean> {
    if (this.active) return true;
    this.active = true;
    this.paused = false;
    this.setStatus('loading', 'Loading the ray tracer…');
    try {
      this.mod ??= await import('three-gpu-pathtracer');
      if (!this.active) return false;
      const v = this.app.view3d;
      v.ensureBuilt();
      if (!this.tracer) {
        // The library's constructor builds an empty scene with options three-mesh-bvh and three.js
        // have since renamed (we pass the new names from configure()): keep those notices quiet.
        const warn = console.warn;
        console.warn = (...args: unknown[]) => {
          const m = String(args[0] ?? '');
          if (m.includes('maxLeafTris') || m.includes('THREE.Clock')) return;
          warn.apply(console, args);
        };
        try {
          this.tracer = new this.mod.WebGLPathTracer(v.renderer);
        } finally {
          console.warn = warn;
        }
        this.patchClamp();
      }
      this.configure();
      this.sceneDirty = true;
      this.lightsDirty = true;
      this.envDirty = true;
      this.lastChange = 0;
      this.camObj = null;
      this.visSig = '';
      this.logAvg = null;
      this.startedAt = performance.now();
      this.setStatus('preparing', 'Preparing the scene…');
      return true;
    } catch (err) {
      console.error('Ray tracing failed to start', err);
      this.stop();
      this.setStatus('error', err instanceof Error ? err.message : String(err));
      this.app.ui.toast('Physically Based rendering is not available on this system (WebGL 2 with float textures is required).', 'error');
      return false;
    }
  }

  stop(): void {
    if (!this.active) return;
    this.active = false;
    this.paused = false;
    // Free the proxies and environment; the tracer itself is kept (its shaders are slow to compile).
    this.disposeProxies();
    for (const m of this.glassCache.values()) m.dispose();
    this.glassCache.clear();
    this.lightLayer.clear();
    this.disposeEnv();
    this.traceScene.environment = null;
    this.traceScene.background = null;
    this.denoiser.dispose();
    this.meter?.dispose();
    this.meter = null;
    this.setStatus('off');
  }

  /** Clamp each sample's radiance (luminance) in the path tracing shader: fireflies from small bright lights. */
  private patchClamp(): void {
    const mat = (this.tracer as unknown as { _pathTracer?: { material?: THREE.ShaderMaterial } })._pathTracer?.material;
    if (!mat) return;
    const tail = 'gl_FragColor.a *= opacity;';
    if (!mat.fragmentShader.includes(tail) || !mat.fragmentShader.includes('void main() {')) {
      console.warn('Path tracing shader changed upstream: no firefly clamp.');
      return;
    }
    mat.uniforms.ptClamp = this.clampUniform;
    mat.fragmentShader = mat.fragmentShader
      .replace('void main() {', 'uniform float ptClamp;\nvoid main() {')
      .replace(tail, `{ float ptL = dot( gl_FragColor.rgb, vec3( 0.2126, 0.7152, 0.0722 ) ); if ( ptL > ptClamp ) gl_FragColor.rgb *= ptClamp / ptL; }\n${tail}`);
    mat.needsUpdate = true;
  }

  private configure(): void {
    const t = this.tracer;
    if (!t) return;
    const r = this.settings();
    t.bounces = r.ptBounces;
    t.transmissiveBounces = Math.max(2, r.ptTransBounces);
    t.filterGlossyFactor = 0.5;
    t.renderDelay = 0;
    t.fadeDuration = 0;
    t.minSamples = 1;
    t.dynamicLowRes = true;
    t.lowResScale = 0.25;
    t.renderScale = 1;
    t.tiles.set(2, 2);
    t.multipleImportanceSampling = true;
    // The library still passes three-mesh-bvh's deprecated "maxLeafTris"; use the new name (no warning).
    const gen = (t as unknown as { _generator?: { bvhOptions: Record<string, unknown> } })._generator;
    if (gen) gen.bvhOptions = { ...gen.bvhOptions, maxLeafTris: 0, targetLeafSize: 1 };
    t.renderToCanvasCallback = (target, renderer, quad) => this.drawToCanvas(target, renderer, quad);
    // While shaders compile, show the normal 3D view (with its sky and fill light).
    t.rasterizeSceneCallback = (_scene, camera) => this.app.view3d.renderer.render(this.app.view3d.scene, camera);
  }

  /** Measure the image for Automatic Exposure (every few samples early on, then less often). */
  private meterExposure(target: THREE.WebGLRenderTarget, renderer: THREE.WebGLRenderer, samples: number, force = false): void {
    const due = force || this.lastMeter < 0 || (samples < 16 ? samples - this.lastMeter >= 2 : samples - this.lastMeter >= Math.max(8, samples * 0.25));
    if (!due) return;
    this.lastMeter = samples;
    this.meter ??= new ExposureMeter();
    const la = this.meter.measure(renderer, target.texture);
    if (la === null || !Number.isFinite(la)) return;
    const first = this.logAvg === null;
    this.logAvg = first ? la : this.logAvg! * 0.4 + la * 0.6;
    const want = exposureFor(this.logAvg);
    this.autoExposure = first ? want : this.autoExposure * 0.5 + want * 0.5;
    this.clampUniform.value = clampFor(this.logAvg);
  }

  private drawToCanvas(target: THREE.WebGLRenderTarget, renderer: THREE.WebGLRenderer, _quad: FullScreenQuad): void {
    const r = this.settings();
    const samples = this.tracer?.samples ?? 0;
    if (r.autoExposure) {
      this.meterExposure(target, renderer, samples, this.exporting);
      renderer.toneMappingExposure = this.autoExposure;
    } else renderer.toneMappingExposure = r.exposure;
    const auto = renderer.autoClear;
    renderer.autoClear = false;
    try {
      const w = target.width;
      const h = target.height;
      const denoise = r.ptDenoise || this.exporting;
      if (denoise) this.denoiser.updateGuide(renderer, this.app.view3d.scene, this.camObj ?? this.app.view3d.camera, w, h, String(this.sceneKey));
      this.denoiser.present(renderer, target.texture, w, h, { denoise, samples, hue: r.hue, saturation: r.saturation, brightness: r.brightness });
    } finally {
      renderer.autoClear = auto;
    }
  }

  // ---------------------------------------------------------------- trace scene

  private disposeProxies(): void {
    this.meshLayer.clear();
    this.proxies.clear();
    for (const g of this.ownedGeometry) g.dispose();
    this.ownedGeometry = [];
  }

  private glassFor(m: THREE.Material): THREE.MeshPhysicalMaterial {
    let g = this.glassCache.get(m.uuid);
    if (!g) {
      const src = m as THREE.MeshStandardMaterial;
      const tint = (src.color ?? new THREE.Color('#ffffff')).clone().lerp(new THREE.Color('#ffffff'), 0.6);
      g = new THREE.MeshPhysicalMaterial({
        color: tint,
        metalness: 0,
        roughness: Math.min(src.roughness ?? 0.05, 0.08),
        transmission: 1,
        thickness: 0,
        ior: 1.5,
        side: THREE.DoubleSide,
      });
      g.name = `${m.name}:traced`;
      this.glassCache.set(m.uuid, g);
    }
    return g;
  }

  /** Proxy meshes (one material each, world transform baked into the matrix) for a source mesh. */
  private proxiesFor(src: THREE.Mesh): THREE.Mesh[] {
    let list = this.proxies.get(src);
    if (list) return list;
    list = [];
    const conv = (m: THREE.Material): THREE.Material => (isGlassy(m) ? this.glassFor(m) : m);
    const parts: { geo: THREE.BufferGeometry; mat: THREE.Material }[] = [];
    const geo = src.geometry;
    if (Array.isArray(src.material)) {
      const mats = src.material;
      const groups = geo.groups.length ? geo.groups : [{ start: 0, count: Infinity, materialIndex: 0 }];
      for (const g of groups) {
        const m = mats[g.materialIndex ?? 0];
        if (!m || !m.visible) continue;
        const total = geo.getIndex()?.count ?? geo.getAttribute('position').count;
        const sub = groupGeometry(geo, g.start, Math.min(g.count, total - g.start));
        this.ownedGeometry.push(sub);
        parts.push({ geo: sub, mat: conv(m) });
      }
    } else if (src.material.visible) parts.push({ geo, mat: conv(src.material) });
    const inst = src as THREE.InstancedMesh;
    const count = inst.isInstancedMesh ? Math.min(inst.count, MAX_INSTANCES) : 1;
    const m4 = new THREE.Matrix4();
    for (let i = 0; i < count; i++) {
      if (inst.isInstancedMesh) {
        inst.getMatrixAt(i, m4);
        m4.premultiply(src.matrixWorld);
      } else m4.copy(src.matrixWorld);
      for (const p of parts) {
        const proxy = new THREE.Mesh(p.geo, p.mat);
        proxy.matrixAutoUpdate = false;
        proxy.matrix.copy(m4);
        list.push(proxy);
      }
    }
    this.proxies.set(src, list);
    return list;
  }

  /** Fill the trace scene with proxies of every visible mesh (and the ground). */
  private rebuildMeshes(): void {
    const v = this.app.view3d;
    this.meshLayer.clear();
    v.root.updateMatrixWorld(true);
    v.root.traverseVisible((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh || (mesh.userData as { techniqueOverlay?: boolean }).techniqueOverlay || isHiddenByView(mesh)) return;
      for (const p of this.proxiesFor(mesh)) this.meshLayer.add(p);
    });
    if (v.ground.visible) {
      v.ground.updateMatrixWorld(true);
      for (const p of this.proxiesFor(v.ground)) this.meshLayer.add(p);
    }
    this.sceneKey += 1;
  }

  /** Copies of the sun (or moon) and the visible interior lights. */
  private rebuildLights(): void {
    const v = this.app.view3d;
    const r = this.settings();
    this.lightLayer.clear();
    // Use Only Backdrop for Lighting: no direct sunlight (overcast days).
    const sources: THREE.Light[] = [...(r.ptOnlyBackdrop ? [] : [v.sun]), ...v.lights.map((l) => l.light)];
    for (const l of sources) {
      if (!isShown(l) || l.intensity <= 0) continue;
      l.updateMatrixWorld(true);
      const c = l.clone(false) as THREE.Light;
      c.matrixAutoUpdate = false;
      c.matrix.copy(l.matrixWorld);
      const src = l as THREE.DirectionalLight;
      if (src.target) {
        src.target.updateMatrixWorld(true);
        const t = new THREE.Object3D();
        t.matrixAutoUpdate = false;
        t.matrix.copy(src.target.matrixWorld);
        this.lightLayer.add(t);
        (c as THREE.DirectionalLight).target = t;
      }
      this.lightLayer.add(c);
    }
    this.traceScene.updateMatrixWorld(true);
  }

  private disposeEnv(): void {
    this.envTarget?.dispose();
    this.envTarget = null;
    this.envTexture?.dispose();
    this.envTexture = null;
  }

  /**
   * Sky light for the tracer: a smooth sky-to-ground gradient with the same
   * colour and energy as the rasteriser's hemisphere light (the sun is a
   * separate traced light), so traced and standard views agree. A spherical
   * backdrop image lights the scene itself. The visible backdrop is the
   * generated sky, the plain colour or the backdrop image.
   */
  private buildEnvironment(): void {
    const v = this.app.view3d;
    const r = this.settings();
    const s = this.traceScene;
    const st = this.sun.state;
    this.disposeEnv();
    const night = !r.sunlight || (st ? st.light.daylight < 0.12 : false);
    const intensity = night ? r.ptNightEnvironment : r.ptEnvironment;
    const bgImage = v.scene.background instanceof THREE.Texture ? v.scene.background : null;
    if (this.backdropEnv) {
      s.environment = this.backdropEnv;
      s.environmentIntensity = intensity;
      s.background = this.backdropEnv;
      s.backgroundIntensity = 1;
      (s as THREE.Scene & { environmentRotation?: THREE.Euler }).environmentRotation?.copy((v.scene as THREE.Scene & { backgroundRotation: THREE.Euler }).backgroundRotation);
      (s as THREE.Scene & { backgroundRotation?: THREE.Euler }).backgroundRotation?.copy((v.scene as THREE.Scene & { backgroundRotation: THREE.Euler }).backgroundRotation);
      return;
    }
    const env = new this.mod!.GradientEquirectTexture(64);
    // Hemisphere light: radiance L gives irradiance pi*L, so L = colour * intensity / pi.
    const k = v.hemi.intensity / Math.PI;
    env.topColor.copy(v.hemi.color).multiplyScalar(k);
    env.bottomColor.copy(v.hemi.groundColor).multiplyScalar(k);
    env.exponent = 1;
    env.update();
    this.envTexture = env;
    s.environment = env;
    s.environmentIntensity = intensity;
    if (bgImage) s.background = bgImage;
    else if (this.sun.sky.mesh.visible && st && !(this.app.view3d.camera as THREE.OrthographicCamera).isOrthographicCamera) {
      this.envTarget = this.sun.sky.renderCube(v.renderer, 256, true);
      s.background = this.envTarget.texture;
    } else {
      const bg = v.scene.background;
      s.background = bg instanceof THREE.Color ? bg.clone() : new THREE.Color(st?.light.horizon ?? '#c7dbed');
    }
    s.backgroundIntensity = 1;
  }

  private visibilitySignature(): string {
    let n = 0;
    let h = 0;
    this.app.view3d.root.traverseVisible((o) => {
      if ((o as THREE.Mesh).isMesh && !isHiddenByView(o)) {
        n += 1;
        h = (h * 31 + o.id) | 0;
      }
    });
    return `${n}:${h}:${this.app.view3d.ground.visible}`;
  }

  private lightSignature(): string {
    const v = this.app.view3d;
    const s = v.sun;
    let sig = `${isShown(s)}:${s.intensity.toFixed(4)}:${s.color.getHexString()}:${s.position.x.toFixed(1)},${s.position.y.toFixed(1)},${s.position.z.toFixed(1)}`;
    for (const l of v.lights) sig += isShown(l.light) ? `1${l.light.intensity.toFixed(2)}` : '0';
    return sig;
  }

  private cameraChanged(camera: THREE.Camera): boolean {
    const a = camera.matrixWorld.elements;
    const b = (camera as THREE.PerspectiveCamera).projectionMatrix.elements;
    const sig = this.camSig;
    let changed = false;
    for (let i = 0; i < 16; i++) {
      if (Math.abs(sig[i] - a[i]) > 1e-6 || Math.abs(sig[16 + i] - b[i]) > 1e-9) changed = true;
      sig[i] = a[i];
      sig[16 + i] = b[i];
    }
    return changed;
  }

  /** The camera the tracer uses: the view's own, or a physical copy with depth of field. */
  private traceCamera(camera: THREE.Camera): THREE.Camera {
    const r = this.settings();
    const persp = camera as THREE.PerspectiveCamera;
    if (!r.dof || !persp.isPerspectiveCamera || !this.mod) return camera;
    const pc = (this.physCam ??= new this.mod.PhysicalCamera()) as THREE.PerspectiveCamera & { fStop: number; focusDistance: number; apertureBlades: number };
    pc.position.copy(persp.position);
    pc.quaternion.copy(persp.quaternion);
    pc.fov = persp.fov;
    pc.aspect = persp.aspect;
    pc.near = persp.near;
    pc.far = persp.far;
    pc.zoom = persp.zoom;
    pc.updateProjectionMatrix();
    pc.updateMatrixWorld(true);
    // The library's aperture is in millimetres over metres; the model is in inches.
    pc.fStop = r.fStop / 39.37;
    pc.apertureBlades = 6;
    pc.focusDistance = r.focusDistance > 0 ? r.focusDistance : Math.max(24, this.app.view3d.orbit.target.distanceTo(persp.position));
    return pc;
  }

  // ---------------------------------------------------------------- rendering

  /** renderOverride body while active. */
  render(renderer: THREE.WebGLRenderer, scene: THREE.Scene, viewCamera: THREE.Camera): boolean {
    if (!this.active) return false;
    if (this.exporting) return true;
    const t = this.tracer;
    if (!t || !this.mod) {
      renderer.render(scene, viewCamera);
      return true;
    }
    const camera = this.traceCamera(viewCamera);
    const vis = this.visibilitySignature();
    if (vis !== this.visSig) {
      this.visSig = vis;
      this.markScene();
    }
    if (this.sceneDirty) {
      // Wait for edits to settle before rebuilding the BVH.
      if (performance.now() - this.lastChange < 250 && this.lastChange !== 0) {
        renderer.render(scene, viewCamera);
        this.notify();
        return true;
      }
      this.setStatus('preparing', 'Preparing the scene…');
      this.rebuildMeshes();
      this.rebuildLights();
      this.buildEnvironment();
      this.envDirty = false;
      t.setScene(this.traceScene, camera);
      this.camObj = camera;
      this.cameraChanged(camera);
      this.sceneDirty = false;
      this.lightsDirty = false;
      this.lightSig = this.lightSignature();
      this.denoiser.invalidateGuide();
      this.startedAt = performance.now();
      this.lastMeter = -1;
    }
    if (camera !== this.camObj) {
      this.camObj = camera;
      t.setCamera(camera);
      this.cameraChanged(camera);
      this.startedAt = performance.now();
      this.lastMeter = -1;
    } else if (this.cameraChanged(camera)) {
      t.updateCamera();
      this.startedAt = performance.now();
      this.lastMeter = -1;
    }
    const ls = this.lightSignature();
    if (ls !== this.lightSig) {
      this.lightSig = ls;
      this.lightsDirty = true;
    }
    if (this.envDirty) {
      this.buildEnvironment();
      t.updateEnvironment();
      this.envDirty = false;
      this.startedAt = performance.now();
      this.lastMeter = -1;
    }
    if (this.lightsDirty) {
      this.rebuildLights();
      t.updateLights();
      this.lightsDirty = false;
      this.startedAt = performance.now();
      this.lastMeter = -1;
    }
    const max = this.settings().ptMaxSamples;
    const compiling = isCompiling(t);
    // Adapt the work per frame to the frame rate (GPU work is asynchronous, so time the frames).
    const now = performance.now();
    const dt = now - this.lastFrame;
    this.lastFrame = now;
    if (dt < 22) this.perFrame = Math.min(16, this.perFrame + 1);
    else if (dt > 40) this.perFrame = Math.max(1, this.perFrame - 1);
    if (!this.paused && t.samples < max && !compiling) {
      t.pausePathTracing = false;
      t.renderToCanvas = false;
      for (let n = 1; n < this.perFrame && t.samples < max; n++) t.renderSample();
      t.renderToCanvas = true;
    }
    // The last call draws the image (and renders one more sample unless paused or finished).
    t.renderToCanvas = true;
    t.pausePathTracing = this.paused || t.samples >= max;
    t.renderSample();
    const status: TraceStatus = compiling ? 'compiling' : this.paused ? 'paused' : t.samples >= max ? 'done' : 'tracing';
    if (status !== this.status) this.setStatus(status, status === 'compiling' ? 'Compiling shaders (first time only)…' : '');
    else this.notify();
    return true;
  }

  setPaused(p: boolean): void {
    this.paused = p;
    this.notify(true);
  }

  /** Restart the accumulation. */
  restart(): void {
    this.restartAccumulation();
    this.notify(true);
  }

  // ---------------------------------------------------------------- images

  /** The current traced image at the view size. */
  captureCurrent(type = 'image/png', quality?: number): Promise<Blob> {
    const v = this.app.view3d;
    const t = this.tracer;
    if (!t) return v.captureImage(v.renderer.domElement.width, v.renderer.domElement.height);
    const prev = t.pausePathTracing;
    t.pausePathTracing = true;
    t.renderToCanvas = true;
    t.renderSample();
    t.pausePathTracing = prev;
    return new Promise((resolve, reject) => v.renderer.domElement.toBlob((b) => (b ? resolve(b) : reject(new Error('Could not capture the image'))), type, quality));
  }

  /**
   * Trace an image off-screen at width x height with `samples` samples.
   * Resolves null when cancelled.
   */
  async renderImage(width: number, height: number, samples: number, progress: (f: number) => void, cancelled: () => boolean, type = 'image/png', quality?: number): Promise<Blob | null> {
    const t = this.tracer;
    const v = this.app.view3d;
    if (!t || !this.active) return null;
    const r = v.renderer;
    const prevSize = r.getSize(new THREE.Vector2());
    const prevRatio = r.getPixelRatio();
    this.exporting = true;
    const setAspect = (aspect: number): void => {
      v.perspCamera.aspect = aspect;
      v.perspCamera.updateProjectionMatrix();
      const o = v.orthoCamera;
      if (o) {
        const h = (o.top - o.bottom) / 2;
        o.left = -h * aspect;
        o.right = h * aspect;
        o.updateProjectionMatrix();
      }
    };
    let blob: Blob | null = null;
    try {
      r.setPixelRatio(1);
      r.setSize(width, height, false);
      setAspect(width / height);
      const cam = this.traceCamera(v.camera);
      if (cam !== this.camObj) {
        this.camObj = cam;
        t.setCamera(cam);
      } else t.updateCamera();
      this.denoiser.invalidateGuide();
      this.lastMeter = -1;
      t.pausePathTracing = false;
      t.renderToCanvas = false;
      const gl = r.getContext();
      while (t.samples < samples) {
        if (cancelled()) return null;
        // finish() waits for the GPU so each step stays short (no long GPU stalls).
        const t0 = performance.now();
        while (t.samples < samples && performance.now() - t0 < 30) {
          t.renderSample();
          gl.finish();
        }
        progress(Math.min(1, t.samples / samples));
        await new Promise((res) => setTimeout(res, 0));
      }
      // Pictures are always denoised (Chief: ray trace views are denoised when exported).
      t.renderToCanvas = true;
      t.pausePathTracing = true;
      t.renderSample();
      blob = await new Promise<Blob | null>((res) => r.domElement.toBlob((b) => res(b), type, quality));
    } finally {
      r.setPixelRatio(prevRatio);
      r.setSize(prevSize.x, prevSize.y);
      setAspect(prevSize.x / Math.max(prevSize.y, 1));
      const cam = this.traceCamera(v.camera);
      if (cam !== this.camObj) {
        this.camObj = cam;
        t.setCamera(cam);
      } else t.updateCamera();
      this.denoiser.invalidateGuide();
      t.renderToCanvas = true;
      t.pausePathTracing = this.paused;
      this.exporting = false;
      this.startedAt = performance.now();
    }
    return blob;
  }
}
