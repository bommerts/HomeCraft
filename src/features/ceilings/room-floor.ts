// Per-room floor height and floor finish (Room Specification > Structure:
// Floor, Floor Finish): sunken and step-up rooms.
//
// The floors and library objects are built by core builders ('floors' from
// the rooms feature, 'objects' from core/catalog.ts). Rather than replace
// them, they are wrapped (in init) with a build context that moves a room's
// floor platform, walk surface and the objects standing in it by the room's
// floor offset, and builds the floor finish at the room's thickness. A sunken
// room also gets the strip of wall face between its floor and the level's
// floor (walls start at the level's floor), and a step-up room's floor block
// shows its floor finish on the riser.

import * as THREE from 'three';
import { dist, dot, norm, perp, pointInPolygon, sub, type Vec2 } from '../../core/geometry';
import type { PlanStore, Room, Wall } from '../../core/model';
import { builders3d, registerBuilder3D, type Build3DContext, type Builder3D, type MeshMeta } from '../../core/registry';
import { wallHooks } from '../walls/index';
import { TriSink } from './build';
import { FLOOR_FINISH, roomStructure } from './spec';

/** The thinnest floor finish layer built in 3D (a 0" finish still needs a paintable surface). */
const MIN_FINISH = 0.125;

/** A room's floor offset and finish thickness. */
export function roomFloor(room: Room | undefined): { offset: number; finish: number } {
  const st = roomStructure(room?.tag?.structure);
  return { offset: st.floorOffset, finish: st.floorFinish };
}

/** Floor offset of the room at a plan point on a level (0 outside rooms). */
export function floorOffsetAt(store: PlanStore, levelId: string, p: Vec2): number {
  return roomFloor(store.roomAt(levelId, p)).offset;
}

/**
 * The y range of a floor prism of a room with floor offset `f` and finish
 * thickness `t`, given the range the core builder asked for. The core builds
 * a 3/4" finish layer (elev - 3/4..elev) over the structure (elev - T..elev
 * - 3/4) when there is a floor below, else one 4" slab (elev - 4..elev).
 */
export function shiftFloorPrism(kind: 'finish' | 'structure', y0: number, y1: number, elev: number, f: number, t: number): [number, number] | null {
  const top = elev + f;
  const fin = Math.max(t, MIN_FINISH);
  if (kind === 'finish') {
    const layer = y1 - y0 < FLOOR_FINISH + 0.25;
    if (!layer) return [f < 0 ? y0 + f : y0, top]; // a slab: raised slabs fill down to their footing
    // Raised: the finish block fills the riser up to the new floor (the riser shows the floor finish).
    return f > 0 ? [y0, top] : [top - fin, top];
  }
  // Structure under a finish layer: a sunken platform drops whole, a raised one keeps its bottom.
  const sTop = f > 0 ? y1 : top - fin;
  const sBot = f < 0 ? y0 + f : y0;
  return sTop - sBot > 0.01 ? [sBot, sTop] : null;
}

const wrapped = new WeakSet<Builder3D['build']>();

/** A build context that moves room floors and the objects in them by their rooms' floor offsets. */
export function roomFloorContext(ctx: Build3DContext): Build3DContext {
  const proxy = Object.create(ctx) as Build3DContext;
  const store = ctx.store;
  let walkOffset = 0;
  proxy.prism = (poly, y0, y1, material, meta, holes) => {
    const ref = meta?.ref;
    if (meta?.layer === 'floors' && ref?.type === 'room') {
      const room = store.room(ref.id);
      const { offset, finish } = roomFloor(room);
      walkOffset = offset;
      if (room && (Math.abs(offset) > 1e-6 || Math.abs(finish - FLOOR_FINISH) > 1e-6)) {
        const elev = ctx.elevation(room.levelId);
        const kind = meta.surface === `${ref.id}:floor` ? 'finish' : 'structure';
        const r = shiftFloorPrism(kind, y0, y1, elev, offset, finish);
        if (!r) return null;
        return ctx.prism(poly, r[0], r[1], material, meta, holes);
      }
    }
    return ctx.prism(poly, y0, y1, material, meta, holes);
  };
  proxy.addWalkSurface = (s) => {
    const f = walkOffset;
    walkOffset = 0;
    ctx.addWalkSurface(Math.abs(f) > 1e-6 ? { contains: (p) => s.contains(p), heightAt: (p) => s.heightAt(p) + f } : s);
  };
  proxy.add = (obj: THREE.Object3D, meta: MeshMeta) => {
    // Library objects stand on their room's floor.
    if (meta?.ref?.type === 'object') {
      const o = store.object(meta.ref.id);
      if (o) {
        const f = floorOffsetAt(store, o.levelId, { x: o.x, y: o.y });
        if (Math.abs(f) > 1e-6) obj.position.y += f;
      }
    }
    ctx.add(obj, meta);
  };
  return proxy;
}

