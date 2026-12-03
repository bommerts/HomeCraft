// The preview pane of a Specification dialog [M p.22]: a live 3D view of
// just the objects being edited, in its own small WebGLRenderer, with
// Chief's controls above it: rendering technique (Standard / Vector View /
// Glass House / Plan View), Fill Window, Mouse Orbit Camera, Color and Show
// Line Weights (plan view only). Click and drag to orbit, wheel to zoom.
// Walls, doors and windows show "Interior" / "Exterior" labels.
//
// The meshes come from the main 3D model (app.view3d.root), found by their
// MeshMeta.ref, so the preview shows exactly what the house shows; the plan
// view uses the editor's display list filtered to the same refs.

import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import type { App } from '../app';
import { BuildContext, disposeTree } from '../build3d';
import type { EntityRef, Prim } from '../drawing';
import { primBounds } from '../drawing';
import type { RoomEdge } from '../geometry';
import type { PlanData, PlanStore } from '../model';
import { builders3d, entityTypes, type MeshMeta } from '../registry';
import { beginFrame, renderPrims, watchPixelRatio } from '../render2d';

export type PreviewTechnique = 'standard' | 'vector' | 'glass' | 'plan';

export const TECHNIQUES: { id: PreviewTechnique; label: string }[] = [
  { id: 'standard', label: 'Standard' },
  { id: 'vector', label: 'Vector View' },
  { id: 'glass', label: 'Glass House' },
  { id: 'plan', label: 'Plan View' },
];

const ICONS = {
  fill: '<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2.5" y="2.5" width="11" height="11" fill="none" stroke="currentColor"/><path d="M5 7V5h2M11 9v2H9M9 5h2v2M7 11H5V9" fill="none" stroke="#2a7de1" stroke-width="1.2"/></svg>',
  orbit:
    '<svg viewBox="0 0 16 16" aria-hidden="true"><ellipse cx="8" cy="8" rx="6.2" ry="2.8" fill="none" stroke="currentColor"/><circle cx="8" cy="8" r="2" fill="#2a7de1"/><path d="M12.6 4.2l1.6 1.2-1.9.5" fill="none" stroke="currentColor"/></svg>',
  color:
    '<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="6" cy="6.5" r="3.4" fill="#e04b4b" opacity=".85"/><circle cx="10" cy="6.5" r="3.4" fill="#3a9a4a" opacity=".85"/><circle cx="8" cy="10" r="3.4" fill="#2a6de1" opacity=".85"/></svg>',
  weights: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4h12" stroke="currentColor" stroke-width="1"/><path d="M2 8h12" stroke="currentColor" stroke-width="2"/><path d="M2 12.5h12" stroke="currentColor" stroke-width="3"/></svg>',
};

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

const keyOf = (r: EntityRef): string => `${r.type}:${r.id}`;

function cssVar(name: string, fallback: string): string {
  try {
    const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    return v || fallback;
  } catch {
    return fallback;
  }
}

interface SideLabel {
  text: 'Interior' | 'Exterior';
  at: THREE.Vector3;
  el: HTMLElement;
  /** A point on the wall's centre plane and the outward normal of this label's side. */
  base: THREE.Vector3;
  normal: THREE.Vector3;
}

export interface PreviewOptions {
  technique: PreviewTechnique;
  /** Called when the user picks another technique (to remember it). */
  onTechnique?(t: PreviewTechnique): void;
}

export class SpecPreview {
  readonly el: HTMLElement;
  private readonly viewport: HTMLElement;
  private readonly labelsHost: HTMLElement;
  private readonly empty: HTMLElement;
  private readonly techSelect: HTMLSelectElement;
  private readonly btnOrbit: HTMLButtonElement;
  private readonly btnColor: HTMLButtonElement;
  private readonly btnWeights: HTMLButtonElement;
  private renderer: THREE.WebGLRenderer | null = null;
  private readonly scene = new THREE.Scene();
  private readonly camera = new THREE.PerspectiveCamera(35, 1, 1, 100000);
  private controls: OrbitControls | null = null;
  private readonly content = new THREE.Group();
  private readonly headlight = new THREE.DirectionalLight('#ffffff', 1.4);
  private readonly owned: { dispose(): void }[] = [];
  private readonly bounds = new THREE.Box3();
  private planCanvas: HTMLCanvasElement | null = null;
  private planView: { zoom: number; cx: number; cy: number } | null = null;
  private prims: Prim[] = [];
  private labels: SideLabel[] = [];
  private technique: PreviewTechnique;
  /** Plan view forced by the active panel (Fill Style...), without changing the chosen technique. */
  private forcedPlan = false;
  private color = true;
  private orbitOn = true;
  private lineWeights = false;
  private framed = false;
  private disposed = false;
  private resizeObs: ResizeObserver | null = null;
  private has3d = false;

