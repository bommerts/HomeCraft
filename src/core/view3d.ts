// The 3D view: scene, lights, orbit and orthographic cameras, the builder
// pipeline (every registered Builder3D, rebuilt when the plan changes), 3D
// picking and the first-person walk-through. World units are inches;
// world X = plan x, world Z = plan y, Y is up.
//
// The view draws on demand (Chief only redraws a 3D view when it changes):
// a frame renders when the camera, lights or scene changed, when something
// asked for it (requestRender), while walking or ray tracing, and briefly
// after any user input. Camera navigation (mouse and keyboard modes, the
// Move/Orbit/Tilt Camera commands, 3D placement of library objects, doors
// and windows) lives in core/view3d-nav.ts.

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
  commands,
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
import { SELECT_COLOR, watchPixelRatio } from './render2d';
import type { PlacedObject, PlanStore } from './model';
import { DEFAULT_EYE_HEIGHT, eyeHeightOf, gradeOf } from './shared';
// --- Agent E: Chief 3D defaults (axes gizmo, selection bounding box in the Selection Line colour)
import { viewColors } from './view-colors';
import { AxesGizmo, boxOutline } from './view3d-overlays';
import { View3DNav } from './view3d-nav';

registerLayer({ id: 'ground', name: 'Ground', group: 'Site', order: 0, has3d: true });

/** Chief's default camera height above the floor (the plan's Camera Defaults may change it: see eyeHeight). */
export const EYE_HEIGHT = DEFAULT_EYE_HEIGHT;
export const STEP_HEIGHT = 14;
const PLAYER_RADIUS = 10;
const WALK_SPEED = 66; // inches per second (~3.75 mph)
const RUN_SPEED = 150;
const FALL_SPEED = 360;
/** While nothing changes, redraw this often anyway (catches changes made outside the tracked state). */
const IDLE_REFRESH_MS = 2000;
/** Keep drawing this long after user input (hover effects, commands that change materials...). */
const SETTLE_MS = 350;

/**
 * Plan keys that only change the 2D drawing or view state: edits to them
 * never rebuild the 3D model (dimensions, text, CAD, layout sheets, prices...).
 * Features with other 2D-only collections may add their keys.
 */
export const PLAN_KEYS_2D = new Set<string>([
  'dimensions',
  'annotations',
  'cadShapes',
  'cadImports',
  'cadData',
  'layout',
  'layoutImages',
  'layerSets',
  'activeLayerSet',
  'layerLocks',
  'costs',
  'estimateSettings',
  'walkPaths',
  'cameras',
  'framingOverview',
]);
/** Plan keys that only change what is visible in 3D (applyVisibility, no rebuild). */
const PLAN_KEYS_VISIBILITY = new Set<string>(['layers3d']);

export type RenderOverride = (renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera) => boolean;

export interface OrthoOptions {
  /** Camera position and the point it looks at (world inches). */
  position: THREE.Vector3;
  target: THREE.Vector3;
  /** World height visible vertically, in inches. */
  height: number;
  up?: THREE.Vector3;
}

/** Where a 3D click landed (see View3D.raycast). */
export interface Hit3D {
  hit: THREE.Intersection;
  /** World-space normal of the face that was hit (facing the camera). */
  normal: THREE.Vector3;
  meta: MeshMeta;
}

