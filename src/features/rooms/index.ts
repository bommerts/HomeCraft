// Rooms: detected from the walls; the 'room' entity (name, type, floor
// height, fill), room fills in the plan, floors (with floor structure
// between levels, sunken and raised floors) and flat ceilings in 3D, walk
// surfaces, the ceiling over room dividers, and the plan's room types
// (registered from room-types, kept in step with the Room Types dialog).

import type { App } from '../../core/app';
import { add, detectFaces, dist, faceProbe, labelPoint, norm, perp, pointInPolygon, roomIndexAt, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, definesRooms, ensureRoomTag, newId, registerWallMergeCheck, registerWallMergeHook, registerWallMergeSpec, type Opening, type PlanData, type PlanStore, type Room, type RoomTag, type Wall } from '../../core/model';
import {
  entityTypes,
  registerBuilder3D,
  registerDrawer,
  registerEntityType,
  registerFeature,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerProps,
  roomKind,
  roomTypes,
  wallKindOf,
  type Build3DContext,
  type Field,
} from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';
import { isDeletedType, planType, planTypes, registerBuiltinTypes, syncRoomTypeRegistry } from '../room-types/types';
import { openRoomTypes } from '../room-types/types-dialog';
import { tagRoomForEditing } from '../room-types/ui';
import { OUTSIDE, paintedFace, parseSection, roomFaceKeys, sectionForTag, shownFaceKey, wallTopAt, type WallSide } from './faces';
import { cleanFloorOffset, FLOOR_FINISH, FLOOR_OFFSET_MAX, FLOOR_OFFSET_MIN, roomFloorOffset } from './structure';

export { roomFloorOffset } from './structure';

registerLayer({ id: 'rooms', name: 'Room Fills', group: 'Architectural', order: 10 });
registerLayer({ id: 'room-labels', name: 'Room Labels', group: 'Annotation', order: 85 });
registerLayer({ id: 'floors', name: 'Floors', group: 'Architectural', order: 15, has3d: true });
registerLayer({ id: 'ceilings', name: 'Ceilings', group: 'Architectural', order: 16, has3d: true });

const ROOM_FILL = 'rgba(214, 196, 160, 0.28)';

// ---------------------------------------------------------------------------
// Room types: the built-in table with its defaults, then whatever the plan
// changed in the Room Types dialog. Rooms load first, so this normalizer
// runs before other features read room kinds.

registerBuiltinTypes();
registerMigration((d) => syncRoomTypeRegistry(d));
registerNormalizer((d) => syncRoomTypeRegistry(d));

// Paint on the part of a wall side facing one room (a section, see faces.ts) goes with its wall and its room's tag on that floor.
registerNormalizer((d) => {
  let walls: Map<string, string> | null = null;
  let tags: Map<string, string> | null = null;
  for (const k of Object.keys(d.materials)) {
    const s = parseSection(k);
    if (!s) continue;
    walls ??= new Map(d.walls.map((w) => [w.id, w.levelId]));
    tags ??= new Map(d.roomTags.map((t) => [t.id, t.levelId]));
    const level = walls.get(s.wallId);
    if (!level || (s.roomId !== null && tags.get(s.roomId) !== level)) delete d.materials[k];
  }
});

