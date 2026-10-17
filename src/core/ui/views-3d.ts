// The 3D side of the view tabs. There is one View3D (one WebGL renderer); a
// 3D tab is a *description* of what it shows (an overview, a saved camera, an
// unsaved section or overview, the walk-through, a ray trace) plus the camera
// pose the user left it at. Activating a 3D tab re-targets the renderer: it
// replays the description through the cameras feature (CameraViews) and puts
// the pose back. The other way round, when the cameras feature opens a view
// on its own (a menu command, the Camera tool, the Project Browser...), the
// tab system follows: the view gets its own tab, like every 3D tool in Chief
// opens a new view window.

import * as THREE from 'three';
import type { App } from '../app';
import { commands, type ViewKind } from '../registry';
import type { SectionData } from '../../features/cameras/data';
import { findCamera, findPath, toolLabel, viewLabel, viewOf } from '../../features/cameras/data';
import { runtime } from '../../features/cameras/runtime';
import type { ActiveView } from '../../features/cameras/views';

/** What a 3D tab shows. */
export type ViewDesc =
  | { type: 'overview' }
  | { type: 'saved'; camId: string }
  | { type: 'kind'; kind: 'ortho-overview' | 'isometric' | 'floor-overview'; iso?: number; lower?: boolean; ortho?: boolean }
  | { type: 'section'; kind: 'section' | 'elevation' | 'wall-elevation'; section: SectionData; title: string }
  | { type: 'walk' }
  /** Walkthrough path playback, in its own tab. */
  | { type: 'playback'; pathId: string; title: string };

/** Where the user left a 3D tab's camera. */
export interface Pose {
  ortho: boolean;
  position: THREE.Vector3;
  quaternion: THREE.Quaternion;
  target: THREE.Vector3;
  zoom: number;
  /** Ortho: visible world height (top - bottom). */
  height: number;
}

export function descKey(d: ViewDesc, raytrace = false): string {
  const base = (() => {
    switch (d.type) {
      case 'overview':
        return '3d:overview';
      case 'saved':
        return `3d:cam:${d.camId}`;
      case 'kind':
        return d.kind === 'isometric' ? `3d:isometric:${d.iso ?? 0}` : `3d:${d.kind}${d.ortho && d.kind === 'floor-overview' ? ':ortho' : ''}`;
      case 'section':
        return `3d:sec:${d.kind}:${d.title}`;
      case 'walk':
        return '3d:walk';
      case 'playback':
        return `3d:play:${d.pathId}`;
    }
  })();
  return raytrace ? `rt:${base}` : base;
}

export function sameDesc(a: ViewDesc, b: ViewDesc): boolean {
  return descKey(a) === descKey(b);
}

/** True while the ray tracer (rendering feature) runs, read through its command's check mark. */
export function isRayTracing(app: App): boolean {
  const c = commands.get('rendering.raytrace') ?? commands.get('rendering.technique.pbr');
  try {
    return !!c?.checked?.(app);
  } catch {
    return false;
  }
}

/** The camera-view state the 3D view is in now; null while a transient view (playback, VR) runs. */
export function currentDesc(app: App): ViewDesc | null {
  const a: ActiveView | null | undefined = runtime()?.views.active;
  // A camera or elevation opened while walking is that view, not the walk-through.
  if (app.view3d.mode === 'walk' && (!a || a.kind === 'playback' || a.kind === 'vr')) return { type: 'walk' };
  if (!a) return { type: 'overview' };
  if (a.kind === 'playback' && a.pathId) return { type: 'playback', pathId: a.pathId, title: a.title };
  if (a.kind === 'playback' || a.kind === 'vr') return null;
  if (a.camId) return { type: 'saved', camId: a.camId };
  if ((a.kind === 'section' || a.kind === 'elevation' || a.kind === 'wall-elevation') && a.section) {
    return { type: 'section', kind: a.kind, section: a.section, title: a.title };
  }
  if (a.kind === 'floor-overview') return { type: 'kind', kind: a.kind, lower: a.showLowerFloors !== false, ortho: a.ortho || undefined };
  if (a.kind === 'ortho-overview') return { type: 'kind', kind: a.kind, lower: a.showLowerFloors !== false };
  if (a.kind === 'isometric') return { type: 'kind', kind: 'isometric', iso: a.iso ?? 0 };
  return { type: 'overview' };
}

/** Tab kind, view type label and view name of a description. */
export function describe(app: App, d: ViewDesc, raytrace: boolean): { kind: ViewKind; typeLabel: string; name: string | null } {
  const out = ((): { kind: ViewKind; typeLabel: string; name: string | null } => {
    switch (d.type) {
      case 'overview':
        return { kind: 'overview', typeLabel: 'Perspective Full Overview', name: null };
      case 'walk':
        return { kind: 'walk', typeLabel: 'Full Camera', name: 'Walkthrough' };
      case 'saved': {
        const c = findCamera(app.store.data, d.camId);
        if (!c) return { kind: 'camera', typeLabel: 'Full Camera', name: null };
        const v = viewOf(c);
        const kind: ViewKind = v === 'section' || v === 'elevation' || v === 'wall-elevation' ? 'elevation' : v === 'camera' ? 'camera' : 'overview';
        // The tool that made it: "Back Clipped Cross Section", "Orthographic Floor Overview"...
        return { kind, typeLabel: v === 'elevation' ? viewTabLabel(v) : toolLabel(c), name: c.name };
      }
      case 'kind': {
        const a = runtime()?.views.active;
        const name = d.kind === 'isometric' && a?.kind === 'isometric' ? a.title.replace(/^Isometric\s*—\s*/, '') : d.kind === 'floor-overview' ? app.level().name : null;
        return { kind: 'overview', typeLabel: d.kind === 'floor-overview' && d.ortho ? 'Orthographic Floor Overview' : viewTabLabel(d.kind), name };
      }
      case 'section':
        return { kind: 'elevation', typeLabel: viewTabLabel(d.kind), name: d.title };
      case 'playback':
        return { kind: 'walk', typeLabel: 'Walkthrough', name: d.title };
    }
  })();
  if (raytrace) return { kind: 'raytrace', typeLabel: 'Ray Trace', name: out.name ?? out.typeLabel };
  return out;
}