/** Overview direction (from the target toward the camera): the front-left corner, about 20° above the horizon (sky shows at the top). */
const OVERVIEW_DIR = new THREE.Vector3(-0.62, 0.43, 1).normalize();
const SCRATCH_EULER = new THREE.Euler(0, 0, 0, 'YXZ');
const SCRATCH_FWD = new THREE.Vector3();
const SCRATCH_RIGHT = new THREE.Vector3();
const SCRATCH_DIR = new THREE.Vector3();
const SCRATCH_BOX = new THREE.Box3();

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
  /** Mouse/keyboard camera modes, Move/Orbit/Tilt Camera, 3D placement (core/view3d-nav.ts). */
  readonly nav: View3DNav;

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
  /** The surface clicked last in 3D (Chief nudges a selection relative to it). */
  lastPick: { ref: MeshMeta['ref']; normal: THREE.Vector3; point: THREE.Vector3 } | null = null;

  private _interiorLights = false;
  private _showLevelsAbove = true;
  private builtRevision = -1;
  private dirty = true;
  private keys = new Set<string>();
  private lastTime = performance.now();
  private hasFramed = false;
  /** frameHouse() was asked for while the pane was hidden: do it when the pane shows. */
  private needsFraming = false;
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

  // --- drawing on demand
  private needsRender = true;
  private shadowDirty = true;
  private lastRenderAt = 0;
  private settleUntil = 0;
  private lastBuildAt = -Infinity;
  private lastBuildMs = 0;
  private readonly signature = new Float64Array(64);
  private readonly keepAlive = new Set<string>();

  constructor(
    private host: HTMLElement,
    private app: App,
  ) {
    this.renderer = new THREE.WebGLRenderer({ antialias: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.shadowMap.enabled = true;
    // PCFSoftShadowMap is deprecated in three r183 (it falls back to PCF with a warning).
    this.renderer.shadowMap.type = THREE.PCFShadowMap;
    // The sun's shadow map is redrawn only when the model, the sun or visibility change, not as the camera moves.
    this.renderer.shadowMap.autoUpdate = false;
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
    this.orbit.addEventListener('change', () => this.requestRender());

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
      SCRATCH_EULER.setFromQuaternion(this.perspCamera.quaternion);
      SCRATCH_EULER.y -= (e.clientX - d.x) * 0.004;
      SCRATCH_EULER.x = Math.max(-Math.PI / 2 + 0.05, Math.min(Math.PI / 2 - 0.05, SCRATCH_EULER.x - (e.clientY - d.y) * 0.004));
      this.perspCamera.quaternion.setFromEuler(SCRATCH_EULER);
      this.dragLook = { x: e.clientX, y: e.clientY };
    });
    const endDrag = (): void => {
      this.dragLook = null;
    };
    el.addEventListener('pointerleave', endDrag);
    el.addEventListener('pointercancel', endDrag);
    el.addEventListener('pointerup', (e) => {
      endDrag();
      const d = this.down;
      this.down = null;
      if (!d || d.button !== 0 || e.button !== 0 || this.mode !== 'orbit') return;
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 4) return;
      this.pick(e);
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
    // Any user input may change what the view shows (commands, dialogs, hover effects): draw for a moment.
    const poke = (): void => this.poke();
    for (const type of ['pointerdown', 'pointerup', 'keydown', 'keyup', 'wheel', 'input', 'change'] as const) window.addEventListener(type, poke, { capture: true, passive: true });
    // Hover effects of 3D tools (painter, placement): draw while the pointer moves over the view.
    this.renderer.domElement.addEventListener('pointermove', () => this.requestRender(), { passive: true });

    app.store.onChange(() => syncTextureAssets());
    onMaterialsChanged(() => (this.dirty = true));
    // Registrations after start-up (async init, lazily loaded libraries...) rebuild the model.
    for (const reg of [builders3d, catalog, wallKinds, openingStyles, roomTypes, floorHoleSources]) reg.onChange(() => this.requestRebuild());
    app.editor?.onSelectionChange(() => this.updateHighlight());
    // The Selection Line colour is a View Colors preference.
    app.prefs?.onChange(() => {
      if (app.selection?.length) this.updateHighlight();
      this.requestRender();
    });

    this.nav = new View3DNav(this, app);

    new ResizeObserver(() => this.resize()).observe(host);
    // Moving the window to a monitor with other scaling changes the pixel ratio without a resize.
    watchPixelRatio(() => this.resize());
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

  /** The 3D pane is on screen (has a size). */
  get visible(): boolean {
    return this.host.clientWidth > 0 && this.host.clientHeight > 0;
  }

  /** Rebuild the 3D model on the next frame. */
  requestRebuild(): void {
    this.dirty = true;
    this.requestRender();
  }

  /** Draw the view on the next frame (the view only redraws when something changed). */
  requestRender(opts: { shadows?: boolean } = {}): void {
    this.needsRender = true;
    if (opts.shadows) this.shadowDirty = true;
  }

  /**
   * Keep drawing every frame while `on` (e.g. an animation or a progressive
   * renderer), identified by `reason`. Walking, VR and ray tracing already do.
   */
  keepRendering(reason: string, on: boolean): void {
    if (on) this.keepAlive.add(reason);
    else this.keepAlive.delete(reason);
    this.requestRender();
  }

  /** User input: draw now and for a short while after. */
  private poke(): void {
    this.needsRender = true;
    this.settleUntil = performance.now() + SETTLE_MS;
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

  /** Eye height above the floor for Full Cameras and the walk-through (the plan's Camera Defaults, Chief: 60"). */
  get eyeHeight(): number {
    return eyeHeightOf(this.app.store.data.settings);
  }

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
      // Outside, stand on the ground (finished grade), not on the floor height.
      this.feet = this.groundBelow(p, elev);
    }
    const eye = this.eyeHeight;
    const cam = this.perspCamera;
    cam.position.set(p.x, this.feet + eye, p.y);
    cam.rotation.set(0, 0, 0, 'YXZ');
    cam.lookAt(p.x + 1, this.feet + eye, p.y);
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

  /**
   * Point the orbit camera at the whole house from the front-left corner,
   * filling the pane (Chief's Perspective Full Overview). While the 3D pane is
   * hidden nothing is built: the framing happens when the pane shows.
   */
  frameHouse(): void {
    this.userOrbited = false;
    if (!this.visible) {
      this.needsFraming = true;
      return;
    }
    this.needsFraming = false;
    this.rebuildIfNeeded(true);
    const cam = this.perspCamera;
    this.requestRender();
    if (this.bounds.isEmpty()) {
      this.orbit.target.set(0, 0, 0);
      cam.position.set(-300, 700, 1100);
      this.orbit.update();
      return;
    }
    const fit = fitBoxView(this.bounds, OVERVIEW_DIR, cam.fov, cam.aspect, 0.92);
    this.orbit.target.copy(fit.target);
    cam.position.copy(fit.position);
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
    const restore = (): void => {
      r.setPixelRatio(prevRatio);
      r.setSize(prevSize.x, prevSize.y, false);
      this.setAspect(prevSize.x / Math.max(prevSize.y, 1));
      this.requestRender();
    };
    try {
      r.setPixelRatio(1);
      r.setSize(width, height, false);
      this.setAspect(width / height);
      r.shadowMap.needsUpdate = true;
      if (!this.renderOverride?.(r, this.scene, cam)) r.render(this.scene, cam);
    } catch (err) {
      restore();
      return Promise.reject(err);
    }
    return new Promise<Blob>((resolve, reject) => {
      try {
        r.domElement.toBlob((b) => {
          restore();
          if (b) resolve(b);
          else reject(new Error('Could not capture the 3D view'));
        }, 'image/png');
      } catch (err) {
        restore();
        reject(err);
      }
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
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    if (this.renderer.getPixelRatio() !== ratio) this.renderer.setPixelRatio(ratio);
    this.renderer.setSize(w, h);
    this.setAspect(w / h);
    this.requestRender();
    // A plan opened while the 3D pane was hidden is framed when the pane first shows.
    if (this.needsFraming && this.mode === 'orbit' && !this.orthoCamera) {
      this.frameHouse();
      return;
    }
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
    this.needsRender = true;
    this.frame();
  }

  /** The path tracer (rendering feature) accumulates samples every frame while it is on. */
  private rayTracing(): boolean {
    for (const id of ['rendering.raytrace', 'rendering.technique.pbr']) {
      const c = commands.get(id);
      if (!c?.checked) continue;
      try {
        if (c.checked(this.app)) return true;
      } catch {
        // not available
      }
    }
    return false;
  }

  /**
   * Compare what the next frame would show with the last drawn one: the
   * camera (32 numbers) and the lights, ground, background, exposure and
   * selection outline. Returns 'camera' when only the camera moved.
   */
  private changedSinceRender(): 'none' | 'camera' | 'scene' {
    const s = this.signature;
    const cam = this.camera;
    cam.updateMatrixWorld();
    let camera = false;
    let scene = false;
    const mw = cam.matrixWorld.elements;
    for (let i = 0; i < 16; i++) {
      if (s[i] !== mw[i]) {
        s[i] = mw[i];
        camera = true;
      }
    }
    const pm = cam.projectionMatrix.elements;
    for (let i = 0; i < 16; i++) {
      const idx = 16 + i;
      if (s[idx] !== pm[i]) {
        s[idx] = pm[i];
        camera = true;
      }
    }
    let idx = 32;
    const put = (val: number): void => {
      if (s[idx] !== val) {
        s[idx] = val;
        scene = true;
      }
      idx += 1;
    };
    const sun = this.sun;
    const bg = this.scene.background as THREE.Color | null;
    const isColor = !!(bg && (bg as THREE.Color).isColor);
    put(sun.position.x);
    put(sun.position.y);
    put(sun.position.z);
    put(sun.intensity);
    put(sun.visible ? 1 : 0);
    put(sun.castShadow ? 1 : 0);
    put(this.hemi.intensity);
    put(this.indoorFill.intensity);
    put(this.ground.position.y);
    put(this.ground.visible ? 1 : 0);
    put(this.renderer.toneMappingExposure);
    put(isColor ? 1 : bg ? 2 : 0);
    put(isColor ? bg!.r : 0);
    put(isColor ? bg!.g : 0);
    put(isColor ? bg!.b : 0);
    put(this.highlight.children.length);
    put(this.scene.children.length);
    put(this.root.children.length);
    put(this.root.id);
    put(this.renderer.getPixelRatio());
    put(this.renderOverride ? 1 : 0);
    return scene ? 'scene' : camera ? 'camera' : 'none';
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
      else if (this.orbit.enabled) this.orbit.update();
      try {
        this.nav.tick(dt);
      } catch (err) {
        this.loopError('navigation', err);
      }
      for (const fn of this.frameHooks) {
        try {
          fn(dt);
        } catch (err) {
          this.loopError('frame hook', err);
        }
      }
      this.updateFacingWalls();
      const change = this.changedSinceRender();
      if (change === 'scene') this.shadowDirty = true;
      const continuous = this.mode === 'walk' || this.keepAlive.size > 0 || this.renderer.xr.isPresenting || this.rayTracing();
      const due = this.needsRender || change !== 'none' || continuous || now < this.settleUntil || now - this.lastRenderAt > IDLE_REFRESH_MS;
      if (!due) return;
      this.needsRender = false;
      this.lastRenderAt = now;
      if (this.shadowDirty) {
        this.renderer.shadowMap.needsUpdate = true;
        this.shadowDirty = false;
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
        cam.getWorldDirection(SCRATCH_FWD);
        SCRATCH_FWD.y = 0;
        SCRATCH_FWD.normalize();
        SCRATCH_RIGHT.set(-SCRATCH_FWD.z, 0, SCRATCH_FWD.x);
        const move = SCRATCH_FWD.multiplyScalar(f).addScaledVector(SCRATCH_RIGHT, r).normalize().multiplyScalar(speed * dt);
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
    cam.position.y = this.feet + this.eyeHeight;
    this.reportWalker();
  }

  /** Height to stand at: the highest walk surface at p no more than a step above the feet. */
  private groundHeight(p: Vec2, feet = this.feet): number {
    let best = -Infinity;
    const limit = feet + STEP_HEIGHT;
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
      best = g <= limit ? g : feet;
    }
    return best;
  }

  /**
   * The floor or ground under plan point p for something standing at about
   * `near` (Chief: a camera is placed above the room's floor inside a room,
   * above the terrain outside): the highest walk surface at p no higher than
   * a step above `near`, else finished grade.
   */
  groundBelow(p: Vec2, near: number): number {
    return this.groundHeight(p, near);
  }

  /**
   * What a camera placed at plan point p on a level stands on [M p.1152]:
   * the level's floor inside a room; outside, the terrain, deck or ground
   * there (finished grade when the 3D model has not been built).
   */
  cameraFloorAt(p: Vec2, levelId: string): number {
    const store = this.app.store;
    const level = store.level(levelId);
    const elev = level?.elevation ?? 0;
    if (store.roomAt(levelId, p)) return elev;
    if (!this.surfaces.length) return gradeOf(store.data.settings);
    return this.groundHeight(p, elev + (level?.height ?? 96));
  }

  /** Is plan point (x, z) inside a wall (or other blocker) for something with its eye at `eye` and feet at `feet`? */
  blockedAt(x: number, z: number, feet: number, eye: number, radius = PLAYER_RADIUS): boolean {
    const p = { x, y: z };
    const lo = feet + STEP_HEIGHT;
    const hi = Math.max(eye, lo + 1);
    for (const b of this.blockers) {
      if (b.y1 <= lo || b.y0 >= hi) continue;
      if (closestOnSegment(p, b.a, b.b).d < b.thickness / 2 + radius) return true;
    }
    return false;
  }

  private blocked(x: number, z: number): boolean {
    return this.blockedAt(x, z, this.feet, this.feet + this.eyeHeight);
  }

  private reportWalker(): void {
    this.perspCamera.getWorldDirection(SCRATCH_DIR);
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
    this.onWalkerMove({ x: this.perspCamera.position.x, y: this.perspCamera.position.z }, Math.atan2(SCRATCH_DIR.z, SCRATCH_DIR.x), levelId);
  }

  // ---------------------------------------------------------------- picking

  /** The first shown mesh under a client (window) point, with the world normal of the face hit. */
  raycast(clientX: number, clientY: number): Hit3D | null {
    const rect = this.renderer.domElement.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return null;
    const ndc = new THREE.Vector2(((clientX - rect.left) / rect.width) * 2 - 1, -((clientY - rect.top) / rect.height) * 2 + 1);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, this.camera);
    const hits = ray.intersectObject(this.root, true).filter((h) => isShown(h.object) && (h.object as THREE.Mesh).isMesh);
    let hit: THREE.Intersection | undefined = hits[0];
    let meta: MeshMeta | null = hit ? (hit.object.userData as MeshMeta) : null;
    if (!hit && this.ground.visible) {
      const g = ray.intersectObject(this.ground, false)[0];
      if (g) {
        hit = g;
        meta = this.ground.userData as MeshMeta;
      }
    }
    if (!hit || !meta) return null;
    const normal = new THREE.Vector3(0, 1, 0);
    if (hit.face) {
      normal.copy(hit.face.normal).transformDirection(hit.object.matrixWorld);
      if (normal.dot(ray.ray.direction) > 0) normal.negate();
    }
    return { hit, normal, meta };
  }

  /** Select (or hand to a pick handler) what is under a click. */
  pick(e: PointerEvent): void {
    if (this.nav.handleClick(e)) return;
    const h = this.raycast(e.clientX, e.clientY);
    const hit = h && h.meta.layer !== 'ground' ? h.hit : null;
    if (!hit || !h) {
      this.app.select(null);
      return;
    }
    for (const handler of pick3dHandlers.all()) {
      try {
        if (handler.pick(this.app, hit, e)) return;
      } catch (err) {
        console.error(err);
      }
    }
    if (this.onPick?.(hit, e)) return;
    const meta = h.meta;
    this.lastPick = meta.ref ? { ref: meta.ref, normal: h.normal.clone(), point: hit.point.clone() } : null;
    this.app.select(meta.ref ?? null);
  }

  // ---------------------------------------------------------------- building

  private rebuildIfNeeded(force: boolean): void {
    if (!force && this.host.clientWidth === 0) return;
    const store = this.app.store;
    if (!this.dirty && this.builtRevision === store.revision) return;
    if (!this.dirty && this.builtRevision >= 0) {
      // Changes that cannot alter the model (dimensions, text, layout, layer sets...) keep the build.
      const keys = store.changedKeysSince(this.builtRevision);
      if (keys !== 'all') {
        let visibilityOnly = false;
        let geometry = false;
        for (const k of keys) {
          if (PLAN_KEYS_2D.has(k)) continue;
          if (PLAN_KEYS_VISIBILITY.has(k)) visibilityOnly = true;
          else geometry = true;
        }
        if (!geometry) {
          this.builtRevision = store.revision;
          if (visibilityOnly) this.applyVisibility();
          return;
        }
      }
      if (!force && store.previewing) {
        // Dragging library objects: move their models instead of rebuilding (the full
        // rebuild follows when the drag ends).
        if (keys !== 'all' && [...keys].every((k) => k === 'objects' || PLAN_KEYS_2D.has(k)) && this.moveObjectsInPlace()) {
          this.builtRevision = store.revision;
          return;
        }
        // Other drags rebuild at most every few frames, slow builds further apart, so the pointer keeps up.
        if (performance.now() - this.lastBuildAt < Math.max(150, this.lastBuildMs * 2.5)) return;
      }
    }
    this.dirty = false;
    this.builtRevision = store.revision;
    const wasEmpty = this.bounds.isEmpty();
    const t0 = performance.now();
    this.build();
    this.lastBuildAt = performance.now();
    this.lastBuildMs = this.lastBuildAt - t0;
    if ((!this.hasFramed || wasEmpty) && !this.bounds.isEmpty() && this.mode === 'orbit') {
      this.hasFramed = true;
      this.frameHouse();
    }
  }

  /** Each library object's model (a child of root) and what it was built from, for moving it without a rebuild. */
  private objectModels = new Map<string, { node: THREE.Object3D; snap: PlacedObject; propsJson: string }>();

  private static sameRest(a: PlacedObject, b: PlacedObject, bPropsJson: string): boolean {
    if (
      a.levelId !== b.levelId ||
      a.catalogId !== b.catalogId ||
      a.width !== b.width ||
      a.depth !== b.depth ||
      a.height !== b.height ||
      a.elevation !== b.elevation ||
      a.mirrored !== b.mirrored ||
      a.label !== b.label
    ) {
      return false;
    }
    if (!a.props && !bPropsJson) return true;
    return (a.props ? JSON.stringify(a.props) : '') === bPropsJson;
  }

  /** Every library object as it was built, to tell which ones a drag changed. */
  private builtObjects = new Map<string, { snap: PlacedObject; propsJson: string }>();

  private indexObjectModels(): void {
    this.objectModels.clear();
    this.builtObjects = new Map(
      this.app.store.data.objects.map((o) => [o.id, { snap: { ...o }, propsJson: o.props ? JSON.stringify(o.props) : '' }]),
    );
    const byId = new Map(this.app.store.data.objects.map((o) => [o.id, o]));
    for (const child of this.root.children) {
      let id: string | null = null;
      let mixed = false;
      child.traverse((c) => {
        const ref = (c.userData as MeshMeta).ref;
        if (!(c as THREE.Mesh).isMesh) return;
        if (ref?.type !== 'object') {
          mixed = true;
          return;
        }
        if (id === null) id = ref.id;
        else if (id !== ref.id) mixed = true;
      });
      const o = id ? byId.get(id) : undefined;
      if (!o || mixed || this.objectModels.has(o.id)) {
        if (o) this.objectModels.delete(o.id);
        continue;
      }
      const entry = this.builtObjects.get(o.id)!;
      this.objectModels.set(o.id, { node: child, snap: entry.snap, propsJson: entry.propsJson });
    }
  }

  /** During a drag that only moves or turns library objects, move their models. False when a rebuild is needed. */
  private moveObjectsInPlace(): boolean {
    const objects = this.app.store.data.objects;
    if (objects.length !== this.builtObjects.size || !objects.length) return false;
    const moves: [THREE.Object3D, PlacedObject][] = [];
    for (const o of objects) {
      const built = this.builtObjects.get(o.id);
      if (!built) return false;
      const m = this.objectModels.get(o.id);
      if (!m) {
        // Not movable on its own (e.g. a cabinet with a shared countertop): it must be unchanged.
        if (o.x !== built.snap.x || o.y !== built.snap.y || o.rotation !== built.snap.rotation || !View3D.sameRest(o, built.snap, built.propsJson)) {
          return false;
        }
        continue;
      }
      if (!View3D.sameRest(o, m.snap, m.propsJson)) return false;
      moves.push([m.node, o]);
    }
    for (const [node, o] of moves) {
      const y = this.app.store.elevation(o.levelId) + o.elevation;
      if (node.position.x === o.x && node.position.z === o.y && node.rotation.y === -o.rotation && node.position.y === y) continue;
      node.position.set(o.x, y, o.y);
      node.rotation.y = -o.rotation;
      node.updateMatrixWorld(true);
    }
    this.shadowDirty = true;
    this.requestRender();
    this.syncHighlightTransforms();
    return true;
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

    this.computeBounds();
    this.indexObjectModels();
    this.facingWalls = null;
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
    this.shadowDirty = true;
    this.requestRender();
    this.applyVisibility();
    for (const fn of this.onRebuild) {
      try {
        fn();
      } catch (err) {
        this.loopError('onRebuild hook', err);
      }
    }
  }

  /**
   * The building's extent (camera framing, sun and shadow bounds). Doors,
   * windows and library objects sit inside it, so their (many) meshes are
   * skipped unless nothing else was built; boxes geometries already have are reused.
   */
  private computeBounds(): void {
    this.bounds.makeEmpty();
    const box = new THREE.Box3();
    const measure = (inner: boolean): void => {
      this.root.traverse((o) => {
        const mesh = o as THREE.Mesh;
        if (!mesh.isMesh) return;
        const meta = mesh.userData as MeshMeta;
        const layer = meta.layer;
        if (layer === 'ground' || layer === 'terrain' || layer === 'site') return;
        const type = meta.ref?.type;
        if (!inner && (type === 'object' || type === 'opening')) return;
        const geo = mesh.geometry;
        if (!geo.boundingBox) geo.computeBoundingBox();
        if (geo.boundingBox) this.bounds.union(box.copy(geo.boundingBox).applyMatrix4(mesh.matrixWorld));
      });
    };
    measure(false);
    if (this.bounds.isEmpty()) measure(true);
  }

  /** Re-apply layer, level, ceiling and light visibility without rebuilding. */
  applyVisibility(): void {
    const app = this.app;
    const levels = app.store.data.levels;
    const levelIndex = new Map<string, number>();
    for (let i = 0; i < levels.length; i++) levelIndex.set(levels[i].id, i);
    const index = (id: string | undefined): number => (id !== undefined ? (levelIndex.get(id) ?? -1) : -1);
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
      (o.userData as { baseVisible?: boolean }).baseVisible = vis;
    });
    // Re-apply Hide Camera-Facing Exterior Walls over the new visibility.
    this.facingKey = '';
    this.updateFacingWalls();
    this.shadowDirty = true;
    this.requestRender();
    this.updateHighlight();
  }

  // ---------------------------------------------------------------- Hide Camera-Facing Exterior Walls

  private _hideFacing = false;
  /** Exterior walls (with their doors and windows) and where and which way their exterior stretches face; null = not computed for this build. */
  private facingWalls: { faces: ExteriorFace[]; meshes: THREE.Object3D[] }[] | null = null;
  private facingKey = '';

  /** Chief's Hide Camera-Facing Exterior Walls (3D > Camera View Options): see into the house from outside. */
  get hideFacingWalls(): boolean {
    return this._hideFacing;
  }
  set hideFacingWalls(on: boolean) {
    this._hideFacing = on;
    this.facingKey = on ? '' : this.facingKey;
    this.updateFacingWalls(true);
    this.requestRender({ shadows: true });
  }

  private computeFacingWalls(): { faces: ExteriorFace[]; meshes: THREE.Object3D[] }[] {
    const store = this.app.store;
    const out: { faces: ExteriorFace[]; meshes: THREE.Object3D[] }[] = [];
    const byWall = new Map<string, number>();
    for (const [id, faces] of exteriorFaces(store)) {
      byWall.set(id, out.length);
      out.push({ faces, meshes: [] });
    }
    if (!out.length) return out;
    const openingWall = new Map(store.data.openings.map((o) => [o.id, o.wallId]));
    this.root.traverse((o) => {
      const ref = (o.userData as MeshMeta).ref;
      if (!ref || !(o as THREE.Mesh).isMesh) return;
      const wallId = ref.type === 'wall' ? ref.id : ref.type === 'opening' ? openingWall.get(ref.id) : undefined;
      const i = wallId !== undefined ? byWall.get(wallId) : undefined;
      if (i !== undefined) out[i].meshes.push(o);
    });
    return out;
  }

  /** Hide the exterior walls whose outside faces the camera (only when the set changes). */
  private updateFacingWalls(force = false): void {
    const active = this._hideFacing && this.mode !== 'walk' && !this.orthoCamera;
    if (!active) {
      if (!this.facingKey && !force) return;
      this.facingKey = '';
      for (const f of this.facingWalls ?? []) for (const m of f.meshes) m.visible = (m.userData as { baseVisible?: boolean }).baseVisible ?? true;
      this.requestRender({ shadows: true });
      return;
    }
    this.facingWalls ??= this.computeFacingWalls();
    const c = this.camera.position;
    let key = '+';
    const hidden: boolean[] = [];
    for (const f of this.facingWalls) {
      const h = f.faces.some((x) => (c.x - x.mid.x) * x.out.x + (c.z - x.mid.y) * x.out.y > 0);
      hidden.push(h);
      key += h ? '1' : '0';
    }
    if (key === this.facingKey && !force) return;
    this.facingKey = key;
    this.facingWalls.forEach((f, i) => {
      for (const m of f.meshes) m.visible = ((m.userData as { baseVisible?: boolean }).baseVisible ?? true) && !hidden[i];
    });
    this.requestRender({ shadows: true });
  }

  /** Outline the meshes of the selected entities (so a 3D-only layout shows what is selected). */
  updateHighlight(): void {
    for (const c of this.highlight.children) (c as THREE.LineSegments).geometry.dispose();
    this.highlight.clear();
    this.requestRender();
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
      line.matrixWorld.copy(mesh.matrixWorld);
      line.userData.source = mesh;
      line.renderOrder = 10;
      this.highlight.add(line);
      const geo = mesh.geometry;
      if (!geo.boundingBox) geo.computeBoundingBox();
      if (geo.boundingBox) box.union(SCRATCH_BOX.copy(geo.boundingBox).applyMatrix4(mesh.matrixWorld));
      count += 1;
    });
    if (!box.isEmpty()) {
      const outline = boxOutline(box.expandByScalar(0.5), this.boxMat);
      outline.userData.isBox = true;
      this.highlight.add(outline);
    }
  }

  /** Reposition existing highlight edge lines during an in-place object drag without rebuilding EdgesGeometry. */
  private syncHighlightTransforms(): void {
    if (!this.highlight.children.length) return;
    const box = new THREE.Box3();
    let oldBox: THREE.LineSegments | null = null;
    for (const c of this.highlight.children) {
      const line = c as THREE.LineSegments;
      if (line.userData.isBox) {
        oldBox = line;
        continue;
      }
      const mesh = line.userData.source as THREE.Mesh | undefined;
      if (!mesh) {
        this.updateHighlight();
        return;
      }
      line.matrix.copy(mesh.matrixWorld);
      line.matrixWorld.copy(mesh.matrixWorld);
      const geo = mesh.geometry;
      if (!geo.boundingBox) geo.computeBoundingBox();
      if (geo.boundingBox) box.union(SCRATCH_BOX.copy(geo.boundingBox).applyMatrix4(mesh.matrixWorld));
    }
    if (oldBox) {
      oldBox.geometry.dispose();
      this.highlight.remove(oldBox);
    }
    if (!box.isEmpty()) {
      const outline = boxOutline(box.expandByScalar(0.5), this.boxMat);
      outline.userData.isBox = true;
      this.highlight.add(outline);
    }
  }
}