// Collinear walls merging (Auto Merge Collinear Walls) compare their sides' paint only per pair, by what each room's
// part of a side shows (its section's paint, else the side's): one wall's side may be painted as a whole and the
// other's by sections (as the Material Painter paints a side looking into one room, or into several), and the merged
// wall's side faces the rooms of both. They merge when each room both walls face shows the same on each; a room only
// one wall faces keeps what it showed there, and a section of a room a wall does not face (left on a piece of a wall
// divided at a T) is ignored.
registerWallMergeSpec((_w, spec) => {
  const slots = spec.materials as Record<string, string> | undefined;
  if (!slots) return;
  const rest = Object.fromEntries(Object.entries(slots).filter(([slot]) => !/^(left|right)(@|$)/.test(slot)));
  if (Object.keys(rest).length) spec.materials = rest;
  else delete spec.materials;
});
registerWallMergeCheck((d, kept, other, turned) => {
  // Sides as the merged wall runs: a wall to be turned around has its left on the merged wall's right.
  const own = (w: Wall, side: WallSide): WallSide => (w !== turned ? side : side === 'left' ? 'right' : 'left');
  const plain = (w: Wall, side: WallSide): string | undefined => d.materials[`${w.id}:${own(w, side)}`];
  const ids = new Set([kept.id, other.id]);
  const sections = Object.keys(d.materials).some((k) => ids.has(parseSection(k)?.wallId ?? ''));
  if (!sections && plain(kept, 'left') === plain(other, 'left') && plain(kept, 'right') === plain(other, 'right')) return true;
  const facing = sideRooms(d, kept.levelId);
  const [fk, fo] = [facing(kept), facing(other)];
  for (const side of ['left', 'right'] as const) {
    const rk = fk[own(kept, side)];
    const ro = fo[own(other, side)];
    const shown = (w: Wall, room: string): string | undefined => d.materials[`${w.id}:${own(w, side)}@${room}`] ?? plain(w, side);
    for (const room of rk) if (ro.has(room) && shown(kept, room) !== shown(other, room)) return false;
    const [pk, po] = [plain(kept, side), plain(other, side)];
    if (pk === po) continue;
    // The merged side keeps the rooms' paint as sections (see the merge hook): a room with no tag can have none.
    if (po !== undefined && [...ro].some((room) => room === '' && !rk.has(room))) return false;
    if (po === undefined && rk.has('')) return false;
  }
  return true;
});
registerWallMergeHook((d, m) => {
  const L = dist(m.kept.a, m.kept.b);
  const facing = sideRooms(d, m.kept.levelId);
  // The rooms each part of the merged wall faces: the kept wall's (before the joint) and the dropped wall's.
  const [fk, fd] = [facing(m.kept, 0, m.shift), facing(m.kept, m.shift, L)];
  const key = (id: string, side: WallSide, room?: string): string => `${id}:${side}${room === undefined ? '' : `@${room}`}`;
  for (const side of ['left', 'right'] as const) {
    const pk = d.materials[key(m.kept.id, side)];
    const pd = d.materials[key(m.droppedId, side)];
    const set = (room: string, mat: string | undefined): void => {
      if (mat === undefined) delete d.materials[key(m.kept.id, side, room)];
      else d.materials[key(m.kept.id, side, room)] = mat;
    };
    // A room only the dropped wall faced shows what it showed there: its section, else its side's paint (a section
    // of the kept wall's for that room was left from a division).
    for (const room of fd[side]) {
      if (room === '' || fk[side].has(room)) continue;
      set(room, d.materials[key(m.droppedId, side, room)] ?? (pd !== pk ? pd : undefined));
    }
    // The dropped wall's side was not painted as a whole: the kept wall's side paint stays on its own rooms only.
    if (pd === undefined && pk !== undefined) {
      for (const room of fk[side]) if (room !== '' && d.materials[key(m.kept.id, side, room)] === undefined) set(room, pk);
      delete d.materials[key(m.kept.id, side)];
    }
  }
});

type SideRooms = Record<WallSide, Set<string>>;

/**
 * The rooms each side of a level's walls looks into along its stretches
 * (between s0 and s1 along it from end a, when given), from the plan alone
 * (as PlanStore.wallStretches), by what sections are keyed by: a room's tag
 * id, OUTSIDE for no room ('' for a room with no tag, which no section names).
 */
function sideRooms(d: PlanData, levelId: string): (w: Wall, s0?: number, s1?: number) => SideRooms {
  const faces = detectFaces(d.walls.filter((w) => w.levelId === levelId && definesRooms(w)));
  const tags = d.roomTags.filter((t) => t.levelId === levelId);
  // Tags go to rooms as the store matches them.
  const used = new Set<string>();
  const ids = faces.rooms.map((r) => {
    const t = tags.find((x) => !used.has(x.id) && pointInPolygon(x.at, r.center));
    if (t) used.add(t.id);
    return t?.id ?? '';
  });
  const key = (i: number): string => (i >= 0 ? (ids[i] ?? '') : OUTSIDE);
  return (w, s0 = -Infinity, s1 = Infinity) => {
    const out: SideRooms = { left: new Set(), right: new Set() };
    const mine = faces.stretches.filter((st) => st.wallId === w.id && Math.min(st.s1, s1) - Math.max(st.s0, s0) > 0.01);
    for (const st of mine) {
      out.left.add(key(st.left));
      out.right.add(key(st.right));
    }
    // A wall that bounds no room: the rooms around it, probed beside its middle (of the part asked about).
    const L = dist(w.a, w.b);
    if (!mine.length && L > 1e-9) {
      const u = { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L };
      const lo = Math.max(0, s0);
      const hi = Math.min(L, s1);
      const [a, b] = hi > lo ? [{ x: w.a.x + u.x * lo, y: w.a.y + u.y * lo }, { x: w.a.x + u.x * hi, y: w.a.y + u.y * hi }] : [w.a, w.b];
      out.left.add(key(roomIndexAt(faces.rooms, faceProbe(a, b, w.thickness, 1))));
      out.right.add(key(roomIndexAt(faces.rooms, faceProbe(a, b, w.thickness, -1))));
    }
    return out;
  };
}

function typeLabel(tag: RoomTag | undefined): string | undefined {
  if (!tag?.type || tag.type === 'unspecified') return undefined;
  return roomTypes.get(tag.type)?.label;
}

/** The name shown for a room: its tag name, else its type, else "Room". */
export function roomName(room: Room): string {
  return room.tag?.name || typeLabel(room.tag) || 'Room';
}