function viewTabLabel(v: Parameters<typeof viewLabel>[0]): string {
  switch (v) {
    case 'camera':
      return 'Full Camera';
    case 'overview':
      return 'Perspective Full Overview';
    case 'floor-overview':
      return 'Perspective Floor Overview';
    case 'ortho-overview':
      return 'Orthographic Full Overview';
    case 'isometric':
      return 'Isometric Overview';
    case 'section':
      return 'Cross Section/Elevation';
    case 'elevation':
      return 'Elevation';
    case 'wall-elevation':
      return 'Wall Elevation';
  }
  return viewLabel(v);
}

export function capturePose(app: App): Pose {
  const v = app.view3d;
  const cam = v.camera as THREE.PerspectiveCamera | THREE.OrthographicCamera;
  const ortho = cam instanceof THREE.OrthographicCamera;
  return {
    ortho,
    position: cam.position.clone(),
    quaternion: cam.quaternion.clone(),
    target: v.orbit.target.clone(),
    zoom: cam.zoom,
    height: ortho ? cam.top - cam.bottom : 0,
  };
}

export function applyPose(app: App, p: Pose, walking: boolean): void {
  const v = app.view3d;
  const cam = v.camera;
  const ortho = cam instanceof THREE.OrthographicCamera;
  if (ortho !== p.ortho) return;
  cam.position.copy(p.position);
  if (walking) {
    cam.quaternion.copy(p.quaternion);
    return;
  }
  if (ortho && p.height > 0) {
    const o = cam as THREE.OrthographicCamera;
    const aspect = (o.right - o.left) / Math.max(o.top - o.bottom, 1e-6);
    o.top = p.height / 2;
    o.bottom = -p.height / 2;
    o.left = (-p.height / 2) * aspect;
    o.right = (p.height / 2) * aspect;
    o.zoom = p.zoom;
    o.updateProjectionMatrix();
  }
  v.orbit.target.copy(p.target);
  cam.lookAt(p.target);
  v.orbit.update();
}

/** Put the 3D view into the state a description asks for (through the cameras feature). Returns false if it no longer exists. */
export function applyDesc(app: App, d: ViewDesc): boolean {
  const rt = runtime();
  const v = app.view3d;
  if (d.type !== 'walk' && v.mode === 'walk') v.stopWalk();
  switch (d.type) {
    case 'overview': {
      if (rt?.views.active) rt.views.exit({ frame: false });
      if (v.orthoCamera) v.setPerspective();
      return true;
    }
    case 'walk': {
      if (rt?.views.active) rt.views.exit({ frame: false });
      if (v.mode !== 'walk') v.startWalk();
      return true;
    }
    case 'saved': {
      if (!rt || !findCamera(app.store.data, d.camId)) return false;
      rt.views.open(d.camId);
      return true;
    }
    case 'kind': {
      if (!rt) return false;
      if (d.kind === 'ortho-overview') rt.views.orthoOverview();
      else if (d.kind === 'isometric') rt.views.isometric(d.iso ?? 0);
      else rt.views.floorOverview(d.lower !== false, !!d.ortho);
      return true;
    }
    case 'section': {
      if (!rt) return false;
      rt.views.openSection(d.section, d.kind, d.title);
      return true;
    }
    case 'playback': {
      // Back to a walkthrough's tab: it plays again from the start.
      if (!rt || !findPath(app.store.data, d.pathId)) return false;
      rt.player.playPath(d.pathId);
      return true;
    }
  }
}

/**
 * A saved camera's tab closed (core/ui/views.ts): the cameras feature asks
 * whether to keep a moved camera's new position [M p.1170].
 */
export function savedViewClosed(camId: string, pose: Pose, userMoved: boolean): void {
  try {
    runtime()?.views.savedViewClosed(camId, pose, userMoved);
  } catch (err) {
    console.error(err);
  }
}

/** Start or stop the ray tracer through the rendering feature's commands. */
export function setRayTracing(app: App, on: boolean): void {
  if (isRayTracing(app) === on) return;
  const id = on ? 'rendering.technique.pbr' : 'rendering.raytrace';
  if (commands.get(id)) app.runCommand(id);
}

/** Hook the cameras feature: its view changes and its Esc handling. */
export function hookCameras(_app: App, onChange: () => void, escConsumes: () => boolean): boolean {
  const rt = runtime();
  if (!rt) return false;
  rt.views.onChange.push(onChange);
  rt.views.escHandlers.push(escConsumes);
  return true;
}

export function cameraViewActive(): boolean {
  return !!runtime()?.views.active;
}

/** The cameras feature's player (walkthrough playback) is running. */
export function playbackActive(): boolean {
  return !!runtime()?.player.active;
}
