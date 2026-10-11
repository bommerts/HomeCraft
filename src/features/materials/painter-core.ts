// Material painter logic without UI: which surfaces a paint click affects
// for each scope (Chief Architect's Component / Object / Room / Floor / Plan
// modes), which wall side faces which room, and writing the overrides into
// plan.materials as one undo step (untagged rooms get a tag first).
//
// A "surface index" maps every paintable surface key ("<entityId>:<slot>",
// see docs/ARCHITECTURE.md) to its current material and level; the app
// builds it from the 3D model, tests build it by hand.

import { add, closestOnSegment, dot, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import { ensureRoomTag, type PlanData, type PlanStore, type Room, type Wall } from '../../core/model';

export type Scope = 'component' | 'object' | 'room' | 'floor' | 'plan';

export const SCOPES: { id: Scope; label: string; title: string }[] = [
  { id: 'component', label: 'Component', title: 'Paint only the surface you click' },
  { id: 'object', label: 'Object', title: 'Paint every surface of the clicked object (with the same material, when matching)' },
  { id: 'room', label: 'Room', title: "Paint the room's floor, ceiling and every wall side facing it (with the same material, when matching)" },
  { id: 'floor', label: 'Floor', title: 'Replace the clicked material on every surface of this floor (level)' },
  { id: 'plan', label: 'Plan', title: 'Replace the clicked material everywhere in the plan' },
];

export interface SurfaceInfo {
  /** Current material id of the surface. */
  material: string;
  levelId?: string;
}

export type SurfaceIndex = Map<string, SurfaceInfo>;

/** What a click hit: a surface key, its level and a plan point on the painted side (for Room scope). */
export interface PaintTarget {
  surface: string;
  levelId: string;
  at?: Vec2;
}

/** Split a surface key into entity id and slot (entity ids may contain ':', e.g. "auto:L1:120,96"). */
export function splitKey(key: string): { entity: string; slot: string } {
  const i = key.lastIndexOf(':');
  return i < 0 ? { entity: key, slot: '' } : { entity: key.slice(0, i), slot: key.slice(i + 1) };
}

/** Every indexed surface key of an entity. */
export function surfacesOf(index: SurfaceIndex, entity: string): string[] {
  const prefix = `${entity}:`;
  const out: string[] = [];
  for (const k of index.keys()) if (k.startsWith(prefix) && k.lastIndexOf(':') === prefix.length - 1) out.push(k);
  return out;
}

/** The material a surface shows now: the index (from the model), else the plan's override. */
export function currentMaterial(index: SurfaceIndex, plan: PlanData, key: string): string | undefined {
  return index.get(key)?.material ?? plan.materials[key];
}

/** Which side of a wall a plan point is on ('left' = the side of the wall's left normal, a -> b). */
export function wallSideAt(w: Wall, p: Vec2): 'left' | 'right' {
  const n = perp(norm(sub(w.b, w.a)));
  return dot(sub(p, w.a), n) >= 0 ? 'left' : 'right';
}

/** A plan point just off a wall's face on one side, at fraction t along it. */
function offFace(w: Wall, side: 'left' | 'right', t: number, gap = 1.5): Vec2 {
  const d = sub(w.b, w.a);
  const n = perp(norm(d));
  const s = side === 'left' ? 1 : -1;
  return add(add(w.a, scale(d, t)), scale(n, s * (w.thickness / 2 + gap)));
}

/** Surface keys of the wall sides that face a room (any part of the side borders the room). */
export function wallSidesFacing(walls: Wall[], room: Pick<Room, 'inner'>): string[] {
  const out: string[] = [];
  for (const w of walls) {
    for (const side of ['left', 'right'] as const) {
      if ([0.5, 0.15, 0.85].some((t) => pointInPolygon(offFace(w, side, t), room.inner))) out.push(`${w.id}:${side}`);
    }
  }
  return out;
}

/** The room a painted surface belongs to or faces. */
export function roomForTarget(store: PlanStore, t: PaintTarget): Room | undefined {
  const { entity, slot } = splitKey(t.surface);
  if (slot === 'floor' || slot === 'ceiling') {
    const r = store.room(entity);
    if (r) return r;
  }
  if (t.at) {
    const r = store.roomAt(t.levelId, t.at);
    if (r) return r;
  }
  const w = store.wall(entity);
  if (w && (slot === 'left' || slot === 'right')) return store.roomAt(w.levelId, offFace(w, slot, 0.5, 3));
  const o = store.object(entity);
  if (o) return store.roomAt(o.levelId, { x: o.x, y: o.y });
  return undefined;
}

/**
 * The surfaces a paint click on `target` affects in a scope. With `match`,
 * Object and Room scopes only take surfaces showing the same material as
 * the clicked one (Chief Architect's behaviour); Floor and Plan always do.
 */
export function scopeSurfaces(store: PlanStore, index: SurfaceIndex, target: PaintTarget, scope: Scope, match: boolean): string[] {
  const plan = store.data;
  const clicked = target.surface;
  const mat = currentMaterial(index, plan, clicked);
  const same = (k: string): boolean => currentMaterial(index, plan, k) === mat;
  const known = (k: string): boolean => index.size === 0 || index.has(k) || k in plan.materials;
  const uniq = (keys: string[]): string[] => [...new Set([clicked, ...keys])];
  switch (scope) {
    case 'component':
      return [clicked];
    case 'object': {
      const keys = surfacesOf(index, splitKey(clicked).entity);
      return uniq(match ? keys.filter(same) : keys);
    }
    case 'room': {
      const room = roomForTarget(store, target);
      if (!room) return [clicked];
      const walls = store.wallsOn(room.levelId);
      const sides = wallSidesFacing(walls, room);
      let keys = [`${room.id}:floor`, `${room.id}:ceiling`, ...sides].filter(known);
      if (match) {
        // Chief's Room mode also repaints other things in the room that show the clicked material.
        const facing = new Set(sides.map((k) => splitKey(k).entity));
        for (const o of store.objectsOn(room.levelId)) if (pointInPolygon({ x: o.x, y: o.y }, room.center)) keys.push(...surfacesOf(index, o.id));
        for (const op of plan.openings) if (facing.has(op.wallId)) keys.push(...surfacesOf(index, op.id));
        keys = keys.filter(same);
      }
      return uniq(keys);
    }
    case 'floor': {
      const out: string[] = [];
      for (const [k, info] of index) if (info.levelId === target.levelId && info.material === mat) out.push(k);
      return uniq(out);
    }
    case 'plan': {
      const out: string[] = [];
      for (const [k, info] of index) if (info.material === mat) out.push(k);
      for (const [k, m] of Object.entries(plan.materials)) if (m === mat && !index.has(k)) out.push(k);
      return uniq(out);
    }
  }
}

/**
 * Write `material` (null = remove the override, back to the default) on
 * every key as ONE undo step. Surfaces of untagged ("auto:") rooms get a room
 * tag first and are keyed by the tag id so the paint survives wall edits.
 * Returns how many surfaces changed.
 */
export function applyPaint(store: PlanStore, keys: string[], material: string | null): number {
  let changed = 0;
  if (!keys.length) return 0;
  store.commit((d) => {
    const tags = new Map<string, string>();
    for (const key of keys) {
      const k = resolveKey(store, d, key, tags);
      if (!k) continue;
      if (material === null) {
        if (k in d.materials) {
          delete d.materials[k];
          changed++;
        }
      } else if (d.materials[k] !== material) {
        d.materials[k] = material;
        changed++;
      }
    }
  });
  return changed;
}

/** The key to write for a surface: untagged rooms are tagged first (inside a commit). */
export function resolveKey(store: PlanStore, d: PlanData, key: string, tags: Map<string, string>): string | null {
  const { entity, slot } = splitKey(key);
  if (!entity.startsWith('auto:')) return key;
  let id = tags.get(entity);
  if (!id) {
    const room = store.room(entity);
    if (!room) return null;
    id = ensureRoomTag(d, room).id;
    tags.set(entity, id);
  }
  return `${id}:${slot}`;
}

/**
 * The wall side under (or next to) plan point p: on the wall itself, the
 * side nearer the point; within `tol` of a face, that face. Returns the
 * wall, the side and a point just off that face (inside whatever is there).
 */
export function wallFaceAt(walls: Wall[], p: Vec2, tol: number): { wall: Wall; side: 'left' | 'right'; at: Vec2 } | null {
  let best: { wall: Wall; side: 'left' | 'right'; at: Vec2 } | null = null;
  let bestD = Infinity;
  for (const w of walls) {
    const c = closestOnSegment(p, w.a, w.b);
    if (c.t <= 0 || c.t >= 1) continue;
    const off = c.d - w.thickness / 2;
    if (off > tol) continue;
    // Prefer the wall whose face is nearest (inside a wall counts as nearest).
    const score = Math.max(off, -w.thickness / 2);
    if (score >= bestD) continue;
    const side = wallSideAt(w, p);
    bestD = score;
    const n = perp(norm(sub(w.b, w.a)));
    best = { wall: w, side, at: add(c.point, scale(n, (side === 'left' ? 1 : -1) * (w.thickness / 2 + 3))) };
  }
  return best;
}