function perimeter(poly: Vec2[]): number {
  let s = 0;
  for (let i = 0; i < poly.length; i++) s += dist(poly[i], poly[(i + 1) % poly.length]);
  return s;
}

/**
 * Ceiling height of a room above its level's floor: the lowest wall around
 * it, each where the room's edge along it starts (a raked wall split at a T
 * starts each piece there). Railings and room dividers (kinds that host no
 * openings and are never exterior) don't count: a porch or loft bounded by
 * railings keeps the floor's height.
 */
export function roomCeilingHeight(app: App, room: Room): number {
  const hs: number[] = [];
  for (const e of room.edges) {
    const w = app.store.wall(e.wallId);
    if (!w || (wallKindOf(w).hostsOpenings === false && wallKindOf(w).exterior === false) || typeof w.height !== 'number') continue;
    hs.push(wallTopAt(w, e.s0));
  }
  return hs.length ? Math.min(...hs) : app.store.level(room.levelId)?.height ?? 96;
}

// ---------------------------------------------------------------------------
// Entity type

const rotateAbout = (p: Vec2, angle: number, about: Vec2): Vec2 => {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: about.x + x * c - y * s, y: about.y + x * s + y * c };
};

registerEntityType({
  id: 'room',
  title: (app, id) => {
    const r = app.store.room(id);
    return r ? roomName(r) : 'Room';
  },
  exists: (app, id) => !!app.store.room(id),
  levelOf: (app, id) => app.store.room(id)?.levelId,
  remove(d, id) {
    // Rooms come from walls; deleting a room clears its name and type.
    d.roomTags = d.roomTags.filter((t) => t.id !== id);
  },
  // The room itself follows its walls; moving/rotating it moves its tag
  // (name and type) so the tag stays inside the room ('auto:' rooms have
  // none), and a label at a fixed position moves along.
  translate(d, id, delta) {
    const t = d.roomTags.find((x) => x.id === id);
    if (!t) return;
    t.at = { x: t.at.x + delta.x, y: t.at.y + delta.y };
    if (t.labelSpec?.absolute && Number.isFinite(t.labelSpec.x) && Number.isFinite(t.labelSpec.y)) t.labelSpec = { ...t.labelSpec, x: t.labelSpec.x! + delta.x, y: t.labelSpec.y! + delta.y };
  },
  rotate(d, id, angle, about) {
    const t = d.roomTags.find((x) => x.id === id);
    if (!t) return;
    t.at = rotateAbout(t.at, angle, about);
    if (t.labelSpec?.absolute && Number.isFinite(t.labelSpec.x) && Number.isFinite(t.labelSpec.y)) {
      const p = rotateAbout({ x: t.labelSpec.x!, y: t.labelSpec.y! }, angle, about);
      t.labelSpec = { ...t.labelSpec, x: p.x, y: p.y };
    }
  },
  // Copy and paste [M p.443]: a room is copied with the walls that define it
  // (the parts of them around the room, with their doors, windows and
  // materials) and its name, type and specification; walls also selected are
  // copied as walls.
  copy(app, id, selection) {
    const room = app.store.room(id);
    if (!room) return null;
    const wallType = entityTypes.get('wall');
    const picked = new Set((selection ?? []).filter((r) => r.type === 'wall').map((r) => r.id));
    const walls = roomWallRuns(app.store, room)
      .filter((run) => !picked.has(run.wallId))
      .map((run) => {
        const clip = wallType?.copy?.(app, run.wallId, selection);
        return clip ? cutWallClip(app.store, clip, run, room) : clip;
      })
      .filter((x) => x !== null && x !== undefined);
    const tag = room.tag ? clone(room.tag) : null;
    const materials: Record<string, string> = {};
    if (tag) for (const [k, m] of Object.entries(app.store.data.materials)) if (k.startsWith(`${tag.id}:`)) materials[k.slice(tag.id.length + 1)] = m;
    const clip: RoomClip = { walls, tag, materials, at: labelPoint(room.inner) };
    return clip;
  },
  paste(d, data, levelId, delta) {
    const c = data as RoomClip;
    if (!c?.at) return null;
    const wallType = entityTypes.get('wall');
    for (const w of c.walls ?? []) wallType?.paste?.(d, clone(w), levelId, delta);
    const at = { x: Math.round((c.at.x + delta.x) * 100) / 100, y: Math.round((c.at.y + delta.y) * 100) / 100 };
    // Pasted onto itself (Paste Hold Position, Copy and Paste in Place): the room is already there.
    const here = d.roomTags.find((t) => t.levelId === levelId && dist(t.at, at) < 0.5);
    if (here) return here.id;
    const id = newId('r');
    const tag: RoomTag = { ...(c.tag ? clone(c.tag) : {}), id, levelId, at };
    const spec = tag.labelSpec;
    if (spec?.absolute && Number.isFinite(spec.x) && Number.isFinite(spec.y)) tag.labelSpec = { ...spec, x: spec.x! + delta.x, y: spec.y! + delta.y };
    d.roomTags.push(tag);
    for (const [slot, m] of Object.entries(c.materials ?? {})) d.materials[`${id}:${slot}`] = m;
    return id;
  },
  // A named room whose walls are all moving moves with them.
  followers(app, moving) {
    const walls = new Set(moving.filter((r) => r.type === 'wall').map((r) => r.id));
    if (!walls.size) return [];
    const levels = new Set([...walls].map((id) => app.store.wall(id)?.levelId).filter((l): l is string => !!l));
    const out: { type: string; id: string }[] = [];
    for (const levelId of levels) {
      for (const r of app.store.rooms(levelId)) {
        if (r.tag && r.wallIds.every((id) => walls.has(id))) out.push({ type: 'room', id: r.tag.id });
      }
    }
    return out;
  },
  // Open Object: an untagged room gets its tag first, so the Room
  // Specification dialog and its 3D preview keep one id for it while it is edited.
  open(app, id) {
    if (!id.startsWith('auto:')) {
      app.ui.showPanel('properties');
      return;
    }
    const tagId = tagRoomForEditing(app, id);
    app.select({ type: 'room', id: tagId });
    app.runCommand('edit.openObject');
  },
});

