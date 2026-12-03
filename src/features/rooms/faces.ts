// Wall faces toward rooms. Chief keeps a wall whole where another wall's end
// meets its middle (a T), so one side of a wall can look into several rooms
// (and the outside) along its length. These helpers work per stretch
// (PlanStore.wallStretches) instead of at a wall's midpoint, so a wall split
// at its T's and the same wall kept whole give the same answers.
//
// A wall side's paint is `<wallId>:left|right` in plan.materials. Paint on
// only the part of a side that looks into one room (Chief: the Material
// Painter "only paints the section of the wall that defines the room", and a
// room's Walls material) is a section: `<wallId>:<side>@<roomId>`, or
// `@outside` for the part that looks into no room. It is used only where the
// side looks into more than one room; the materials feature draws it over
// the wall's face in 3D.

import { dot, norm, perp, POINT_EPS, sub, type WallOutline } from '../../core/geometry';
import { ensureRoomTag, wallLength, type PlanData, type PlanStore, type Room, type TeeStem, type Wall, type WallStretch } from '../../core/model';

export type WallSide = 'left' | 'right';

/** The section of a wall side that looks into no room. */
export const OUTSIDE = 'outside';

/** The top of a wall at s along it from end a (a raked top slopes from `height` at a to `heightB` at b). */
export function wallTopAt(w: Wall, s: number): number {
  const hb = (w as Wall & { heightB?: number }).heightB;
  const L = wallLength(w);
  if (typeof hb !== 'number' || !Number.isFinite(hb) || L < 1e-9) return w.height;
  return w.height + ((hb - w.height) * Math.min(Math.max(s, 0), L)) / L;
}

/** Where a wall's face on one side runs along it, from end a: between its mitred ends (the joined outline). */
export function faceExtent(w: Wall, outline: WallOutline | undefined, side: WallSide): [number, number] {
  const L = wallLength(w);
  if (!outline || L < 1e-9) return [0, L];
  const u = norm(sub(w.b, w.a));
  const [p, q] = side === 'left' ? [outline.aLeft, outline.bLeft] : [outline.aRight, outline.bRight];
  const s0 = dot(sub(p, w.a), u);
  const s1 = dot(sub(q, w.a), u);
  return s0 <= s1 ? [s0, s1] : [s1, s0];
}

/** The part of one side of a wall along one of its stretches, and the room it looks into. */
export interface FaceSpan {
  wall: Wall;
  side: WallSide;
  stretch: WallStretch;
  /** The room on that side (null = outside). */
  room: Room | null;
  /**
   * The face along the wall from end a: the stretch, out to the mitred end
   * at the wall's own ends, and cut where other walls end on this side at
   * their faces (on a slanted wall's obtuse side, a little past the T).
   */
  f0: number;
  f1: number;
}

/**
 * Where a wall ending on a host's side (a T) covers that side's face, along
 * the host from end a: between the stem's two faces where they cross the
 * host's face, as the mitred outlines of a host split there end. A square T
 * covers the stem's thickness about the T; a stem meeting at an angle θ
 * covers half / sin θ either side of a point h·cot θ off it (h = half the
 * host's thickness).
 */
export function stemCover(store: PlanStore, host: Wall, t: TeeStem): [number, number] {
  const stem = store.wall(t.stemId);
  if (stem) {
    // The stem's direction away from the host, in the host's frame (along it, and out of the stem's side).
    const v = norm(sub(stem[t.stemEnd === 'a' ? 'b' : 'a'], stem[t.stemEnd]));
    const cos = dot(v, norm(sub(host.b, host.a)));
    const sin = dot(v, sideNormal(host, t.side));
    if (sin > 1e-3) {
      const s = Math.max(sin, 0.1);
      const mid = t.s + ((host.thickness / 2) * cos) / s;
      return [mid - t.half / s, mid + t.half / s];
    }
  }
  return [t.s - t.half, t.s + t.half];
}

/**
 * The parts of one side of a wall in order from end a, each with the room it
 * looks into. A wall split at its T's has one part per side (one stretch);
 * kept whole it has one per stretch, and their faces add up to the pieces'.
 */
export function faceSpans(store: PlanStore, w: Wall, side: WallSide): FaceSpan[] {
  const stretches = [...(store.wallStretches(w.levelId).get(w.id) ?? [])].sort((m, n) => m.s0 - n.s0);
  if (!stretches.length) return [];
  const [e0, e1] = faceExtent(w, store.outlines(w.levelId).get(w.id), side);
  // The walls ending on this side cover the face between their own faces.
  const stems = (store.teeStems(w.levelId).get(w.id) ?? []).filter((t) => t.side === side).map((t) => ({ s: t.s, cover: stemCover(store, w, t) }));
  const covered = stems.map((t) => t.cover);
  // Where a stretch's face ends and the next one's starts: at the T, or at the faces of the walls ending on this side there
  // (a stem at a slant leaves the face on its obtuse side running on past the T).
  const cut = (s: number): [number, number] => {
    const here = stems.filter((t) => Math.abs(t.s - s) < POINT_EPS).map((t) => t.cover);
    return here.length ? [Math.min(...here.map((c) => c[0])), Math.max(...here.map((c) => c[1]))] : [s, s];
  };
  const out: FaceSpan[] = [];
  let from = e0;
  stretches.forEach((st, i) => {
    const [to, next] = i === stretches.length - 1 ? [e1, e1] : cut(st.s1);
    let parts: [number, number][] = [[from, to]];
    from = next;
    for (const [c0, c1] of covered) {
      parts = parts.flatMap(([p0, p1]): [number, number][] => {
        if (c1 <= p0 || c0 >= p1) return [[p0, p1]];
        return [
          [p0, c0],
          [c1, p1],
        ];
      });
    }
    const room = side === 'left' ? st.left : st.right;
    for (const [f0, f1] of parts) if (f1 - f0 > 0.01) out.push({ wall: w, side, stretch: st, room, f0, f1 });
  });
  return out;
}

