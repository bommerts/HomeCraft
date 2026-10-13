// The camera view controller: opens saved cameras and the overview,
// elevation, cross-section and wall-elevation views in the 3D pane, and
// owns everything a view changes in the scene — clip planes (three.js global
// clipping), a poché pass that fills cut surfaces, an earth block below grade
// in sections and elevations, visibility tweaks (ceilings in Full Cameras,
// all floors in sections, nothing above the cut in Floor Overviews) — and
// restores the normal 3D view on Esc / Exit View.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import type { Level, PlanStore } from '../../core/model';
import { floorHoleSources, pick3dHandlers, roomKind, wallKindOf, type MeshMeta } from '../../core/registry';
import { gradeOf, type SavedCamera } from '../../core/shared';
import { isDialogOpen } from '../../core/ui/dialog';
import { isTyping } from '../../core/ui/shell';
import { viewColors } from '../../core/view-colors';
import { resolveCeiling } from '../ceilings/resolve';
import { ceilingPlatform, joistDepth, sectionCaps, sliceMesh, type CapSlab, type CapWall, type SlicePlane, type SlicePolygon } from './caps';
import type { SectionNotes } from './notes';
import {
  cameraDefaults,
  findCamera,
  newCameraId,
  sectionClip,
  viewLabel,
  viewOf,
  type Backdrop,
  type CameraView,
  type ElevationSide,
  type SectionData,
} from './data';
import {
  bumpsWall,
  chooseLookSide,
  facingWalls,
  fitOrthoHeight,
  keptByPlanes,
  lineFrame,
  lineIntervals,
  mergeIntervals,
  nextLetterLabel,
  nextNumberedName,
  sectionDirection,
  sectionPlanes,
  type PlaneLike,
} from './math';

// ---------------------------------------------------------------------------
// Scene state

export interface EarthSpec {
  a: Vec2;
  b: Vec2;
  look: 1 | -1;
  grade: number;
  /** [t0, t1, bottomY]: openings in the earth where basements are cut. */
  holes: [number, number, number][];
}

/** What a view changes in the scene (applied by CameraViews.applySpec). */
export interface SceneSpec {
  clips: PlaneLike[];
  /** Fill the cut faces of clipped solids. */
  poche: boolean;
  earth: EarthSpec | null;
  /** Solid cut faces of walls and floor platforms on this section plane. */
  caps?: { a: Vec2; b: Vec2; look: 1 | -1 } | null;
  /** Show ceilings (hidden by core in the orbit view). */
  showCeilings: boolean;
  /** Show every floor, even with "Show Levels Above" off. */
  allLevels: boolean;
  /** Hide meshes entirely above this height (Floor Overviews). */
  hideAboveY: number | null;
  /** Hide these layers on this floor and the floors above (Floor Overviews: the roof over the cut floor). */
  hideLayersFrom?: { layers: string[]; levelId: string } | null;
  sunShadows: boolean;
  /** Indoor fill light intensity (0 = off). */
  indoorFill: number;
  /** Scene background colour while the view shows (absent = the generated sky / time-of-day colour). */
  background?: string | null;
  /** Use Sunlight (false turns the sun off in this view). */
  sunlight?: boolean;
  /** Drafting views (sections, elevations): light them like daytime whatever the sun's time. */
  daylight?: boolean;
  /** Hide Camera-Facing Exterior Walls (and the doors and windows in them). */
  hideFacing?: boolean;
}

/** Default nearest distance drawn in a perspective view (inches). */
export const DEFAULT_NEAR = 2;

/** The near clip of a perspective camera for a Clip Surfaces Within distance. */
export function clipNear(within: number | undefined): number {
  return typeof within === 'number' && Number.isFinite(within) ? Math.max(0.5, Math.min(within, 20000)) : DEFAULT_NEAR;
}

const NO_SPEC: SceneSpec = {
  clips: [],
  poche: false,
  earth: null,
  showCeilings: false,
  allLevels: false,
  hideAboveY: null,
  sunShadows: true,
  indoorFill: 0,
};

/** A view's lighting and backdrop settings (a saved camera's fields, or a tool's defaults). */
export type ViewLook = Pick<SavedCamera, 'shadows' | 'sunlight' | 'poche' | 'backdrop' | 'backdropColor' | 'hideFacing'>;
export const LOOK_KEYS = ['shadows', 'sunlight', 'poche', 'backdrop', 'backdropColor', 'hideFacing'] as const;

/** Where a view's camera is (a view tab's remembered pose; core/ui/views-3d.ts Pose). */
export interface PoseLike {
  ortho: boolean;
  position: THREE.Vector3;
  target: THREE.Vector3;
  zoom: number;
  /** Ortho: visible world height before zoom. */
  height: number;
}

export type ActiveKind = CameraView | 'playback' | 'vr';

export interface ActiveView {
  kind: ActiveKind;
  /** The saved camera being viewed, if any. */
  camId: string | null;
  title: string;
  ortho: boolean;
  spec: SceneSpec;
  section?: SectionData | null;
  levelId?: string;
  showLowerFloors?: boolean;
  iso?: number;
  auto?: ElevationSide;
  /** Walkthrough playback: the path being played (null for an orbit around the model). */
  pathId?: string | null;
  /** Unsaved views: their lighting and backdrop (a tool's defaults, or Edit Active View). */
  look?: ViewLook;
  /** Re-frame the view when the 3D pane changes shape (until the user pans or zooms). */
  refit?: (() => void) | null;
  fitAspect?: number;
}

const POCHE_COLOR = '#30343b';
/** Daytime lighting for drafting views at night (the core 3D view's own daylight values). */
const DAY_SKY = '#eaf4ff';
const DAY_GROUND = '#a39d8a';
const DAY_HEMI = 1.45;
const DAY_SUN = '#fff3e0';
const DAY_SUN_INTENSITY = 2.6;
/** Roof layers that a Floor Overview leaves out over the cut floor. */
const ROOF_LAYERS = ['roof', 'roof-trim'];
/** Built structure whose cut faces are sliced from its meshes in sections (walls, floors and ceilings come from the plan). */
const SLICE_LAYERS = new Set(['roof', 'roof-trim', 'foundation', 'footings', 'stairs', 'railings', 'beams', 'decks', 'framing']);
/** Overview direction (from the target toward the camera), like core's frameHouse. */
const FRONT_DIR = new THREE.Vector3(-0.55, 0.75, 1.05).normalize();
/** Floor Overviews look down more steeply, into the rooms. */
const FLOOR_DIR = new THREE.Vector3(-0.45, 1.15, 0.85).normalize();
/** Id of the 3D click handler that sees through clipped-away geometry (index.ts registers it). */
export const CLIPPED_PICK = 'cameras-clipped';
/** How close a Full Camera may come to a wall's face when it bumps off walls. */
const CAMERA_RADIUS = 6;
const ISO_DIRS: [number, number][] = [
  [-1, 1],
  [1, 1],
  [1, -1],
  [-1, -1],
];

export function sideName(side: ElevationSide): string {
  return { front: 'Front', back: 'Back', left: 'Left', right: 'Right' }[side];
}

/**
 * Hide Camera-Facing Exterior Walls: the exterior walls of a level with an
 * exterior stretch whose outside faces the eye (plan point). Chief keeps a
 * wall whole where others tee into it, so it can be exterior along part of
 * its length only: each exterior stretch is judged on its own, and the
 * wall is hidden when any of them faces the eye.
 */
export function facingExteriorWalls(store: PlanStore, levelId: string, eye: Vec2): string[] {
  const rooms = store.rooms(levelId);
  const inside = (p: Vec2): boolean => rooms.some((r) => pointInPolygon(p, r.center));
  const parts = [...store.exteriorStretches(levelId)].flatMap(([id, list]) => {
    const thickness = store.wall(id)?.thickness ?? 0;
    return list.map((st) => ({ id, a: st.a, b: st.b, thickness }));
  });
  return [...new Set(facingWalls(parts, inside, eye))];
}

let hatchTexture: THREE.CanvasTexture | null = null;

/** A diagonal earth hatch (sections and elevations below grade). */
function earthTexture(): THREE.CanvasTexture {
  if (hatchTexture) return hatchTexture;
  const c = document.createElement('canvas');
  c.width = 64;
  c.height = 64;
  const g = c.getContext('2d')!;
  g.fillStyle = '#dbcfb6';
  g.fillRect(0, 0, 64, 64);
  g.strokeStyle = '#b4a27f';
  g.lineWidth = 1.5;
  for (let k = -64; k <= 128; k += 16) {
    g.beginPath();
    g.moveTo(k, 64);
    g.lineTo(k + 64, 0);
    g.stroke();
  }
  hatchTexture = new THREE.CanvasTexture(c);
  hatchTexture.wrapS = THREE.RepeatWrapping;
  hatchTexture.wrapT = THREE.RepeatWrapping;
  hatchTexture.colorSpace = THREE.SRGBColorSpace;
  hatchTexture.repeat.set(1 / 30, 1 / 30);
  return hatchTexture;
}

// ---------------------------------------------------------------------------

export class CameraViews {
  active: ActiveView | null = null;
  /** Called when the active view changes (panel, plan symbols, overlay bar). */
  onChange: (() => void)[] = [];
  /** Which pane the user last pressed in (Esc in the plan should not leave the 3D view). */
  lastPane: 'plan' | '3d' = 'plan';
  /** Extra Esc handler (playback / VR) consulted before leaving a view. */
  escHandlers: (() => boolean)[] = [];

  private spec: SceneSpec = NO_SPEC;
  private saved: { fov: number; near: number; maxPolar: number; minDist: number; maxDist: number; enabled: boolean } | null = null;
  private earth: THREE.Group | null = null;
  private caps: THREE.Mesh | null = null;
  private readonly capMat = new THREE.MeshBasicMaterial({ color: POCHE_COLOR, side: THREE.DoubleSide, fog: false, toneMapped: false });
  private earthMaterials: THREE.Material[] = [];
  private readonly pocheMat = new THREE.MeshBasicMaterial({
    color: POCHE_COLOR,
    side: THREE.BackSide,
    fog: false,
    toneMapped: false,
    polygonOffset: true,
    polygonOffsetFactor: -1,
    polygonOffsetUnits: -2,
  });
  private overrideFn: ((r: THREE.WebGLRenderer, s: THREE.Scene, c: THREE.Camera) => boolean) | null = null;
  private prevOverride: typeof this.overrideFn = null;
  private pocheSkip: { root: THREE.Object3D; list: THREE.Object3D[] } | null = null;
  private minYCache = new WeakMap<THREE.Mesh, number>();
  private internal = 0;
  private savedSun = true;
  private readonly bgColor = new THREE.Color();
  /** What beforeRender changed for one render, restored by afterRender. */
  private renderSaved: {
    background?: THREE.Scene['background'];
    fog?: THREE.Scene['fog'];
    sky?: THREE.Object3D;
    sunVisible?: boolean;
    sun?: { color: THREE.Color; intensity: number };
    hemi?: { color: THREE.Color; ground: THREE.Color; intensity: number };
  } | null = null;
  /** Full Camera: the last position that did not pass through a wall (Camera Bumps Off Walls). */
  private bumpFrom: THREE.Vector3 | null = null;
  private bar: HTMLElement | null = null;
  private markerKey = '';
  private planes: THREE.Plane[] = [];
  private settingUp = false;
  private refreshQueued = false;