/** What Copy keeps of a room: its walls (as the wall type copies them), tag and tag materials. */
interface RoomClip {
  walls: unknown[];
  tag: RoomTag | null;
  materials: Record<string, string>;
  /** The room's label point, where the pasted room's tag goes (moved by the paste). */
  at: Vec2;
}

/**
 * The part of a wall around a room: its edges along that wall joined where
 * they meet, the side facing the room, and the room across (null: outside).
 */
export interface RoomWallRun {
  wallId: string;
  s0: number;
  s1: number;
  side: WallSide;
  across: string | null;
}

/**
 * The parts of the walls around a room, wall by wall as its edges reach them:
 * a wall others tee into is cut at the room's corners, and where the paint
 * its far side shows changes with the room across (as the wall split at its
 * T's is), so each part keeps that paint; where the rooms across show the
 * same paint, the part runs on whole.
 */
export function roomWallRuns(store: PlanStore, room: Room): RoomWallRun[] {
  const stretches = store.wallStretches(room.levelId);
  const out: RoomWallRun[] = [];
  const byWall = new Map<string, RoomWallRun[]>();
  for (const e of room.edges) {
    let list = byWall.get(e.wallId);
    if (!list) byWall.set(e.wallId, (list = []));
    // Each room edge is a stretch of its wall.
    const st = stretches.get(e.wallId)?.find((x) => x.s0 < e.s1 - 1e-6 && x.s1 > e.s0 + 1e-6);
    const across = (e.side === 'left' ? st?.right : st?.left)?.id ?? null;
    list.push({ wallId: e.wallId, s0: e.s0, s1: e.s1, side: e.side, across });
  }
  /** Does the far side of wall `id` (from the room on `side`) show the same paint toward rooms `p` and `q`? */
  const looksAlike = (id: string, side: WallSide, p: string | null, q: string | null): boolean => {
    const far = side === 'left' ? 'right' : 'left';
    return p === q || paintedFace(store.data, id, far, p) === paintedFace(store.data, id, far, q);
  };
  for (const list of byWall.values()) {
    list.sort((m, n) => m.s0 - n.s0);
    let cur: RoomWallRun | null = null;
    for (const r of list) {
      if (cur && cur.side === r.side && looksAlike(r.wallId, r.side, cur.across, r.across) && r.s0 <= cur.s1 + 1e-6) cur.s1 = Math.max(cur.s1, r.s1);
      else out.push((cur = { ...r }));
    }
  }
  return out;
}

/** The walls feature's copy of a wall (see walls/index.ts WallClip). */
interface WallClipLike {
  wall?: Wall & { heightB?: number };
  openings?: Opening[];
  materials?: Record<string, string>;
  openingMaterials?: Record<string, Record<string, string>>;
}

/**
 * A copied wall cut to the part of it around a copied room, with its doors
 * and windows there. Each side keeps the paint it shows there: the section
 * of the room it looks into (toward the room, the room; across, the room
 * beyond, one per run) if the side has one, else the side's.
 */
