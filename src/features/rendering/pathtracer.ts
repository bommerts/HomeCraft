// Physically Based rendering: progressive GPU path tracing with
// three-gpu-pathtracer (WebGLPathTracer), driven through the 3D view's
// renderOverride. The library is loaded on first use.
//
// The tracer gets its own "trace scene" mirroring what the 3D view shows:
//   - one proxy mesh per visible mesh, and per material group of
//     multi-material meshes (walls carry one group per face: the library's
//     scene merger assumes one material per mesh);
//   - window glass as thin transmissive glass; emissive materials glow;
//   - copies of the sun / moon and the visible interior lights;
//   - sky light matched to the rasteriser's hemisphere light, and the
//     generated sky (or plain backdrop) as the visible background.
// Camera moves, rebuilds, layer changes and sun changes restart the
// accumulation. Images can be saved at the view size or traced off-screen at
// any resolution with a set number of samples.

import * as THREE from 'three';
import type { WebGLPathTracer } from 'three-gpu-pathtracer';
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js';
import type { App } from '../../core/app';
import { renderOf } from './settings';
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
}

/** Instanced meshes with more instances than this are left out of the traced scene. */
const MAX_INSTANCES = 4000;

function isCompiling(t: WebGLPathTracer): boolean {
  return Boolean((t as unknown as { isCompiling?: boolean }).isCompiling);
}

function isGlassy(m: THREE.Material): boolean {
  return m.transparent && m.opacity < 0.95 && !(m as THREE.MeshStandardMaterial).map;
}

