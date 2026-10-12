// Material painter logic without UI: which surfaces a paint click affects
// for each scope (Chief Architect's Component / Object / Room / Floor / Plan
// modes), which wall side faces which room, and writing the overrides into
// plan.materials as one undo step (untagged rooms get a tag first).
//
// A "surface index" maps every paintable surface key ("<entityId>:<slot>",
// see docs/ARCHITECTURE.md) to its current material and level; the app
// builds it from the 3D model, tests build it by hand.

import { add, closestOnSegment, cross, dot, norm, perp, pointInPolygon, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
import { ensureRoomTag, type PlanData, type PlanStore, type Room, type Wall } from '../../core/model';

export type Scope = 'component' | 'object' | 'room' | 'floor' | 'plan';

export const SCOPES: { id: Scope; label: string; title: string }[] = [
  { id: 'component', label: 'Component', title: 'Paint one component: the clicked surface (a wall side along its whole straight run in the same room)' },
  { id: 'object', label: 'Object', title: 'Replace the clicked material on every surface of the clicked object' },
  { id: 'room', label: 'Room', title: 'Replace the clicked material on the walls, floor, ceiling and objects of the clicked room' },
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

/** The room one side of a wall faces (undefined outside the building). */
export function roomFacing(store: PlanStore, w: Wall, side: 'left' | 'right'): Room | undefined {
  return store.roomAt(w.levelId, offFace(w, side, 0.5, 3));
}

const typeOf = (w: Wall): unknown => (w as { typeId?: unknown }).typeId;

/**
 * The straight wall a wall record belongs to: the wall plus the collinear
 * walls of the same kind, type and thickness joined to it end to end. Walls
 * are split wherever another wall meets them, so one straight facade is
 * usually several wall records; Chief Architect treats it as one wall.
 */
export function collinearRun(walls: Wall[], w: Wall): Wall[] {
  const dir = norm(sub(w.b, w.a));
  if (dir.x === 0 && dir.y === 0) return [w];
  const onLine = (p: Vec2): boolean => Math.abs(cross(dir, sub(p, w.a))) < 0.5;
  const same = walls.filter(
    (x) =>
      x.id !== w.id &&
      x.levelId === w.levelId &&
      (x.kind ?? 'wall') === (w.kind ?? 'wall') &&
      typeOf(x) === typeOf(w) &&
      Math.abs(x.thickness - w.thickness) < 0.01 &&
      Math.abs(cross(dir, norm(sub(x.b, x.a)))) < 1e-3 &&
      onLine(x.a) &&
      onLine(x.b),
  );
  const run = [w];
  const ends = [w.a, w.b];
  for (let grew = true; grew; ) {
    grew = false;
    for (let i = same.length - 1; i >= 0; i--) {
      const x = same[i];
      if (!ends.some((p) => samePoint(p, x.a) || samePoint(p, x.b))) continue;
      run.push(x);
      ends.push(x.a, x.b);
      same.splice(i, 1);
      grew = true;
    }
  }
  return run;
}

/** The side of wall `x` that faces the same way as side `side` of wall `w` (they are parallel). */
export function matchingSide(w: Wall, side: 'left' | 'right', x: Wall): 'left' | 'right' {
  const n = scale(perp(norm(sub(w.b, w.a))), side === 'left' ? 1 : -1);
  return dot(perp(norm(sub(x.b, x.a))), n) >= 0 ? 'left' : 'right';
}

/**
 * The rest of a clicked wall side: the same side of the collinear walls it
 * continues into that face the same room (or, outside, no room) and show
 * the same material. Chief's walls are continuous, so Component and Object
 * modes paint the whole stretch of wall that bounds the clicked room (the
 * whole straight facade outside) rather than one split wall record.
 */
export function continuedWallSides(store: PlanStore, index: SurfaceIndex, key: string): string[] {
  const { entity, slot } = splitKey(key);
  if (slot !== 'left' && slot !== 'right') return [];
  const w = store.wall(entity);
  if (!w) return [];
  const plan = store.data;
  const walls = store.wallsOn(w.levelId);
  const run = collinearRun(walls, w);
  if (run.length < 2) return [];
  const room = roomFacing(store, w, slot)?.id;
  const mat = currentMaterial(index, plan, key);
  const out: string[] = [];
  for (const x of run) {
    if (x.id === w.id) continue;
    const s = matchingSide(w, slot, x);
    const k = `${x.id}:${s}`;
    if (index.size && !index.has(k) && !(k in plan.materials)) continue;
    if (currentMaterial(index, plan, k) !== mat) continue;
    if (roomFacing(store, x, s)?.id !== room) continue;
    out.push(k);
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
 * The surfaces a paint click on `target` affects in a scope (Chief
 * Architect's Material Painter Scoping Modes [M p.1104]):
 *
 * - Component: the clicked surface; a wall side together with the rest of
 *   that straight wall bounding the same room (outside: the whole facade)
 *   that shows the same material.
 * - Object: with `match`, every surface of the clicked object showing the
 *   clicked material (a wall also along its straight run), else all of them.
 * - Room: the clicked material on the walls (and solid railings) bounding
 *   the room, its floor, ceiling and moldings, the objects in it and the
 *   doors and windows in its walls. Without `match` only the clicked kind
 *   of surface is taken, whatever it shows: a wall click paints every wall
 *   side facing the room, a floor click the floor, a ceiling click the
 *   ceiling.
 * - Floor and Plan: the clicked material everywhere on the level or plan.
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
      return uniq(continuedWallSides(store, index, clicked));
    case 'object': {
      const keys = surfacesOf(index, splitKey(clicked).entity);
      return uniq([...(match ? keys.filter(same) : keys), ...continuedWallSides(store, index, clicked)]);
    }
    case 'room': {
      const room = roomForTarget(store, target);
      if (!room) return [clicked];
      const walls = store.wallsOn(room.levelId);
      const sides = wallSidesFacing(walls, room);
      const { slot } = splitKey(clicked);
      if (!match) {
        // Only the clicked kind of surface, whatever material it shows now.
        if (slot === 'floor' || slot === 'ceiling') return uniq([`${room.id}:${slot}`].filter(known));
        if (slot === 'left' || slot === 'right') return uniq(sides.filter(known));
      }
      // Chief's Room mode repaints everything in the room that shows the clicked material.
      const keys = [`${room.id}:floor`, `${room.id}:ceiling`, ...surfacesOf(index, room.id), ...sides].filter(known);
      const facing = new Set(sides.map((k) => splitKey(k).entity));
      for (const o of store.objectsOn(room.levelId)) if (pointInPolygon({ x: o.x, y: o.y }, room.center)) keys.push(...surfacesOf(index, o.id));
      for (const op of plan.openings) if (facing.has(op.wallId)) keys.push(...surfacesOf(index, op.id));
      return uniq(keys.filter(same));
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