function cutWallClip(store: PlanStore, clip: unknown, run: RoomWallRun, room: Room): unknown {
  const c = clip as WallClipLike;
  const w = store.wall(run.wallId);
  if (!c?.wall || !w) return clip;
  const L = dist(w.a, w.b);
  const s0 = Math.max(0, run.s0);
  const s1 = Math.min(L, run.s1);
  const out: WallClipLike = { ...c };
  if (s0 > 1e-6 || s1 < L - 1e-6) {
    const u = norm(sub(w.b, w.a));
    const wall: Wall & { heightB?: number } = { ...c.wall, a: add(w.a, scale(u, s0)), b: add(w.a, scale(u, s1)), height: wallTopAt(w, s0) };
    const topB = wallTopAt(w, s1);
    if (Math.abs(topB - wall.height) > 0.01) wall.heightB = topB;
    else delete wall.heightB;
    out.wall = wall;
    out.openings = (c.openings ?? []).filter((o) => o.offset >= s0 - 1e-6 && o.offset <= s1 + 1e-6).map((o) => ({ ...o, offset: o.offset - s0 }));
    const kept = new Set(out.openings.map((o) => o.id));
    out.openingMaterials = Object.fromEntries(Object.entries(c.openingMaterials ?? {}).filter(([id]) => kept.has(id)));
  }
  const materials = Object.fromEntries(Object.entries(c.materials ?? {}).filter(([slot]) => !parseSection(`${w.id}:${slot}`)));
  for (const side of ['left', 'right'] as const) {
    const m = paintedFace(store.data, w.id, side, side === run.side ? room.id : run.across);
    if (m) materials[side] = m;
    else delete materials[side];
  }
  out.materials = materials;
  return out;
}

/** Edit a room's tag (creating it if needed) and keep it selected. */
function editRoom(app: App, roomId: string, fn: (tag: RoomTag, d: PlanData) => void): void {
  const room = app.store.room(roomId);
  if (!room) return;
  let tagId: string | null = null;
  app.store.commit((d) => {
    const tag = ensureRoomTag(d, room);
    fn(tag, d);
    tagId = tag.id;
  });
  if (tagId && tagId !== roomId && app.selection.some((r) => r.type === 'room' && r.id === roomId)) app.select({ type: 'room', id: tagId });
}

registerProps({
  id: 'room',
  type: 'room',
  order: 0,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const d = app.store.data;
    const cur = room.tag?.type && roomTypes.get(room.tag.type) ? room.tag.type : 'unspecified';
    const types = planTypes(d);
    if (!types.some((t) => t.id === cur)) {
      const t = planType(d, cur);
      if (t) types.push(t);
    }
    const floor = roomFloorOffset(room.tag);
    return {
      title: 'Room',
      order: 0,
      fields: [
        {
          kind: 'select',
          label: 'Room type',
          value: cur,
          options: types.map((t) => ({ value: t.id, label: isDeletedType(d, t.id) ? `${t.label} (deleted)` : t.label })),
          set: (v) =>
            editRoom(app, ref.id, (t, dd) => {
              t.type = v === 'unspecified' ? undefined : v;
              // Chief: picking a room type turns Show Room Label back on.
              if (v !== 'unspecified' && t.labelOptions?.show === false) {
                const o = { ...t.labelOptions };
                delete o.show;
                t.labelOptions = Object.keys(o).length ? o : undefined;
              }
              roomTypes.get(v)?.apply?.(dd, t.id);
            }),
        },
        { kind: 'button', label: 'Define Room Types…', run: () => openRoomTypes(app, cur) },
        { kind: 'text', label: 'Room name', value: room.tag?.name ?? '', set: (v) => editRoom(app, ref.id, (t) => (t.name = v.trim() || undefined)) },
        { kind: 'info', label: 'Function', value: functionLabel(planType(d, cur)?.fn) },
        { kind: 'info', label: 'Interior area', value: formatArea(room.area) },
        { kind: 'info', label: 'Perimeter', value: formatLength(perimeter(room.inner)) },
        { kind: 'info', label: 'Ceiling height', value: formatLength(roomCeilingHeight(app, room) - floor) },
      ],
    };
  },
});

function functionLabel(fn: string | undefined): string {
  switch (fn) {
    case undefined:
    case 'interior':
      return 'Interior';
    case 'deck':
    case 'balcony':
    case 'court':
      return `Exterior (${fn[0].toUpperCase()}${fn.slice(1)})`;
    case 'open-below':
      return 'Hybrid (Open Below)';
    default:
      return `Hybrid (${fn[0].toUpperCase()}${fn.slice(1)})`;
  }
}

// ---------------------------------------------------------------------------
// Room Specification: STRUCTURE panel (floor height)