  constructor(private app: App) {
    const v = app.view3d;
    // Visibility: after core's rules, apply this view's tweaks.
    const coreVisibility = v.applyVisibility.bind(v);
    v.applyVisibility = () => {
      coreVisibility();
      try {
        this.adjustVisibility();
      } catch (err) {
        console.error('Camera view visibility failed', err);
      }
    };
    // Anything else that re-frames the 3D view (Frame House, walk-through,
    // opening a plan) leaves the camera view first.
    const coreFrame = v.frameHouse.bind(v);
    v.frameHouse = () => {
      if (this.active && !this.internal && this.active.kind !== 'vr') {
        const ortho = !!v.orthoCamera;
        this.exit({ frame: false });
        if (ortho) {
          v.setPerspective();
          return;
        }
      }
      coreFrame();
      // Chief's Full Overview fills the window with the whole model, terrain and site included.
      if (v.mode === 'orbit' && !v.orthoCamera) this.fitSite();
    };
    v.frameHooks.push(() => this.tick());
    this.installRenderHooks();
    // The user panning or zooming keeps their framing from then on.
    v.orbit.addEventListener('start', () => {
      if (this.active && !this.settingUp) this.active.refit = null;
    });
    app.store.onLoad(() => this.exit({ frame: false }));
    app.store.onChange(() => {
      const a = this.active;
      if (a?.camId && !findCamera(app.store.data, a.camId)) {
        a.camId = null;
        this.emit();
      }
      // Views follow the model and their saved camera's settings as they change (once per frame).
      if (a && a.kind !== 'playback' && a.kind !== 'vr' && !this.refreshQueued) {
        this.refreshQueued = true;
        requestAnimationFrame(() => {
          this.refreshQueued = false;
          this.refreshSpec();
        });
      }
    });
    v.renderer.domElement.addEventListener('pointerdown', () => (this.lastPane = '3d'), true);
    app.editor.canvas.addEventListener('pointerdown', () => (this.lastPane = 'plan'), true);
    window.addEventListener('keydown', (e) => this.onKey(e));
    this.buildBar();
  }

  private get v() {
    return this.app.view3d;
  }

  private emit(): void {
    this.updateBar();
    // The active camera's plan symbol is highlighted.
    this.app.editor.invalidate();
    for (const fn of this.onChange) {
      try {
        fn();
      } catch (err) {
        console.error(err);
      }
    }
  }

  // ---------------------------------------------------------------- scene state

  /** Apply a scene spec (clipping, poché, earth, lighting, visibility). */
  applySpec(spec: SceneSpec, from?: THREE.Vector3): void {
    const v = this.v;
    const r = v.renderer;
    const prev = this.spec;
    this.spec = spec;
    this.planes = spec.clips.map((p) => new THREE.Plane(new THREE.Vector3(p.normal.x, p.normal.y, p.normal.z), p.constant));
    r.clippingPlanes = this.planes;
    // Earth block below grade.
    if (this.earth) {
      v.scene.remove(this.earth);
      this.earth.traverse((o) => (o as THREE.Mesh).isMesh && (o as THREE.Mesh).geometry.dispose());
      this.earth = null;
    }
    if (spec.earth) {
      this.earth = this.buildEarth(spec.earth);
      v.scene.add(this.earth);
    }
    if (this.caps) {
      v.scene.remove(this.caps);
      this.caps.geometry.dispose();
      this.caps = null;
    }
    if (spec.caps) {
      this.caps = this.buildCaps(spec.caps);
      if (this.caps) v.scene.add(this.caps);
    } else this.capPoints = [];
    // Lighting (remember the sun's shadow setting when leaving the plain view).
    if (prev === NO_SPEC && spec !== NO_SPEC) this.savedSun = v.sun.castShadow;
    v.sun.castShadow = spec === NO_SPEC ? this.savedSun : spec.sunShadows && this.savedSun;
    if (v.mode !== 'walk') v.indoorFill.intensity = spec.indoorFill;
    // The background, sunlight and drafting daylight are applied around every render (beforeRender).
    // Poché render pass.
    if (spec.poche && spec.clips.length) this.installOverride();
    else this.uninstallOverride();
    // Hide Camera-Facing Exterior Walls: from this camera (an offscreen render's own camera, else the view's).
    this.facingActive = from ? !!spec.hideFacing : this.hideFacingOn();
    this.facing = this.facingActive ? this.facingFrom(from ?? v.camera.position) : new Set();
    this.facingKey = '';
    v.applyVisibility();
  }

  private clearSpec(): void {
    this.applySpec(NO_SPEC);
  }

  private installOverride(): void {
    const v = this.v;
    if (this.overrideFn && v.renderOverride === this.overrideFn) return;
    const prev = v.renderOverride;
    this.prevOverride = prev;
    const fn = (r: THREE.WebGLRenderer, scene: THREE.Scene, cam: THREE.Camera): boolean => {
      if (prev) {
        try {
          if (prev(r, scene, cam)) return true;
        } catch (err) {
          console.error(err);
        }
      }
      r.render(scene, cam);
      this.pochePass(r, scene, cam);
      return true;
    };
    this.overrideFn = fn;
    v.renderOverride = fn;
  }

  private uninstallOverride(): void {
    const v = this.v;
    if (this.overrideFn && v.renderOverride === this.overrideFn) v.renderOverride = this.prevOverride;
    this.overrideFn = null;
    this.prevOverride = null;
  }

  /**
   * Wrap every render of the scene (the live view, thumbnails, exports): the
   * view's backdrop colour replaces the time-of-day sky, Use Sunlight off
   * hides the sun, and drafting views are lit like daytime. The rendering
   * feature's sun controller keeps owning these values; they are swapped in
   * for the render only and put back afterwards.
   */
  private installRenderHooks(): void {
    const scene = this.v.scene;
    const before = scene.onBeforeRender;
    const after = scene.onAfterRender;
    scene.onBeforeRender = (...args: Parameters<THREE.Scene['onBeforeRender']>) => {
      before.apply(scene, args);
      try {
        this.beforeRender();
        // A section view's annotations show when its camera is rendered (live, thumbnail or layout sheet).
        this.notes?.show(args[2]);
      } catch (err) {
        console.error('Camera view render setup failed', err);
      }
    };
    scene.onAfterRender = (...args: Parameters<THREE.Scene['onAfterRender']>) => {
      this.notes?.hide();
      this.afterRender();
      after.apply(scene, args);
    };
  }

  /** Annotations of section views (notes.ts), set by the feature's init. */
  notes: SectionNotes | null = null;
  /** Corners of the cut faces of the active section view, as (t along the cut line, height), for snapping. */
  capPoints: Vec2[] = [];

  private beforeRender(): void {
    const s = this.spec;
    if (this.renderSaved || (!s.background && s.sunlight !== false && !s.daylight)) return;
    const v = this.v;
    const scene = v.scene;
    const saved: NonNullable<CameraViews['renderSaved']> = {};
    // A pass that clears nothing (scene.background null, e.g. the poché pass) keeps it that way.
    if (s.background && scene.background !== null) {
      saved.background = scene.background;
      saved.fog = scene.fog;
      scene.background = this.bgColor.set(s.background);
      scene.fog = null;
      const sky = scene.getObjectByName('generated-sky');
      if (sky?.visible) {
        sky.visible = false;
        saved.sky = sky;
      }
    }
    if (s.daylight && v.hemi.intensity < DAY_HEMI - 0.03) {
      // Night or twilight: a construction drawing still looks like daytime (Chief: no generated sky here).
      saved.hemi = { color: v.hemi.color.clone(), ground: v.hemi.groundColor.clone(), intensity: v.hemi.intensity };
      saved.sun = { color: v.sun.color.clone(), intensity: v.sun.intensity };
      saved.sunVisible = v.sun.visible;
      v.hemi.color.set(DAY_SKY);
      v.hemi.groundColor.set(DAY_GROUND);
      v.hemi.intensity = DAY_HEMI;
      v.sun.color.set(DAY_SUN);
      v.sun.intensity = DAY_SUN_INTENSITY;
      v.sun.visible = true;
    }
    if (s.sunlight === false) {
      if (saved.sunVisible === undefined) saved.sunVisible = v.sun.visible;
      v.sun.visible = false;
    }
    this.renderSaved = saved;
  }

  private afterRender(): void {
    const saved = this.renderSaved;
    if (!saved) return;
    this.renderSaved = null;
    const v = this.v;
    if ('background' in saved) {
      v.scene.background = saved.background ?? null;
      v.scene.fog = saved.fog ?? null;
    }
    if (saved.sky) saved.sky.visible = true;
    if (saved.hemi) {
      v.hemi.color.copy(saved.hemi.color);
      v.hemi.groundColor.copy(saved.hemi.ground);
      v.hemi.intensity = saved.hemi.intensity;
    }
    if (saved.sun) {
      v.sun.color.copy(saved.sun.color);
      v.sun.intensity = saved.sun.intensity;
    }
    if (saved.sunVisible !== undefined) v.sun.visible = saved.sunVisible;
  }

