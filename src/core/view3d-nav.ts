// Camera navigation in 3D views, the Chief Architect way [M p.1160-1164]:
//
// - Move Camera With Mouse: Mouse-Orbit, Mouse-Pan, Mouse-Dolly and
//   Mouse-Tilt (left-drag = the mode, right-drag = its secondary behaviour),
//   3D Center Camera on Point and 3D Focus on Object (click once). Each view
//   tab keeps its own mode: Full Cameras open in Mouse-Dolly, overviews in
//   Mouse-Orbit (UI-REFERENCE §6.2). The middle button pans and the wheel moves
//   the camera toward the pointer.
// - Move Camera With Keyboard: the arrow keys move the camera in the tab's
//   Keyboard mode (Orbit, Pan, Dolly, Tilt) by the camera's Incremental Move
//   Distance and Rotate Angle; with something selected they nudge it relative
//   to the clicked surface instead.
// - 3D > Move Camera, Orbit Camera and Tilt Camera commands.
// - Full Cameras bump off walls and climb stairs (Camera Bumps Off Walls).
// - Click-to-place tools (library objects, doors, windows, cabinets) work in
//   camera views: the click is handed to the tool at the plan point where the
//   pointer ray hits a wall (on the clicked face) or a floor.

import * as THREE from 'three';
import type { App } from './app';
import type { EntityRef } from './drawing';
import type { Vec2 } from './geometry';
import { closestOnSegment, dist } from './geometry';
import {
  catalog,
  entityTypes,
  registerCommand,
  registerEditTool,
  registerFeature,
  tools,
  type MeshMeta,
  type SnapResult,
  type Tool,
  type ToolPointer,
} from './registry';
import { CAMERA_MOVE_STEP, CAMERA_ROTATE_STEP, type SavedCamera } from './shared';
import type { Hit3D, View3D } from './view3d';

export type MouseMode = 'orbit' | 'pan' | 'dolly' | 'tilt';
export type KeyMode = 'orbit' | 'pan' | 'dolly' | 'tilt';
type ClickMode = 'center' | 'focus';

interface TabNav {
  mouse: MouseMode;
  key: KeyMode;
}

/** Tool groups whose tools are click-to-place and so also work in camera views. */
const PLACE_GROUPS = new Set(['doors', 'windows', 'cabinets']);
const PLACE_TOOLS = new Set(['place-object']);
/** Radius a Full Camera keeps from walls when it bumps off them. */
const CAMERA_RADIUS = 9;
const STEP_UP = 14;
const DRAG_PX = 4;

/** A tool that is used by clicking once where something goes (see Tool.place3d). */
export function isPlaceTool(t: Tool | undefined): boolean {
  if (!t) return false;
  const own = (t as Tool & { place3d?: boolean }).place3d;
  if (own !== undefined) return own;
  return PLACE_TOOLS.has(t.id) || (!!t.group && PLACE_GROUPS.has(t.group));
}

// Placement tools stay in a camera tab when chosen there (App.setTool keeps tools with views '3d').
tools.onChange(() => {
  for (const t of tools.all()) {
    if (!isPlaceTool(t)) continue;
    const views = t.views ?? ['plan'];
    if (!views.includes('3d')) t.views = [...new Set([...views, 'plan' as const, '3d' as const])];
  }
});

export class View3DNav {
  /** Per view tab (by tab id): the mouse and keyboard modes. */
  private tabs = new Map<string, TabNav>();
  /** Fallback when the app has no view tabs (tests, embedding). */
  private plain: TabNav = { mouse: 'orbit', key: 'orbit' };
  private click: ClickMode | null = null;
  private drag: {
    button: number;
    x: number;
    y: number;
    lastX: number;
    lastY: number;
    moved: boolean;
    action: MouseMode | null;
    lastT: number;
    vx: number;
  } | null = null;
  /** Mouse-Orbit "throw": keep spinning (radians per second) until the next click. */
  private spin = 0;
  private suppressMenu = false;
  private hover: { x: number; y: number } | null = null;
  private hoverQueued = false;
  private marker: THREE.Object3D | null = null;
  private ghost: { key: string; obj: THREE.Object3D } | null = null;
  private readonly ghostMat = new THREE.MeshBasicMaterial({ color: '#2f7de1', transparent: true, opacity: 0.35, depthWrite: false });

  constructor(
    private v: View3D,
    private app: App,
  ) {
    const orbit = v.orbit as unknown as { mouseButtons: Record<string, number | null> };
    // Left and right drags are ours; OrbitControls keeps the middle button (pan) and touch.
    // (Assignments from elsewhere are ignored so they cannot bring its left-drag back.)
    const buttons = { LEFT: null, MIDDLE: THREE.MOUSE.PAN, RIGHT: null };
    Object.defineProperty(orbit, 'mouseButtons', { get: () => buttons, set: () => {}, configurable: true });

    const el = v.renderer.domElement;
    el.addEventListener('pointerdown', (e) => this.onDown(e));
    window.addEventListener('pointermove', (e) => this.onMove(e));
    window.addEventListener('pointerup', (e) => this.onUp(e));
    el.addEventListener('pointerleave', () => this.clearHover());
    el.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    el.addEventListener(
      'contextmenu',
      (e) => {
        // A right-drag that moved the camera is not a right-click.
        if (!this.suppressMenu) return;
        this.suppressMenu = false;
        e.preventDefault();
        e.stopImmediatePropagation();
      },
      true,
    );
    window.addEventListener('keydown', (e) => this.onKey(e), true);
    app.editor?.onToolChange(() => this.clearHover());
  }

  // ---------------------------------------------------------------- state

  private tabInfo(): { id: string; kind: string; camId?: string | null } | null {
    try {
      return this.app.views?.active ?? null;
    } catch {
      return null;
    }
  }

  private state(): TabNav {
    const t = this.tabInfo();
    if (!t) return this.plain;
    let s = this.tabs.get(t.id);
    if (!s) {
      // Chief: Full Camera views open with Mouse-Dolly, overviews with Mouse-Orbit.
      const cam = t.kind === 'camera' || t.kind === 'walk';
      const ortho = t.kind === 'elevation';
      s = cam ? { mouse: 'dolly', key: 'dolly' } : ortho ? { mouse: 'orbit', key: 'pan' } : { mouse: 'orbit', key: 'orbit' };
      this.tabs.set(t.id, s);
    }
    return s;
  }