  constructor(
    private app: App,
    private refs: EntityRef[],
    private opts: PreviewOptions,
  ) {
    this.technique = validTechnique(opts.technique);
    this.el = h('div', 'spec-preview');
    const bar = h('div', 'spec-preview-bar');
    this.techSelect = h('select', 'cdlg-select spec-tech');
    this.techSelect.title = 'Rendering Technique';
    this.techSelect.setAttribute('aria-label', 'Rendering Technique');
    for (const t of TECHNIQUES) {
      const o = h('option', '', t.label);
      o.value = t.id;
      this.techSelect.append(o);
    }
    this.syncTechnique();
    this.techSelect.addEventListener('change', () => {
      this.technique = validTechnique(this.techSelect.value);
      this.syncTechnique();
      this.forcedPlan = false;
      this.opts.onTechnique?.(this.technique);
      this.rebuild();
    });
    const tool = (icon: string, title: string, fn: () => void): HTMLButtonElement => {
      const b = h('button', 'spec-tool');
      b.type = 'button';
      b.title = title;
      b.setAttribute('aria-label', title);
      b.innerHTML = icon;
      b.addEventListener('click', fn);
      return b;
    };
    const btnFill = tool(ICONS.fill, 'Fill Window', () => this.fill());
    this.btnOrbit = tool(ICONS.orbit, 'Mouse Orbit Camera', () => {
      this.orbitOn = !this.orbitOn;
      this.syncTools();
    });
    this.btnColor = tool(ICONS.color, 'Color', () => {
      this.color = !this.color;
      this.syncTools();
      this.rebuild();
    });
    this.btnWeights = tool(ICONS.weights, 'Show Line Weights', () => {
      this.lineWeights = !this.lineWeights;
      this.syncTools();
      this.drawPlan();
    });
    bar.append(this.techSelect, btnFill, this.btnOrbit, this.btnColor, this.btnWeights);
    this.viewport = h('div', 'spec-preview-view');
    this.labelsHost = h('div', 'spec-preview-labels');
    this.empty = h('div', 'spec-preview-empty', 'No preview available');
    this.empty.hidden = true;
    this.viewport.append(this.labelsHost, this.empty);
    this.el.append(bar, this.viewport);

    this.scene.add(new THREE.HemisphereLight('#ffffff', '#b8b4a8', 1.0));
    this.scene.add(new THREE.AmbientLight('#ffffff', 0.2));
    this.scene.add(this.camera);
    this.camera.add(this.headlight);
    this.headlight.position.set(0.4, 0.6, 1);
    this.scene.add(this.content);
    this.syncTools();
  }

  /** Mount into the dialog (after the element is in the document). */
  start(): void {
    try {
      this.renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
      this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
      this.renderer.toneMappingExposure = 1.05;
      this.renderer.domElement.className = 'spec-preview-canvas';
      this.viewport.prepend(this.renderer.domElement);
      this.controls = new OrbitControls(this.camera, this.renderer.domElement);
      this.controls.enablePan = false;
      this.controls.enableDamping = false;
      this.controls.zoomSpeed = 1.2;
      this.controls.addEventListener('change', () => this.render());
    } catch (err) {
      console.warn('Preview renderer unavailable', err);
      this.renderer = null;
    }
    this.planCanvas = h('canvas', 'spec-preview-plan');
    this.viewport.prepend(this.planCanvas);
    this.wirePlanMouse(this.planCanvas);
    this.resizeObs = new ResizeObserver(() => this.resize());
    this.resizeObs.observe(this.viewport);
    // Moving the window to a monitor with other scaling changes the pixel ratio without a resize.
    this.stopPixelRatio = watchPixelRatio(() => this.resize());
    this.controls?.addEventListener('start', () => (this.userMoved = true));
    this.resize();
    this.rebuild();
  }