registerProps({
  id: 'room-floor',
  type: 'room',
  order: 8,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const level = app.store.level(room.levelId);
    const elev = level?.elevation ?? 0;
    const off = roomFloorOffset(room.tag);
    const ceiling = roomCeilingHeight(app, room);
    const set = (v: number | undefined): void => editRoom(app, ref.id, (t) => (t.floorOffset = v === undefined ? undefined : cleanFloorOffset(v)));
    const fields: Field[] = [
      { kind: 'checkbox', label: `Default floor height (${level?.name ?? 'floor'})`, value: !off, set: (v) => set(v ? undefined : -4) },
      { kind: 'length', label: 'Relative floor height', value: off, min: FLOOR_OFFSET_MIN, max: FLOOR_OFFSET_MAX, set: (v) => set(v) },
      { kind: 'length', label: 'Absolute floor height', value: elev + off, min: elev + FLOOR_OFFSET_MIN, max: elev + FLOOR_OFFSET_MAX, set: (v) => set(v - elev) },
      { kind: 'info', label: 'Rough ceiling (above this floor)', value: formatLength(ceiling - off) },
      { kind: 'info', label: 'Floor finish', value: `${formatLength(FLOOR_FINISH)} (floor finish material on the Materials panel)` },
    ];
    if (roomKind(room) === 'open-below') fields.unshift({ kind: 'info', label: 'Floor', value: 'None: the room is open below' });
    return { title: 'Floor', order: 8, panel: 'Structure', fields };
  },
});

// ---------------------------------------------------------------------------
// Room Specification: FILL STYLE panel

/** A room's plan fill: its own, else its type's, else the default tint ('' = none). */
export function roomFill(app: App, room: Room): string {
  const own = room.tag?.fill;
  if (typeof own === 'string') return own;
  const byType = planType(app.store.data, room.tag?.type)?.fill;
  if (typeof byType === 'string') return byType;
  return ROOM_FILL;
}

registerProps({
  id: 'room-fill',
  type: 'room',
  order: 85,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const own = room.tag?.fill;
    const mode = own === undefined ? 'default' : own === '' ? 'none' : 'color';
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Fill',
        value: mode,
        options: [
          { value: 'default', label: 'Use Room Type Default' },
          { value: 'none', label: 'No Fill' },
          { value: 'color', label: 'Solid Color' },
        ],
        set: (v) => editRoom(app, ref.id, (t) => (t.fill = v === 'default' ? undefined : v === 'none' ? '' : t.fill || '#e9dfc9')),
      },
    ];
    if (mode === 'color') fields.push({ kind: 'color', label: 'Fill color', value: own!, set: (v) => editRoom(app, ref.id, (t) => (t.fill = v)) });
    return { title: 'Fill Style', order: 85, panel: 'Fill Style', fields };
  },
});

// ---------------------------------------------------------------------------
// Room Specification: MATERIALS panel — the walls facing the room

/**
 * Surface keys of the wall faces that look into a room (bounding walls and
 * walls standing in it): a side's own, or the room's section of a side that
 * also looks into other rooms (rooms/faces.ts).
 */
export function roomWallFaces(app: App, room: Room): string[] {
  return roomFaceKeys(
    app.store,
    room,
    app.store.wallsOn(room.levelId).filter((w) => wallKindOf(w).hostsOpenings !== false),
  );
}

registerProps({
  id: 'room-walls-material',
  type: 'room',
  order: 90.5,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const keys = roomWallFaces(app, room);
    if (!keys.length) return null;
    const mats = app.store.data.materials;
    const values = new Set(keys.map((k) => mats[k] ?? ''));
    const common = values.size === 1 ? [...values][0] : null;
    return {
      title: 'Walls',
      order: 90.5,
      panel: 'Materials',
      fields: [
        {
          kind: 'material',
          label: values.size > 1 ? 'Walls (mixed)' : 'Walls',
          value: common || null,
          set: (v) => {
            const now = app.store.room(ref.id) ?? room;
            let tagId: string | null = null;
            app.store.commit((d) => {
              // A section is kept by the room's tag (an untagged room is tagged first).
              const tags = new Map<string, string>();
              for (const k of roomWallFaces(app, now)) {
                const key = sectionForTag(app.store, d, k, tags);
                if (v) d.materials[key] = v;
                else delete d.materials[key];
              }
              tagId = tags.get(now.id) ?? null;
            });
            if (tagId && app.selection.some((r) => r.type === 'room' && r.id === ref.id)) app.select({ type: 'room', id: tagId });
          },
        },
        { kind: 'info', label: 'Applies to', value: `${keys.length} wall face${keys.length === 1 ? '' : 's'} toward this room` },
      ],
    };
  },
});

// ---------------------------------------------------------------------------
// Plan

registerDrawer({
  id: 'rooms',
  order: 10,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const r of app.store.rooms(level.id)) {
      const fill = roomFill(app, r);
      // A room with no fill still needs a (transparent) background to be picked.
      d.with({ layer: 'rooms', ref: { type: 'room', id: r.id }, pick: 0 }, () => d.polygon(r.inner, { fill: fill || 'rgba(0, 0, 0, 0.001)' }));
    }
  },
});

// ---------------------------------------------------------------------------
// 3D: floors and ceilings

/**
 * The holes that fall in a room's polygon: holes overlapping it are kept
 * (only those, so unrelated holes don't confuse triangulation), and `covered`
 * is true when one hole covers the whole room.
 */