  /** The active tab's Move Camera With Mouse mode. */
  get mouseMode(): MouseMode {
    return this.state().mouse;
  }
  setMouseMode(m: MouseMode): void {
    this.state().mouse = m;
    this.click = null;
    this.spin = 0;
    this.v.renderer.domElement.style.cursor = '';
  }

  /** The active tab's Move Camera With Keyboard mode. */
  get keyMode(): KeyMode {
    return this.state().key;
  }
  setKeyMode(m: KeyMode): void {
    this.state().key = m;
  }

  /** The pending one-click mode (3D Center Camera on Point / 3D Focus on Object). */
  get clickMode(): ClickMode | null {
    return this.click;
  }
  setClickMode(m: ClickMode | null): void {
    this.click = m;
    this.v.renderer.domElement.style.cursor = m ? 'crosshair' : '';
  }

  /** Is a 3D view tab showing, with the camera ours to move (not walking, not playing back)? */
  get active(): boolean {
    const t = this.tabInfo();
    if (t && !['camera', 'overview', 'elevation', 'raytrace', 'walk'].includes(t.kind)) return false;
    return this.v.mode !== 'walk' && this.v.orbit.enabled && this.v.visible;
  }

  /** A Full Camera view (bumps off walls, climbs stairs). */
  private get fullCamera(): boolean {
    return this.tabInfo()?.kind === 'camera' && !this.v.orthoCamera;
  }

  /** Orthographic views only orbit in an Orthographic Overview [M p.1162]. */
  private canOrbit(): boolean {
    if (!this.v.orthoCamera) return true;
    return this.tabInfo()?.kind === 'overview' && this.v.orbit.enableRotate !== false;
  }

  private savedCamera(): SavedCamera | undefined {
    const id = this.tabInfo()?.camId;
    return id ? (this.app.store.data.cameras ?? []).find((c) => c.id === id) : undefined;
  }

  /** Incremental Move Distance (inches) for the active view. */
  moveStep(): number {
    const s = Number(this.savedCamera()?.moveStep);
    if (Number.isFinite(s) && s > 0) return s;
    if (this.fullCamera) return CAMERA_MOVE_STEP;
    // Overviews look at the whole model: step a twentieth of the line of sight.
    return Math.max(CAMERA_MOVE_STEP, this.lineOfSight() / 20);
  }

  /** Incremental Rotate Angle (radians) for the active view. */
  rotateStep(): number {
    const s = Number(this.savedCamera()?.rotateStep);
    return THREE.MathUtils.degToRad(Number.isFinite(s) && s > 0 ? s : CAMERA_ROTATE_STEP);
  }

  private lineOfSight(): number {
    return this.v.camera.position.distanceTo(this.v.orbit.target);
  }

  /** Camera Bumps Off Walls (3D View Defaults; default on). */
  private bumps(): boolean {
    const cd = (this.app.store.data.settings as { cameraDefaults?: { bumpsOffWalls?: unknown } }).cameraDefaults;
    return cd?.bumpsOffWalls !== false;
  }

  // ---------------------------------------------------------------- per frame

  tick(dt: number): void {
    const v = this.v;
    if (!this.active) {
      this.spin = 0;
      return;
    }
    // Our moves turn the camera freely; keep OrbitControls from clamping them back.
    if (!v.orthoCamera) {
      v.orbit.enableZoom = false;
      if (v.orbit.maxPolarAngle < Math.PI - 0.02) v.orbit.maxPolarAngle = Math.PI - 0.02;
      if (v.orbit.minDistance > 1) v.orbit.minDistance = 1;
    } else v.orbit.enableZoom = true;
    if (this.spin && !this.drag) {
      this.orbitBy(this.spin * dt, 0);
      v.requestRender();
    }
  }

  // ---------------------------------------------------------------- camera moves

  private get cam(): THREE.Camera {
    return this.v.camera;
  }

  private changed(): void {
    const v = this.v;
    this.cam.updateMatrixWorld();
    v.orbit.dispatchEvent({ type: 'change' } as never);
    v.requestRender();
  }

  /** Tell listeners (view tabs, saved-view refit) that the user moved the camera. */
  private started(): void {
    this.v.orbit.dispatchEvent({ type: 'start' } as never);
  }

  private basis(): { fwd: THREE.Vector3; flat: THREE.Vector3; right: THREE.Vector3; up: THREE.Vector3 } {
    const cam = this.cam;
    const fwd = new THREE.Vector3().subVectors(this.v.orbit.target, cam.position);
    if (fwd.lengthSq() < 1e-9) cam.getWorldDirection(fwd);
    fwd.normalize();
    const flat = new THREE.Vector3(fwd.x, 0, fwd.z);
    if (flat.lengthSq() < 1e-9) {
      // Looking straight down/up: use the camera's up vector projected on the ground.
      flat.set(0, 1, 0).applyQuaternion(cam.quaternion);
      flat.y = 0;
      if (flat.lengthSq() < 1e-9) flat.set(0, 0, -1);
    }
    flat.normalize();
    const right = new THREE.Vector3(-flat.z, 0, flat.x);
    const up = new THREE.Vector3(0, 1, 0).applyQuaternion(cam.quaternion).normalize();
    return { fwd, flat, right, up };
  }