/** Where an exterior stretch of a wall is (its middle) and which way its outside faces. */
export interface ExteriorFace {
  mid: Vec2;
  out: Vec2;
}

/**
 * Hide Camera-Facing Exterior Walls: per wall (by id), each of its exterior
 * stretches. Chief keeps a wall whole where others tee into it, so it can
 * be exterior along part of its length only; the wall is hidden when the
 * camera is outside any of its exterior stretches.
 */
export function exteriorFaces(store: PlanStore): Map<string, ExteriorFace[]> {
  const out = new Map<string, ExteriorFace[]>();
  for (const level of store.data.levels) {
    for (const [id, list] of store.exteriorStretches(level.id)) {
      const w = store.wall(id);
      if (!w) continue;
      const faces: ExteriorFace[] = [];
      for (const { a, b, outside } of list) {
        const L = Math.hypot(b.x - a.x, b.y - a.y);
        if (L < 1) continue;
        const n = { x: -(b.y - a.y) / L, y: (b.x - a.x) / L };
        const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
        faces.push({ mid, out: outside === 'left' ? n : { x: -n.x, y: -n.y } });
      }
      if (faces.length) out.set(id, faces);
    }
  }
  return out;
}

function isShown(o: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
  return true;
}

/**
 * Camera position and target that show a box from direction `dir` (from the
 * target toward the camera) as large as fits a perspective view with the
 * given vertical field of view (degrees) and aspect, its projected corners
 * within `margin` of the view's edges (1 = touching).
 */
