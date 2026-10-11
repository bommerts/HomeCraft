// The 3D view: scene, lights, orbit and orthographic cameras, the builder
// pipeline (every registered Builder3D, rebuilt when the plan changes), 3D
// picking and the first-person walk-through. World units are inches;
// world X = plan x, world Z = plan y, Y is up.

import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { PointerLockControls } from 'three/examples/jsm/controls/PointerLockControls.js';
import type { App } from './app';
import { applyWorldUVs, buildScene, disposeTree, type BuiltLight } from './build3d';
import { closestOnSegment, labelPoint, type Vec2 } from './geometry';
import { getMaterial, onMaterialsChanged, syncTextureAssets } from './materials';
import {
  builders3d,
  catalog,
  floorHoleSources,
  openingStyles,
  pick3dHandlers,
  registerLayer,
  roomTypes,
  wallKinds,
  type Blocker,
  type MeshMeta,
  type WalkSurface,
} from './registry';
import { SELECT_COLOR } from './render2d';
import { gradeOf } from './shared';
// --- Agent E: Chief 3D defaults (axes gizmo, selection bounding box in the Selection Line colour)
import { viewColors } from './view-colors';
import { AxesGizmo, boxOutline } from './view3d-chief';

registerLayer({ id: 'ground', name: 'Ground', group: 'Site', order: 0, has3d: true });

export const EYE_HEIGHT = 64;
export const STEP_HEIGHT = 14;
const PLAYER_RADIUS = 10;
const WALK_SPEED = 66; // inches per second (~3.75 mph)
const RUN_SPEED = 150;
const FALL_SPEED = 360;

export type RenderOverride = (renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera) => boolean;

export interface OrthoOptions {
  /** Camera position and the point it looks at (world inches). */
  position: THREE.Vector3;
  target: THREE.Vector3;
  /** World height visible vertically, in inches. */
  height: number;
  up?: THREE.Vector3;
}

export class View3D {
  readonly renderer: THREE.WebGLRenderer;
  readonly scene = new THREE.Scene();
  readonly perspCamera = new THREE.PerspectiveCamera(55, 1, 2, 60000);
  orthoCamera: THREE.OrthographicCamera | null = null;
  readonly orbit: OrbitControls;
  readonly look: PointerLockControls;
  readonly sun: THREE.DirectionalLight;
  readonly hemi: THREE.HemisphereLight;
  /** Soft fill light used inside while walking. */
  readonly indoorFill = new THREE.AmbientLight('#fff8ee', 0);
  readonly ground: THREE.Mesh;
  /** The built house: everything the registered builders produced. */
  root = new THREE.Group();
  /** Called every frame with the elapsed seconds (animations, path tracer progress...). */
  frameHooks: ((dt: number) => void)[] = [];
  /** Return true to skip the default render (e.g. a path tracer drew the frame). */
  renderOverride: RenderOverride | null = null;
  /** Extra pick callback after registered handlers, before default selection; return true if handled. */
  onPick: ((hit: THREE.Intersection, e: PointerEvent) => boolean) | null = null;

  mode: 'orbit' | 'walk' = 'orbit';
  /** Called with the walker's plan position, heading and level while walking (null when leaving). */
  onWalkerMove: (p: Vec2 | null, heading: number, levelId: string | null) => void = () => {};
  onLockChange: (locked: boolean) => void = () => {};
  /**
   * Called when the browser refuses pointer lock. Walking still works without
   * it: W/A/S/D or the arrow keys move and dragging with the left button looks around.
   */
  onLockError: () => void = () => {};
  /** True after pointer lock was refused in this walk (drag-to-look is used instead). */
  lockUnavailable = false;
  /** Called after each rebuild. */
  onRebuild: (() => void)[] = [];

  blockers: Blocker[] = [];
  surfaces: WalkSurface[] = [];
  lights: BuiltLight[] = [];
  readonly bounds = new THREE.Box3();