  /**
   * Move the camera and its focal point by a world vector. A Full Camera with
   * Camera Bumps Off Walls stops at walls (sliding along them) and steps up
   * and down stairs and floors.
   */
  moveBy(delta: THREE.Vector3): void {
    const cam = this.cam;
    const target = this.v.orbit.target;
    if (this.fullCamera && this.bumps() && (delta.x !== 0 || delta.z !== 0)) {
      const eye = this.v.eyeHeight;
      const len = Math.hypot(delta.x, delta.z);
      const steps = Math.min(256, Math.max(1, Math.ceil(len / 4)));
      const sx = delta.x / steps;
      const sz = delta.z / steps;
      let feet = this.v.groundBelow({ x: cam.position.x, y: cam.position.z }, cam.position.y - eye);
      for (let i = 0; i < steps; i++) {
        const p = cam.position;
        const nx = p.x + sx;
        const nz = p.z + sz;
        const tryMove = (x: number, z: number): boolean => !this.v.blockedAt(x, z, feet, feet + eye, CAMERA_RADIUS);
        let mx = 0;
        let mz = 0;
        if (tryMove(nx, nz)) {
          mx = sx;
          mz = sz;
        } else if (tryMove(nx, p.z)) mx = sx;
        else if (tryMove(p.x, nz)) mz = sz;
        else break;
        p.x += mx;
        p.z += mz;
        target.x += mx;
        target.z += mz;
        // Climb or descend to the floor (a stair tread, the next floor, the ground) under the new spot.
        const next = this.v.groundBelow({ x: p.x, y: p.z }, feet);
        if (Math.abs(next - feet) > 0.01 && next - feet <= STEP_UP) {
          const dy = next - feet;
          p.y += dy;
          target.y += dy;
          feet = next;
        }
      }
      if (delta.y) {
        cam.position.y += delta.y;
        target.y += delta.y;
      }
    } else {
      cam.position.add(delta);
      target.add(delta);
    }
    this.changed();
  }

  /** Rotate the camera about the focal point (Orbit Camera): yaw > 0 moves it to its left, pitch > 0 up. */
  orbitBy(yaw: number, pitch: number, maxPolar = Math.PI - 0.02): void {
    if (!this.canOrbit()) return;
    const cam = this.cam;
    const target = this.v.orbit.target;
    const offset = new THREE.Vector3().subVectors(cam.position, target);
    const s = new THREE.Spherical().setFromVector3(offset);
    s.theta -= yaw;
    s.phi = THREE.MathUtils.clamp(s.phi - pitch, 0.02, Math.max(0.03, maxPolar));
    offset.setFromSpherical(s);
    cam.position.copy(target).add(offset);
    cam.lookAt(target);
    this.changed();
  }

  /** Change the direction the camera looks without moving it (Tilt / Turn Camera): yaw > 0 turns right, pitch > 0 looks up. */
  tiltBy(yaw: number, pitch: number): void {
    if (this.v.orthoCamera) return;
    const cam = this.cam;
    const target = this.v.orbit.target;
    const offset = new THREE.Vector3().subVectors(target, cam.position);
    if (offset.lengthSq() < 1e-6) offset.set(0, 0, -120);
    const s = new THREE.Spherical().setFromVector3(offset);
    s.theta -= yaw;
    s.phi = THREE.MathUtils.clamp(s.phi - pitch, 0.02, Math.PI - 0.02);
    offset.setFromSpherical(s);
    target.copy(cam.position).add(offset);
    cam.lookAt(target);
    this.changed();
  }

  /** Move the camera along its line of sight toward (positive) or away from the focal point, never past it. */
  orbitDistance(by: number): void {
    const cam = this.cam;
    const target = this.v.orbit.target;
    if (this.v.orthoCamera) {
      const o = this.v.orthoCamera;
      o.zoom = THREE.MathUtils.clamp(o.zoom * (by > 0 ? 1.15 : 1 / 1.15), 0.01, 500);
      o.updateProjectionMatrix();
      this.changed();
      return;
    }
    const offset = new THREE.Vector3().subVectors(cam.position, target);
    const d = offset.length();
    const next = Math.max(6, d - by);
    if (d < 1e-6) {
      cam.getWorldDirection(offset).negate();
      if (offset.lengthSq() < 1e-6) offset.set(0, 0, 1);
    }
    offset.setLength(next);
    cam.position.copy(target).add(offset);
    this.changed();
  }

  /** Move Camera commands: right/up/forward in steps of the Incremental Move Distance. */
  move(right: number, up: number, forward: number): void {
    if (this.v.orthoCamera) {
      // Ortho views pan in the view plane.
      const b = this.basis();
      const h = (this.v.orthoCamera.top - this.v.orthoCamera.bottom) / this.v.orthoCamera.zoom;
      const step = h / 10;
      this.moveBy(b.right.clone().multiplyScalar(right * step).addScaledVector(b.up, up * step));
      return;
    }
    const step = this.moveStep();
    const b = this.basis();
    this.moveBy(b.right.clone().multiplyScalar(right * step).add(new THREE.Vector3(0, up * step, 0)).addScaledVector(b.flat, forward * step));
  }

  /** Aim the camera at a point without moving it (3D Center Camera on Point). */
  centerOn(point: THREE.Vector3): void {
    const cam = this.cam;
    this.started();
    const d = Math.max(24, cam.position.distanceTo(point));
    if (this.v.orthoCamera) {
      const shift = new THREE.Vector3().subVectors(point, this.v.orbit.target);
      const b = this.basis();
      const along = b.fwd.clone().multiplyScalar(shift.dot(b.fwd));
      shift.sub(along);
      cam.position.add(shift);
      this.v.orbit.target.add(shift);
    } else {
      this.v.orbit.target.copy(point);
      if (cam.position.distanceTo(point) < 1) this.v.orbit.target.add(new THREE.Vector3(0, 0, -d));
      cam.lookAt(this.v.orbit.target);
    }
    this.changed();
  }