export function fitBoxView(box: THREE.Box3, dir: THREE.Vector3, fovDeg: number, aspect: number, margin = 0.92): { position: THREE.Vector3; target: THREE.Vector3 } {
  const center = box.getCenter(new THREE.Vector3());
  const back = dir.clone().normalize();
  const fwd = back.clone().negate();
  const right = new THREE.Vector3().crossVectors(fwd, new THREE.Vector3(0, 1, 0));
  if (right.lengthSq() < 1e-9) right.set(1, 0, 0);
  right.normalize();
  const up = new THREE.Vector3().crossVectors(right, fwd).normalize();
  const tanV = Math.tan(THREE.MathUtils.degToRad(fovDeg) / 2) * margin;
  const tanH = tanV * Math.max(aspect, 1e-3);
  const corners: THREE.Vector3[] = [];
  for (const x of [box.min.x, box.max.x]) for (const y of [box.min.y, box.max.y]) for (const z of [box.min.z, box.max.z]) corners.push(new THREE.Vector3(x, y, z));
  let target = center.clone();
  let distance = 0;
  for (let pass = 0; pass < 3; pass++) {
    // The smallest distance from `target` (back along `fwd`) at which every corner is in view.
    distance = 1;
    for (const c of corners) {
      const rel = c.clone().sub(target);
      const a = rel.dot(right);
      const b = rel.dot(up);
      const e = rel.dot(fwd);
      distance = Math.max(distance, Math.abs(a) / tanH - e, Math.abs(b) / tanV - e);
    }
    // Centre the projected corners on screen, then fit again.
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    for (const c of corners) {
      const rel = c.clone().sub(target);
      const depth = distance + rel.dot(fwd);
      if (depth <= 1e-6) continue;
      const x = rel.dot(right) / depth;
      const y = rel.dot(up) / depth;
      minX = Math.min(minX, x);
      maxX = Math.max(maxX, x);
      minY = Math.min(minY, y);
      maxY = Math.max(maxY, y);
    }
    if (!Number.isFinite(minX)) break;
    const dx = ((minX + maxX) / 2) * distance;
    const dy = ((minY + maxY) / 2) * distance;
    if (Math.abs(dx) + Math.abs(dy) < 0.5) break;
    target = target.clone().addScaledVector(right, dx).addScaledVector(up, dy);
  }
  return { position: target.clone().addScaledVector(back, distance), target };
}
