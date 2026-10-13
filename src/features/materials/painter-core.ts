// Material painter logic without UI: which surfaces a paint click affects
// for each scope (Chief Architect's Component / Object / Room / Floor / Plan
// modes), which wall side faces which room, and writing the overrides into
// plan.materials as one undo step (untagged rooms get a tag first).
//
// A "surface index" maps every paintable surface key ("<entityId>:<slot>",
// see docs/ARCHITECTURE.md) to its current material and level; the app
// builds it from the 3D model, tests build it by hand.
//
// Chief keeps a wall whole where others tee into it, so one side of a wall
// can look into several rooms; Component, Object and Room modes "only paint
// the section of the wall that defines the room" [Material Painter and
// Walls]. Such a part of a side is a section key, `<wallId>:<side>@<roomId>`
// (rooms/faces.ts); a side that looks into one room only is painted as a
// whole, so walls split at their T's paint exactly as before.

import { add, closestOnSegment, cross, dist, dot, norm, perp, pointInPolygon, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
import { ensureRoomTag, type PlanData, type PlanStore, type Room, type Wall } from '../../core/model';
import { alongWall, faceSpans, openingFacesRoom, parseSection, roomFaceKey, roomFaceKeys, sectionForTag, stretchAt, type WallSection, type WallSide } from '../rooms/faces';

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

/**
 * The material a surface shows now: the index (from the model), else the
 * plan's override. A wall section not painted yet shows its side's.
 */
export function currentMaterial(index: SurfaceIndex, plan: PlanData, key: string): string | undefined {
  const own = index.get(key)?.material ?? plan.materials[key];
  if (own !== undefined) return own;
  const s = parseSection(key);
  return s ? currentMaterial(index, plan, `${s.wallId}:${s.side}`) : undefined;
}

/** Is a surface in the model (or painted)? Anything is with no index; a wall section is when its side is. */
export function knownSurface(index: SurfaceIndex, plan: PlanData, key: string): boolean {
  if (index.size === 0 || index.has(key) || key in plan.materials) return true;
  const s = parseSection(key);
  return !!s && knownSurface(index, plan, `${s.wallId}:${s.side}`);
}

/** The wall face a surface key names: a wall side, or a room's section of one (`section`). */
export function wallFaceOf(store: PlanStore, key: string): { wall: Wall; side: WallSide; section: WallSection | null } | null {
  const section = parseSection(key);
  if (section) {
    const wall = store.wall(section.wallId);
    return wall ? { wall, side: section.side, section } : null;
  }
  const { entity, slot } = splitKey(key);
  const wall = slot === 'left' || slot === 'right' ? store.wall(entity) : undefined;
  return wall ? { wall, side: slot as WallSide, section: null } : null;
}

/** The room the part of a wall side at `at` (else its middle) looks into: its id, null outside. */
export function roomAlongSide(store: PlanStore, w: Wall, side: WallSide, at?: Vec2): string | null {
  const spans = faceSpans(store, w, side);
  if (!spans.length) return roomFacing(store, w, side)?.id ?? null;
  const s = at ? alongWall(w, at) : dist(w.a, w.b) / 2;
  const gap = (sp: (typeof spans)[number]): number => Math.max(sp.f0 - s, s - sp.f1, 0);
  const span = spans.reduce((best, sp) => (gap(sp) < gap(best) ? sp : best));
  return span.room?.id ?? null;
}

/**
 * The key a Component, Object or Room mode click paints: a click on a wall
 * side paints the part of it that looks into the clicked room (the whole
 * side when it looks into that room only); other surfaces as they are.
 */
export function clickedSurface(store: PlanStore, target: PaintTarget): string {
  const face = wallFaceOf(store, target.surface);
  if (!face || face.section) return target.surface;
  return roomFaceKey(store, face.wall, face.side, roomAlongSide(store, face.wall, face.side, target.at));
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

/**
 * Surface keys of the wall sides that face a room (any part of the side
 * borders the room), by probing beside the walls. Painting uses the room's
 * own parts of the sides instead (rooms/faces.ts roomFaceKeys).
 */
export function wallSidesFacing(walls: Wall[], room: Pick<Room, 'inner'>): string[] {
  const out: string[] = [];
  for (const w of walls) {
    for (const side of ['left', 'right'] as const) {
      if ([0.5, 0.15, 0.85].some((t) => pointInPolygon(offFace(w, side, t), room.inner))) out.push(`${w.id}:${side}`);
    }
  }
  return out;
}

/** The room one side of a wall faces at its middle (undefined outside the building). */
export function roomFacing(store: PlanStore, w: Wall, side: 'left' | 'right'): Room | undefined {
  return store.roomAt(w.levelId, offFace(w, side, 0.5, 3));
}

const typeOf = (w: Wall): unknown => (w as { typeId?: unknown }).typeId;

/**
 * The straight wall a wall record belongs to: the wall plus the collinear
 * walls of the same kind, type and thickness joined to it end to end. A
 * wall split where others tee into it (or at a break) is several wall
 * records; Chief Architect treats the straight facade as one wall.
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
 * The rest of a clicked wall side (a side, or a room's section of one): the
 * same side of the collinear walls it continues into, where they face the
 * same room (or, outside, no room) and show the same material. Chief's
 * walls are continuous, so Component and Object modes paint the whole
 * stretch of wall that bounds the clicked room (the whole straight facade
 * outside) rather than one split wall record.
 */
export function continuedWallSides(store: PlanStore, index: SurfaceIndex, key: string): string[] {
  const face = wallFaceOf(store, key);
  if (!face) return [];
  const { wall: w, side: slot } = face;
  const plan = store.data;
  const walls = store.wallsOn(w.levelId);
  const run = collinearRun(walls, w);
  if (run.length < 2) return [];
  const room = face.section ? face.section.roomId : roomAlongSide(store, w, slot);
  const mat = currentMaterial(index, plan, key);
  const out: string[] = [];
  for (const x of run) {
    if (x.id === w.id) continue;
    const s = matchingSide(w, slot, x);
    if (!faceSpans(store, x, s).some((sp) => (sp.room?.id ?? null) === room)) continue;
    const k = roomFaceKey(store, x, s, room);
    if (!knownSurface(index, plan, k)) continue;
    if (currentMaterial(index, plan, k) !== mat) continue;
    out.push(k);
  }
  return out;
}

/** The room a painted surface belongs to or faces (a wall side: the room the clicked part of it looks into). */
export function roomForTarget(store: PlanStore, t: PaintTarget): Room | undefined {
  const face = wallFaceOf(store, t.surface);
  if (face) {
    // Not the room at the side's middle: a whole wall's side can look into a room there and outside where clicked.
    const id = face.section ? face.section.roomId : roomAlongSide(store, face.wall, face.side, t.at);
    return id === null ? undefined : store.room(id);
  }
  const { entity, slot } = splitKey(t.surface);
  if (slot === 'floor' || slot === 'ceiling') {
    const r = store.room(entity);
    if (r) return r;
  }
  if (t.at) {
    const r = store.roomAt(t.levelId, t.at);
    if (r) return r;
  }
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
 *   that shows the same material. A wall that faces several rooms on the
 *   clicked side is painted only where it faces the clicked room.
 * - Object: with `match`, every surface of the clicked object showing the
 *   clicked material (a wall also along its straight run, and its far side
 *   across the clicked stretch), else all of them.
 * - Room: the clicked material on the walls (and solid railings) bounding
 *   the room, its floor, ceiling and moldings, the objects in it and the
 *   doors and windows in its walls. Without `match` only the clicked kind
 *   of surface is taken, whatever it shows: a wall click paints every wall
 *   face looking into the room, a floor click the floor, a ceiling click
 *   the ceiling. A wall face shared with other rooms is painted only where
 *   it looks into this one.
 * - Floor and Plan: the clicked material everywhere on the level or plan.
 */
export function scopeSurfaces(store: PlanStore, index: SurfaceIndex, target: PaintTarget, scope: Scope, match: boolean): string[] {
  const plan = store.data;
  const local = scope === 'component' || scope === 'object' || scope === 'room';
  const clicked = local ? clickedSurface(store, target) : target.surface;
  const mat = currentMaterial(index, plan, clicked);
  const same = (k: string): boolean => currentMaterial(index, plan, k) === mat;
  const known = (k: string): boolean => knownSurface(index, plan, k);
  const uniq = (keys: string[]): string[] => [...new Set([clicked, ...keys])];
  const face = wallFaceOf(store, clicked);
  switch (scope) {
    case 'component':
      return uniq(continuedWallSides(store, index, clicked));
    case 'object': {
      if (face) {
        // The wall's far side across the clicked stretch (a split wall's other side), for each room it looks into there.
        const st = stretchAt(store, face.wall, target.at ? alongWall(face.wall, target.at) : dist(face.wall.a, face.wall.b) / 2);
        const far: WallSide = face.side === 'left' ? 'right' : 'left';
        const across = new Set(faceSpans(store, face.wall, far).filter((sp) => sp.stretch === st).map((sp) => sp.room?.id ?? null));
        const sides = [...across].map((r) => roomFaceKey(store, face.wall, far, r)).filter(known);
        // And the wall's surfaces that are not its sides: a pony wall's lower faces and cap, a foundation wall's sill...
        const keys = [...sides, ...surfacesOf(index, face.wall.id).filter((k) => !wallFaceOf(store, k))];
        return uniq([...(match ? keys.filter(same) : keys), ...continuedWallSides(store, index, clicked)]);
      }
      const keys = surfacesOf(index, splitKey(clicked).entity);
      return uniq([...(match ? keys.filter(same) : keys), ...continuedWallSides(store, index, clicked)]);
    }
    case 'room': {
      const room = roomForTarget(store, target);
      if (!room) return [clicked];
      const sides = roomFaceKeys(store, room);
      const { slot } = splitKey(clicked);
      if (!match) {
        // Only the clicked kind of surface, whatever material it shows now.
        if (slot === 'floor' || slot === 'ceiling') return uniq([`${room.id}:${slot}`].filter(known));
        if (face) return uniq(sides.filter(known));
      }
      // Chief's Room mode repaints everything in the room that shows the clicked material.
      const keys = [`${room.id}:floor`, `${room.id}:ceiling`, ...surfacesOf(index, room.id), ...sides].filter(known);
      for (const o of store.objectsOn(room.levelId)) if (pointInPolygon({ x: o.x, y: o.y }, room.center)) keys.push(...surfacesOf(index, o.id));
      for (const op of plan.openings) if (openingFacesRoom(store, op.wallId, op.offset, room.id)) keys.push(...surfacesOf(index, op.id));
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

/** The key to write for a surface: untagged rooms are tagged first (inside a commit), also for their sections of wall sides. */
export function resolveKey(store: PlanStore, d: PlanData, key: string, tags: Map<string, string>): string | null {
  if (parseSection(key)) return sectionForTag(store, d, key, tags);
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