  /** Frame a box from the current direction (3D Focus on Object): position, direction, focal point and line of sight change. */
  focusBox(box: THREE.Box3): void {
    if (box.isEmpty()) return;
    const cam = this.cam;
    this.started();
    const center = box.getCenter(new THREE.Vector3());
    const size = box.getSize(new THREE.Vector3());
    const dir = new THREE.Vector3().subVectors(cam.position, this.v.orbit.target).normalize();
    if (!Number.isFinite(dir.x) || dir.lengthSq() < 1e-9) dir.set(-0.5, 0.4, 1).normalize();
    if (this.v.orthoCamera) {
      const o = this.v.orthoCamera;
      const h = Math.max(size.x, size.y, size.z) * 1.6;
      o.zoom = THREE.MathUtils.clamp((o.top - o.bottom) / Math.max(h, 1), 0.01, 500);
      o.updateProjectionMatrix();
      const shift = new THREE.Vector3().subVectors(center, this.v.orbit.target);
      cam.position.add(shift);
      this.v.orbit.target.copy(center);
    } else {
      const pc = cam as THREE.PerspectiveCamera;
      const r = Math.max(size.length() / 2, 6);
      const fov = THREE.MathUtils.degToRad(pc.fov);
      const fit = Math.min(fov, 2 * Math.atan(Math.tan(fov / 2) * pc.aspect));
      const d = (r / Math.sin(fit / 2)) * 1.1;
      this.v.orbit.target.copy(center);
      cam.position.copy(center).addScaledVector(dir, d);
      cam.lookAt(center);
    }
    this.changed();
  }