  private _interiorLights = false;
  private _showLevelsAbove = true;
  private builtRevision = -1;
  private dirty = true;
  private keys = new Set<string>();
  private lastTime = performance.now();
  private hasFramed = false;
  private feet = 0;
  private walkerLevel: string | null = null;
  private down: { x: number; y: number; button: number } | null = null;
  private failedBuilders = new Set<string>();
  private frameErrors = new Set<string>();
  /** Has the user orbited since the last frameHouse()? (If not, resizing re-frames.) */
  private userOrbited = false;
  /** Left-button drag looking around while walking without pointer lock. */
  private dragLook: { x: number; y: number } | null = null;
  /** Edge outlines of the selected entities. */
  private readonly highlight = new THREE.Group();
  private readonly highlightMat = new THREE.LineBasicMaterial({ color: SELECT_COLOR });
  /** Chief's 3D selection bounding box (Selection Line colour, lighter than the edges). */
  private readonly boxMat = new THREE.LineBasicMaterial({ color: SELECT_COLOR, transparent: true, opacity: 0.55, depthTest: false });
  /** Floating coordinate axes at the lower left (Chief: Preferences > Coordinate System). */
  readonly axesGizmo = new AxesGizmo();

  constructor(
    private host: HTMLElement,
    private app: App,
  ) {
    this.renderer = new THREE.WebGLRenderer({ antialias: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.shadowMap.enabled = true;
    // PCFSoftShadowMap is deprecated in three r183 (it falls back to PCF with a warning).
    this.renderer.shadowMap.type = THREE.PCFShadowMap;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.05;
    this.renderer.localClippingEnabled = true;
    host.appendChild(this.renderer.domElement);

    this.scene.background = new THREE.Color('#bcd8ee');
    this.scene.fog = new THREE.Fog('#bcd8ee', 6000, 30000);

    this.hemi = new THREE.HemisphereLight('#eaf4ff', '#a39d8a', 1.5);
    this.scene.add(this.hemi);
    this.scene.add(this.indoorFill);
    this.sun = new THREE.DirectionalLight('#fff3e0', 2.2);
    this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(2048, 2048);
    this.sun.shadow.bias = -0.0005;
    this.sun.shadow.normalBias = 0.5;
    this.sun.shadow.radius = 3;
    this.scene.add(this.sun, this.sun.target);

    this.ground = new THREE.Mesh(new THREE.CircleGeometry(25000, 64), getMaterial('ground-grass'));
    this.ground.rotation.x = -Math.PI / 2;
    this.ground.position.y = -0.6;
    this.ground.receiveShadow = true;
    this.ground.userData = { layer: 'ground' } satisfies MeshMeta;
    this.ground.updateMatrixWorld(true);
    applyWorldUVs(this.ground);
    this.scene.add(this.ground);

    this.scene.add(this.root);
    this.highlight.name = 'selection-highlight';
    this.scene.add(this.highlight);

    this.perspCamera.position.set(-300, 700, 1100);
    this.orbit = new OrbitControls(this.perspCamera, this.renderer.domElement);
    this.orbit.enableDamping = true;
    this.orbit.maxPolarAngle = Math.PI / 2 - 0.03;
    this.orbit.minDistance = 60;
    this.orbit.maxDistance = 15000;
    this.orbit.screenSpacePanning = false;
    this.orbit.addEventListener('start', () => (this.userOrbited = true));

    this.look = new PointerLockControls(this.perspCamera, this.renderer.domElement);
    this.look.addEventListener('lock', () => this.onLockChange(true));
    this.look.addEventListener('unlock', () => {
      this.keys.clear();
      this.onLockChange(false);
    });

    const el = this.renderer.domElement;
    el.addEventListener('click', () => {
      if (this.mode === 'walk' && !this.look.isLocked && !this.lockUnavailable) this.lockPointer();
    });
    el.addEventListener('pointerdown', (e) => {
      this.down = { x: e.clientX, y: e.clientY, button: e.button };
      if (this.mode === 'walk' && !this.look.isLocked && e.button === 0) this.dragLook = { x: e.clientX, y: e.clientY };
    });
    el.addEventListener('pointermove', (e) => {
      const d = this.dragLook;
      if (!d || this.mode !== 'walk' || this.look.isLocked) return;
      const euler = new THREE.Euler(0, 0, 0, 'YXZ').setFromQuaternion(this.perspCamera.quaternion);
      euler.y -= (e.clientX - d.x) * 0.004;
      euler.x = Math.max(-Math.PI / 2 + 0.05, Math.min(Math.PI / 2 - 0.05, euler.x - (e.clientY - d.y) * 0.004));
      this.perspCamera.quaternion.setFromEuler(euler);
      this.dragLook = { x: e.clientX, y: e.clientY };
    });
    const endDrag = (): void => {
      this.dragLook = null;
    };
    el.addEventListener('pointerleave', endDrag);
    el.addEventListener('pointerup', (e) => {
      endDrag();
      const d = this.down;
      this.down = null;
      if (!d || d.button !== 0 || e.button !== 0 || this.mode !== 'orbit') return;
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 4) return;
      this.pickAt(e);
    });
    el.ownerDocument.addEventListener('pointerlockerror', () => this.lockRefused());

    window.addEventListener('keydown', (e) => {
      if (this.mode !== 'walk') return;
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable)) return;
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      this.keys.add(e.code);
    });
    window.addEventListener('keyup', (e) => this.keys.delete(e.code));
    window.addEventListener('blur', () => this.keys.clear());

