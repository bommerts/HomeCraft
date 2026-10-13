// Hide Camera-Facing Exterior Walls (Chief Architect [M p.1205]): from a
// camera outside the building, exterior walls whose outer face looks toward
// the camera are removed from the view, with the doors and windows in them
// and the wall / full-height cabinets and wall-mounted fixtures against
// them, so the rooms behind can be seen. Hidden objects are moved off
// three.js layer 0 (the cameras' layer): the core's visibility rules, which
// set `visible`, keep working underneath.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import type { MeshMeta } from '../../core/registry';

/** An exterior wall, or an exterior stretch of one (a wall others tee into is exterior along part of its length only). */
export interface FacingWall {
  /** The wall's id. */
  id: string;
  a: Vec2;
  b: Vec2;
  /** Unit plan normal pointing outside. */
  out: Vec2;
  thickness: number;
}

/** Walls with an exterior stretch whose outside faces the camera at plan point `cam` (the camera must be outside). */
export function facingWallIds(walls: FacingWall[], cam: Vec2): Set<string> {
  const out = new Set<string>();
  for (const w of walls) {
    const mid = { x: (w.a.x + w.b.x) / 2, y: (w.a.y + w.b.y) / 2 };
    const d = (cam.x - mid.x) * w.out.x + (cam.y - mid.y) * w.out.y;
    if (d > w.thickness / 2 + 1) out.add(w.id);
  }
  return out;
}

/** The exterior stretches of the walls of every level (Chief keeps a wall whole at a T) with their outward normals. */
export function exteriorWallFaces(app: App): { levelId: string; walls: FacingWall[]; footprints: Vec2[][]; y0: number; y1: number }[] {
  const store = app.store;
  const out: { levelId: string; walls: FacingWall[]; footprints: Vec2[][]; y0: number; y1: number }[] = [];
  for (const level of store.data.levels) {
    const rooms = store.rooms(level.id);
    const inside = (p: Vec2): boolean => rooms.some((r) => pointInPolygon(p, r.center));
    const walls: FacingWall[] = [];
    for (const [id, list] of store.exteriorStretches(level.id)) {
      const w = store.wall(id);
      if (!w) continue;
      for (const { a, b } of list) {
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const len = Math.hypot(dx, dy) || 1;
        const n = { x: -dy / len, y: dx / len };
        const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
        const off = w.thickness / 2 + 3;
        const plusInside = inside({ x: mid.x + n.x * off, y: mid.y + n.y * off });
        walls.push({ id, a, b, out: plusInside ? { x: -n.x, y: -n.y } : n, thickness: w.thickness });
      }
    }
    const elev = store.elevation(level.id);
    out.push({ levelId: level.id, walls, footprints: store.footprints(level.id), y0: elev, y1: elev + level.height });
  }
  return out;
}

/** Hidden walls, openings and wall-hung objects for a camera position (empty when the camera is inside). */
export function hiddenForCamera(app: App, camPos: THREE.Vector3): Set<string> {
  const plan = { x: camPos.x, y: camPos.z };
  const levels = exteriorWallFaces(app);
  // Inside the building (within a footprint at the camera's height): nothing is hidden.
  for (const l of levels) {
    if (camPos.y >= l.y0 - 1 && camPos.y <= l.y1 + 1 && l.footprints.some((f) => pointInPolygon(plan, f))) return new Set();
  }
  const keys = new Set<string>();
  // A hidden wall goes as a whole (with what hangs anywhere along it), even where it is not exterior.
  const hiddenWalls: { id: string; a: Vec2; b: Vec2; thickness: number }[] = [];
  for (const l of levels) {
    for (const id of facingWallIds(l.walls, plan)) {
      keys.add(`wall:${id}`);
      const w = app.store.wall(id);
      if (w) hiddenWalls.push(w);
    }
  }
  if (!hiddenWalls.length) return keys;
  const wallIds = new Set(hiddenWalls.map((w) => w.id));
  for (const o of app.store.data.openings) if (wallIds.has(o.wallId)) keys.add(`opening:${o.id}`);
  // Wall cabinets, full-height cabinets and mounted fixtures against a hidden wall.
  for (const o of app.store.data.objects) {
    if (o.elevation < 30 && o.height < 80) continue;
    for (const w of hiddenWalls) {
      const dx = w.b.x - w.a.x;
      const dy = w.b.y - w.a.y;
      const len2 = dx * dx + dy * dy || 1;
      const t = ((o.x - w.a.x) * dx + (o.y - w.a.y) * dy) / len2;
      if (t < -0.05 || t > 1.05) continue;
      const px = w.a.x + dx * t;
      const py = w.a.y + dy * t;
      const dist = Math.hypot(o.x - px, o.y - py);
      if (dist <= w.thickness / 2 + Math.min(o.width, o.depth) / 2 + 2) {
        keys.add(`object:${o.id}`);
        break;
      }
    }
  }
  return keys;
}

/** Apply a hidden set to the built model (layer 0 off for hidden meshes). Returns whether anything changed. */
export function applyHidden(root: THREE.Object3D, keys: Set<string>): boolean {
  let changed = false;
  const visit = (o: THREE.Object3D, inherited: boolean): void => {
    const ref = (o.userData as MeshMeta).ref;
    const hide = inherited || (!!ref && keys.has(`${ref.type}:${ref.id}`));
    const isOn = o.layers.isEnabled(0);
    if (hide && isOn) {
      o.layers.disable(0);
      o.layers.enable(1);
      changed = true;
    } else if (!hide && !isOn && o.layers.isEnabled(1)) {
      o.layers.enable(0);
      o.layers.disable(1);
      changed = true;
    }
    for (const c of o.children) visit(c, hide);
  };
  visit(root, false);
  return changed;
}