  /** Frame entities (Focus on Selected): the meshes that belong to the refs. */
  focusOn(refs: EntityRef[]): boolean {
    const keys = new Set(refs.map((r) => `${r.type}:${r.id}`));
    const box = new THREE.Box3();
    this.v.ensureBuilt();
    this.v.root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      const ref = (mesh.userData as MeshMeta).ref;
      if (mesh.isMesh && ref && keys.has(`${ref.type}:${ref.id}`)) box.expandByObject(mesh);
    });
    if (box.isEmpty()) return false;
    this.focusBox(box);
    return true;
  }

  // ---------------------------------------------------------------- mouse

  private onDown(e: PointerEvent): void {
    this.spin = 0;
    if (!this.active || (e.button !== 0 && e.button !== 2)) return;
    const s = this.state();
    let action: MouseMode | null;
    if (e.button === 0) action = s.mouse;
    else {
      // Right-drag: Orbit and Dolly tilt, Pan and Tilt orbit [M p.1162].
      action = s.mouse === 'orbit' || s.mouse === 'dolly' ? 'tilt' : 'orbit';
    }
    // Orthographic views: only Mouse-Orbit, and only in an Orthographic Overview [M p.1162]; the
    // middle button still pans and the wheel zooms.
    if (this.v.orthoCamera && !(action === 'orbit' && this.canOrbit())) action = null;
    this.drag = { button: e.button, x: e.clientX, y: e.clientY, lastX: e.clientX, lastY: e.clientY, moved: false, action, lastT: performance.now(), vx: 0 };
    this.suppressMenu = false;
  }

  private onMove(e: PointerEvent): void {
    const d = this.drag;
    if (!d) {
      if (e.target === this.v.renderer.domElement && e.buttons === 0) this.queueHover(e);
      return;
    }
    if (!this.active) {
      this.drag = null;
      return;
    }
    const dx = e.clientX - d.lastX;
    const dy = e.clientY - d.lastY;
    if (!d.moved) {
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) < DRAG_PX) return;
      d.moved = true;
      if (d.button === 2) this.suppressMenu = true;
      if (d.action) this.started();
    }
    d.lastX = e.clientX;
    d.lastY = e.clientY;
    const now = performance.now();
    const h = Math.max(1, this.v.renderer.domElement.clientHeight);
    switch (d.action) {
      case 'orbit': {
        const k = (Math.PI * 1.5) / h;
        const yaw = dx * k;
        // Overviews stay above the ground; cameras may orbit below the focal point.
        this.orbitBy(yaw, dy * k, this.fullCamera ? Math.PI - 0.02 : Math.PI / 2 - 0.02);
        const dt = Math.max(1, now - d.lastT) / 1000;
        d.vx = d.vx * 0.5 + (yaw / dt) * 0.5;
        break;
      }
      case 'tilt': {
        const k = (THREE.MathUtils.degToRad((this.cam as THREE.PerspectiveCamera).fov ?? 55) * 1.2) / h;
        this.tiltBy(dx * k, -dy * k);
        break;
      }
      case 'pan': {
        // The point at the focal distance follows the pointer.
        const b = this.basis();
        let perPx: number;
        if (this.v.orthoCamera) {
          const o = this.v.orthoCamera;
          perPx = (o.top - o.bottom) / o.zoom / h;
        } else {
          const fov = THREE.MathUtils.degToRad((this.cam as THREE.PerspectiveCamera).fov);
          perPx = (2 * this.lineOfSight() * Math.tan(fov / 2)) / h;
        }
        this.moveBy(b.right.clone().multiplyScalar(-dx * perPx).addScaledVector(b.up, dy * perPx));
        break;
      }
      case 'dolly': {
        // Up/down: forward/back; left/right: turn the camera [M p.1162].
        if (Math.abs(dy) > 0) {
          const speed = THREE.MathUtils.clamp(this.lineOfSight() * 0.01, 1, 40) * (e.shiftKey ? 3 : 1);
          const b = this.basis();
          this.moveBy(b.flat.clone().multiplyScalar(-dy * speed));
        }
        if (Math.abs(dx) > 0) {
          const k = (THREE.MathUtils.degToRad((this.cam as THREE.PerspectiveCamera).fov ?? 55) * 1.2) / h;
          this.tiltBy(dx * k, 0);
        }
        break;
      }
    }
    d.lastT = now;
  }

  private onUp(e: PointerEvent): void {
    const d = this.drag;
    if (!d || e.button !== d.button) return;
    this.drag = null;
    if (!d.moved) return;
    this.v.orbit.dispatchEvent({ type: 'end' } as never);
    // Mouse-Orbit throw: released while still moving keeps the view spinning until the next click.
    if (d.action === 'orbit' && d.button === 0 && performance.now() - d.lastT < 60 && Math.abs(d.vx) > 0.6) this.spin = THREE.MathUtils.clamp(d.vx, -3, 3);
  }

  private onWheel(e: WheelEvent): void {
    if (!this.active || this.v.orthoCamera) return;
    e.preventDefault();
    this.spin = 0;
    const cam = this.cam as THREE.PerspectiveCamera;
    // Zoom by moving the camera toward the pointer, faster the farther the surface under it [M p.1161].
    const rect = this.v.renderer.domElement.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;
    const ndc = new THREE.Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, cam);
    const hit = this.v.raycast(e.clientX, e.clientY);
    const surface = hit ? hit.hit.distance : this.lineOfSight();
    let step = THREE.MathUtils.clamp(surface * 0.15, 2, 4000);
    if (e.shiftKey) step *= 3;
    if (e.ctrlKey) step *= 0.3;
    const lines = e.deltaMode === 1 ? e.deltaY / 3 : e.deltaMode === 2 ? e.deltaY * 10 : e.deltaY / 100;
    const amount = -THREE.MathUtils.clamp(lines, -5, 5) * step;
    if (amount > 0 && hit) {
      // Never zoom through the surface under the pointer.
      const max = Math.max(0, hit.hit.distance - 6);
      if (amount > max && max < 1) return;
    }
    this.started();
    const delta = ray.ray.direction.clone().multiplyScalar(amount > 0 && hit ? Math.min(amount, Math.max(0, hit.hit.distance - 6)) : amount);
    if (this.fullCamera) delta.y = 0; // a Full Camera keeps its height (use Move Camera Up/Down)
    this.moveBy(delta);
  }

  // ---------------------------------------------------------------- clicks

  /** A left click in a 3D view: one-click modes and 3D placement come before selection. Returns true if used. */
  handleClick(e: PointerEvent): boolean {
    if (!this.active) return false;
    if (this.click) {
      const mode = this.click;
      this.setClickMode(null);
      const h = this.v.raycast(e.clientX, e.clientY);
      if (!h) return true;
      if (mode === 'center') this.centerOn(h.hit.point.clone());
      else if (!(h.meta.ref && this.focusOn([h.meta.ref]))) this.focusBox(new THREE.Box3().setFromObject(h.hit.object));
      return true;
    }
    const tool = tools.get(this.app.tool);
    if (!isPlaceTool(tool)) return false;
    const place = this.placePoint(e.clientX, e.clientY);
    if (!place) {
      this.app.ui?.setHint?.('Click on a wall or a floor to place it there.');
      return true;
    }
    if (place.levelId !== this.app.levelId) this.app.setLevel(place.levelId);
    const ptr = this.pointer(e, place.p, place.wallId);
    try {
      tool!.pointerMove?.(this.app, ptr);
      tool!.pointerDown?.(this.app, ptr);
      tool!.pointerUp?.(this.app, ptr);
    } catch (err) {
      console.error(err);
    }
    this.queueHover(e);
    return true;
  }

  /** Where a placement tool would act for a pointer position: a plan point on the level that was hit. */
  placePoint(clientX: number, clientY: number): { p: Vec2; levelId: string; wallId?: string; hit: Hit3D } | null {
    const h = this.v.raycast(clientX, clientY);
    if (!h) return null;
    const store = this.app.store;
    const pt = h.hit.point;
    const ref = h.meta.ref;
    let levelId = h.meta.levelId;
    let p: Vec2 = { x: pt.x, y: pt.z };
    let wallId: string | undefined;
    const wall = ref?.type === 'wall' ? store.wall(ref.id) : undefined;
    if (wall) {
      levelId = wall.levelId;
      wallId = wall.id;
      // Just outside the clicked face, so wall-mounted items back onto that side.
      const c = closestOnSegment(p, wall.a, wall.b);
      const L = dist(wall.a, wall.b);
      const n = L > 1e-6 ? { x: -(wall.b.y - wall.a.y) / L, y: (wall.b.x - wall.a.x) / L } : { x: 0, y: 1 };
      const side = (h.normal.x * n.x + h.normal.z * n.y) >= 0 ? 1 : -1;
      const off = wall.thickness / 2 + 0.5;
      p = { x: c.point.x + n.x * off * side, y: c.point.y + n.y * off * side };
    } else if (ref?.type === 'opening') {
      const o = store.opening(ref.id);
      const w = o ? store.wall(o.wallId) : undefined;
      if (w) {
        levelId = w.levelId;
        wallId = w.id;
        p = closestOnSegment(p, w.a, w.b).point;
      }
    }
    if (!levelId || !store.level(levelId)) {
      // The level whose floor is the highest at or below the point.
      let best = -Infinity;
      for (const l of store.data.levels) {
        if (l.elevation <= pt.y + 1 && l.elevation > best) {
          best = l.elevation;
          levelId = l.id;
        }
      }
      levelId ??= this.app.levelId;
    }
    return { p, levelId: levelId!, wallId, hit: h };
  }

  /** A ToolPointer for a plan point found in 3D (snapping keeps the point: it is already where the user clicked). */
  private pointer(e: { clientX: number; clientY: number; button?: number; shiftKey: boolean; ctrlKey: boolean; altKey: boolean; metaKey?: boolean }, p: Vec2, wallId?: string): ToolPointer {
    const ed = this.app.editor;
    return {
      p,
      screen: ed ? ed.planToScreen(p) : { x: 0, y: 0 },
      button: e.button ?? 0,
      shift: e.shiftKey,
      ctrl: e.ctrlKey || !!e.metaKey,
      alt: e.altKey,
      snap: (): SnapResult => ({ point: { ...p }, kind: wallId ? 'wall' : 'none', wallId }),
    };
  }

  private queueHover(e: PointerEvent): void {
    if (!this.active || !isPlaceTool(tools.get(this.app.tool))) {
      if (this.marker || this.ghost) this.clearHover();
      return;
    }
    this.hover = { x: e.clientX, y: e.clientY };
    if (this.hoverQueued) return;
    this.hoverQueued = true;
    requestAnimationFrame(() => {
      this.hoverQueued = false;
      const h = this.hover;
      if (h) this.updateHover(h.x, h.y, e);
    });
  }

  /** Follow the pointer with the placement tool: the tool's own preview, and a marker or ghost model in 3D. */
  private updateHover(x: number, y: number, e: PointerEvent): void {
    const tool = tools.get(this.app.tool);
    if (!tool || !isPlaceTool(tool)) return this.clearHover();
    const place = this.placePoint(x, y);
    if (!place) return this.clearHover();
    if (place.levelId !== this.app.levelId) this.app.setLevel(place.levelId);
    try {
      tool.pointerMove?.(this.app, this.pointer(e, place.p, place.wallId));
    } catch (err) {
      console.error(err);
    }
    this.app.editor?.requestDraw();
    const preview = tool.id === 'place-object' ? placingPreview() : null;
    if (preview) this.showGhost(preview);
    else this.showMarker(place.hit);
    this.v.requestRender();
  }

  private showMarker(h: Hit3D): void {
    this.removeGhost();
    if (!this.marker) {
      const ring = new THREE.Mesh(new THREE.RingGeometry(3, 4.5, 32), new THREE.MeshBasicMaterial({ color: '#2f7de1', side: THREE.DoubleSide, depthTest: false, transparent: true, opacity: 0.9 }));
      ring.renderOrder = 20;
      const dot = new THREE.Mesh(new THREE.CircleGeometry(1, 16), ring.material);
      dot.renderOrder = 20;
      const g = new THREE.Group();
      g.add(ring, dot);
      g.name = 'placement-marker';
      this.marker = g;
      this.v.scene.add(g);
    }
    const m = this.marker;
    m.position.copy(h.hit.point).addScaledVector(h.normal, 0.3);
    m.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), h.normal);
    m.visible = true;
  }

  private showGhost(o: import('./model').PlacedObject): void {
    if (this.marker) this.marker.visible = false;
    const item = catalog.get(o.catalogId);
    if (!item) return;
    const key = `${o.catalogId}|${o.width}|${o.depth}|${o.height}|${JSON.stringify(o.props ?? {})}`;
    if (!this.ghost || this.ghost.key !== key) {
      this.removeGhost();
      let model: THREE.Object3D;
      try {
        model = item.model(o, ghostKit(this.ghostMat));
      } catch {
        model = new THREE.Mesh(new THREE.BoxGeometry(o.width, o.height, o.depth).translate(0, o.height / 2, 0), this.ghostMat);
      }
      model.traverse((c) => {
        const mesh = c as THREE.Mesh;
        if (mesh.isMesh) {
          mesh.material = this.ghostMat;
          mesh.renderOrder = 15;
          mesh.castShadow = false;
          mesh.raycast = () => {};
        }
      });
      const g = new THREE.Group();
      g.add(model);
      g.name = 'placement-ghost';
      this.ghost = { key, obj: g };
      this.v.scene.add(g);
    }
    const g = this.ghost.obj;
    g.position.set(o.x, this.app.store.elevation(o.levelId) + o.elevation, o.y);
    g.rotation.set(0, -o.rotation, 0);
    g.scale.set(o.mirrored ? -1 : 1, 1, 1);
    this.ghostMat.color.set(placingOk() ? '#2f7de1' : '#c2412d');
  }

  private removeGhost(): void {
    if (!this.ghost) return;
    this.v.scene.remove(this.ghost.obj);
    this.ghost.obj.traverse((c) => {
      const mesh = c as THREE.Mesh;
      if (mesh.isMesh && !mesh.geometry.userData?.shared) mesh.geometry.dispose();
    });
    this.ghost = null;
  }

  private clearHover(): void {
    this.hover = null;
    if (this.marker) {
      this.marker.visible = false;
    }
    this.removeGhost();
    this.v.requestRender();
  }

  // ---------------------------------------------------------------- keys

  private onKey(e: KeyboardEvent): void {
    if (!e.key.startsWith('Arrow') || e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented) return;
    const t = e.target as HTMLElement | null;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable)) return;
    if (document.querySelector('.modal-backdrop, dialog[open]')) return;
    if (!this.active || this.tabInfo()?.kind === 'walk') return;
    const sel = this.app.selection ?? [];
    e.preventDefault();
    e.stopImmediatePropagation();
    if (sel.length) {
      this.nudge(e.key, e.shiftKey);
      return;
    }
    this.spin = 0;
    this.keyMove(e.key);
  }

  /** The arrow keys in the tab's Keyboard mode [M p.1163]. */
  keyMove(key: string): void {
    const mode = this.keyMode;
    const a = this.rotateStep();
    const dirs: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };
    const dir = dirs[key];
    if (!dir) return;
    const [x, y] = dir;
    this.started();
    if (this.v.orthoCamera && mode !== 'orbit') {
      this.move(x, y, 0);
      return;
    }
    switch (mode) {
      case 'orbit':
        if (this.canOrbit()) this.orbitBy(-x * a, y * a);
        else this.move(x, y, 0);
        break;
      case 'pan':
        this.move(x, y, 0);
        break;
      case 'dolly':
        if (y) this.move(0, 0, y);
        if (x) this.tiltBy(x * a, 0);
        break;
      case 'tilt':
        this.tiltBy(x * a, y * a);
        break;
    }
  }

  /**
   * Nudge the selection with an arrow key in 3D, relative to the surface that
   * was clicked [M p.237]: Left/Right along it as seen facing it, Up/Down away
   * from / toward the viewer. Walls only move perpendicular to themselves, so
   * their joins stay square.
   */
  nudge(key: string, further: boolean): void {
    const sel = this.app.selection;
    const step = further ? 12 : Number(this.app.prefs?.get('grid')) || 1;
    // The clicked face's outward normal in plan (x, y), else the direction toward the camera.
    const last = this.v.lastPick;
    const lastSelected = last?.ref && sel.some((r) => r.type === last.ref!.type && r.id === last.ref!.id);
    let n: Vec2;
    if (lastSelected && last && Math.hypot(last.normal.x, last.normal.z) > 0.3) n = { x: last.normal.x, y: last.normal.z };
    else {
      const b = this.basis();
      n = { x: -b.flat.x, y: -b.flat.z };
    }
    const nl = Math.hypot(n.x, n.y) || 1;
    n = { x: n.x / nl, y: n.y / nl };
    // Facing the surface: the viewer's right is the plan normal turned a quarter counter-clockwise on screen.
    const right = { x: n.y, y: -n.x };
    let d: Vec2 = { x: 0, y: 0 };
    if (key === 'ArrowLeft') d = { x: -right.x * step, y: -right.y * step };
    else if (key === 'ArrowRight') d = { x: right.x * step, y: right.y * step };
    else if (key === 'ArrowUp') d = { x: -n.x * step, y: -n.y * step };
    else if (key === 'ArrowDown') d = { x: n.x * step, y: n.y * step };
    if (sel.every((r) => r.type === 'wall')) {
      // Only the part perpendicular to the (first) wall.
      const w = this.app.store.wall(sel[0].id);
      if (w) {
        const L = dist(w.a, w.b) || 1;
        const wn = { x: -(w.b.y - w.a.y) / L, y: (w.b.x - w.a.x) / L };
        const k = d.x * wn.x + d.y * wn.y;
        d = { x: wn.x * k, y: wn.y * k };
      }
    }
    // A surface (or view) within a few degrees of the plan axes nudges exactly along them.
    const round = (x: number): number => (Math.abs(x) < step * 0.05 ? 0 : Math.round(x * 1000) / 1000);
    d = { x: round(d.x), y: round(d.y) };
    if (Math.abs(d.x) + Math.abs(d.y) < 1e-6) return;
    if (!sel.some((r) => entityTypes.get(r.type)?.translate)) return;
    this.app.editor.translateSelection(d);
  }
}