    app.store.onChange(() => syncTextureAssets());
    onMaterialsChanged(() => (this.dirty = true));
    // Registrations after start-up (async init, lazily loaded libraries...) rebuild the model.
    for (const reg of [builders3d, catalog, wallKinds, openingStyles, roomTypes, floorHoleSources]) reg.onChange(() => this.requestRebuild());
    app.editor?.onSelectionChange(() => this.updateHighlight());
    // The Selection Line colour is a View Colors preference.
    app.prefs?.onChange(() => {
      if (app.selection?.length) this.updateHighlight();
    });

    new ResizeObserver(() => this.resize()).observe(host);
    this.resize();
    this.renderer.setAnimationLoop(() => this.frame());
  }

  /** The active camera (orthographic when set, else perspective). */
  get camera(): THREE.Camera {
    return this.orthoCamera ?? this.perspCamera;
  }

  get interiorLights(): boolean {
    return this._interiorLights;
  }
  set interiorLights(on: boolean) {
    this._interiorLights = on;
    this.applyVisibility();
  }

  get showLevelsAbove(): boolean {
    return this._showLevelsAbove;
  }
  set showLevelsAbove(on: boolean) {
    this._showLevelsAbove = on;
    this.applyVisibility();
  }

  /** Rebuild the 3D model on the next frame. */
  requestRebuild(): void {
    this.dirty = true;
  }

  /**
   * Make `root`, `bounds`, `blockers`, `surfaces` and `lights` current now,
   * even while the 3D pane is hidden (exporters, layout viewports, section
   * views). No camera or renderer side effects.
   */
  ensureBuilt(): void {
    this.rebuildIfNeeded(true);
  }

  /**
   * After a change that bumped store.revision but cannot affect geometry
   * (e.g. a layer visibility toggle), keep the current build if it was up to
   * date at `revisionBefore`, and just re-apply visibility.
   */
  acceptRevision(revisionBefore: number): void {
    if (this.builtRevision === revisionBefore && !this.dirty) this.builtRevision = this.app.store.revision;
    this.applyVisibility();
  }

  // ---------------------------------------------------------------- cameras

  setOrthographic(opts: OrthoOptions): THREE.OrthographicCamera {
    const aspect = this.aspect();
    const h = opts.height / 2;
    const cam = this.orthoCamera ?? new THREE.OrthographicCamera(-h * aspect, h * aspect, h, -h, 1, 100000);
    cam.left = -h * aspect;
    cam.right = h * aspect;
    cam.top = h;
    cam.bottom = -h;
    cam.zoom = 1;
    cam.position.copy(opts.position);
    cam.up.copy(opts.up ?? new THREE.Vector3(0, 1, 0));
    cam.lookAt(opts.target);
    cam.updateProjectionMatrix();
    this.orthoCamera = cam;
    this.orbit.object = cam;
    this.orbit.target.copy(opts.target);
    this.orbit.enableRotate = false;
    this.orbit.maxPolarAngle = Math.PI;
    this.orbit.update();
    this.applyVisibility();
    return cam;
  }

  setPerspective(): void {
    if (!this.orthoCamera) return;
    this.orthoCamera = null;
    this.orbit.object = this.perspCamera;
    this.orbit.enableRotate = true;
    this.orbit.maxPolarAngle = Math.PI / 2 - 0.03;
    this.frameHouse();
    this.applyVisibility();
  }

  // ---------------------------------------------------------------- modes

  startWalk(): void {
    this.setPerspective();
    this.rebuildIfNeeded(true);
    this.mode = 'walk';
    this.orbit.enabled = false;
    this.indoorFill.intensity = 0.9;
    this.lockUnavailable = false;
    this.dragLook = null;
    const levelId = this.app.levelId;
    const elev = this.app.store.elevation(levelId);
    const rooms = [...this.app.store.rooms(levelId)].sort((a, b) => b.area - a.area);
    let p: Vec2;
    if (rooms.length) {
      p = labelPoint(rooms[0].inner);
      this.feet = elev;
    } else {
      const c = this.bounds.isEmpty() ? new THREE.Vector3() : this.bounds.getCenter(new THREE.Vector3());
      const size = this.bounds.isEmpty() ? new THREE.Vector3(240, 0, 240) : this.bounds.getSize(new THREE.Vector3());
      p = { x: c.x, y: c.z + size.z / 2 + 240 };
      this.feet = Math.max(0, elev);
    }
    const cam = this.perspCamera;
    cam.position.set(p.x, this.feet + EYE_HEIGHT, p.y);
    cam.rotation.set(0, 0, 0, 'YXZ');
    cam.lookAt(p.x + 1, this.feet + EYE_HEIGHT, p.y);
    this.walkerLevel = levelId;
    this.applyVisibility();
    this.reportWalker();
  }

  lockPointer(): void {
    if (this.mode !== 'walk' || this.look.isLocked) return;
    try {
      // Called directly (not look.lock()) so a refusal is a handled rejection.
      const r = this.renderer.domElement.requestPointerLock() as unknown as Promise<void> | undefined;
      if (r && typeof r.catch === 'function') r.catch(() => this.lockRefused());
    } catch {
      this.lockRefused();
    }
  }

  private lockRefused(): void {
    if (this.mode !== 'walk' || this.lockUnavailable) return;
    this.lockUnavailable = true;
    this.onLockError();
  }

  stopWalk(): void {
    if (this.mode !== 'walk') return;
    this.mode = 'orbit';
    this.keys.clear();
    this.dragLook = null;
    if (this.look.isLocked) this.look.unlock();
    this.indoorFill.intensity = 0;
    this.orbit.enabled = true;
    this.walkerLevel = null;
    this.onWalkerMove(null, 0, null);
    this.applyVisibility();
    this.frameHouse();
  }

  /** Point the orbit camera at the whole house, fitting it to the pane's shape. */
  frameHouse(): void {
    this.rebuildIfNeeded(true);
    this.userOrbited = false;
    const cam = this.perspCamera;
    if (this.bounds.isEmpty()) {
      this.orbit.target.set(0, 0, 0);
      cam.position.set(-300, 700, 1100);
      this.orbit.update();
      return;
    }
    const sphere = this.bounds.getBoundingSphere(new THREE.Sphere());
    const r = Math.max(sphere.radius, 120);
    const vFov = THREE.MathUtils.degToRad(cam.fov);
    const hFov = 2 * Math.atan(Math.tan(vFov / 2) * cam.aspect);
    const distance = (r / Math.sin(Math.min(vFov, hFov) / 2)) * 1.02;
    const dir = new THREE.Vector3(-0.55, 0.75, 1.05).normalize();
    this.orbit.target.copy(sphere.center);
    cam.position.copy(sphere.center).addScaledVector(dir, distance);
    cam.lookAt(this.orbit.target);
    this.orbit.update();
  }

  /** Render the current view at a given size and return it as a PNG. */
  captureImage(width: number, height: number): Promise<Blob> {
    this.rebuildIfNeeded(true);
    const r = this.renderer;
    const prevSize = r.getSize(new THREE.Vector2());
    const prevRatio = r.getPixelRatio();
    const cam = this.camera;
    r.setPixelRatio(1);
    r.setSize(width, height, false);
    this.setAspect(width / height);
    if (!this.renderOverride?.(r, this.scene, cam)) r.render(this.scene, cam);
    return new Promise<Blob>((resolve, reject) => {
      r.domElement.toBlob((b) => {
        r.setPixelRatio(prevRatio);
        r.setSize(prevSize.x, prevSize.y);
        this.setAspect(prevSize.x / Math.max(prevSize.y, 1));
        if (b) resolve(b);
        else reject(new Error('Could not capture the 3D view'));
      }, 'image/png');
    });
  }

  // ---------------------------------------------------------------- loop

  private aspect(): number {
    const w = this.host.clientWidth;
    const h = this.host.clientHeight;
    return w > 0 && h > 0 ? w / h : 1;
  }

  private setAspect(aspect: number): void {
    this.perspCamera.aspect = aspect;
    this.perspCamera.updateProjectionMatrix();
    const o = this.orthoCamera;
    if (o) {
      const h = (o.top - o.bottom) / 2;
      o.left = -h * aspect;
      o.right = h * aspect;
      o.updateProjectionMatrix();
    }
  }

  private resize(): void {
    const w = this.host.clientWidth;
    const h = this.host.clientHeight;
    if (w === 0 || h === 0) return;
    const before = this.perspCamera.aspect;
    this.renderer.setSize(w, h);
    this.setAspect(w / h);
    // Keep the whole house in view when the pane changes shape, until the user orbits.
    if (!this.userOrbited && this.hasFramed && this.mode === 'orbit' && !this.orthoCamera && Math.abs(before - w / h) > 1e-3) this.frameHouse();
  }

  /** Log an error from the render loop once per message (the loop keeps running). */
  private loopError(where: string, err: unknown): void {
    const key = `${where}:${err instanceof Error ? err.message : String(err)}`;
    if (this.frameErrors.has(key)) return;
    this.frameErrors.add(key);
    console.error(`3D view: ${where} failed`, err);
  }

  /**
   * Run one frame now (rebuild if needed, step, render). Useful for tests and
   * automation in background tabs, where the browser pauses animation frames.
   */
  renderNow(): void {
    this.frame();
  }

  private frame(): void {
    // Never let an exception escape: three's animation loop would stop for good.
    try {
      const now = performance.now();
      const dt = Math.min((now - this.lastTime) / 1000, 0.1);
      this.lastTime = now;
      if (this.host.clientWidth === 0 || this.host.clientHeight === 0) return;
      try {
        this.rebuildIfNeeded(false);
      } catch (err) {
        this.loopError('rebuild', err);
      }
      if (this.mode === 'walk') this.walkStep(dt);
      else this.orbit.update();
      for (const fn of this.frameHooks) {
        try {
          fn(dt);
        } catch (err) {
          this.loopError('frame hook', err);
        }
      }
      const cam = this.camera;
      let drawn = false;
      if (this.renderOverride) {
        try {
          drawn = this.renderOverride(this.renderer, this.scene, cam);
        } catch (err) {
          this.loopError('render override', err);
        }
      }
      if (!drawn) {
        this.renderer.render(this.scene, cam);
        this.axesGizmo.render(this.renderer, cam);
      }
    } catch (err) {
      this.loopError('frame', err);
    }
  }

  // ---------------------------------------------------------------- walking

  private walkStep(dt: number): void {
    const cam = this.perspCamera;
    {
      // Keys move with or without pointer lock (without it, drag to look).
      const k = this.keys;
      const f = (k.has('KeyW') || k.has('ArrowUp') ? 1 : 0) - (k.has('KeyS') || k.has('ArrowDown') ? 1 : 0);
      const r = (k.has('KeyD') || k.has('ArrowRight') ? 1 : 0) - (k.has('KeyA') || k.has('ArrowLeft') ? 1 : 0);
      if (f !== 0 || r !== 0) {
        const speed = k.has('ShiftLeft') || k.has('ShiftRight') ? RUN_SPEED : WALK_SPEED;
        const fwd = new THREE.Vector3();
        cam.getWorldDirection(fwd);
        fwd.y = 0;
        fwd.normalize();
        const right = new THREE.Vector3(-fwd.z, 0, fwd.x);
        const move = fwd.multiplyScalar(f).add(right.multiplyScalar(r)).normalize().multiplyScalar(speed * dt);
        // Move each axis separately so walls slide rather than stop you dead.
        const pos = cam.position;
        if (!this.blocked(pos.x + move.x, pos.z)) pos.x += move.x;
        if (!this.blocked(pos.x, pos.z + move.z)) pos.z += move.z;
      }
    }
    // Stand on the highest surface within a step of our feet; otherwise fall.
    const p = { x: cam.position.x, y: cam.position.z };
    const target = this.groundHeight(p);
    if (target > this.feet) this.feet = target;
    else if (target < this.feet) this.feet = Math.max(target, this.feet - FALL_SPEED * dt);
    cam.position.y = this.feet + EYE_HEIGHT;
    this.reportWalker();
  }

  /** Height to stand at: the highest walk surface at p no more than a step above the feet. */
  private groundHeight(p: Vec2): number {
    let best = -Infinity;
    const limit = this.feet + STEP_HEIGHT;
    for (const s of this.surfaces) {
      try {
        if (!s.contains(p)) continue;
        const h = s.heightAt(p);
        if (Number.isFinite(h) && h <= limit + 1e-6 && h > best) best = h;
      } catch (err) {
        this.loopError('walk surface', err);
      }
    }
    // The ground plane catches you outside the house.
    if (best === -Infinity) {
      const g = gradeOf(this.app.store.data.settings);
      best = g <= limit ? g : this.feet;
    }
    return best;
  }

  private blocked(x: number, z: number): boolean {
    const p = { x, y: z };
    const lo = this.feet + STEP_HEIGHT;
    const hi = this.feet + EYE_HEIGHT;
    for (const b of this.blockers) {
      if (b.y1 <= lo || b.y0 >= hi) continue;
      if (closestOnSegment(p, b.a, b.b).d < b.thickness / 2 + PLAYER_RADIUS) return true;
    }
    return false;
  }

  private reportWalker(): void {
    const dir = new THREE.Vector3();
    this.perspCamera.getWorldDirection(dir);
    // The level whose floor is the highest at or below the feet.
    let levelId: string | null = null;
    let bestElev = -Infinity;
    for (const l of this.app.store.data.levels) {
      if (l.elevation <= this.feet + 1 && l.elevation > bestElev) {
        bestElev = l.elevation;
        levelId = l.id;
      }
    }
    levelId ??= this.app.store.data.levels[0]?.id ?? null;
    if (levelId !== this.walkerLevel) {
      this.walkerLevel = levelId;
      this.applyVisibility();
    }
    this.onWalkerMove({ x: this.perspCamera.position.x, y: this.perspCamera.position.z }, Math.atan2(dir.z, dir.x), levelId);
  }

  // ---------------------------------------------------------------- picking

  private pickAt(e: PointerEvent): void {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const ndc = new THREE.Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, this.camera);
    const hits = ray.intersectObject(this.root, true).filter((h) => isShown(h.object) && (h.object as THREE.Mesh).isMesh);
    const hit = hits[0];
    if (!hit) {
      this.app.select(null);
      return;
    }
    for (const h of pick3dHandlers.all()) {
      try {
        if (h.pick(this.app, hit, e)) return;
      } catch (err) {
        console.error(err);
      }
    }
    if (this.onPick?.(hit, e)) return;
    const meta = hit.object.userData as MeshMeta;
    this.app.select(meta.ref ?? null);
  }

  // ---------------------------------------------------------------- building

  private rebuildIfNeeded(force: boolean): void {
    if (!force && this.host.clientWidth === 0) return;
    if (!this.dirty && this.builtRevision === this.app.store.revision) return;
    this.dirty = false;
    this.builtRevision = this.app.store.revision;
    const wasEmpty = this.bounds.isEmpty();
    this.build();
    if ((!this.hasFramed || wasEmpty) && !this.bounds.isEmpty() && this.mode === 'orbit') {
      this.hasFramed = true;
      this.frameHouse();
    }
  }

  private build(): void {
    this.scene.remove(this.root);
    disposeTree(this.root);
    const result = buildScene(this.app);
    this.root = result.root;
    this.blockers = result.blockers;
    this.surfaces = result.surfaces;
    this.lights = result.lights;
    this.scene.add(this.root);
    for (const f of result.failed) {
      if (this.failedBuilders.has(f.id)) continue;
      this.failedBuilders.add(f.id);
      try {
        this.app.ui.toast(`3D: "${f.id}" failed to build — see the console.`, 'error');
      } catch {
        // UI not ready yet.
      }
    }

    // Finished grade (owned by the foundations feature) sets the ground plane height.
    this.ground.position.y = gradeOf(this.app.store.data.settings) - 0.6;
    this.ground.updateMatrixWorld(true);
    // Re-resolve the ground material: the cached one is replaced whenever
    // materials change (e.g. the Materials feature registering a richer lawn),
    // and the ground can be painted (plan.materials['ground']).
    this.ground.material = getMaterial(this.app.store.data.materials['ground'] ?? 'ground-grass');

    this.bounds.makeEmpty();
    this.root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh) return;
      const layer = (mesh.userData as MeshMeta).layer;
      if (layer === 'ground' || layer === 'terrain' || layer === 'site') return;
      mesh.geometry.computeBoundingBox();
      const bb = mesh.geometry.boundingBox;
      if (bb) this.bounds.union(bb.clone().applyMatrix4(mesh.matrixWorld));
    });
    if (!this.bounds.isEmpty()) {
      const c = this.bounds.getCenter(new THREE.Vector3());
      const s = this.bounds.getSize(new THREE.Vector3());
      const r = Math.max(s.x, s.z, s.y);
      this.sun.position.set(c.x + r * 0.5, r * 1.3 + 400, c.z + r * 0.9);
      this.sun.target.position.copy(c);
      const cam = this.sun.shadow.camera;
      const half = r * 0.9 + 200;
      cam.left = -half;
      cam.right = half;
      cam.top = half;
      cam.bottom = -half;
      cam.near = 10;
      cam.far = r * 4 + 2000;
      cam.updateProjectionMatrix();
    }
    this.applyVisibility();
    for (const fn of this.onRebuild) {
      try {
        fn();
      } catch (err) {
        this.loopError('onRebuild hook', err);
      }
    }
  }

  /** Re-apply layer, level, ceiling and light visibility without rebuilding. */
  applyVisibility(): void {
    const app = this.app;
    const levels = app.store.data.levels;
    const index = (id: string | undefined): number => levels.findIndex((l) => l.id === id);
    const walking = this.mode === 'walk';
    const current = index(app.levelId);
    const hideAbove = !walking && !this._showLevelsAbove;
    const layerCache = new Map<string, boolean>();
    const layerOn = (id: string): boolean => {
      let v = layerCache.get(id);
      if (v === undefined) layerCache.set(id, (v = app.isLayerVisible3d(id)));
      return v;
    };
    // Looking at a level below grade from outside: the ground would hide it.
    const cur = levels[current];
    const belowGrade = !walking && !!cur && cur.elevation < gradeOf(app.store.data.settings) - 1;
    this.ground.visible = layerOn('ground') && !belowGrade;
    this.root.traverse((o) => {
      const meta = o.userData as MeshMeta & { isLight?: boolean; kind?: string };
      if (meta.isLight) {
        o.visible = meta.kind === 'interior' ? this._interiorLights : true;
        return;
      }
      if (!meta.layer) return;
      let vis = layerOn(meta.layer);
      if (meta.layer === 'ceilings' && !walking && !this.orthoCamera) vis = false;
      if (vis && hideAbove && meta.levelId && index(meta.levelId) > current) vis = false;
      o.visible = vis;
    });
    this.updateHighlight();
  }

  /** Outline the meshes of the selected entities (so a 3D-only layout shows what is selected). */
  updateHighlight(): void {
    for (const c of this.highlight.children) (c as THREE.LineSegments).geometry.dispose();
    this.highlight.clear();
    const sel = this.app.selection ?? [];
    if (!sel.length) return;
    const vc = viewColors(this.app.prefs);
    this.highlightMat.color.set(vc.selectionLine);
    this.boxMat.color.set(vc.selectionLine);
    const keys = new Set(sel.map((r) => `${r.type}:${r.id}`));
    const box = new THREE.Box3();
    let count = 0;
    this.root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh || count >= 800) return;
      const ref = (mesh.userData as MeshMeta).ref;
      if (!ref || !keys.has(`${ref.type}:${ref.id}`) || !isShown(mesh)) return;
      const line = new THREE.LineSegments(new THREE.EdgesGeometry(mesh.geometry, 25), this.highlightMat);
      line.matrixAutoUpdate = false;
      line.matrix.copy(mesh.matrixWorld);
      line.renderOrder = 10;
      this.highlight.add(line);
      box.expandByObject(mesh);
      count += 1;
    });
    if (!box.isEmpty()) this.highlight.add(boxOutline(box.expandByScalar(0.5), this.boxMat));
  }
}

function isShown(o: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
  return true;
}
