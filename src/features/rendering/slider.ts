// Cross Section Slider (Chief Architect [M p.1176]): up to three cutting
// planes slide through the model in any camera view or overview — left to
// right, front to back and top to bottom. Each position is measured from the
// edge of the model the plane cuts first. The planes join the view's own
// clipping (sections) on the renderer, and the cut faces are filled with
// poché like a section.

import * as THREE from 'three';
import type { RenderSettings } from './settings';

export type SliceAxis = 'x' | 'y' | 'z';

export interface SliceSpec {
  axis: SliceAxis;
  /** Distance from the model edge the plane starts at, inches. */
  position: number;
  /** +1: cut from the low side (left / back / top...), -1: from the high side. */
  from: number;
}

/** The active cutting planes of a view. */
export function slicesOf(r: RenderSettings): SliceSpec[] {
  const out: SliceSpec[] = [];
  if (r.sliceX) out.push({ axis: 'x', position: r.sliceXPos, from: r.sliceXFrom });
  if (r.sliceY) out.push({ axis: 'y', position: r.sliceYPos, from: r.sliceYFrom });
  if (r.sliceZ) out.push({ axis: 'z', position: r.sliceZPos, from: 1 });
  return out;
}

/** Model extent along an axis (plan x, plan y = world z, height = world y). */
export function axisRange(box: THREE.Box3, axis: SliceAxis): [number, number] {
  if (box.isEmpty()) return [0, 0];
  if (axis === 'x') return [box.min.x, box.max.x];
  if (axis === 'y') return [box.min.z, box.max.z];
  return [box.min.y, box.max.y];
}

/**
 * A three.js clipping plane for a slice: geometry between the starting edge
 * and the plane is removed (three.js clips where the signed distance is negative).
 */
export function slicePlane(s: SliceSpec, box: THREE.Box3): THREE.Plane {
  const [lo, hi] = axisRange(box, s.axis);
  const n = new THREE.Vector3();
  let at: number;
  if (s.axis === 'z') {
    // Top to bottom: keep what is below the plane.
    at = hi - s.position;
    n.set(0, -1, 0);
    return new THREE.Plane(n, at);
  }
  const dir = s.axis === 'x' ? new THREE.Vector3(1, 0, 0) : new THREE.Vector3(0, 0, 1);
  if (s.from >= 0) {
    at = lo + s.position;
    n.copy(dir);
    return new THREE.Plane(n, -at);
  }
  at = hi - s.position;
  n.copy(dir).negate();
  return new THREE.Plane(n, at);
}

export const SLICE_LABELS: Record<SliceAxis, string> = {
  x: 'Left to Right',
  y: 'Back to Front',
  z: 'Top to Bottom',
};

/** The label of a plane as it cuts now (plan left/right, back = top of the plan). */
export function sliceLabel(axis: SliceAxis, from: number): string {
  if (axis === 'x') return from >= 0 ? 'Left to Right' : 'Right to Left';
  if (axis === 'y') return from >= 0 ? 'Back to Front' : 'Front to Back';
  return SLICE_LABELS.z;
}

/**
 * The side a plane should start cutting from so it opens the model up toward
 * the camera (+1 low side, -1 high side): moving the slider then removes what
 * stands between the camera and the rooms.
 */
export function nearSide(axis: SliceAxis, box: THREE.Box3, camera: { x: number; z: number }): number {
  if (axis === 'z' || box.isEmpty()) return 1;
  const [lo, hi] = axisRange(box, axis);
  const at = axis === 'x' ? camera.x : camera.z;
  return at <= (lo + hi) / 2 ? 1 : -1;
}