// ---------------------------------------------------------------- placement preview helpers

let placing: { preview: () => import('./model').PlacedObject | null; ok: () => boolean } | null = null;

/** core/catalog.ts hands over its place-object preview (the object that would be placed). */
export function setPlacingSource(src: { preview: () => import('./model').PlacedObject | null; ok: () => boolean }): void {
  placing = src;
}
function placingPreview(): import('./model').PlacedObject | null {
  return placing?.preview() ?? null;
}
function placingOk(): boolean {
  return placing?.ok() ?? true;
}

/** A ModelKit whose parts all use one (ghost) material. */
function ghostKit(mat: THREE.Material): import('./registry').ModelKit {
  const part = (geo: THREE.BufferGeometry): THREE.Mesh => new THREE.Mesh(geo, mat);
  return {
    THREE,
    mat: () => mat,
    box(w, h, dd, x, y, z) {
      const m = part(new THREE.BoxGeometry(Math.max(w, 0.01), Math.max(h, 0.01), Math.max(dd, 0.01)));
      m.position.set(x, y + h / 2, z);
      return m;
    },
    cylinder(rTop, rBottom, h, x, y, z, _slot, segments = 16) {
      const m = part(new THREE.CylinderGeometry(rTop, rBottom, Math.max(h, 0.01), segments));
      m.position.set(x, y + h / 2, z);
      return m;
    },
    sphere(r, x, y, z) {
      const m = part(new THREE.SphereGeometry(r, 12, 8));
      m.position.set(x, y, z);
      return m;
    },
    extrude(outline, depth, z) {
      const shape = new THREE.Shape(outline.map((p) => new THREE.Vector2(p.x, p.y)));
      const geo = new THREE.ExtrudeGeometry(shape, { depth, bevelEnabled: false });
      geo.translate(0, 0, z);
      return part(geo);
    },
    lathe(profile, _slot, segments = 16) {
      return part(new THREE.LatheGeometry(profile.map((p) => new THREE.Vector2(p.x, p.y)), segments));
    },
    group(...children) {
      const g = new THREE.Group();
      for (const c of children) g.add(c);
      return g;
    },
  };
}