  /** Has the user orbited or zoomed? (If not, resizing the pane re-fills it.) */
  private userMoved = false;

  /** Preview other objects (the selection changed inside the dialog, e.g. a room's new tag). */
  setRefs(refs: EntityRef[]): void {
    const same = refs.length === this.refs.length && refs.every((r, i) => keyOf(r) === keyOf(this.refs[i]));
    if (same) return;
    this.refs = refs;
    this.builderIds = null;
    this.framed = false;
    this.planView = null;
  }

  /** Show plan view for panels about plan display (Fill Style...), else the chosen technique. */
  setPanelWantsPlan(on: boolean): void {
    if (on === this.forcedPlan) return;
    this.forcedPlan = on;
    this.rebuild();
  }

  private get planMode(): boolean {
    return this.technique === 'plan' || this.forcedPlan || !this.has3dContent();
  }

  private has3dContent(): boolean {
    return this.has3d;
  }

  /** The technique drop-down always shows a valid choice (never a blank select). */
  private syncTechnique(): void {
    const i = TECHNIQUES.findIndex((t) => t.id === this.technique);
    if (this.techSelect.selectedIndex !== i) this.techSelect.selectedIndex = Math.max(0, i);
  }

  private syncTools(): void {
    this.syncTechnique();
    this.btnOrbit.classList.toggle('on', this.orbitOn);
    this.btnOrbit.setAttribute('aria-pressed', String(this.orbitOn));
    this.btnColor.classList.toggle('on', this.color);
    this.btnColor.setAttribute('aria-pressed', String(this.color));
    this.btnWeights.classList.toggle('on', this.lineWeights);
    this.btnWeights.setAttribute('aria-pressed', String(this.lineWeights));
    const plan = this.planCanvas ? this.planMode : this.technique === 'plan';
    this.btnWeights.disabled = !plan;
    this.btnOrbit.disabled = plan;
    if (this.controls) this.controls.enableRotate = this.orbitOn;
    this.viewport.classList.toggle('orbit', this.orbitOn && !plan);
  }

  // ---------------------------------------------------------------- content

  private rebuildTimer = 0;
  private lastRebuild = 0;

  /**
   * Rebuild soon: edits that arrive in quick succession (typing, spinning a
   * value) are drawn once they pause, but a single edit shows at once.
   */
  scheduleRebuild(): void {
    if (this.disposed) return;
    window.clearTimeout(this.rebuildTimer);
    const idle = performance.now() - this.lastRebuild > 150;
    this.rebuildTimer = window.setTimeout(() => this.rebuild(), idle ? 0 : 60);
  }

  /** Re-collect the objects (after the plan changed) and redraw. */
  rebuild(): void {
    if (this.disposed) return;
    window.clearTimeout(this.rebuildTimer);
    this.lastRebuild = performance.now();
    const wantPlan = this.technique === 'plan' || this.forcedPlan;
    if (wantPlan) {
      this.collectPlan();
    } else {
      this.collect3d();
      if (!this.has3d) this.collectPlan();
    }
    const plan = this.planMode;
    if (this.renderer) this.renderer.domElement.hidden = plan;
    if (this.planCanvas) this.planCanvas.hidden = !plan;
    this.labelsHost.hidden = plan;
    this.empty.hidden = plan ? this.prims.length > 0 : this.has3d;
    this.syncTools();
    if (plan) this.drawPlan();
    else {
      if (!this.framed && !this.bounds.isEmpty()) {
        this.initialCamera();
        this.framed = true;
      }
      this.render();
    }
  }

  private clearContent(): void {
    for (const o of this.owned.splice(0)) o.dispose();
    this.content.clear();
  }

  /** The 3D builders that draw the previewed objects (learned once from the house model). */
  private builderIds: Set<string> | null = null;

  /** Keys ("type:id") of what the preview shows (previewKeysOf). */
  private previewKeys(): Set<string> {
    return previewKeysOf(this.app.store, this.refs);
  }