export function holesIn(poly: Vec2[], holes: Vec2[][]): { holes: Vec2[][]; covered: boolean } {
  const out: Vec2[][] = [];
  for (const h of holes) {
    if (h.length < 3) continue;
    if (poly.every((p) => pointInPolygon(p, h) || h.some((q) => dist(p, q) < 0.5))) return { holes: [], covered: true };
    if (h.some((q) => pointInPolygon(q, poly)) || poly.some((p) => pointInPolygon(p, h))) out.push(h);
  }
  return { holes: out, covered: false };
}

/**
 * The sides of a sunken room below its walls: each wall's face continues
 * down to the lower floor (with that face's material), and the edge under
 * a room divider becomes a plain riser — the step down into the room.
 */
function buildSunkenSides(ctx: Build3DContext, room: Room, y0: number, y1: number, floorTop: number, levelId: string): void {
  const poly = room.inner;
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % n];
    if (dist(a, b) < 0.01) continue;
    let out = perp(norm(sub(b, a)));
    const mid = scale(add(a, b), 0.5);
    if (pointInPolygon(add(mid, scale(out, 0.25)), poly)) out = scale(out, -1);
    const w = ctx.store.wall(room.wallIds[i]);
    let key: string | null = null;
    if (w && wallKindOf(w).hostsOpenings !== false) {
      const wn = perp(norm(sub(w.b, w.a)));
      // The face the room shows: its section of the side when painted, else the side.
      key = shownFaceKey(ctx.plan, w.id, wn.x * out.x + wn.y * out.y < 0 ? 'left' : 'right', room.id);
    }
    // A thin slab behind the face, so its side toward the room faces the room.
    // Under a divider (no wall above) the riser runs up to the floor level.
    // Under a divider the riser reaches the divider's centreline, where the next room's floor starts.
    const depth = key ? 0.5 : (w ? w.thickness / 2 : 1) + 0.05;
    const slab = [a, b, add(b, scale(out, depth)), add(a, scale(out, depth))];
    const top = key ? y1 : floorTop;
    if (top - y0 < 0.01) continue;
    ctx.prism(slab, y0, top, ctx.mat(key, key ? 'paint-white' : 'trim-white'), { layer: key ? 'walls' : 'floors', ref: w && key ? { type: 'wall', id: w.id } : { type: 'room', id: room.id }, levelId, surface: key ?? undefined });
  }
}

registerBuilder3D({
  id: 'floors',
  order: 20,
  build(ctx) {
    const store = ctx.store;
    for (const level of ctx.plan.levels) {
      const levelHoles = ctx.floorHoles(level.id);
      const hasBelow = !!store.levelBelow(level.id);
      for (const room of store.rooms(level.id)) {
        if (roomKind(room) === 'open-below') continue;
        const cut = holesIn(room.center, levelHoles);
        if (cut.covered) continue;
        const holes = cut.holes;
        const off = roomFloorOffset(room.tag);
        const top = level.elevation + off;
        const meta = { layer: 'floors', ref: { type: 'room', id: room.id }, levelId: level.id };
        const finish = ctx.mat(`${room.id}:floor`, 'floor-oak');
        if (hasBelow) {
          const structure = ctx.mat(null, 'floor-structure');
          ctx.prism(room.center, top - level.floorThickness, top - FLOOR_FINISH, structure, { ...meta, surface: undefined }, holes);
          ctx.prism(room.center, top - FLOOR_FINISH, top, finish, { ...meta, surface: `${room.id}:floor` }, holes);
        } else {
          ctx.prism(room.center, top - 4, top, finish, { ...meta, surface: `${room.id}:floor` }, holes);
        }
        // A sunken floor: the walls' faces continue down to it (and step down at doors).
        // Walls above the bottom level already reach down through the floor structure.
        const wallBottom = hasBelow ? level.elevation - level.floorThickness : level.elevation;
        if (top < wallBottom - 0.01 || top < level.elevation - 0.01) buildSunkenSides(ctx, room, top, wallBottom, level.elevation, level.id);
        const poly = room.center;
        ctx.addWalkSurface({
          // Walking falls through any stairwell hole on the level.
          contains: (p) => pointInPolygon(p, poly) && !holes.some((h) => pointInPolygon(p, h)),
          heightAt: () => top,
        });
      }
    }
  },
});

registerBuilder3D({
  id: 'ceilings',
  order: 30,
  build(ctx) {
    const store = ctx.store;
    for (const level of ctx.plan.levels) {
      // Stairwells cut in the floor above, and rooms above that are open to
      // this level ('open-below', e.g. a two-storey foyer), cut this ceiling.
      const above = store.levelAbove(level.id);
      const holesAbove = above
        ? [...ctx.floorHoles(above.id), ...store.rooms(above.id).filter((r) => roomKind(r) === 'open-below').map((r) => r.center)]
        : [];
      for (const room of store.rooms(level.id)) {
        const kind = roomKind(room);
        if (kind === 'exterior' || kind === 'attic') continue;
        const cut = holesIn(room.inner, holesAbove);
        if (cut.covered) continue;
        const y = level.elevation + roomCeilingHeight(ctx.app, room);
        ctx.prism(
          room.inner,
          y - 0.5,
          y,
          ctx.mat(`${room.id}:ceiling`, 'paint-ceiling'),
          {
            layer: 'ceilings',
            ref: { type: 'room', id: room.id },
            levelId: level.id,
            surface: `${room.id}:ceiling`,
            shadows: false,
          },
          cut.holes,
        );
      }
    }
  },
});