/** The stretch of a wall that a point s along it (from end a) lies on: the first one reaching it. */
export function stretchAt(store: PlanStore, w: Wall, s: number): WallStretch | undefined {
  const list = store.wallStretches(w.levelId).get(w.id) ?? [];
  return list.find((st) => s <= st.s1 + 1e-6) ?? list[list.length - 1];
}

/** Along a wall from end a to the point nearest p. */
export function alongWall(w: Wall, p: { x: number; y: number }): number {
  return dot(sub(p, w.a), norm(sub(w.b, w.a)));
}

/** The outward normal of one side of a wall (left = perp of a->b). */
export function sideNormal(w: Wall, side: WallSide): { x: number; y: number } {
  const n = perp(norm(sub(w.b, w.a)));
  return side === 'left' ? n : { x: -n.x, y: -n.y };
}

// ---------------------------------------------------------------------------
// Sections: paint on the part of a wall side that looks into one room

export interface WallSection {
  wallId: string;
  side: WallSide;
  /** The room's id; null = the part looking into no room. */
  roomId: string | null;
}

/** Surface key of the part of a wall side that looks into a room (null: the outside). */
export function sectionKey(wallId: string, side: WallSide, roomId: string | null): string {
  return `${wallId}:${side}@${roomId ?? OUTSIDE}`;
}

/** The section a surface key names, or null for any other key. */
export function parseSection(key: string): WallSection | null {
  const m = /^([^:@]+):(left|right)@(.+)$/.exec(key);
  if (!m) return null;
  return { wallId: m[1], side: m[2] as WallSide, roomId: m[3] === OUTSIDE ? null : m[3] };
}

/**
 * The key to write, inside a commit, for a surface key: a section of an
 * untagged ("auto:") room is kept by the room's tag, made first (`tags`
 * remembers the tags made, by the room's old id). Other keys are returned as
 * they are.
 */
export function sectionForTag(store: PlanStore, d: PlanData, key: string, tags: Map<string, string>): string {
  const s = parseSection(key);
  if (!s?.roomId?.startsWith('auto:')) return key;
  let id = tags.get(s.roomId);
  if (!id) {
    const room = store.room(s.roomId);
    if (!room) return key;
    id = ensureRoomTag(d, room).id;
    tags.set(s.roomId, id);
  }
  return sectionKey(s.wallId, s.side, id);
}

/** The painted material of the part of a wall side that looks into a room: its section's, else the side's (undefined: not painted). */
export function paintedFace(d: Pick<PlanData, 'materials'>, wallId: string, side: WallSide, roomId: string | null): string | undefined {
  return d.materials[sectionKey(wallId, side, roomId)] ?? d.materials[`${wallId}:${side}`];
}

/** The plan.materials key whose material shows on the part of a wall side that looks into a room: its section's when painted, else the side's. */
export function shownFaceKey(d: Pick<PlanData, 'materials'>, wallId: string, side: WallSide, roomId: string | null): string {
  const k = sectionKey(wallId, side, roomId);
  return k in d.materials ? k : `${wallId}:${side}`;
}

/**
 * The key to paint for the part of a wall side that looks into a room (null:
 * the outside): the side's own when all of it looks into that room, else that
 * room's section (also when the section is painted already).
 */
export function roomFaceKey(store: PlanStore, w: Wall, side: WallSide, roomId: string | null): string {
  const k = sectionKey(w.id, side, roomId);
  if (k in store.data.materials) return k;
  return faceSpans(store, w, side).every((s) => (s.room?.id ?? null) === roomId) ? `${w.id}:${side}` : k;
}

/**
 * The keys to paint for every wall face looking into a room (the walls around
 * it and the walls standing in it), in wall order, left side first.
 */
export function roomFaceKeys(store: PlanStore, room: Room, walls: Wall[] = store.wallsOn(room.levelId)): string[] {
  const out: string[] = [];
  for (const w of walls) {
    for (const side of ['left', 'right'] as const) {
      if (faceSpans(store, w, side).some((s) => s.room?.id === room.id)) out.push(roomFaceKey(store, w, side, room.id));
    }
  }
  return out;
}

/** Does a door or window (by its offset along its wall) sit on a stretch that bounds or stands in the room? */
export function openingFacesRoom(store: PlanStore, wallId: string, offset: number, roomId: string): boolean {
  const w = store.wall(wallId);
  const st = w && stretchAt(store, w, offset);
  return !!st && (st.left?.id === roomId || st.right?.id === roomId);
}
