// Virtual reality: WebXR immersive-vr through three.js's renderer.xr. The
// viewer starts where the walk-through camera (or the current camera view)
// stands, at real scale (the world is in inches, WebXR in metres, so the
// headset rides in a "dolly" scaled 39.37x). Point a controller at a floor
// and pull the trigger to teleport; squeeze the grip to turn 45°.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { labelPoint } from '../../core/geometry';
import type { MeshMeta } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { EYE_HEIGHT } from '../../core/view3d';
import type { CameraViews } from './views';

const INCHES_PER_METRE = 39.37;

/** True when this browser exposes WebXR and reports an immersive-vr device. */
export async function vrSupported(): Promise<boolean> {
  const xr = (navigator as Navigator & { xr?: XRSystem }).xr;
  if (!xr) return false;
  try {
    return await xr.isSessionSupported('immersive-vr');
  } catch {
    return false;
  }
}

interface ControllerState {
  group: THREE.XRTargetRaySpace;
  ray: THREE.Line;
  selecting: boolean;
  hand: string;
  onConnected: (e: unknown) => void;
  onDisconnected: () => void;
  onSelectStart: () => void;
  onSelectEnd: () => void;
  onSqueezeStart: () => void;
}

export class VRSessionManager {
  private session: XRSession | null = null;
  private dolly: THREE.Group | null = null;
  private controllers: ControllerState[] = [];
  private marker: THREE.Mesh | null = null;
  private teleportTo: THREE.Vector3 | null = null;
  private saved: { position: THREE.Vector3; quaternion: THREE.Quaternion; orbit: boolean } | null = null;
  private floorMode: 'local-floor' | 'local' = 'local-floor';

  constructor(
    private app: App,
    private views: CameraViews,
  ) {
    app.view3d.frameHooks.push(() => this.tick());
    views.escHandlers.push(() => {
      if (!this.session) return false;
      void this.session.end();
      return true;
    });
  }

  get active(): boolean {
    return !!this.session;
  }

  /** Where the viewer starts: the walker, the open camera view, or the largest room of the current floor. */
  private startPose(): { x: number; z: number; feet: number; heading: number } {
    const app = this.app;
    const v = app.view3d;
    const pc = v.perspCamera;
    const dir = new THREE.Vector3();
    pc.getWorldDirection(dir);
    const heading = Math.atan2(dir.z, dir.x);
    const level = app.level();
    const a = this.views.active;
    if (v.mode === 'walk' || (a && !a.ortho && (a.kind === 'camera' || a.kind === 'playback'))) {
      return { x: pc.position.x, z: pc.position.z, feet: pc.position.y - EYE_HEIGHT, heading };
    }
    const rooms = [...app.store.rooms(level.id)].sort((x, y) => y.area - x.area);
    if (rooms.length) {
      const p = labelPoint(rooms[0].inner);
      return { x: p.x, z: p.y, feet: level.elevation, heading: 0 };
    }
    return { x: 0, z: 240, feet: gradeOf(app.store.data.settings), heading: -Math.PI / 2 };
  }