  private findMeshes(root: THREE.Object3D, keys: Set<string>): THREE.Mesh[] {
    root.updateMatrixWorld(true);
    const found: THREE.Mesh[] = [];
    root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh) return;
      const ref = (mesh.userData as MeshMeta).ref;
      if (!ref || !keys.has(keyOf(ref))) return;
      // A roof plane's gutter run (with its downspouts) follows the whole eave around the roof; it would frame one plane wrongly.
      if (ref.type === 'roofPlane' && surfaceKeys(mesh).some((k) => k.endsWith(':gutter'))) return;
      found.push(mesh);
    });
    return found;
  }

  /**
   * The meshes of the previewed objects, built fresh for this edit. Only the
   * builders that draw them run (learned once from the house model), on a
   * view of the plan whose collections hold just the edited objects where
   * they hold any (a sofa's preview builds one sofa, not every object in the
   * house), so a field edit costs milliseconds instead of a whole-house
   * rebuild. Falls back to the unfiltered plan, then to the house model.
   */
  private previewMeshes(keys: Set<string>): { meshes: THREE.Mesh[]; dispose(): void } {
    const app = this.app;
    const none = { meshes: [] as THREE.Mesh[], dispose: () => undefined };
    if (!this.builderIds) {
      let found = this.findMeshes(app.view3d.root, keys);
      if (!found.length) {
        try {
          app.view3d.ensureBuilt();
        } catch (err) {
          console.error(err);
        }
        found = this.findMeshes(app.view3d.root, keys);
      }
      this.builderIds = new Set(found.map((m) => String((m.userData as { builder?: string }).builder ?? '')).filter(Boolean));
    }
    if (!this.builderIds.size) return none;
    const ids = new Set([...keys].map((k) => k.slice(k.indexOf(':') + 1)));
    for (const filtered of [true, false]) {
      const group = new THREE.Group();
      const ctx = new BuildContext(app, group);
      if (filtered) (ctx as { plan: PlanData }).plan = narrowPlan(app.store.data, ids);
      let failed = false;
      for (const id of this.builderIds) {
        const b = builders3d.get(id);
        if (!b) continue;
        ctx.builderId = id;
        try {
          b.build(ctx);
        } catch (err) {
          failed = true;
          if (!filtered) console.error(`3D builder "${id}" failed in the preview`, err);
        }
      }
      const meshes = this.findMeshes(group, keys);
      if (!failed && meshes.length) return { meshes, dispose: () => disposeTree(group) };
      disposeTree(group);
    }
    // Last resort: the house model itself.
    try {
      app.view3d.ensureBuilt();
    } catch (err) {
      console.error(err);
    }
    return { meshes: this.findMeshes(app.view3d.root, keys), dispose: () => undefined };
  }

  private collect3d(): void {
    this.clearContent();
    this.bounds.makeEmpty();
    const keys = this.previewKeys();
    const built = this.previewMeshes(keys);
    const found = built.meshes;
    // A room's ceiling would hide its floor from above; leave ceilings out unless that's all there is.
    const notCeilings = found.filter((m) => (m.userData as MeshMeta).layer !== 'ceilings');
    const meshes = notCeilings.length ? notCeilings : found;
    const edgeMat = new THREE.LineBasicMaterial({ color: this.technique === 'glass' ? '#33475e' : '#1a1a1a' });
    this.owned.push(edgeMat);
    const tech = this.technique === 'plan' ? 'standard' : this.technique;
    const flatCache = new Map<string, THREE.Material>();
    const matFor = (src: THREE.Material): THREE.Material => {
      const base = (src as THREE.MeshStandardMaterial).color;
      const hex = this.color && base ? `#${base.getHexString()}` : '#ffffff';
      if (tech === 'standard' && this.color) return src;
      const k = `${tech}|${hex}|${src.side}`;
      let m = flatCache.get(k);
      if (!m) {
        if (tech === 'vector')
          m = new THREE.MeshBasicMaterial({ color: hex, side: src.side, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
        else if (tech === 'glass')
          m = new THREE.MeshStandardMaterial({ color: hex, transparent: true, opacity: 0.28, depthWrite: false, side: THREE.DoubleSide, roughness: 0.2 });
        else m = new THREE.MeshStandardMaterial({ color: '#f2f2f2', roughness: 0.85, side: src.side });
        flatCache.set(k, m);
        this.owned.push(m);
      }
      return m;
    };
    for (const src of meshes) {
      const geo = src.geometry.clone();
      geo.applyMatrix4(src.matrixWorld);
      this.owned.push(geo);
      const mat = Array.isArray(src.material) ? src.material.map(matFor) : matFor(src.material);
      const mesh = new THREE.Mesh(geo, mat);
      this.content.add(mesh);
      if (tech !== 'standard') {
        const edges = new THREE.EdgesGeometry(geo, 25);
        this.owned.push(edges);
        this.content.add(new THREE.LineSegments(edges, edgeMat));
      }
      geo.computeBoundingBox();
      if (geo.boundingBox) this.bounds.union(geo.boundingBox);
    }
    built.dispose();
    this.has3d = meshes.length > 0;
    // A builder may suggest where to look from (userData.previewDir, world, toward the camera), e.g. a roof plane's downslope side.
    const hint = meshes.map((m) => (m.userData as { previewDir?: { x: number; y: number; z: number } }).previewDir).find((v) => !!v);
    this.previewDir = hint ? new THREE.Vector3(hint.x, hint.y, hint.z).normalize() : null;
    this.makeSideLabels();
  }

  private previewDir: THREE.Vector3 | null = null;

  /** "Interior" / "Exterior" labels for a wall or a door/window [M p.22]. */
  private makeSideLabels(): void {
    this.labelsHost.replaceChildren();
    this.labels = [];
    const ref = this.refs[0];
    if (!ref || this.refs.length !== 1 || (ref.type !== 'wall' && ref.type !== 'opening')) return;
    const store = this.app.store;
    const opening = ref.type === 'opening' ? store.opening(ref.id) : undefined;
    const wall = store.wall(opening ? opening.wallId : ref.id);
    if (!wall) return;
    const dx = wall.b.x - wall.a.x;
    const dy = wall.b.y - wall.a.y;
    const len = Math.hypot(dx, dy);
    if (len < 1) return;
    const u = { x: dx / len, y: dy / len };
    const n = { x: -u.y, y: u.x };
    const along = opening ? opening.offset : len / 2;
    const base = { x: wall.a.x + u.x * along, y: wall.a.y + u.y * along };
    const elev = store.elevation(wall.levelId);
    const y = elev + (opening ? opening.sill + opening.height / 2 : wall.height / 2);
    const off = wall.thickness / 2 + 10;
    const side = (s: number): { x: number; y: number } => ({ x: base.x + n.x * s * off, y: base.y + n.y * s * off });
    const inRoom = (p: { x: number; y: number }): boolean => !!store.roomAt(wall.levelId, p);
    const plusIn = inRoom(side(1));
    const minusIn = inRoom(side(-1));
    // The side with a room is Interior; when both or neither have one, the wall's right side is.
    const plusInterior = plusIn !== minusIn ? plusIn : false;
    const labelOff = wall.thickness / 2 + Math.max(18, Math.min(60, (opening?.width ?? len) * 0.18));
    for (const s of [1, -1]) {
      const p = { x: base.x + n.x * s * labelOff, y: base.y + n.y * s * labelOff };
      const interior = s === 1 ? plusInterior : !plusInterior;
      const text = interior ? 'Interior' : 'Exterior';
      const el = h('span', 'spec-side-label', text);
      this.labelsHost.append(el);
      this.labels.push({
        text,
        at: new THREE.Vector3(p.x, y, p.y),
        el,
        base: new THREE.Vector3(base.x, y, base.y),
        normal: new THREE.Vector3(n.x * s, 0, n.y * s),
      });
    }
  }

  private collectPlan(): void {
    const keys = new Set(this.refs.map(keyOf));
    // Doors and windows are drawn in a stub of their wall.
    for (const r of this.refs) {
      if (r.type !== 'opening') continue;
      const o = this.app.store.opening(r.id);
      if (o) keys.add(`wall:${o.wallId}`);
    }
    const levels = new Set<string>();
    for (const r of this.refs) {
      let lv: string | undefined;
      try {
        lv = entityTypes.get(r.type)?.levelOf?.(this.app, r.id);
      } catch {
        lv = undefined;
      }
      levels.add(lv ?? this.app.levelId);
    }
    const out: Prim[] = [];
    for (const lv of levels) {
      let prims: Prim[] = [];
      try {
        prims = this.app.editor.buildDisplayList(lv);
      } catch (err) {
        console.error(err);
      }
      for (const p of prims) if (p.ref && keys.has(keyOf(p.ref))) out.push(p);
    }
    this.prims = out;
  }

  // ---------------------------------------------------------------- camera

  private initialCamera(): void {
    const c = this.bounds.getCenter(new THREE.Vector3());
    // A library object (furniture, cabinet, fixture...) is seen from its front (local +y in plan),
    // from the right and a little above, whichever way it is turned in the plan.
    // A builder's own hint (userData.previewDir, e.g. a roof plane's downslope side) comes first.
    let dir = this.previewDir?.clone() ?? frontView(this.objectRotation());
    // Look at a wall or opening square-on from its exterior side, a little from above and to the side.
    const ext = this.labels.find((l) => l.text === 'Exterior');
    if (ext && !this.previewDir) {
      const v = new THREE.Vector3(ext.at.x - c.x, 0, ext.at.z - c.z);
      if (v.lengthSq() > 1e-6) {
        v.normalize();
        const side = new THREE.Vector3(-v.z, 0, v.x).multiplyScalar(0.45);
        dir = v.add(side).add(new THREE.Vector3(0, 0.35, 0)).normalize();
      }
    }
    this.camera.position.copy(c).addScaledVector(dir, 100);
    this.controls?.target.copy(c);
    this.fill();
  }

  /** Plan rotation of the previewed library object(s) (0 when they differ or are not objects). */
  private objectRotation(): number {
    const objs = this.refs.filter((r) => r.type === 'object').map((r) => this.app.store.data.objects.find((o) => o.id === r.id));
    if (!objs.length || objs.length !== this.refs.length || objs.some((o) => !o)) return 0;
    const rot = objs[0]!.rotation;
    return objs.every((o) => Math.abs(o!.rotation - rot) < 1e-6) ? rot : 0;
  }

  /** Fill Window: zoom so the object fills the pane, keeping the rotation [M p.22]. */
  fill(): void {
    if (this.planMode) {
      this.planView = null;
      this.drawPlan();
      return;
    }
    if (this.bounds.isEmpty()) return;
    const sphere = this.bounds.getBoundingSphere(new THREE.Sphere());
    const target = sphere.center;
    const dir = this.camera.position.clone().sub(this.controls?.target ?? target);
    if (dir.lengthSq() < 1e-9) dir.set(0.8, 0.55, 1);
    dir.normalize();
    const vfov = (this.camera.fov * Math.PI) / 180;
    const hfov = 2 * Math.atan(Math.tan(vfov / 2) * Math.max(this.camera.aspect, 0.2));
    const dist = (Math.max(sphere.radius, 6) / Math.sin(Math.min(vfov, hfov) / 2)) * 1.02;
    this.camera.position.copy(target).addScaledVector(dir, dist);
    this.camera.near = Math.max(0.5, dist / 200);
    this.camera.far = dist * 20 + sphere.radius * 4;
    this.camera.updateProjectionMatrix();
    if (this.controls) {
      this.controls.target.copy(target);
      this.controls.minDistance = Math.max(2, sphere.radius * 0.2);
      this.controls.maxDistance = dist * 8;
      this.controls.update();
    }
    this.render();
  }

  private stopPixelRatio: (() => void) | null = null;

  private resize(): void {
    const w = Math.max(1, this.viewport.clientWidth);
    const hgt = Math.max(1, this.viewport.clientHeight);
    if (this.renderer) {
      const ratio = Math.min(window.devicePixelRatio || 1, 2);
      if (this.renderer.getPixelRatio() !== ratio) this.renderer.setPixelRatio(ratio);
      this.renderer.setSize(w, hgt, false);
      this.renderer.domElement.style.width = `${w}px`;
      this.renderer.domElement.style.height = `${hgt}px`;
    }
    this.camera.aspect = w / hgt;
    this.camera.updateProjectionMatrix();
    if (this.planMode) this.drawPlan();
    else if (this.framed && !this.userMoved) this.fill();
    else this.render();
  }

  render(): void {
    if (this.disposed || !this.renderer || this.planMode) return;
    const bg = cssVar('--preview-bg', '#ffffff');
    this.renderer.setClearColor(bg, 1);
    this.renderer.render(this.scene, this.camera);
    this.placeLabels();
  }

  private placeLabels(): void {
    const w = this.viewport.clientWidth;
    const hgt = this.viewport.clientHeight;
    for (const l of this.labels) {
      const p = l.at.clone().project(this.camera);
      let visible = p.z < 1 && p.z > -1;
      // Only the side of the wall the camera is on is labelled (unless the wall is see-through).
      if (visible && this.technique !== 'glass') visible = this.camera.position.clone().sub(l.base).dot(l.normal) > 0;
      l.el.hidden = !visible;
      if (!visible) continue;
      l.el.style.left = `${((p.x + 1) / 2) * w}px`;
      l.el.style.top = `${((1 - p.y) / 2) * hgt}px`;
    }
  }

  // ---------------------------------------------------------------- plan view

  private wirePlanMouse(canvas: HTMLCanvasElement): void {
    canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        const v = this.planView;
        if (!v) return;
        const r = canvas.getBoundingClientRect();
        const mx = e.clientX - r.left;
        const my = e.clientY - r.top;
        const px = v.cx + (mx - r.width / 2) / v.zoom;
        const py = v.cy + (my - r.height / 2) / v.zoom;
        const k = Math.exp(-e.deltaY * 0.0015);
        v.zoom = Math.max(0.05, Math.min(20, v.zoom * k));
        v.cx = px - (mx - r.width / 2) / v.zoom;
        v.cy = py - (my - r.height / 2) / v.zoom;
        this.drawPlan();
      },
      { passive: false },
    );
    canvas.addEventListener('pointerdown', (e) => {
      const v = this.planView;
      if (!v || e.button !== 0) return;
      canvas.setPointerCapture(e.pointerId);
      let last = { x: e.clientX, y: e.clientY };
      const move = (ev: PointerEvent): void => {
        v.cx -= (ev.clientX - last.x) / v.zoom;
        v.cy -= (ev.clientY - last.y) / v.zoom;
        last = { x: ev.clientX, y: ev.clientY };
        this.drawPlan();
      };
      const up = (): void => {
        canvas.removeEventListener('pointermove', move);
        canvas.removeEventListener('pointerup', up);
        canvas.removeEventListener('pointercancel', up);
      };
      canvas.addEventListener('pointermove', move);
      canvas.addEventListener('pointerup', up);
      canvas.addEventListener('pointercancel', up);
    });
  }

  private drawPlan(): void {
    const canvas = this.planCanvas;
    if (!canvas || !this.planMode || this.disposed) return;
    const w = Math.max(1, this.viewport.clientWidth);
    const hgt = Math.max(1, this.viewport.clientHeight);
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(hgt * dpr);
    canvas.style.width = `${w}px`;
    canvas.style.height = `${hgt}px`;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    beginFrame(ctx, dpr);
    ctx.fillStyle = cssVar('--preview-bg', '#ffffff');
    ctx.fillRect(0, 0, w, hgt);
    const prims = this.lineWeights
      ? this.prims
      : this.prims.map((p) => ('stroke' in p && p.stroke ? ({ ...p, stroke: { ...p.stroke, width: 1, planWidth: undefined } } as Prim) : p));
    if (!this.planView) {
      const b = primBounds(prims.filter((p) => p.k !== 'text')) ?? primBounds(prims);
      if (!b) return;
      const pad = 24;
      const bw = Math.max(b.maxX - b.minX, 1);
      const bh = Math.max(b.maxY - b.minY, 1);
      this.planView = {
        zoom: Math.max(0.05, Math.min((w - pad * 2) / bw, (hgt - pad * 2) / bh, 12)),
        cx: (b.minX + b.maxX) / 2,
        cy: (b.minY + b.maxY) / 2,
      };
    }
    const v = this.planView;
    const origin = { x: v.cx - w / 2 / v.zoom, y: v.cy - hgt / 2 / v.zoom };
    // Text stays legible at any preview scale (e.g. the numbers of a long dimension string).
    const legible = prims.map((p) => (p.k === 'text' && p.px === undefined && p.size * v.zoom < 7 ? ({ ...p, px: 7 } as Prim) : p));
    renderPrims(ctx, legible, { zoom: v.zoom, origin }, { highlight: this.color ? undefined : '#000000', onImageLoad: () => this.drawPlan() });
  }

  // ---------------------------------------------------------------- cleanup

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.resizeObs?.disconnect();
    this.stopPixelRatio?.();
    this.controls?.dispose();
    this.clearContent();
    if (this.renderer) {
      this.renderer.dispose();
      this.renderer.forceContextLoss();
      this.renderer.domElement.remove();
      this.renderer = null;
    }
  }
}