/** Wrap a core builder (once) so it builds with roomFloorContext. */
function wrapBuilder(id: string): void {
  const b = builders3d.get(id);
  if (!b || wrapped.has(b.build)) return;
  const inner = b.build;
  const build = (ctx: Build3DContext): void => inner(roomFloorContext(ctx));
  wrapped.add(build);
  registerBuilder3D({ ...b, build });
}

/** Install the wrappers on the floors and objects builders (called from the feature's init). */
export function installRoomFloors(): void {
  wrapBuilder('floors');
  wrapBuilder('objects');
}

// ---------------------------------------------------------------------------
// Sunken rooms: the strip of wall face below the level's floor

/** The wall (and its side) whose face runs along a room's inner edge p-q. */
function wallAlongEdge(store: PlanStore, room: Room, p: Vec2, q: Vec2): { id: string; side: 'left' | 'right' } | null {
  const mid = { x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 };
  const d = norm(sub(q, p));
  for (const id of room.wallIds) {
    const w = store.wall(id);
    if (!w) continue;
    const L = dist(w.a, w.b);
    if (L < 1e-6) continue;
    const u = { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L };
    if (Math.abs(u.x * d.y - u.y * d.x) > 0.02) continue;
    const off = dot(sub(mid, w.a), perp(u));
    const along = dot(sub(mid, w.a), u);
    if (Math.abs(Math.abs(off) - w.thickness / 2) > 1 || along < -w.thickness || along > L + w.thickness) continue;
    return { id, side: off > 0 ? 'left' : 'right' };
  }
  return null;
}

const faceDefault = (wall: Wall, side: 'left' | 'right'): string => {
  for (const h of wallHooks.faceMaterial) {
    try {
      const m = h(wall, side);
      if (m) return m;
    } catch {
      // A failing hook is reported by the walls builder.
    }
  }
  return 'paint-white';
};

/** The 'room-floor-steps' builder: wall faces down to a sunken room's floor. */
export function buildFloorSteps(ctx: Build3DContext): void {
  for (const level of ctx.plan.levels) {
    const elev = ctx.elevation(level.id);
    // Walls over a floor below already run down through the floor structure (the walls builder).
    const wallBottom = ctx.store.levelBelow(level.id) ? elev - level.floorThickness : elev;
    for (const room of ctx.store.rooms(level.id)) {
      const { offset } = roomFloor(room);
      if (elev + offset >= wallBottom - 0.01) continue;
      const poly = room.inner;
      for (let i = 0; i < poly.length; i++) {
        const p = poly[i];
        const q = poly[(i + 1) % poly.length];
        if (dist(p, q) < 0.01) continue;
        const wall = wallAlongEdge(ctx.store, room, p, q);
        const w = wall ? ctx.store.wall(wall.id) : undefined;
        // Faces look into the room.
        const n = perp(norm(sub(q, p)));
        const mid = { x: (p.x + q.x) / 2 + n.x * 0.5, y: (p.y + q.y) / 2 + n.y * 0.5 };
        const inward = pointInPolygon(mid, poly) ? n : { x: -n.x, y: -n.y };
        const sink = new TriSink();
        const V = (a: Vec2, y: number): THREE.Vector3 => new THREE.Vector3(a.x, y, a.y);
        sink.quad(V(p, elev + offset), V(q, elev + offset), V(q, wallBottom), V(p, wallBottom), new THREE.Vector3(inward.x, 0, inward.y));
        const surface = w && wall ? `${w.id}:${wall.side}` : null;
        const mat = ctx.mat(surface, w && wall ? faceDefault(w, wall.side) : 'paint-white');
        const meta: MeshMeta = w ? { layer: 'walls', ref: { type: 'wall', id: w.id }, levelId: level.id, surface: surface ?? undefined } : { layer: 'walls', levelId: level.id };
        ctx.add(new THREE.Mesh(sink.geometry(), mat), meta);
      }
    }
  }
}

registerBuilder3D({ id: 'room-floor-steps', order: 21, build: buildFloorSteps });