  async enter(): Promise<void> {
    const app = this.app;
    if (this.session) return;
    const xr = (navigator as Navigator & { xr?: XRSystem }).xr;
    if (!xr) {
      await app.ui.dialog({
        title: 'VR is not available',
        body:
          'This browser does not support WebXR, so it cannot show the model in a VR headset.\n\nUse a WebXR-capable browser (Chrome or Edge with a PC VR headset connected through SteamVR, Oculus Link or Windows Mixed Reality, or the Meta Quest Browser), and make sure the page is opened over https or from localhost.',
      });
      return;
    }
    if (!(await vrSupported())) {
      await app.ui.dialog({
        title: 'No VR headset found',
        body: 'WebXR is available, but no immersive VR device was found. Connect and start your headset (and its runtime, e.g. SteamVR or Oculus), then choose 3D › Enter VR again.',
      });
      return;
    }
    const pose = this.startPose();
    if (app.layout !== 'split' && app.layout !== '3d') app.setLayout('3d');
    let session: XRSession;
    try {
      session = await xr.requestSession('immersive-vr', { optionalFeatures: ['local-floor', 'bounded-floor'] });
    } catch (err) {
      console.error(err);
      app.ui.toast(`Could not start VR: ${err instanceof Error ? err.message : String(err)}`, 'error');
      return;
    }
    try {
      await session.requestReferenceSpace('local-floor');
      this.floorMode = 'local-floor';
    } catch {
      this.floorMode = 'local';
    }
    const v = app.view3d;
    const r = v.renderer;
    const pc = v.perspCamera;
    this.saved = { position: pc.position.clone(), quaternion: pc.quaternion.clone(), orbit: v.orbit.enabled };
    this.views.beginScripted('vr', 'Virtual Reality', { showCeilings: true, indoorFill: 0.9 });
    // The rig: the headset camera rides in a dolly scaled from metres to inches.
    const dolly = new THREE.Group();
    dolly.name = 'vr-dolly';
    dolly.scale.setScalar(INCHES_PER_METRE);
    dolly.position.set(pose.x, this.floorMode === 'local-floor' ? pose.feet : pose.feet + EYE_HEIGHT, pose.z);
    // Face the start heading: the rig's -Z axis points along it.
    dolly.rotation.y = Math.atan2(-Math.cos(pose.heading), -Math.sin(pose.heading));
    v.scene.add(dolly);
    pc.position.set(0, 0, 0);
    pc.quaternion.identity();
    dolly.add(pc);
    this.dolly = dolly;
    this.addControllers(dolly);
    r.xr.enabled = true;
    r.xr.setReferenceSpaceType(this.floorMode);
    // Clean up after three.js has restored the renderer.
    const onEnd = (): void => {
      r.xr.removeEventListener('sessionend', onEnd);
      this.cleanup();
    };
    r.xr.addEventListener('sessionend', onEnd);
    this.session = session;
    try {
      await r.xr.setSession(session);
    } catch (err) {
      console.error(err);
      app.ui.toast('Could not start VR — see the console.', 'error');
      r.xr.removeEventListener('sessionend', onEnd);
      void session.end().catch(() => undefined);
      this.cleanup();
      return;
    }
    app.ui.toast('VR started. Trigger: teleport to where you point. Grip: turn 45°. Esc or the headset menu ends VR.');
  }

  exit(): void {
    void this.session?.end().catch(() => this.cleanup());
  }