/** A known rendering technique ('standard' for anything else). */
export function validTechnique(v: unknown): PreviewTechnique {
  return TECHNIQUES.some((t) => t.id === v) ? (v as PreviewTechnique) : 'standard';
}

/**
 * The preview camera's direction for an object turned `rotation` (plan
 * radians, clockwise on screen): its front (local +y in plan, world
 * (-sin, 0, cos)), from the front-right and a little above.
 */
export function frontView(rotation: number): THREE.Vector3 {
  const s = Math.sin(rotation);
  const c = Math.cos(rotation);
  const front = new THREE.Vector3(-s, 0, c);
  const right = new THREE.Vector3(c, 0, s);
  return front.addScaledVector(right, 0.8).add(new THREE.Vector3(0, 0.55, 0)).normalize();
}

/**
 * Keys ("type:id") of what a preview of `refs` shows: the objects, and a
 * wall's doors and windows. A room is shown with the walls around it and
 * the doors and windows in the parts of them it runs along (a wall others
 * tee into stays whole and faces several rooms, as in Chief).
 */
export function previewKeysOf(store: PlanStore, refs: EntityRef[]): Set<string> {
  const keys = new Set(refs.map(keyOf));
  const walls = new Set(refs.filter((r) => r.type === 'wall').map((r) => r.id));
  const spans: RoomEdge[] = [];
  for (const r of refs) {
    if (r.type !== 'room') continue;
    const room = store.room(r.id);
    for (const id of room?.wallIds ?? []) keys.add(`wall:${id}`);
    spans.push(...(room?.edges ?? []));
  }
  for (const o of store.data.openings) {
    if (walls.has(o.wallId) || spans.some((e) => e.wallId === o.wallId && o.offset >= e.s0 - 0.5 && o.offset <= e.s1 + 0.5)) keys.add(`opening:${o.id}`);
  }
  return keys;
}

/**
 * The plan as the preview's builders see it: every collection that holds
 * one of the previewed objects holds only those (other keys are shared).
 */
export function narrowPlan(d: PlanData, ids: Set<string>): PlanData {
  const out: Record<string, unknown> = { ...(d as unknown as Record<string, unknown>) };
  for (const [k, v] of Object.entries(out)) {
    if (k === 'levels' || !Array.isArray(v) || !v.length) continue;
    const isEntity = (x: unknown): x is { id: string } => !!x && typeof x === 'object' && typeof (x as { id?: unknown }).id === 'string';
    if (!v.some((x) => isEntity(x) && ids.has(x.id))) continue;
    out[k] = v.filter((x) => isEntity(x) && ids.has(x.id));
  }
  return out as unknown as PlanData;
}

/** Material-painter surface keys of a mesh (its own and per material group). */
function surfaceKeys(mesh: THREE.Mesh): string[] {
  const u = mesh.userData as { surface?: unknown; surfaces?: unknown };
  const out: string[] = [];
  if (typeof u.surface === 'string') out.push(u.surface);
  if (u.surfaces && typeof u.surfaces === 'object') for (const v of Object.values(u.surfaces as Record<string, unknown>)) if (typeof v === 'string') out.push(v);
  return out;
}