/** A room's flat ceiling height above its level's floor, or null when it has no flat ceiling. */
export function flatCeilingHeight(app: App, room: Room): number | null {
  const kind = roomKind(room);
  if (kind === 'exterior' || kind === 'attic') return null;
  const c = (room.tag as { ceiling?: { type?: string; height?: number } } | undefined)?.ceiling;
  if (c?.type && c.type !== 'flat' && c.type !== 'tray' && c.type !== 'coffered') return null;
  return typeof c?.height === 'number' && Number.isFinite(c.height) && c.height > 12 ? c.height : roomCeilingHeight(app, room);
}

/** The ceiling over one stretch of a room divider or railing. */
export interface DividerCeiling {
  /** The strip over the divider (its outline, cut square where other walls tee into it). */
  strip: Vec2[];
  /** The stretch's centerline. */
  a: Vec2;
  b: Vec2;
  room: Room;
  /** The ceiling height above the level's floor. */
  h: number;
}

/**
 * Room dividers and railings are invisible 0" walls for rooms [ca-x18 §2]:
 * the ceilings either side meet at the divider's centreline. Each room's
 * ceiling stops at the divider's face, so the strip over the divider gets
 * the ceiling of the room with the lower ceiling (Chief: the break is at
 * the face toward the higher ceiling). A divider others tee into divides
 * other rooms along each stretch, so it gets a strip per stretch.
 */
export function dividerCeilings(app: App, levelId: string): DividerCeiling[] {
  const store = app.store;
  const rooms = store.rooms(levelId);
  const outlines = store.outlines(levelId);
  const out: DividerCeiling[] = [];
  for (const w of store.wallsOn(levelId)) {
    const kind = wallKindOf(w);
    if (kind.boundsRooms === false || kind.hostsOpenings !== false) continue;
    const o = outlines.get(w.id);
    if (!o) continue;
    const n = perp(norm(sub(w.b, w.a)));
    const half = w.thickness / 2;
    const stretches = store.wallStretches(levelId).get(w.id) ?? [];
    stretches.forEach((st, i) => {
      let best: { room: Room; h: number } | null = null;
      for (const r of rooms) {
        if (!r.edges.some((e) => e.wallId === w.id && e.s0 < st.s1 - 1e-6 && e.s1 > st.s0 + 1e-6)) continue;
        const h = flatCeilingHeight(app, r);
        if (h === null) continue;
        if (!best || h < best.h - 1e-6) best = { room: r, h };
      }
      if (!best) return;
      // The divider's own ends keep their joined corners; a T cuts the strip square.
      const aL = i === 0 ? o.aLeft : add(st.a, scale(n, half));
      const aR = i === 0 ? o.aRight : sub(st.a, scale(n, half));
      const bL = i === stretches.length - 1 ? o.bLeft : add(st.b, scale(n, half));
      const bR = i === stretches.length - 1 ? o.bRight : sub(st.b, scale(n, half));
      out.push({ strip: [aL, bL, bR, aR], a: st.a, b: st.b, room: best.room, h: best.h });
    });
  }
  return out;
}

registerBuilder3D({
  id: 'room-divider-ceilings',
  order: 31,
  build(ctx) {
    const store = ctx.store;
    for (const level of ctx.plan.levels) {
      const above = store.levelAbove(level.id);
      const holesAbove = above ? [...ctx.floorHoles(above.id), ...store.rooms(above.id).filter((r) => roomKind(r) === 'open-below').map((r) => r.center)] : [];
      for (const c of dividerCeilings(ctx.app, level.id)) {
        const mid = scale(add(c.a, c.b), 0.5);
        if (holesAbove.some((h) => pointInPolygon(mid, h))) continue;
        const y = level.elevation + c.h;
        const id = c.room.id;
        ctx.prism(c.strip, y - 0.5, y, ctx.mat(`${id}:ceiling`, 'paint-ceiling'), { layer: 'ceilings', ref: { type: 'room', id }, levelId: level.id, surface: `${id}:ceiling`, shadows: false });
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Startup

registerFeature({
  id: 'rooms',
  init(app) {
    // Undo, redo and opening a plan change room types without a commit.
    app.store.onChange(() => syncRoomTypeRegistry(app.store.data));
    app.store.onLoad(() => syncRoomTypeRegistry(app.store.data));
    syncRoomTypeRegistry(app.store.data);
  },
});