  private addControllers(dolly: THREE.Group): void {
    const r = this.app.view3d.renderer;
    const lineGeo = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(0, 0, 0), new THREE.Vector3(0, 0, -1)]);
    const lineMat = new THREE.LineBasicMaterial({ color: '#7fb4ff' });
    for (let i = 0; i < 2; i++) {
      const group = r.xr.getController(i);
      const ray = new THREE.Line(lineGeo, lineMat);
      ray.scale.z = 5;
      ray.visible = false;
      group.add(ray);
      const state: ControllerState = {
        group,
        ray,
        selecting: false,
        hand: i === 0 ? 'left' : 'right',
        onConnected: (e) => {
          const data = (e as { data?: XRInputSource }).data;
          state.hand = data?.handedness ?? state.hand;
          ray.visible = data?.targetRayMode === 'tracked-pointer';
        },
        onDisconnected: () => (ray.visible = false),
        onSelectStart: () => (state.selecting = true),
        onSelectEnd: () => {
          state.selecting = false;
          this.teleport();
        },
        onSqueezeStart: () => this.turn(state.hand === 'left' ? Math.PI / 4 : -Math.PI / 4),
      };
      group.addEventListener('connected', state.onConnected);
      group.addEventListener('disconnected', state.onDisconnected);
      group.addEventListener('selectstart', state.onSelectStart);
      group.addEventListener('selectend', state.onSelectEnd);
      group.addEventListener('squeezestart', state.onSqueezeStart);
      dolly.add(group);
      this.controllers.push(state);
    }
    const ring = new THREE.Mesh(new THREE.RingGeometry(7, 10, 32), new THREE.MeshBasicMaterial({ color: '#7fb4ff', side: THREE.DoubleSide, transparent: true, opacity: 0.85, depthTest: false }));
    ring.rotation.x = -Math.PI / 2;
    ring.visible = false;
    ring.renderOrder = 10;
    this.app.view3d.scene.add(ring);
    this.marker = ring;
  }

  /** Aim: while a trigger is held, find a floor under the controller's ray. */
  private tick(): void {
    if (!this.session || !this.marker) return;
    const v = this.app.view3d;
    const held = this.controllers.find((c) => c.selecting);
    this.teleportTo = null;
    this.marker.visible = false;
    if (!held) return;
    const m = held.group.matrixWorld;
    const origin = new THREE.Vector3().setFromMatrixPosition(m);
    const dir = new THREE.Vector3(0, 0, -1).transformDirection(m);
    const ray = new THREE.Raycaster(origin, dir, 0, 20000);
    const shown = (o: THREE.Object3D): boolean => {
      for (let q: THREE.Object3D | null = o; q; q = q.parent) if (!q.visible) return false;
      return true;
    };
    const hits = ray.intersectObjects([v.root, v.ground], true).filter((h) => (h.object as THREE.Mesh).isMesh && shown(h.object));
    const hit = hits[0];
    if (!hit?.face) return;
    const n = hit.face.normal.clone().transformDirection(hit.object.matrixWorld);
    const layer = (hit.object.userData as MeshMeta).layer;
    if (n.y < 0.7 || layer === 'ceilings') return;
    this.teleportTo = hit.point.clone();
    this.marker.position.copy(hit.point).add(new THREE.Vector3(0, 0.5, 0));
    this.marker.visible = true;
    held.ray.scale.z = hit.distance / INCHES_PER_METRE;
  }

  private headWorld(): THREE.Vector3 {
    const pc = this.app.view3d.renderer.xr.getCamera();
    return new THREE.Vector3().setFromMatrixPosition(pc.matrixWorld);
  }

  private teleport(): void {
    const to = this.teleportTo;
    const dolly = this.dolly;
    if (!to || !dolly) return;
    const head = this.headWorld();
    dolly.position.x += to.x - head.x;
    dolly.position.z += to.z - head.z;
    dolly.position.y = this.floorMode === 'local-floor' ? to.y : to.y + EYE_HEIGHT;
    this.teleportTo = null;
    if (this.marker) this.marker.visible = false;
  }

  /** Snap-turn the rig about the viewer's head. */
  private turn(angle: number): void {
    const dolly = this.dolly;
    if (!dolly) return;
    const head = this.headWorld();
    const off = dolly.position.clone().sub(head);
    off.applyAxisAngle(new THREE.Vector3(0, 1, 0), angle);
    dolly.position.copy(head).add(off);
    dolly.rotation.y += angle;
  }

  private cleanup(): void {
    const v = this.app.view3d;
    const r = v.renderer;
    if (!this.session && !this.dolly) return;
    this.session = null;
    r.xr.enabled = false;
    const pc = v.perspCamera;
    if (this.dolly) {
      this.dolly.remove(pc);
      for (const c of this.controllers) this.dolly.remove(c.group);
      v.scene.remove(this.dolly);
    }
    this.dolly = null;
    if (this.controllers.length) {
      const first = this.controllers[0];
      for (const c of this.controllers) {
        c.group.remove(c.ray);
        c.group.removeEventListener('connected', c.onConnected);
        c.group.removeEventListener('disconnected', c.onDisconnected);
        c.group.removeEventListener('selectstart', c.onSelectStart);
        c.group.removeEventListener('selectend', c.onSelectEnd);
        c.group.removeEventListener('squeezestart', c.onSqueezeStart);
      }
      first.ray.geometry.dispose();
      (first.ray.material as THREE.Material).dispose();
    }
    this.controllers = [];
    if (this.marker) {
      v.scene.remove(this.marker);
      this.marker.geometry.dispose();
      (this.marker.material as THREE.Material).dispose();
      this.marker = null;
    }
    pc.scale.set(1, 1, 1);
    if (this.saved) {
      pc.position.copy(this.saved.position);
      pc.quaternion.copy(this.saved.quaternion);
      pc.updateMatrixWorld();
    }
    this.saved = null;
    if (this.views.active?.kind === 'vr') this.views.exit();
    this.app.ui.toast('VR ended.');
  }
}