  /** After Frame House: widen the view to take in the terrain, fences and site objects. */
  private fitSite(): void {
    const v = this.v;
    if (v.bounds.isEmpty()) return;
    const box = v.bounds.clone();
    let grew = false;
    v.root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh) return;
      const layer = (mesh.userData as MeshMeta).layer;
      if (layer !== 'terrain' && layer !== 'site') return;
      for (let q: THREE.Object3D | null = mesh; q; q = q.parent) if (!q.visible) return;
      if (!mesh.geometry.boundingBox) mesh.geometry.computeBoundingBox();
      const bb = mesh.geometry.boundingBox;
      if (!bb || bb.isEmpty()) return;
      const wb = bb.clone().applyMatrix4(mesh.matrixWorld);
      if (!box.containsBox(wb)) {
        box.union(wb);
        grew = true;
      }
    });
    if (!grew) return;
    const cam = v.perspCamera;
    const sphere = box.getBoundingSphere(new THREE.Sphere());
    const r = Math.max(sphere.radius, 120);
    const vFov = THREE.MathUtils.degToRad(cam.fov);
    const hFov = 2 * Math.atan(Math.tan(vFov / 2) * cam.aspect);
    const distance = (r / Math.sin(Math.min(vFov, hFov) / 2)) * 1.06;
    v.orbit.target.copy(sphere.center);
    cam.position.copy(sphere.center).addScaledVector(FRONT_DIR, distance);
    cam.lookAt(v.orbit.target);
    v.orbit.update();
  }

  /**
   * Fill cut solids: with the clip planes active, draw the back faces of the
   * model in a flat dark colour on top of the normal render. Where a solid is
   * cut open its inside back faces show through the cut, so the cut reads as
   * a solid poché; everywhere else front faces are nearer and win the depth test.
   */
  private pochePass(r: THREE.WebGLRenderer, scene: THREE.Scene, cam: THREE.Camera): void {
    if (!r.clippingPlanes.length) return;
    const v = this.v;
    const root = v.root;
    if (this.pocheSkip?.root !== root) {
      const list: THREE.Object3D[] = [];
      root.traverse((o) => {
        const mesh = o as THREE.Mesh;
        if ((o as THREE.Line).isLine || (o as THREE.Points).isPoints || (o as THREE.Sprite).isSprite) {
          list.push(o);
          return;
        }
        if (!mesh.isMesh) return;
        const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
        const meta = mesh.userData as MeshMeta;
        if (meta.layer === 'ground' || mats.some((m) => !m || m.transparent || m.side !== THREE.FrontSide || (m as THREE.MeshBasicMaterial).alphaTest > 0)) list.push(o);
      });
      this.pocheSkip = { root, list };
    }
    const hidden: THREE.Object3D[] = [];
    for (const c of scene.children) {
      if (c !== root && c.visible) {
        c.visible = false;
        hidden.push(c);
      }
    }
    for (const o of this.pocheSkip.list) {
      if (o.visible) {
        o.visible = false;
        hidden.push(o);
      }
    }
    const bg = scene.background;
    const fog = scene.fog;
    const autoClear = r.autoClear;
    const shadowAuto = r.shadowMap.autoUpdate;
    const override = scene.overrideMaterial;
    scene.background = null;
    scene.fog = null;
    scene.overrideMaterial = this.pocheMat;
    r.autoClear = false;
    r.shadowMap.autoUpdate = false;
    try {
      r.render(scene, cam);
    } finally {
      scene.background = bg;
      scene.fog = fog;
      scene.overrideMaterial = override;
      r.autoClear = autoClear;
      r.shadowMap.autoUpdate = shadowAuto;
      for (const o of hidden) o.visible = true;
    }
  }

  private worldMinY(mesh: THREE.Mesh): number {
    let y = this.minYCache.get(mesh);
    if (y === undefined) {
      const g = mesh.geometry;
      if (!g.boundingBox) g.computeBoundingBox();
      y = g.boundingBox ? g.boundingBox.clone().applyMatrix4(mesh.matrixWorld).min.y : -Infinity;
      this.minYCache.set(mesh, y);
    }
    return y;
  }

  /** Visibility tweaks of the current view, after core's applyVisibility. */
  private adjustVisibility(): void {
    const s = this.spec;
    const facing = this.facingActive ? this.facing : null;
    if (!s.showCeilings && !s.allLevels && s.hideAboveY === null && !s.hideLayersFrom && !facing?.size) return;
    const app = this.app;
    // Doors and windows go with their wall.
    const openingWall = facing?.size ? new Map(app.store.data.openings.map((o) => [o.id, o.wallId])) : null;
    const hiddenByFacing = (ref: MeshMeta['ref']): boolean => {
      if (!facing || !ref) return false;
      if (ref.type === 'wall') return facing.has(ref.id);
      if (ref.type === 'opening') return facing.has(openingWall?.get(ref.id) ?? '');
      return false;
    };
    const v = this.v;
    const levels = app.store.data.levels;
    const index = new Map(levels.map((l, i) => [l.id, i]));
    const current = index.get(app.levelId) ?? 0;
    const hideFrom = s.hideLayersFrom ? (index.get(s.hideLayersFrom.levelId) ?? 0) : Infinity;
    const hideLayers = new Set(s.hideLayersFrom?.layers ?? []);
    const layerCache = new Map<string, boolean>();
    const layerOn = (id: string): boolean => {
      let on = layerCache.get(id);
      if (on === undefined) layerCache.set(id, (on = app.isLayerVisible3d(id)));
      return on;
    };
    let changed = false;
    v.root.traverse((o) => {
      const meta = o.userData as MeshMeta & { isLight?: boolean };
      if (meta.isLight || !meta.layer) return;
      if (o.visible && facing && hiddenByFacing(meta.ref)) {
        o.visible = false;
        changed = true;
        return;
      }
      if (o.visible && hideLayers.has(meta.layer) && (meta.levelId === undefined || (index.get(meta.levelId) ?? 0) >= hideFrom)) {
        o.visible = false;
        changed = true;
        return;
      }
      if (s.hideAboveY !== null && (o as THREE.Mesh).isMesh && o.visible && this.worldMinY(o as THREE.Mesh) >= s.hideAboveY) {
        o.visible = false;
        changed = true;
        return;
      }
      if (o.visible || !layerOn(meta.layer)) return;
      const above = meta.levelId !== undefined && (index.get(meta.levelId) ?? 0) > current;
      if (meta.layer === 'ceilings') {
        if (s.showCeilings && (s.allLevels || !above || v.showLevelsAbove)) {
          o.visible = true;
          changed = true;
        }
        return;
      }
      if (above && s.allLevels) {
        o.visible = true;
        changed = true;
      }
    });
    if (changed) v.updateHighlight();
  }

  /**
   * Solid poché for the walls and floor platforms the cut passes through,
   * on the cut plane (exact even where solids overlap, e.g. walls running
   * down through the floor structure, which the back-face pass can't fill).
   */
  private buildCaps(sec: { a: Vec2; b: Vec2; look: 1 | -1 }): THREE.Mesh | null {
    const app = this.app;
    const store = app.store;
    const walls: CapWall[] = [];
    const slabs: CapSlab[] = [];
    const wallsOn = app.isLayerVisible3d('walls');
    const floorsOn = app.isLayerVisible3d('floors');
    const ceilingsOn = app.isLayerVisible3d('ceilings');
    for (const level of store.data.levels) {
      const below = store.levelBelow(level.id);
      if (wallsOn) {
        const outlines = store.outlines(level.id);
        const y0 = below ? level.elevation - level.floorThickness : level.elevation;
        const openings = store.openingsOn(level.id);
        for (const w of store.wallsOn(level.id)) {
          if (wallKindOf(w).build3d) continue;
          const o = outlines.get(w.id);
          if (!o) continue;
          walls.push({
            outline: [o.aLeft, o.bLeft, o.bRight, o.aRight],
            a: w.a,
            b: w.b,
            thickness: w.thickness,
            y0,
            y1: level.elevation + w.height,
            holes: openings
              .filter((op) => op.wallId === w.id)
              .map((op) => ({ s0: op.offset - op.width / 2, s1: op.offset + op.width / 2, y0: level.elevation + op.sill, y1: level.elevation + op.sill + op.height })),
          });
        }
      }
      if (floorsOn && below) {
        // Stairwells and other floor holes are cut from the floor platform, as in the model.
        const holes = this.floorHoles(level);
        for (const r of store.rooms(level.id)) {
          if (roomKind(r) === 'open-below') continue;
          slabs.push({ poly: r.center, y0: level.elevation - level.floorThickness, y1: level.elevation, holes });
        }
      }
      if (ceilingsOn) slabs.push(...this.ceilingPlatforms(level));
    }
    const rects = sectionCaps(sec.a, sec.b, walls, slabs);
    const { u } = lineFrame(sec.a, sec.b);
    const dir = sectionDirection(sec.a, sec.b, sec.look);
    const polys = this.sliceStructure({ origin: [sec.a.x, 0, sec.a.y], normal: [dir.x, 0, dir.y], u: [u.x, 0, u.y], v: [0, 1, 0] });
    const pts: Vec2[] = [];
    for (const r of rects) pts.push({ x: r.t0, y: r.y0 }, { x: r.t1, y: r.y0 }, { x: r.t1, y: r.y1 }, { x: r.t0, y: r.y1 });
    for (const poly of polys) for (const ring of [poly.outer, ...poly.holes]) pts.push(...ring);
    this.capPoints = pts;
    if (!rects.length && !polys.length) return null;
    const off = 0.25;
    const pos: number[] = [];
    const P = (t: number, y: number): void => {
      pos.push(sec.a.x + u.x * t + dir.x * off, y, sec.a.y + u.y * t + dir.y * off);
    };
    for (const r of rects) {
      P(r.t0, r.y0);
      P(r.t1, r.y0);
      P(r.t1, r.y1);
      P(r.t0, r.y0);
      P(r.t1, r.y1);
      P(r.t0, r.y1);
    }
    for (const poly of polys) {
      const outer = poly.outer.map((p) => new THREE.Vector2(p.x, p.y));
      const holes = poly.holes.map((h) => h.map((p) => new THREE.Vector2(p.x, p.y)));
      const all = [...outer, ...holes.flat()];
      try {
        for (const f of THREE.ShapeUtils.triangulateShape(outer, holes)) for (const k of f) P(all[k].x, all[k].y);
      } catch {
        // a degenerate outline: leave it to the back-face fill
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    g.computeBoundingSphere();
    const mesh = new THREE.Mesh(g, this.capMat);
    mesh.name = 'section-caps';
    mesh.renderOrder = 1;
    return mesh;
  }

  /**
   * Exact cut faces of the built roof planes, foundations, stairs and other
   * structure on a section plane, sliced from their meshes (the back-face
   * fill cannot fill a solid that also runs past a back clip).
   */
  private sliceStructure(plane: SlicePlane): SlicePolygon[] {
    const v = this.v;
    v.ensureBuilt();
    v.root.updateMatrixWorld(true);
    const out: SlicePolygon[] = [];
    const n = new THREE.Vector3(...plane.normal);
    const o = new THREE.Vector3(...plane.origin);
    const box = new THREE.Box3();
    const p = new THREE.Vector3();
    v.root.traverse((obj) => {
      const mesh = obj as THREE.Mesh;
      if (!mesh.isMesh || (mesh as unknown as THREE.InstancedMesh).isInstancedMesh) return;
      const meta = mesh.userData as MeshMeta;
      if (!SLICE_LAYERS.has(meta.layer)) return;
      for (let q: THREE.Object3D | null = mesh; q; q = q.parent) if (!q.visible) return;
      const geo = mesh.geometry;
      const posAttr = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
      if (!posAttr || posAttr.count > 200000) return;
      if (!geo.boundingBox) geo.computeBoundingBox();
      if (!geo.boundingBox) return;
      box.copy(geo.boundingBox).applyMatrix4(mesh.matrixWorld);
      // Only meshes the plane passes through.
      let pos = false;
      let neg = false;
      for (const x of [box.min.x, box.max.x])
        for (const y of [box.min.y, box.max.y])
          for (const z of [box.min.z, box.max.z]) {
            const s = p.set(x, y, z).sub(o).dot(n);
            if (s > 0) pos = true;
            else neg = true;
          }
      if (!pos || !neg) return;
      const index = geo.getIndex();
      const count = index ? index.count : posAttr.count;
      const tris = new Float32Array(count * 3);
      for (let i = 0; i < count; i++) {
        p.fromBufferAttribute(posAttr, index ? index.getX(i) : i).applyMatrix4(mesh.matrixWorld);
        tris[i * 3] = p.x;
        tris[i * 3 + 1] = p.y;
        tris[i * 3 + 2] = p.z;
      }
      try {
        out.push(...sliceMesh(tris, plane));
      } catch (err) {
        console.error('Section cut failed', err);
      }
    });
    return out;
  }

  /** Ceiling platforms of a floor's rooms with flat ceilings (finish, plus joists under an attic). */
  private ceilingPlatforms(level: Level): CapSlab[] {
    const app = this.app;
    const joist = joistDepth(app.store.data.settings.ceilingJoistSize);
    const out: CapSlab[] = [];
    // Stairwells in the floor above and rooms above open to this floor cut the ceiling (as the ceilings builder does).
    const above = app.store.levelAbove(level.id);
    const holes = above ? [...this.floorHoles(above), ...app.store.rooms(above.id).filter((r) => roomKind(r) === 'open-below').map((r) => r.center)] : [];
    for (const r of app.store.rooms(level.id)) {
      let c: ReturnType<typeof resolveCeiling>;
      try {
        c = resolveCeiling(app, r);
      } catch {
        continue;
      }
      // Sloped (vaulted, cathedral) ceilings are not flat platforms; rooms without a ceiling have none.
      if (c.type !== 'flat' && c.type !== 'tray' && c.type !== 'coffered') continue;
      out.push({ ...ceilingPlatform(r.center, level.elevation + c.base, c.floorAbove, joist), holes });
    }
    return out;
  }

  /** The holes registered in a level's floor (stairwells, deck platforms...). */
  private floorHoles(level: Level): Vec2[][] {
    const out: Vec2[][] = [];
    for (const s of floorHoleSources.all()) {
      try {
        out.push(...s.holes(this.app, level));
      } catch (err) {
        console.error(`Floor holes "${s.id}" failed`, err);
      }
    }
    return out;
  }

  /** The earth below grade, as a face just behind the section cut, with openings for basements. */
  private buildEarth(e: EarthSpec): THREE.Group {
    const { u } = lineFrame(e.a, e.b);
    const dir = sectionDirection(e.a, e.b, e.look);
    const span = 40000;
    const top = e.grade;
    const bottom = e.grade - 3000;
    const off = 0.4;
    const holes = mergeIntervals(e.holes.map(([t0, t1]) => [Math.max(-span + 1, t0), Math.min(span - 1, t1)] as [number, number])).map(([t0, t1]) => {
      const yb = Math.min(...e.holes.filter((h) => h[0] < t1 && h[1] > t0).map((h) => h[2]));
      return [t0, t1, Math.max(bottom + 1, Math.min(top - 0.5, yb))] as [number, number, number];
    });
    const pts: THREE.Vector2[] = [new THREE.Vector2(-span, top)];
    for (const [t0, t1, yb] of holes) {
      pts.push(new THREE.Vector2(t0, top), new THREE.Vector2(t0, yb), new THREE.Vector2(t1, yb), new THREE.Vector2(t1, top));
    }
    pts.push(new THREE.Vector2(span, top), new THREE.Vector2(span, bottom), new THREE.Vector2(-span, bottom));
    const toWorld = (geo: THREE.BufferGeometry): void => {
      const pos = geo.getAttribute('position') as THREE.BufferAttribute;
      for (let i = 0; i < pos.count; i++) {
        const t = pos.getX(i);
        const y = pos.getY(i);
        pos.setXYZ(i, e.a.x + u.x * t + dir.x * off, y, e.a.y + u.y * t + dir.y * off);
      }
      pos.needsUpdate = true;
      geo.computeBoundingSphere();
      geo.computeBoundingBox();
    };
    const group = new THREE.Group();
    group.name = 'section-earth';
    if (!this.earthMaterials.length) {
      this.earthMaterials = [
        new THREE.MeshBasicMaterial({ map: earthTexture(), side: THREE.DoubleSide, fog: false, toneMapped: false }),
        new THREE.MeshBasicMaterial({ color: '#4a4036', side: THREE.DoubleSide, fog: false, toneMapped: false }),
      ];
    }
    const face = new THREE.ShapeGeometry(new THREE.Shape(pts));
    toWorld(face);
    const mesh = new THREE.Mesh(face, this.earthMaterials[0]);
    mesh.renderOrder = -1;
    group.add(mesh);
    // A ground line along grade, broken where the building stands.
    const line: number[] = [];
    let t = -span;
    const quad = (t0: number, t1: number): void => {
      if (t1 - t0 < 0.5) return;
      const y0 = top - 1.5;
      const y1 = top + 0.25;
      line.push(t0, y0, 0, t1, y0, 0, t1, y1, 0, t0, y0, 0, t1, y1, 0, t0, y1, 0);
    };
    for (const [t0, t1] of holes) {
      quad(t, t0);
      t = t1;
    }
    quad(t, span);
    if (line.length) {
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', new THREE.Float32BufferAttribute(line, 3));
      toWorld(g);
      const m = new THREE.Mesh(g, this.earthMaterials[1]);
      m.renderOrder = -1;
      // Just in front of the earth face.
      m.position.set(-dir.x * 0.1, 0, -dir.y * 0.1);
      group.add(m);
    }
    return group;
  }

  // ---------------------------------------------------------------- bounds

  /** World bounds of the model (house only), building the 3D model if needed. */
  modelBounds(): THREE.Box3 {
    const v = this.v;
    v.ensureBuilt();
    if (!v.bounds.isEmpty()) return v.bounds.clone();
    const d = this.app.store.data;
    const box = new THREE.Box3();
    for (const w of d.walls) {
      const y0 = this.app.store.elevation(w.levelId);
      box.expandByPoint(new THREE.Vector3(w.a.x, y0, w.a.y));
      box.expandByPoint(new THREE.Vector3(w.b.x, y0 + w.height, w.b.y));
    }
    if (box.isEmpty()) box.set(new THREE.Vector3(-120, 0, -120), new THREE.Vector3(120, 96, 120));
    return box;
  }

  aspect(): number {
    const el = this.v.renderer.domElement;
    const w = el.clientWidth;
    const h = el.clientHeight;
    return w > 0 && h > 0 ? w / h : 1.6;
  }

  // ---------------------------------------------------------------- specs

  /** The colour a backdrop setting gives (null: the generated sky / time-of-day background). */
  backdropColor(look: ViewLook, fallback: Backdrop): string | null {
    const mode = look.backdrop ?? fallback;
    if (mode === 'custom' && look.backdropColor) return look.backdropColor;
    if (mode === 'sky') return null;
    // Use Plan/Detail Background (Preferences › Colors) [M p.1193].
    return viewColors(this.app.prefs).planBackground;
  }

  /** Lighting and backdrop of a view (Show Shadows, Use Sunlight, Backdrop). */
  private withLook(spec: SceneSpec, look: ViewLook, backdrop: Backdrop, shadows: boolean): SceneSpec {
    return {
      ...spec,
      sunShadows: look.shadows ?? shadows,
      sunlight: look.sunlight !== false,
      background: this.backdropColor(look, backdrop),
      hideFacing: !!look.hideFacing,
    };
  }

  // ---------------------------------------------------------------- Hide Camera-Facing Exterior Walls

  /** Walls hidden for facing the camera, and where the camera was when they were found. */
  private facing = new Set<string>();
  private facingKey = '';
  /** The facing walls are hidden in what is being rendered. */
  private facingActive = false;

  /**
   * Is the view's own Hide Camera-Facing Exterior Walls on (CAMERA panel ›
   * Options)? The 3D › Camera View Options toggle for every view belongs to
   * the rendering settings.
   */
  hideFacingOn(): boolean {
    return !!this.active && !!this.spec.hideFacing;
  }

  /** The exterior walls facing a camera at this position (none from inside the building). */
  private facingFrom(pos: THREE.Vector3): Set<string> {
    const store = this.app.store;
    const eye = { x: pos.x, y: pos.z };
    const out = new Set<string>();
    for (const level of store.data.levels) {
      const walls = store.wallsOn(level.id);
      const top = level.elevation + Math.max(96, ...walls.map((w) => w.height));
      // From inside the building nothing is hidden [M p.1205: only when the camera is outside].
      if (pos.y >= level.elevation - 1 && pos.y <= top && store.rooms(level.id).some((r) => pointInPolygon(eye, r.center))) return new Set();
    }
    for (const level of store.data.levels) for (const id of facingExteriorWalls(store, level.id, eye)) out.add(id);
    return out;
  }

  /** Re-find the facing walls when the camera moved (or `force`); re-apply visibility if they changed. */
  private updateFacing(force = false): void {
    const on = this.hideFacingOn();
    if (!on) {
      if (this.facingActive || this.facing.size) {
        this.facingActive = false;
        this.facing = new Set();
        this.facingKey = '';
        this.v.applyVisibility();
      }
      return;
    }
    this.facingActive = true;
    const p = this.v.camera.position;
    const key = `${Math.round(p.x / 3)},${Math.round(p.y / 3)},${Math.round(p.z / 3)}|${this.app.store.revision}`;
    if (!force && key === this.facingKey) return;
    this.facingKey = key;
    const next = this.facingFrom(p);
    const same = next.size === this.facing.size && [...next].every((id) => this.facing.has(id));
    if (same && !force) return;
    this.facing = next;
    this.v.applyVisibility();
  }

  /** Scene spec for a section/elevation/wall elevation. */
  sectionSpec(sec: SectionData, kind: CameraView, look: ViewLook = {}): SceneSpec {
    const clips = sectionPlanes(sec);
    const b = this.modelBounds();
    const corners: { x: number; y: number; z: number }[] = [];
    for (const x of [b.min.x, b.max.x]) for (const y of [b.min.y, b.max.y]) for (const z of [b.min.z, b.max.z]) corners.push({ x, y, z });
    const front = clips.slice(0, 1);
    const kept = corners.filter((p) => keptByPlanes(front, p)).length;
    const cuts = kind === 'wall-elevation' || (kept > 0 && kept < corners.length);
    const poche = look.poche !== false;
    // Drafting views: the plan background, daytime light whatever the sun's time [M p.1193].
    const drafting = { daylight: true };
    if (kind === 'wall-elevation') {
      const base: SceneSpec = { clips, poche, earth: null, showCeilings: true, allLevels: true, hideAboveY: null, sunShadows: false, indoorFill: 0.8, ...drafting };
      return this.withLook(base, look, 'plan', false);
    }
    const app = this.app;
    const grade = gradeOf(app.store.data.settings);
    const holes: [number, number, number][] = [];
    for (const level of app.store.data.levels) {
      if (level.elevation >= grade - 12) continue;
      for (const poly of app.store.footprints(level.id)) {
        for (const [t0, t1] of lineIntervals(sec.a, sec.b, poly)) holes.push([t0, t1, level.elevation - level.floorThickness - 1]);
      }
    }
    const base: SceneSpec = {
      clips,
      poche: cuts && poche,
      earth: { a: sec.a, b: sec.b, look: sec.look, grade, holes },
      caps: cuts && poche ? { a: sec.a, b: sec.b, look: sec.look } : null,
      showCeilings: true,
      allLevels: true,
      hideAboveY: null,
      sunShadows: !cuts,
      indoorFill: cuts ? 0.6 : 0,
      ...drafting,
    };
    return this.withLook(base, look, 'plan', !cuts);
  }

  floorSpec(levelId: string, lower: boolean, look: ViewLook = {}): SceneSpec {
    const level = this.app.store.level(levelId) ?? this.app.level();
    const cutY = level.elevation + level.height - 0.25;
    const clips: PlaneLike[] = [{ normal: { x: 0, y: -1, z: 0 }, constant: cutY }];
    if (!lower) clips.push({ normal: { x: 0, y: 1, z: 0 }, constant: -(level.elevation - level.floorThickness - 0.5) });
    const base: SceneSpec = {
      clips,
      poche: look.poche !== false,
      earth: null,
      showCeilings: false,
      allLevels: false,
      hideAboveY: cutY - 0.75,
      // Chief: the current floor with its ceiling removed, nothing over it — not even the eaves of its roof.
      hideLayersFrom: { layers: ROOF_LAYERS, levelId: level.id },
      sunShadows: true,
      indoorFill: 0.35,
    };
    return this.withLook(base, look, 'sky', true);
  }

  /** Is a plan point inside a room on a level? */
  private insideRoom(levelId: string | undefined, p: Vec2): boolean {
    if (!levelId) return false;
    return this.app.store.rooms(levelId).some((r) => pointInPolygon(p, r.center));
  }

  /** Scene spec for any saved camera. */
  specFor(cam: SavedCamera): SceneSpec {
    const view = viewOf(cam);
    switch (view) {
      case 'camera': {
        const inside = this.insideRoom(cam.levelId, { x: cam.position.x, y: cam.position.z });
        return this.withLook({ ...NO_SPEC, showCeilings: true, indoorFill: inside ? 0.9 : 0 }, cam, 'sky', true);
      }
      case 'floor-overview':
        return this.floorSpec(cam.levelId ?? this.app.levelId, cam.showLowerFloors !== false, cam);
      case 'section':
      case 'elevation':
      case 'wall-elevation':
        return cam.section ? this.sectionSpec(cam.section, view, cam) : NO_SPEC;
      default:
        return this.withLook({ ...NO_SPEC }, cam, 'sky', true);
    }
  }

  /** The look of a view a tool makes, from its Camera Tools defaults. */
  defaultLook(kind: CameraView, ortho: boolean, backClipped = false): ViewLook {
    const d = cameraDefaults(this.app.store.data);
    switch (kind) {
      case 'camera':
        return { shadows: d.cameraShadows };
      case 'floor-overview':
        return ortho ? { poche: d.orthoFloorPoche, shadows: d.orthoShadows } : { poche: d.floorPoche };
      case 'ortho-overview':
      case 'isometric':
        return { shadows: d.orthoShadows };
      case 'section':
      case 'elevation':
        return { poche: backClipped ? d.backClippedPoche : d.sectionPoche, backdrop: d.sectionBackdrop, backdropColor: d.sectionBackdropColor };
      case 'wall-elevation':
        return { poche: d.wallPoche, backdrop: d.wallBackdrop, backdropColor: d.wallBackdropColor };
      default:
        return {};
    }
  }

  // ---------------------------------------------------------------- framing

  /** Orthographic placement of a section view fitted to the model. */
  sectionFrame(sec: SectionData, kind: CameraView, aspect: number): { position: THREE.Vector3; target: THREE.Vector3; height: number } {
    const { u, length } = lineFrame(sec.a, sec.b);
    const dir = sectionDirection(sec.a, sec.b, sec.look);
    const b = this.modelBounds();
    let t0 = Infinity;
    let t1 = -Infinity;
    for (const x of [b.min.x, b.max.x])
      for (const z of [b.min.z, b.max.z]) {
        const t = (x - sec.a.x) * u.x + (z - sec.a.y) * u.y;
        t0 = Math.min(t0, t);
        t1 = Math.max(t1, t);
      }
    if (sec.clipSides || kind === 'wall-elevation') {
      t0 = 0;
      t1 = length;
    }
    const grade = gradeOf(this.app.store.data.settings);
    let y0 = Math.min(b.min.y, grade - 30);
    let y1 = b.max.y;
    if (sec.clipY) [y0, y1] = sec.clipY;
    const pad = kind === 'wall-elevation' ? 1.08 : 1.12;
    const W = Math.max(t1 - t0, 24);
    const H = Math.max(y1 - y0, 24);
    const height = Math.max(H, W / Math.max(aspect, 0.1)) * pad;
    const tc = (t0 + t1) / 2;
    // Spare height goes mostly above the model (sky), less below grade (earth).
    const yc = sec.clipY ? (y0 + y1) / 2 : y0 - (height - H) * 0.3 + height / 2;
    const base = { x: sec.a.x + u.x * tc, y: sec.a.y + u.y * tc };
    return {
      position: new THREE.Vector3(base.x - dir.x * 24, yc, base.y - dir.y * 24),
      target: new THREE.Vector3(base.x + dir.x * 100, yc, base.y + dir.y * 100),
      height,
    };
  }

  /** The line of an exterior elevation, 10' out from the model on one side. */
  elevationLine(side: ElevationSide): SectionData {
    const b = this.modelBounds();
    const m = 120;
    const x0 = b.min.x - 24;
    const x1 = b.max.x + 24;
    const z0 = b.min.z - 24;
    const z1 = b.max.z + 24;
    let a: Vec2;
    let bb: Vec2;
    switch (side) {
      case 'front':
        a = { x: x0, y: b.max.z + m };
        bb = { x: x1, y: b.max.z + m };
        break;
      case 'back':
        a = { x: x1, y: b.min.z - m };
        bb = { x: x0, y: b.min.z - m };
        break;
      case 'left':
        a = { x: b.min.x - m, y: z0 };
        bb = { x: b.min.x - m, y: z1 };
        break;
      default:
        a = { x: b.max.x + m, y: z1 };
        bb = { x: b.max.x + m, y: z0 };
    }
    const center = { x: (b.min.x + b.max.x) / 2, y: (b.min.z + b.max.z) / 2 };
    const r = (p: Vec2): Vec2 => ({ x: Math.round(p.x), y: Math.round(p.y) });
    const A = r(a);
    const B = r(bb);
    return { a: A, b: B, look: chooseLookSide(A, B, center) };
  }

  // ---------------------------------------------------------------- entering views

  /** Make the 3D view visible (opening a view from the plan or a menu). */
  private show3d(): void {
    const app = this.app;
    if (app.layout !== 'split' && app.layout !== '3d') app.setLayout('3d');
  }

  /** Remember the camera settings a view changes (once per view session). */
  private begin(): void {
    const v = this.v;
    if (!this.saved) {
      this.saved = {
        fov: v.perspCamera.fov,
        near: v.perspCamera.near,
        maxPolar: Math.PI / 2 - 0.03,
        minDist: v.orbit.minDistance,
        maxDist: v.orbit.maxDistance,
        enabled: v.orbit.enabled,
      };
    }
    v.orbit.enabled = true;
  }

  private restoreCameraSettings(): void {
    const v = this.v;
    const s = this.saved;
    if (!s) return;
    v.perspCamera.fov = s.fov;
    v.perspCamera.near = s.near;
    v.perspCamera.updateProjectionMatrix();
    v.orbit.maxPolarAngle = s.maxPolar;
    v.orbit.minDistance = s.minDist;
    v.orbit.maxDistance = s.maxDist;
    // Walking turns the orbit controls off itself; leave them off.
    if (v.mode !== 'walk') v.orbit.enabled = s.enabled;
    v.orbit.enableRotate = true;
    this.saved = null;
  }

  private setActive(view: ActiveView): void {
    this.active = view;
    this.applySpec(view.spec);
    // Keep core from re-framing the camera when the pane changes size.
    this.settingUp = true;
    try {
      this.v.orbit.dispatchEvent({ type: 'start' });
      this.v.orbit.dispatchEvent({ type: 'end' });
    } finally {
      this.settingUp = false;
    }
    view.fitAspect = this.aspect();
    this.markerKey = '';
    this.emit();
  }

  /**
   * Drop the orbit controls' leftover damping (the glide after a drag): it
   * would otherwise turn or pan the next view set up before it dies away,
   * e.g. a cross section opened just after orbiting a camera view.
   */
  private stopOrbitMomentum(): void {
    const o = this.v.orbit as unknown as { _sphericalDelta?: THREE.Spherical; _panOffset?: THREE.Vector3; _scale?: number };
    o._sphericalDelta?.set(0, 0, 0);
    o._panOffset?.set(0, 0, 0);
    if (typeof o._scale === 'number') o._scale = 1;
  }

  /** Look through a perspective camera (position, target, vertical FOV). */
  private setPerspectiveCamera(position: THREE.Vector3, target: THREE.Vector3, fov: number, near = DEFAULT_NEAR): void {
    const v = this.v;
    this.stopOrbitMomentum();
    if (v.orthoCamera) {
      this.internal += 1;
      try {
        v.setPerspective();
      } finally {
        this.internal -= 1;
      }
    }
    const pc = v.perspCamera;
    pc.fov = Math.max(5, Math.min(140, fov));
    // Clip Surfaces Within.
    pc.near = clipNear(near);
    pc.updateProjectionMatrix();
    pc.position.copy(position);
    v.orbit.target.copy(target);
    pc.up.set(0, 1, 0);
    pc.lookAt(target);
    v.orbit.minDistance = 1;
    v.orbit.maxDistance = 200000;
    v.orbit.maxPolarAngle = Math.PI - 0.02;
    v.orbit.update();
  }

  private setOrthoCamera(position: THREE.Vector3, target: THREE.Vector3, height: number, rotate: boolean): void {
    const v = this.v;
    this.stopOrbitMomentum();
    v.setOrthographic({ position, target, height });
    v.orbit.enableRotate = rotate;
    v.orbit.minDistance = 1;
    v.orbit.maxDistance = 200000;
    if (rotate) v.orbit.maxPolarAngle = Math.PI / 2 - 0.02;
    v.orbit.update();
  }

  private frameSection(sec: SectionData, view: CameraView): void {
    const f = this.sectionFrame(sec, view, this.aspect());
    this.setOrthoCamera(f.position, f.target, f.height, false);
  }

  private frameOrthoOverview(): void {
    const b = this.modelBounds();
    const c = b.getCenter(new THREE.Vector3());
    const size = b.getSize(new THREE.Vector3()).length();
    const height = fitOrthoHeight(b.min, b.max, FRONT_DIR.clone().negate(), { x: 0, y: 1, z: 0 }, this.aspect(), 1.08);
    this.setOrthoCamera(c.clone().addScaledVector(FRONT_DIR, size + 600), c, height, true);
  }

  private frameIsometric(q: number): void {
    const b = this.modelBounds();
    const c = b.getCenter(new THREE.Vector3());
    const size = b.getSize(new THREE.Vector3()).length();
    const [sx, sz] = ISO_DIRS[q];
    const dir = new THREE.Vector3(sx, 1, sz).normalize();
    const height = fitOrthoHeight(b.min, b.max, dir.clone().negate(), { x: 0, y: 1, z: 0 }, this.aspect(), 1.08);
    this.setOrthoCamera(c.clone().addScaledVector(dir, size + 600), c, height, false);
  }

  private frameFloor(level: Level, ortho = false): void {
    const box = this.levelBounds(level);
    if (ortho) {
      const c = box.getCenter(new THREE.Vector3());
      const size = box.getSize(new THREE.Vector3()).length();
      const height = fitOrthoHeight(box.min, box.max, FLOOR_DIR.clone().negate(), { x: 0, y: 1, z: 0 }, this.aspect(), 1.08);
      this.setOrthoCamera(c.clone().addScaledVector(FLOOR_DIR, size + 600), c, height, true);
      return;
    }
    const sphere = box.getBoundingSphere(new THREE.Sphere());
    const fov = cameraDefaults(this.app.store.data).floorFov;
    const vFov = THREE.MathUtils.degToRad(fov);
    const hFov = 2 * Math.atan(Math.tan(vFov / 2) * this.aspect());
    const dist = (Math.max(sphere.radius, 120) / Math.sin(Math.min(vFov, hFov) / 2)) * 0.98;
    this.setPerspectiveCamera(sphere.center.clone().addScaledVector(FLOOR_DIR, dist), sphere.center, fov);
  }

  /** Open a saved camera in the 3D view. */
  open(id: string): void {
    const cam = findCamera(this.app.store.data, id);
    if (!cam) return;
    this.show3d();
    const view = viewOf(cam);
    this.leaveForNewView();
    this.begin();
    const pos = new THREE.Vector3(cam.position.x, cam.position.y, cam.position.z);
    const tgt = new THREE.Vector3(cam.target.x, cam.target.y, cam.target.z);
    const base: ActiveView = { kind: view, camId: cam.id, title: cam.name, ortho: cam.kind === 'orthographic', spec: NO_SPEC };
    if (cam.levelId && (view === 'camera' || view === 'floor-overview' || view === 'wall-elevation') && cam.levelId !== this.app.levelId) {
      this.app.setLevel(cam.levelId);
    }
    if (view === 'floor-overview') {
      base.levelId = cam.levelId ?? this.app.levelId;
      base.showLowerFloors = cam.showLowerFloors !== false;
    }
    if (cam.kind === 'orthographic') {
      if (cam.section && (view === 'section' || view === 'elevation' || view === 'wall-elevation')) {
        const sec = cam.section;
        base.section = sec;
        base.auto = cam.auto;
        if (cam.fit !== false) {
          this.frameSection(sec, view);
          base.refit = () => this.frameSection(sec, view);
        } else this.setOrthoCamera(pos, tgt, Math.max(cam.fov, 12), false);
      } else {
        this.setOrthoCamera(pos, tgt, Math.max(cam.fov, 12), view === 'ortho-overview' || view === 'floor-overview');
        base.iso = cam.iso;
      }
    } else {
      this.setPerspectiveCamera(pos, tgt, cam.fov, cam.clipWithin);
      if (view === 'camera') base.levelId = cam.levelId;
    }
    base.spec = this.specFor(cam);
    this.bumpFrom = null;
    this.setActive(base);
  }

  /** Open an unsaved section view (used while editing). */
  openSection(sec: SectionData, kind: CameraView, title: string, look?: ViewLook): void {
    this.show3d();
    this.leaveForNewView();
    this.begin();
    this.frameSection(sec, kind);
    const l = look ?? this.defaultLook(kind, true, !!sec.backClip);
    this.setActive({ kind, camId: null, title, ortho: true, spec: this.sectionSpec(sec, kind, l), look: l, section: sec, refit: () => this.frameSection(sec, kind) });
  }

  /** If another view is showing, drop its scene state (but keep the camera). */
  private leaveForNewView(): void {
    if (!this.active) return;
    if (this.active.kind === 'vr') return;
    this.active = null;
    this.clearSpec();
  }

  /** Perspective Overview: the normal orbit view of the whole model. */
  perspectiveOverview(): void {
    this.show3d();
    if (this.active) this.exit({ frame: true });
    else if (this.v.orthoCamera) this.v.setPerspective();
    else this.v.frameHouse();
  }

  orthoOverview(): void {
    this.show3d();
    this.leaveForNewView();
    this.begin();
    this.frameOrthoOverview();
    const look = this.defaultLook('ortho-overview', true);
    this.setActive({
      kind: 'ortho-overview',
      camId: null,
      title: 'Orthographic Overview',
      ortho: true,
      spec: this.withLook({ ...NO_SPEC }, look, 'sky', true),
      look,
      refit: () => this.frameOrthoOverview(),
    });
  }

  isometric(q = 0): void {
    this.show3d();
    this.leaveForNewView();
    this.begin();
    const k = ((q % 4) + 4) % 4;
    this.frameIsometric(k);
    const corner = ['Front Left', 'Front Right', 'Back Right', 'Back Left'][k];
    const look = this.defaultLook('isometric', true);
    this.setActive({
      kind: 'isometric',
      camId: null,
      title: `Isometric — ${corner}`,
      ortho: true,
      spec: this.withLook({ ...NO_SPEC }, look, 'sky', true),
      look,
      iso: k,
      refit: () => this.frameIsometric(k),
    });
  }

  /**
   * Floor Overview (perspective, or orthographic with `ortho`): the current
   * floor with its ceilings, the roof and the floors above removed.
   */
  floorOverview(lower?: boolean, ortho = false): void {
    this.show3d();
    this.leaveForNewView();
    this.begin();
    const level = this.app.level();
    const d = cameraDefaults(this.app.store.data);
    const show = lower ?? (ortho ? d.orthoFloorLower : d.floorLower);
    this.frameFloor(level, ortho);
    const look = this.defaultLook('floor-overview', ortho);
    this.setActive({
      kind: 'floor-overview',
      camId: null,
      title: `Floor Overview — ${level.name}`,
      ortho,
      spec: this.floorSpec(level.id, show, look),
      look,
      levelId: level.id,
      showLowerFloors: show,
      refit: () => this.frameFloor(this.app.level(), ortho),
    });
  }

  private levelBounds(level: Level): THREE.Box3 {
    const box = new THREE.Box3();
    const store = this.app.store;
    for (const w of store.wallsOn(level.id)) {
      box.expandByPoint(new THREE.Vector3(w.a.x, level.elevation - level.floorThickness, w.a.y));
      box.expandByPoint(new THREE.Vector3(w.b.x, level.elevation + level.height, w.b.y));
    }
    for (const o of store.objectsOn(level.id)) box.expandByPoint(new THREE.Vector3(o.x, level.elevation, o.y));
    if (box.isEmpty()) return this.modelBounds();
    return box;
  }

  /** Toggle the floors below in the active Floor Overview. */
  setShowLowerFloors(on: boolean): void {
    const a = this.active;
    if (!a || a.kind !== 'floor-overview') return;
    a.showLowerFloors = on;
    const cam = a.camId ? findCamera(this.app.store.data, a.camId) : undefined;
    a.spec = this.floorSpec(a.levelId ?? this.app.levelId, on, cam ?? a.look ?? {});
    if (a.camId) {
      const id = a.camId;
      this.app.store.commit((d) => {
        const c = findCamera(d, id);
        if (c) {
          if (on) delete c.showLowerFloors;
          else c.showLowerFloors = false;
        }
      });
    }
    this.applySpec(a.spec);
    this.emit();
  }

  /** Re-derive the active view's scene spec (the model, the cut line or the floor changed). */
  private refreshSpec(): void {
    const a = this.active;
    if (!a) return;
    const cam = a.camId ? findCamera(this.app.store.data, a.camId) : undefined;
    const look: ViewLook = cam ?? a.look ?? {};
    if (a.kind === 'floor-overview') {
      a.spec = this.floorSpec(a.levelId ?? this.app.levelId, a.showLowerFloors !== false, look);
    } else if (a.section && (a.kind === 'section' || a.kind === 'elevation' || a.kind === 'wall-elevation')) {
      if (cam?.section && JSON.stringify(cam.section) !== JSON.stringify(a.section)) {
        // The cut line was edited in the plan: follow it.
        const sec = cam.section;
        a.section = sec;
        const kind = a.kind;
        if (cam.fit !== false) {
          this.frameSection(sec, kind);
          a.refit = () => this.frameSection(sec, kind);
        }
      }
      a.spec = this.sectionSpec(a.section, a.kind, look);
    } else if (a.kind === 'camera' && cam) {
      a.spec = this.specFor(cam);
      // Clip Surfaces Within follows the saved camera (an edit, undo or redo).
      const pc = this.v.perspCamera;
      const near = clipNear(cam.clipWithin);
      if (!this.v.orthoCamera && Math.abs(pc.near - near) > 1e-6) {
        pc.near = near;
        pc.updateProjectionMatrix();
      }
    } else if (a.kind === 'ortho-overview' || a.kind === 'isometric' || a.kind === 'overview') {
      a.spec = this.withLook({ ...NO_SPEC }, look, 'sky', true);
    } else return;
    this.applySpec(a.spec);
  }

  /** Re-apply the active view's settings after its saved camera (or unsaved look) was edited. */
  refresh(): void {
    this.refreshSpec();
    this.emit();
  }

  /** The initial lighting and backdrop a tool gives a new saved camera (its Camera Tools defaults). */
  initialLook(kind: CameraView, ortho: boolean, backClipped = false): ViewLook {
    const l = this.defaultLook(kind, ortho, backClipped);
    if (l.backdrop !== 'custom') delete l.backdropColor;
    return l;
  }

  /** Open an exterior elevation of one side, creating (or updating) its saved camera. */
  elevation(side: ElevationSide): string | null {
    const app = this.app;
    if (!app.store.data.walls.length) {
      app.ui.toast('Draw some walls first — elevations show the outside of the building.', 'error');
      return null;
    }
    const line = this.elevationLine(side);
    const existing = (app.store.data.cameras ?? []).find((c) => c.auto === side && viewOf(c) === 'elevation');
    let id = existing?.id ?? null;
    const frame = this.sectionFrame(line, 'elevation', this.aspect());
    const same = existing?.section && Math.abs(existing.section.a.x - line.a.x) < 1 && Math.abs(existing.section.a.y - line.a.y) < 1 && Math.abs(existing.section.b.x - line.b.x) < 1 && Math.abs(existing.section.b.y - line.b.y) < 1;
    if (!existing || !same) {
      const labels = { front: 'F', back: 'B', left: 'L', right: 'R' } as const;
      app.store.commit((d) => {
        d.cameras ??= [];
        let c = existing ? findCamera(d, existing.id) : undefined;
        if (!c) {
          c = {
            id: newCameraId(),
            name: `${sideName(side)} Elevation`,
            kind: 'orthographic',
            position: { x: 0, y: 0, z: 0 },
            target: { x: 0, y: 0, z: 1 },
            fov: frame.height,
            view: 'elevation',
            auto: side,
            label: labels[side],
            fit: true,
            ...this.initialLook('elevation', true),
          };
          d.cameras.push(c);
        }
        c.section = line;
        c.clip = sectionClip(line);
        c.position = { x: frame.position.x, y: frame.position.y, z: frame.position.z };
        c.target = { x: frame.target.x, y: frame.target.y, z: frame.target.z };
        c.fov = frame.height;
        c.fit = true;
        id = c.id;
      });
    }
    if (id) this.open(id);
    return id;
  }

  /** Exit the active view and return to the normal (framed) 3D orbit view. */
  exit(opts: { frame?: boolean } = {}): void {
    const a = this.active;
    if (!a) return;
    this.active = null;
    this.clearSpec();
    const v = this.v;
    const wasOrtho = !!v.orthoCamera;
    this.restoreCameraSettings();
    if (!v.look.isLocked && v.mode !== 'walk') this.app.editor.cameraMarker = null;
    this.app.editor.requestDraw();
    if (opts.frame !== false) {
      this.internal += 1;
      try {
        if (wasOrtho) v.setPerspective();
        else v.frameHouse();
      } finally {
        this.internal -= 1;
      }
    }
    this.emit();
  }

  /** Begin a scripted camera (walkthrough playback, turntable, VR): perspective, orbit off. */
  beginScripted(kind: 'playback' | 'vr', title: string, spec: Partial<SceneSpec> = {}, pathId: string | null = null): void {
    this.show3d();
    this.leaveForNewView();
    this.begin();
    const v = this.v;
    if (v.orthoCamera) {
      this.internal += 1;
      try {
        v.setPerspective();
      } finally {
        this.internal -= 1;
      }
    }
    v.orbit.enabled = false;
    v.orbit.minDistance = 1;
    v.orbit.maxDistance = 200000;
    v.orbit.maxPolarAngle = Math.PI - 0.02;
    v.perspCamera.near = DEFAULT_NEAR;
    v.perspCamera.updateProjectionMatrix();
    this.setActive({ kind, camId: null, title, ortho: false, spec: { ...NO_SPEC, ...spec }, pathId });
  }

  // ---------------------------------------------------------------- per frame

  private tick(): void {
    const a = this.active;
    const v = this.v;
    this.updateFacing();
    if (!a) return;
    if (a.kind !== 'vr') {
      // Someone else took over the 3D camera (walk-through, another tool): let go.
      if (v.mode === 'walk' || a.ortho !== !!v.orthoCamera) {
        this.exit({ frame: false });
        return;
      }
    }
    if (a.refit && a.fitAspect !== undefined && Math.abs(this.aspect() - a.fitAspect) > 0.01) {
      // The 3D pane changed shape (split <-> 3D): fit the view again.
      a.fitAspect = this.aspect();
      try {
        a.refit();
      } catch (err) {
        console.error(err);
        a.refit = null;
      }
    }
    if (a.kind === 'floor-overview' && a.levelId !== this.app.levelId && !a.camId) {
      // Floor Overviews follow the current floor (Floor Up / Floor Down).
      a.levelId = this.app.levelId;
      a.title = `Floor Overview — ${this.app.level().name}`;
      a.spec = this.floorSpec(a.levelId, a.showLowerFloors !== false, a.look ?? {});
      this.applySpec(a.spec);
      this.emit();
    }
    if (a.kind === 'camera') {
      this.followFloor(a);
      this.bump();
    }
    if (a.kind === 'camera' || a.kind === 'playback') this.updateMarker();
  }

  /** Is this view's tab the one in front (not the plan or another view)? */
  private inFront(a: ActiveView): boolean {
    const tab = this.app.views?.active;
    return !!tab && !!a.camId && tab.camId === a.camId;
  }

  /**
   * Up One Floor / Down One Floor in a Full Camera tab moves the camera to
   * that floor, keeping its height above the floor [M p.1160].
   */
  private followFloor(a: ActiveView): void {
    const app = this.app;
    if (!a.levelId || a.levelId === app.levelId || !this.inFront(a)) return;
    const from = app.store.level(a.levelId);
    const to = app.store.level(app.levelId);
    a.levelId = app.levelId;
    if (!from || !to) return;
    const dy = to.elevation - from.elevation;
    const v = this.v;
    v.perspCamera.position.y += dy;
    v.orbit.target.y += dy;
    v.orbit.update();
    this.bumpFrom = null;
    // The camera's own floor decides its lighting (indoors or out).
    const cam = a.camId ? findCamera(app.store.data, a.camId) : undefined;
    if (cam) {
      a.spec = this.specFor({ ...cam, levelId: to.id, position: { ...cam.position, y: v.perspCamera.position.y } });
      this.applySpec(a.spec);
    }
    this.emit();
  }

  /** Camera Bumps Off Walls (3D View Defaults): a Full Camera stops at walls instead of passing through them. */
  private bump(): void {
    const v = this.v;
    const pc = v.perspCamera;
    if (!cameraDefaults(this.app.store.data).bumpWalls || !v.orbit.enabled) {
      this.bumpFrom = null;
      return;
    }
    const from = this.bumpFrom;
    if (from && from.distanceToSquared(pc.position) > 1e-6) {
      const p0 = { x: from.x, y: from.z };
      const p1 = { x: pc.position.x, y: pc.position.z };
      const y = pc.position.y;
      const hit = v.blockers.some((b) => y >= b.y0 - 6 && y <= b.y1 + 6 && bumpsWall(p0, p1, b.a, b.b, b.thickness, CAMERA_RADIUS));
      if (hit) {
        // Stay where the camera was, still looking at its focal point.
        pc.position.copy(from);
        pc.lookAt(v.orbit.target);
        v.orbit.update();
        return;
      }
    }
    this.bumpFrom = pc.position.clone();
  }

  private updateMarker(): void {
    const v = this.v;
    if (v.mode === 'walk') return;
    const pc = v.perspCamera;
    const dir = new THREE.Vector3();
    pc.getWorldDirection(dir);
    const p = { x: pc.position.x, y: pc.position.z };
    const heading = Math.atan2(dir.z, dir.x);
    const key = `${Math.round(p.x)},${Math.round(p.y)},${Math.round(heading * 100)}`;
    if (key === this.markerKey) return;
    this.markerKey = key;
    // The saved camera's own symbol already shows where it is; mark the live
    // camera only once it has moved away from it.
    const a = this.active;
    const saved = a?.camId ? findCamera(this.app.store.data, a.camId) : undefined;
    let atSaved = false;
    if (saved && saved.kind === 'perspective') {
      const sh = Math.atan2(saved.target.z - saved.position.z, saved.target.x - saved.position.x);
      const dh = Math.abs(Math.atan2(Math.sin(sh - heading), Math.cos(sh - heading)));
      atSaved = Math.hypot(saved.position.x - p.x, saved.position.z - p.y) < 2 && dh < 0.02;
    }
    this.app.editor.cameraMarker = atSaved ? null : { p, heading };
    this.app.editor.requestDraw();
  }

  // ---------------------------------------------------------------- saving

  /** A SavedCamera describing what the 3D view shows now. */
  capture(name: string): SavedCamera {
    const v = this.v;
    const a = this.active;
    const app = this.app;
    const o = v.orthoCamera;
    if (o) {
      const height = (o.top - o.bottom) / Math.max(o.zoom, 1e-6);
      const cam: SavedCamera = {
        id: newCameraId(),
        name,
        kind: 'orthographic',
        position: { x: o.position.x, y: o.position.y, z: o.position.z },
        target: { x: v.orbit.target.x, y: v.orbit.target.y, z: v.orbit.target.z },
        fov: height,
        view: a && (a.kind === 'section' || a.kind === 'elevation' || a.kind === 'wall-elevation' || a.kind === 'isometric' || a.kind === 'floor-overview') ? a.kind : 'ortho-overview',
      };
      this.copyLook(cam);
      if (a?.kind === 'floor-overview') {
        cam.levelId = a.levelId ?? app.levelId;
        if (a.showLowerFloors === false) cam.showLowerFloors = false;
      }
      if (a?.section) {
        cam.section = JSON.parse(JSON.stringify(a.section)) as SectionData;
        cam.clip = sectionClip(a.section);
        cam.fit = false;
        const src = a.camId ? findCamera(app.store.data, a.camId) : undefined;
        if (src?.label) cam.label = nextLetterLabel((app.store.data.cameras ?? []).map((c) => c.label ?? ''));
        if (cam.view === 'wall-elevation') cam.levelId = src?.levelId ?? app.levelId;
      }
      if (a?.iso !== undefined) cam.iso = a.iso;
      return cam;
    }
    const pc = v.perspCamera;
    const position = { x: pc.position.x, y: pc.position.y, z: pc.position.z };
    let target: SavedCamera['target'];
    if (v.mode === 'walk' || !v.orbit.enabled) {
      const dir = new THREE.Vector3();
      pc.getWorldDirection(dir);
      target = { x: position.x + dir.x * 120, y: position.y + dir.y * 120, z: position.z + dir.z * 120 };
    } else target = { x: v.orbit.target.x, y: v.orbit.target.y, z: v.orbit.target.z };
    const interior = v.mode === 'walk' || a?.kind === 'camera' || a?.kind === 'playback';
    const cam: SavedCamera = { id: newCameraId(), name, kind: 'perspective', position, target, fov: pc.fov };
    // Clip Surfaces Within, when the view sets one.
    if (Math.abs(pc.near - DEFAULT_NEAR) > 1e-6 && v.mode !== 'walk') cam.clipWithin = pc.near;
    this.copyLook(cam);
    if (a?.kind === 'floor-overview') {
      cam.view = 'floor-overview';
      cam.levelId = a.levelId ?? app.levelId;
      if (a.showLowerFloors === false) cam.showLowerFloors = false;
    } else if (interior) {
      cam.view = 'camera';
      const levelId = this.levelForEye(position.y, a?.levelId ?? app.levelId) ?? app.levelId;
      cam.levelId = levelId;
      cam.eyeHeight = Math.round((position.y - app.store.elevation(levelId)) * 100) / 100;
    } else cam.view = 'overview';
    return cam;
  }

  /** Carry the showing view's lighting and backdrop over to a camera made from it. */
  private copyLook(cam: SavedCamera): void {
    const a = this.active;
    if (!a) return;
    const src = a.camId ? findCamera(this.app.store.data, a.camId) : undefined;
    const look: ViewLook = src ?? a.look ?? {};
    for (const k of LOOK_KEYS) {
      const val = look[k];
      if (val !== undefined) (cam as unknown as Record<string, unknown>)[k] = val;
    }
    if (src?.backClipped) cam.backClipped = true;
  }

  /**
   * The floor a camera at eye level `y` stands on: the preferred floor when
   * the eye is within its storey, else the highest floor at least a foot below it.
   */
  private levelForEye(y: number, preferred?: string | null): string | null {
    const levels = this.app.store.data.levels;
    const p = preferred ? levels.find((l) => l.id === preferred) : undefined;
    if (p && y > p.elevation && y < p.elevation + p.height + 24) return p.id;
    return this.levelAtHeight(y - 12) ?? preferred ?? null;
  }

  /** The level whose floor is the highest at or below a height. */
  private levelAtHeight(y: number): string | null {
    let best: string | null = null;
    let bestElev = -Infinity;
    for (const l of this.app.store.data.levels) {
      if (l.elevation <= y + 1 && l.elevation > bestElev) {
        bestElev = l.elevation;
        best = l.id;
      }
    }
    return best;
  }

  /** Default name for saving the current view. */
  defaultName(): string {
    const a = this.active;
    const used = (this.app.store.data.cameras ?? []).map((c) => c.name);
    if (this.v.mode === 'walk' || a?.kind === 'camera' || a?.kind === 'playback') return nextNumberedName('Camera', used);
    if (a?.kind === 'floor-overview') return nextNumberedName('Floor Overview', used);
    if (a?.kind === 'isometric') return nextNumberedName('Isometric', used);
    if (a?.kind === 'section') return nextNumberedName('Section', used);
    if (a?.kind === 'elevation') return nextNumberedName('Elevation', used);
    if (a?.kind === 'wall-elevation') return nextNumberedName('Wall Elevation', used);
    if (this.v.orthoCamera) return nextNumberedName('Orthographic Overview', used);
    return nextNumberedName('Overview', used);
  }

  /** Save the current 3D view as a new camera; returns its id. */
  saveCurrent(name: string): string {
    const cam = this.capture(name);
    this.app.store.commit((d) => {
      d.cameras ??= [];
      d.cameras.push(cam);
    });
    if (this.active && this.active.kind !== 'playback' && this.active.kind !== 'vr') {
      this.active.camId = cam.id;
      this.active.title = cam.name;
      this.emit();
    }
    return cam.id;
  }

  /** Overwrite a saved camera's position, direction and zoom with the current 3D view. */
  updateFromView(id: string): void {
    const cur = findCamera(this.app.store.data, id);
    if (!cur) return;
    const snap = this.capture(cur.name);
    this.app.store.commit((d) => {
      const c = findCamera(d, id);
      if (!c) return;
      c.position = snap.position;
      c.target = snap.target;
      c.fov = snap.fov;
      if (c.kind !== snap.kind) {
        c.kind = snap.kind;
        c.view = snap.view;
      }
      if (c.section) c.fit = false;
      if (viewOf(c) === 'camera' && snap.eyeHeight !== undefined) {
        c.eyeHeight = snap.eyeHeight;
        c.levelId = snap.levelId;
      }
    });
  }

  /** Is the given saved camera the one showing? */
  isActive(id: string): boolean {
    return this.active?.camId === id;
  }

  // ---------------------------------------------------------------- changed saved views (Reset Saved Camera)

  /** Where the live 3D camera is now. */
  currentPose(): PoseLike {
    const v = this.v;
    const o = v.orthoCamera;
    const cam = o ?? v.perspCamera;
    return { ortho: !!o, position: cam.position.clone(), target: v.orbit.target.clone(), zoom: cam.zoom, height: o ? o.top - o.bottom : 0 };
  }

  /**
   * Has the camera of a saved view been moved away from what is saved? A
   * section that fits itself to the model only counts once the user panned
   * or zoomed it.
   */
  poseDiffers(cam: SavedCamera, pose: PoseLike, userMoved = true): boolean {
    const view = viewOf(cam);
    let position = new THREE.Vector3(cam.position.x, cam.position.y, cam.position.z);
    let target = new THREE.Vector3(cam.target.x, cam.target.y, cam.target.z);
    let height = cam.fov;
    if (cam.kind === 'orthographic' && cam.section && cam.fit !== false && (view === 'section' || view === 'elevation' || view === 'wall-elevation')) {
      if (!userMoved) return false;
      const f = this.sectionFrame(cam.section, view, this.aspect());
      position = f.position;
      target = f.target;
      height = f.height;
    }
    if ((cam.kind === 'orthographic') !== pose.ortho) return true;
    const tol = 0.5;
    if (pose.ortho) {
      // An orthographic view's direction and framing: where it looks along the line of sight does not matter.
      const dir = target.clone().sub(position).normalize();
      const pdir = pose.target.clone().sub(pose.position).normalize();
      if (dir.angleTo(pdir) > 0.002) return true;
      const off = pose.target.clone().sub(target);
      off.addScaledVector(dir, -off.dot(dir));
      if (off.length() > tol) return true;
      return Math.abs(pose.height / Math.max(pose.zoom, 1e-6) - height) > Math.max(tol, height * 0.002);
    }
    if (pose.position.distanceTo(position) > tol) return true;
    const dir = target.clone().sub(position).normalize();
    const pdir = pose.target.clone().sub(pose.position).normalize();
    return dir.angleTo(pdir) > 0.002;
  }

  /** Does the live view of a saved camera differ from what is saved? */
  liveDiffers(id: string): boolean {
    const cam = findCamera(this.app.store.data, id);
    return !!cam && this.isActive(id) && this.poseDiffers(cam, this.currentPose(), !this.active?.refit);
  }

  /** Store a pose in a saved camera (position, direction, zoom; Full Cameras keep their floor and eye height). */
  storePose(id: string, pose: PoseLike): void {
    const app = this.app;
    app.store.commit((d) => {
      const c = findCamera(d, id);
      if (!c) return;
      c.position = { x: pose.position.x, y: pose.position.y, z: pose.position.z };
      c.target = { x: pose.target.x, y: pose.target.y, z: pose.target.z };
      if (pose.ortho) c.fov = pose.height / Math.max(pose.zoom, 1e-6);
      if (c.section) c.fit = false;
      if (viewOf(c) === 'camera') {
        const levelId = this.levelForEye(pose.position.y, c.levelId) ?? app.levelId;
        c.levelId = levelId;
        c.eyeHeight = Math.round((pose.position.y - (d.levels.find((l) => l.id === levelId)?.elevation ?? 0)) * 100) / 100;
      }
    });
  }

  private closePrompts: Promise<void> = Promise.resolve();

  /**
   * A saved camera's view was closed (core/ui/views.ts). If its camera was
   * moved, Chief asks whether to save the new position or restore the
   * original one [M p.1170, p.1184].
   */
  savedViewClosed(id: string, pose: PoseLike, userMoved: boolean): void {
    const cam = findCamera(this.app.store.data, id);
    if (!cam || !this.poseDiffers(cam, pose, userMoved)) return;
    const snapshot: PoseLike = { ...pose, position: pose.position.clone(), target: pose.target.clone() };
    this.closePrompts = this.closePrompts.then(async () => {
      const c = findCamera(this.app.store.data, id);
      if (!c) return;
      const res = await this.app.ui.dialog({
        title: 'Save Camera Changes',
        width: '440px',
        body: `The view "${c.name}" was changed. Save its new position and settings, or restore the original camera?`,
        buttons: [
          { id: 'restore', label: 'Restore Original' },
          { id: 'save', label: 'Save Changes', primary: true },
        ],
      });
      if (res !== 'save') return;
      this.storePose(id, snapshot);
      this.app.ui.toast(`"${c.name}" saved.`, 'success');
    });
  }

  /**
   * Reset Saved Camera (3D › Camera View Options): put the showing saved
   * view back the way it is saved. `all` also drops changes made in the view
   * to its other settings (only its position and zoom can change in a view
   * here; other settings are saved as they are edited).
   */
  resetSaved(): boolean {
    const a = this.active;
    if (!a?.camId || !findCamera(this.app.store.data, a.camId)) return false;
    this.open(a.camId);
    return true;
  }

  /** Apply an edited unsaved view (Edit Active View on an overview or unsaved section) to the live view. */
  applyUnsaved(cam: SavedCamera): void {
    const a = this.active;
    if (!a || a.camId || a.kind === 'playback' || a.kind === 'vr') return;
    const v = this.v;
    a.look = {};
    for (const k of LOOK_KEYS) if (cam[k] !== undefined) (a.look as Record<string, unknown>)[k] = cam[k];
    if (a.kind === 'floor-overview') a.showLowerFloors = cam.showLowerFloors !== false;
    if (a.section && cam.section) {
      const sec = cam.section;
      const kind = a.kind;
      a.section = sec;
      this.settingUp = true;
      try {
        this.frameSection(sec, kind);
      } finally {
        this.settingUp = false;
      }
      a.refit = () => this.frameSection(sec, kind);
    } else if (!a.ortho) {
      const pc = v.perspCamera;
      pc.fov = Math.max(5, Math.min(140, cam.fov));
      pc.near = clipNear(cam.clipWithin);
      pc.updateProjectionMatrix();
      pc.position.set(cam.position.x, cam.position.y, cam.position.z);
      v.orbit.target.set(cam.target.x, cam.target.y, cam.target.z);
      pc.lookAt(v.orbit.target);
      v.orbit.update();
    }
    this.refreshSpec();
    this.emit();
  }

  // ---------------------------------------------------------------- offscreen rendering

  /** A THREE camera and scene spec for a saved camera at an aspect ratio. */
  private cameraFor(cam: SavedCamera, aspect: number): THREE.Camera {
    const view = viewOf(cam);
    if (cam.kind === 'orthographic') {
      let position = new THREE.Vector3(cam.position.x, cam.position.y, cam.position.z);
      let target = new THREE.Vector3(cam.target.x, cam.target.y, cam.target.z);
      let height = Math.max(cam.fov, 12);
      if (cam.section && cam.fit !== false && (view === 'section' || view === 'elevation' || view === 'wall-elevation')) {
        const f = this.sectionFrame(cam.section, view, aspect);
        position = f.position;
        target = f.target;
        height = f.height;
      }
      const h = height / 2;
      const c = new THREE.OrthographicCamera(-h * aspect, h * aspect, h, -h, 1, 100000);
      c.position.copy(position);
      c.lookAt(target);
      c.updateMatrixWorld();
      return c;
    }
    const c = new THREE.PerspectiveCamera(Math.max(5, Math.min(140, cam.fov)), aspect, clipNear(cam.clipWithin), 60000);
    c.position.set(cam.position.x, cam.position.y, cam.position.z);
    c.lookAt(cam.target.x, cam.target.y, cam.target.z);
    c.updateMatrixWorld();
    return c;
  }

  /**
   * Render a saved camera offscreen (for thumbnails) without disturbing the
   * 3D view. Returns a canvas, or null if rendering isn't possible now.
   */
  renderImage(cam: SavedCamera, width: number, height: number): HTMLCanvasElement | null {
    const v = this.v;
    const r = v.renderer;
    if (r.xr.isPresenting) return null;
    v.ensureBuilt();
    const camera = this.cameraFor(cam, width / height);
    const spec = this.specFor(cam);
    const prevSpec = this.spec;
    const prevSize = r.getSize(new THREE.Vector2());
    const prevRatio = r.getPixelRatio();
    const prevFill = v.indoorFill.intensity;
    const out = document.createElement('canvas');
    out.width = width;
    out.height = height;
    const savedOverride = this.overrideFn;
    if (this.notes) this.notes.renderingCam = cam.id;
    try {
      this.applySpec(spec, camera.position);
      if (spec.indoorFill) v.indoorFill.intensity = spec.indoorFill;
      r.setPixelRatio(1);
      r.setSize(width, height, false);
      r.render(v.scene, camera);
      if (spec.poche && spec.clips.length) this.pochePass(r, v.scene, camera);
      out.getContext('2d')?.drawImage(r.domElement, 0, 0, width, height);
    } catch (err) {
      console.error('Camera thumbnail failed', err);
      return null;
    } finally {
      if (this.notes) this.notes.renderingCam = null;
      r.setPixelRatio(prevRatio);
      // The canvas's CSS size was never touched (it may be locked for a recording).
      r.setSize(prevSize.x, prevSize.y, false);
      this.applySpec(prevSpec);
      v.indoorFill.intensity = prevFill;
      if (!savedOverride) this.uninstallOverride();
    }
    return out;
  }

  // ---------------------------------------------------------------- picking in clipped views

  /** Clicks on clipped-away geometry select what is actually visible behind it. */
  pickClipped(hit: THREE.Intersection, e: PointerEvent): boolean {
    if (!this.planes.length) return false;
    const p = hit.point;
    if (this.planes.every((pl) => pl.distanceToPoint(p) >= -0.01)) return false;
    const v = this.v;
    const rect = v.renderer.domElement.getBoundingClientRect();
    const ndc = new THREE.Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, v.camera);
    const shown = (o: THREE.Object3D): boolean => {
      for (let q: THREE.Object3D | null = o; q; q = q.parent) if (!q.visible) return false;
      return true;
    };
    const hits = ray.intersectObject(v.root, true).filter((h) => (h.object as THREE.Mesh).isMesh && shown(h.object) && this.planes.every((pl) => pl.distanceToPoint(h.point) >= -0.01));
    const first = hits[0];
    if (!first) {
      this.app.select(null);
      return true;
    }
    // The other 3D click handlers (Material Painter, Eyedropper...) get what is actually visible.
    for (const h of pick3dHandlers.all()) {
      if (h.id === CLIPPED_PICK) continue;
      try {
        if (h.pick(this.app, first, e)) return true;
      } catch (err) {
        console.error(err);
      }
    }
    try {
      if (v.onPick?.(first, e)) return true;
    } catch (err) {
      console.error(err);
    }
    this.app.select((first.object.userData as MeshMeta | undefined)?.ref ?? null);
    return true;
  }

  // ---------------------------------------------------------------- keys & overlay bar

  private onKey(e: KeyboardEvent): void {
    if (e.key !== 'Escape' || e.defaultPrevented || isDialogOpen() || isTyping(e)) return;
    // An open menu or popover takes Esc first.
    if (document.querySelector('.menu-dropdown, .popover')) return;
    // Workspace views (Layout, Materials List) handle their own Esc: placing a
    // view in the middle of the page, clearing a selection, cancelling a tool.
    const layout = this.app.layout;
    if (layout !== 'plan' && layout !== 'split' && layout !== '3d' && layout !== 'walk') return;
    for (const h of this.escHandlers) {
      if (h()) {
        e.preventDefault();
        return;
      }
    }
    const app = this.app;
    if (!this.active || app.layout === 'walk' || this.active.kind === 'vr') return;
    const planActive = app.layout === 'plan' || app.layout === 'split';
    const planBusy = planActive && (app.tool !== 'select' || app.selection.length > 0 || app.editor.dragging);
    if (app.layout === '3d' || this.lastPane === '3d' || !planBusy) {
      e.preventDefault();
      this.exit();
    }
  }

  /** Extra controls in the overlay bar (set by index.ts: save/update buttons...). */
  barExtras: ((bar: HTMLElement, view: ActiveView) => void)[] = [];
  /** Show the Camera Info Bar in 3D views (a preference; off as in Chief). */
  showBar = false;

  private buildBar(): void {
    const host = document.getElementById('view-pane');
    if (!host) return;
    const bar = document.createElement('div');
    bar.className = 'cam-bar';
    bar.hidden = true;
    bar.addEventListener('pointerdown', (e) => e.stopPropagation());
    host.append(bar);
    this.bar = bar;
  }

  updateBar(): void {
    const bar = this.bar;
    if (!bar) return;
    const a = this.active;
    bar.replaceChildren();
    // Chief has no chrome inside its 3D views; the bar is an opt-in (3D › Camera View Options).
    if (!a || a.kind === 'vr' || a.kind === 'playback' || !this.showBar) {
      bar.hidden = true;
      return;
    }
    bar.hidden = false;
    const kind = document.createElement('span');
    kind.className = 'cam-bar-kind';
    kind.textContent = a.kind === 'camera' ? 'Camera' : viewLabel(a.kind);
    const title = document.createElement('strong');
    title.className = 'cam-bar-title';
    title.textContent = a.camId ? findCamera(this.app.store.data, a.camId)?.name ?? a.title : a.title;
    bar.append(kind, title);
    for (const fn of this.barExtras) {
      try {
        fn(bar, a);
      } catch (err) {
        console.error(err);
      }
    }
    const exit = document.createElement('button');
    exit.type = 'button';
    exit.className = 'cam-bar-exit';
    exit.title = 'Return to the normal 3D view (Esc)';
    exit.textContent = 'Exit View';
    exit.addEventListener('click', () => this.exit());
    bar.append(exit);
  }
}