// ---------------------------------------------------------------- commands

const nav = (app: App): View3DNav | null => (app.view3d as View3D | undefined)?.nav ?? null;
const navActive = (app: App): boolean => !!nav(app)?.active;
const perspective = (app: App): boolean => navActive(app) && !app.view3d.orthoCamera;

function registerNavCommands(): void {
  const mouseModes: [string, MouseMode, string, string][] = [
    ['view3d.orbit', 'orbit', 'Mouse-Orbit Camera', 'Left-drag orbits the camera around its focal point; right-drag tilts. Release while moving to keep it spinning.'],
    ['view3d.pan', 'pan', 'Mouse-Pan Camera', 'Left-drag moves the camera without turning it; right-drag orbits.'],
    ['view3d.dolly', 'dolly', 'Mouse-Dolly Camera', 'Drag up and down to move the camera forward and back, left and right to turn it; right-drag tilts.'],
    ['view3d.mouseTilt', 'tilt', 'Mouse-Tilt Camera', 'Drag to change the direction the camera looks without moving it; right-drag orbits.'],
    ['view3d.tilt', 'tilt', 'Mouse-Tilt Camera', 'Drag to change the direction the camera looks without moving it; right-drag orbits.'],
  ];
  for (const [id, mode, label, description] of mouseModes) {
    registerCommand({
      id,
      label,
      menu: '3D/Move Camera With Mouse',
      order: 10,
      description,
      enabled: (app) => navActive(app) && (!app.view3d.orthoCamera || (mode === 'orbit' && app.views?.active.kind === 'overview')),
      checked: (app) => navActive(app) && nav(app)!.mouseMode === mode && !nav(app)!.clickMode,
      run: (app) => nav(app)?.setMouseMode(mode),
    });
  }
  registerCommand({
    id: 'view3d.centerOnPoint',
    label: '3D Center Camera on Point',
    menu: '3D/Move Camera With Mouse',
    order: 20,
    description: 'Click a point in the view to aim the camera at it; the camera stays where it is.',
    enabled: navActive,
    checked: (app) => nav(app)?.clickMode === 'center',
    run: (app) => nav(app)?.setClickMode(nav(app)?.clickMode === 'center' ? null : 'center'),
  });
  registerCommand({
    id: 'view3d.focus',
    label: '3D Focus on Object',
    menu: '3D/Move Camera With Mouse',
    order: 21,
    description: 'Click an object to frame it: the camera moves and turns to show it.',
    enabled: navActive,
    checked: (app) => nav(app)?.clickMode === 'focus',
    run: (app) => nav(app)?.setClickMode(nav(app)?.clickMode === 'focus' ? null : 'focus'),
  });
  const keyModes: [string, KeyMode, string, string][] = [
    ['view3d.keyOrbit', 'orbit', 'Keyboard-Orbit Camera', 'The arrow keys rotate the camera around its focal point.'],
    ['view3d.keyPan', 'pan', 'Keyboard-Pan Camera', 'The arrow keys move the camera up, down, left and right.'],
    ['view3d.keyDolly', 'dolly', 'Keyboard-Dolly Camera', 'Up and Down move the camera forward and back; Left and Right turn it.'],
    ['view3d.keyTilt', 'tilt', 'Keyboard-Tilt Camera', 'The arrow keys turn the camera without moving it.'],
  ];
  for (const [id, mode, label, description] of keyModes) {
    registerCommand({
      id,
      label,
      menu: '3D/Move Camera With Keyboard',
      order: 30,
      description,
      enabled: (app) => navActive(app) && (mode === 'pan' || !app.view3d.orthoCamera || mode === 'orbit'),
      checked: (app) => navActive(app) && nav(app)!.keyMode === mode,
      run: (app) => nav(app)?.setKeyMode(mode),
    });
  }
  const moves: [string, string, [number, number, number]][] = [
    ['view3d.moveForward', 'Move Camera Forward', [0, 0, 1]],
    ['view3d.moveBack', 'Move Camera Back', [0, 0, -1]],
    ['view3d.moveLeft', 'Move Camera Left', [-1, 0, 0]],
    ['view3d.moveRight', 'Move Camera Right', [1, 0, 0]],
    ['view3d.moveUp', 'Move Camera Up', [0, 1, 0]],
    ['view3d.moveDown', 'Move Camera Down', [0, -1, 0]],
  ];
  for (const [id, label, [x, y, z]] of moves) {
    registerCommand({
      id,
      label,
      menu: '3D/Move Camera',
      order: 40,
      description: `${label.replace('Move Camera', 'Moves the camera and its focal point')} by the camera's Incremental Move Distance${z ? ' (Full Cameras climb stairs)' : ''}.`,
      enabled: perspective,
      run: (app) => nav(app)?.move(x, y, z),
    });
  }
  const orbits: [string, string, (n: View3DNav) => void][] = [
    ['view3d.orbitIn', 'Move Camera In', (n) => n.orbitDistance(n.moveStep())],
    ['view3d.orbitOut', 'Move Camera Out', (n) => n.orbitDistance(-n.moveStep())],
    ['view3d.orbitUp', 'Orbit Camera Upward', (n) => n.orbitBy(0, n.rotateStep())],
    ['view3d.orbitDown', 'Orbit Camera Downward', (n) => n.orbitBy(0, -n.rotateStep())],
    ['view3d.orbitLeft', 'Orbit Camera Left', (n) => n.orbitBy(n.rotateStep(), 0)],
    ['view3d.orbitRight', 'Orbit Camera Right', (n) => n.orbitBy(-n.rotateStep(), 0)],
  ];
  for (const [id, label, fn] of orbits) {
    registerCommand({
      id,
      label,
      menu: '3D/Orbit Camera',
      order: 50,
      description: `${label}: rotates the camera about its focal point by the Incremental Rotate Angle (In/Out: along the line of sight).`,
      enabled: (app) => navActive(app) && app.views?.active.kind !== 'elevation',
      run: (app) => {
        const n = nav(app);
        if (n) fn(n);
      },
    });
  }
  const tilts: [string, string, (n: View3DNav) => void][] = [
    ['view3d.tiltUp', 'Tilt Camera Upward', (n) => n.tiltBy(0, n.rotateStep())],
    ['view3d.tiltDown', 'Tilt Camera Downward', (n) => n.tiltBy(0, -n.rotateStep())],
    ['view3d.turnLeft', 'Turn Camera Left', (n) => n.tiltBy(-n.rotateStep(), 0)],
    ['view3d.turnRight', 'Turn Camera Right', (n) => n.tiltBy(n.rotateStep(), 0)],
  ];
  for (const [id, label, fn] of tilts) {
    registerCommand({
      id,
      label,
      menu: '3D/Tilt Camera',
      order: 60,
      description: `${label}: turns the camera in place by the Incremental Rotate Angle.`,
      enabled: perspective,
      run: (app) => {
        const n = nav(app);
        if (n) fn(n);
      },
    });
  }
}