function isShown(o: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
  return true;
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
  private denoiseQuad: FullScreenQuad | null = null;
  private listeners: ((i: TraceInfo) => void)[] = [];
  private lastNotify = 0;
  /** Samples (tiles) rendered per frame, adapted to keep the view responsive. */
  private perFrame = 1;
  private lastFrame = 0;

  constructor(
    private app: App,
    private sun: SunController,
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
    const r = renderOf(this.app.store.data);
    return {
      status: this.status,
      samples: this.tracer ? Math.floor(this.tracer.samples) : 0,
      maxSamples: r.ptMaxSamples,
      elapsed: (performance.now() - this.startedAt) / 1000,
      message: this.message,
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
    this.tracer.reset();
    this.startedAt = performance.now();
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
        this.tracer = new this.mod.WebGLPathTracer(v.renderer);
        this.denoiseQuad = new FullScreenQuad(
          new this.mod.DenoiseMaterial({ blending: THREE.NoBlending, premultipliedAlpha: v.renderer.getContextAttributes()?.premultipliedAlpha ?? true }),
        );
      }
      this.configure();
      this.sceneDirty = true;
      this.lightsDirty = true;
      this.envDirty = true;
      this.lastChange = 0;
      this.camObj = null;
      this.visSig = '';
      this.startedAt = performance.now();
      this.setStatus('preparing', 'Preparing the scene…');
      return true;
    } catch (err) {
      console.error('Ray tracing failed to start', err);
      this.stop();
      this.setStatus('error', err instanceof Error ? err.message : String(err));
      this.app.ui.toast('Ray tracing is not available on this system (WebGL 2 with float textures is required).', 'error');
      return false;
    }
  }

  stop(): void {
    if (!this.active) return;
    this.active = false;
    this.paused = false;
    // Free the proxies and environment; the tracer itself is kept (its shaders are slow to compile).
    this.disposeProxies();
    this.lightLayer.clear();
    this.disposeEnv();
    this.traceScene.environment = null;
    this.traceScene.background = null;
    this.setStatus('off');
  }

  private configure(): void {
    const t = this.tracer;
    if (!t) return;
    const r = renderOf(this.app.store.data);
    t.bounces = r.ptBounces;
    t.transmissiveBounces = Math.max(4, r.ptBounces);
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

  private drawToCanvas(target: THREE.WebGLRenderTarget, renderer: THREE.WebGLRenderer, quad: FullScreenQuad): void {
    const r = renderOf(this.app.store.data);
    const samples = this.tracer?.samples ?? 0;
    const auto = renderer.autoClear;
    renderer.autoClear = false;
    if (r.ptDenoise && samples >= 2 && this.denoiseQuad) {
      const m = this.denoiseQuad.material as THREE.ShaderMaterial & { map: THREE.Texture | null; sigma: number; threshold: number; kSigma: number };
      m.map = target.texture;
      m.sigma = Math.max(0.8, 5 / Math.sqrt(samples / 4));
      m.threshold = 0.03;
      m.kSigma = 1;
      this.denoiseQuad.render(renderer);
    } else quad.render(renderer);
    renderer.autoClear = auto;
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
      if (!mesh.isMesh || (mesh.userData as { techniqueOverlay?: boolean }).techniqueOverlay) return;
      for (const p of this.proxiesFor(mesh)) this.meshLayer.add(p);
    });
    if (v.ground.visible) {
      v.ground.updateMatrixWorld(true);
      for (const p of this.proxiesFor(v.ground)) this.meshLayer.add(p);
    }
  }

  /** Copies of the sun (or moon) and the visible interior lights. */
  private rebuildLights(): void {
    const v = this.app.view3d;
    this.lightLayer.clear();
    const sources: THREE.Light[] = [v.sun, ...v.lights.map((l) => l.light)];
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
   * separate traced light), so traced and standard views agree. The visible
   * backdrop is the generated sky (or the plain backdrop colour).
   */
  private buildEnvironment(): void {
    const v = this.app.view3d;
    const r = renderOf(this.app.store.data);
    const s = this.traceScene;
    const st = this.sun.state;
    this.disposeEnv();
    const env = new this.mod!.GradientEquirectTexture(64);
    // Hemisphere light: radiance L gives irradiance pi*L, so L = colour * intensity / pi.
    const k = v.hemi.intensity / Math.PI;
    env.topColor.copy(v.hemi.color).multiplyScalar(k);
    env.bottomColor.copy(v.hemi.groundColor).multiplyScalar(k);
    env.exponent = 1;
    env.update();
    this.envTexture = env;
    s.environment = env;
    s.environmentIntensity = r.ptEnvironment;
    if (r.sky && this.sun.skyAllowed && st && !(this.app.view3d.camera as THREE.OrthographicCamera).isOrthographicCamera) {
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
      if ((o as THREE.Mesh).isMesh) {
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
    for (const l of v.lights) sig += isShown(l.light) ? '1' : '0';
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

  // ---------------------------------------------------------------- rendering

  /** renderOverride body while active. */
  render(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera): boolean {
    if (!this.active) return false;
    if (this.exporting) return true;
    const t = this.tracer;
    if (!t || !this.mod) {
      renderer.render(scene, camera);
      return true;
    }
    const vis = this.visibilitySignature();
    if (vis !== this.visSig) {
      this.visSig = vis;
      this.markScene();
    }
    if (this.sceneDirty) {
      // Wait for edits to settle before rebuilding the BVH.
      if (performance.now() - this.lastChange < 250 && this.lastChange !== 0) {
        renderer.render(scene, camera);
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
      this.startedAt = performance.now();
    }
    if (camera !== this.camObj) {
      this.camObj = camera;
      t.setCamera(camera);
      this.cameraChanged(camera);
      this.startedAt = performance.now();
    } else if (this.cameraChanged(camera)) {
      t.updateCamera();
      this.startedAt = performance.now();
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
    }
    if (this.lightsDirty) {
      this.rebuildLights();
      t.updateLights();
      this.lightsDirty = false;
      this.startedAt = performance.now();
    }
    const max = renderOf(this.app.store.data).ptMaxSamples;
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
    this.tracer?.reset();
    this.startedAt = performance.now();
    this.notify(true);
  }

  // ---------------------------------------------------------------- images

  /** The current traced image at the view size. */
  captureCurrent(): Promise<Blob> {
    const v = this.app.view3d;
    const t = this.tracer;
    if (!t) return v.captureImage(v.renderer.domElement.width, v.renderer.domElement.height);
    const prev = t.pausePathTracing;
    t.pausePathTracing = true;
    t.renderToCanvas = true;
    t.renderSample();
    t.pausePathTracing = prev;
    return new Promise((resolve, reject) => v.renderer.domElement.toBlob((b) => (b ? resolve(b) : reject(new Error('Could not capture the image'))), 'image/png'));
  }

  /**
   * Trace an image off-screen at width x height with `samples` samples.
   * Resolves null when cancelled.
   */
  async renderImage(width: number, height: number, samples: number, progress: (f: number) => void, cancelled: () => boolean): Promise<Blob | null> {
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
      t.updateCamera();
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
      t.renderToCanvas = true;
      t.pausePathTracing = true;
      t.renderSample();
      blob = await new Promise<Blob | null>((res) => r.domElement.toBlob((b) => res(b), 'image/png'));
    } finally {
      r.setPixelRatio(prevRatio);
      r.setSize(prevSize.x, prevSize.y);
      setAspect(prevSize.x / Math.max(prevSize.y, 1));
      t.updateCamera();
      t.pausePathTracing = this.paused;
      this.exporting = false;
      this.startedAt = performance.now();
    }
    return blob;
  }
}