/**
 * Core defaults for 3D > Camera View Options > Toggle Shadows and Hide
 * Camera-Facing Exterior Walls. Registered once, at load, so a feature can
 * replace them (the rendering feature keeps both in each view's rendering
 * settings and applies them itself); unlike the navigation commands they
 * are not registered again when features start.
 */
function registerViewOptionCommands(): void {
  registerCommand({
    id: 'view3d.shadows',
    label: 'Toggle Shadows',
    menu: '3D/Camera View Options',
    order: 70,
    description: 'Show or hide the shadows the sun casts in 3D views.',
    checked: (app) => !!app.view3d?.sun.castShadow,
    run: (app) => {
      const v = app.view3d;
      v.sun.castShadow = !v.sun.castShadow;
      v.requestRender({ shadows: true });
    },
  });
  registerCommand({
    id: 'view3d.hideFacingWalls',
    label: 'Hide Camera-Facing Exterior Walls',
    menu: '3D/Camera View Options',
    order: 71,
    description: 'Hide the exterior walls (with their doors and windows) between the camera and the house, to look inside from outside.',
    enabled: (app) => !!app.view3d && !app.view3d.orthoCamera,
    checked: (app) => !!app.view3d?.hideFacingWalls,
    run: (app) => {
      app.view3d.hideFacingWalls = !app.view3d.hideFacingWalls;
    },
  });
}

registerViewOptionCommands();
registerNavCommands();
// Registered again when features start, after core/ui/shell-commands has registered
// its global Mouse-Orbit/Pan/Dolly commands: these per-tab versions replace them.
registerFeature({
  id: 'core.camera-navigation',
  init: () => registerNavCommands(),
});

registerEditTool({
  id: 'view3d.focusSelected',
  label: 'Focus on Selected',
  icon: 'view3d.focus',
  order: 495,
  views: ['3d'],
  description: 'Move the camera to frame the selected objects (3D Focus on Object).',
  run: (app, refs) => {
    nav(app)?.focusOn(refs);
  },
});

