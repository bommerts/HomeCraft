// Rooms: detected from the walls; the 'room' entity (name, type), room fill
// and labels in the plan, floors (with floor structure between levels) and
// flat ceilings in 3D, walk-through floor surfaces, and the core room types.

import type { App } from '../../core/app';
import { dist, pointInPolygon, labelPoint, type Vec2 } from '../../core/geometry';
import { ensureRoomTag, type PlanData, type Room, type RoomTag } from '../../core/model';
import {
  registerBuilder3D,
  registerDrawer,
  registerEntityType,
  registerLayer,
  registerProps,
  registerRoomType,
  roomKind,
  roomTypes,
  wallKindOf,
  type RoomType,
} from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';

registerLayer({ id: 'rooms', name: 'Room Fills', group: 'Architectural', order: 10 });
registerLayer({ id: 'room-labels', name: 'Room Labels', group: 'Annotation', order: 85 });
registerLayer({ id: 'floors', name: 'Floors', group: 'Architectural', order: 15, has3d: true });
registerLayer({ id: 'ceilings', name: 'Ceilings', group: 'Architectural', order: 16, has3d: true });

const ROOM_FILL = 'rgba(214, 196, 160, 0.28)';
const LABEL = '#5b5446';

// ---------------------------------------------------------------------------
// Room types (a later feature extends these with defaults)

const coreTypes: RoomType[] = [
  { id: 'unspecified', label: 'Unspecified', order: 0 },
  { id: 'living', label: 'Living Room', order: 10 },
  { id: 'family', label: 'Family Room', order: 11 },
  { id: 'kitchen', label: 'Kitchen', order: 20 },
  { id: 'dining', label: 'Dining Room', order: 21 },
  { id: 'bedroom', label: 'Bedroom', order: 30 },
  { id: 'bath', label: 'Bathroom', order: 40 },
  { id: 'hall', label: 'Hallway', order: 50 },
  { id: 'closet', label: 'Closet', order: 51 },
  { id: 'laundry', label: 'Laundry', order: 60 },
  { id: 'office', label: 'Office', order: 61 },
  { id: 'utility', label: 'Utility', order: 62 },
  { id: 'garage', label: 'Garage', order: 70, kind: 'garage' },
  { id: 'porch', label: 'Porch', order: 71, kind: 'porch' },
];
for (const t of coreTypes) registerRoomType(t);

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
 * Ceiling height of a room: the lowest wall around it. Railings and room
 * dividers (kinds that host no openings and are never exterior) don't
 * count: a porch or loft bounded by railings keeps the floor's height.
 */
export function roomCeilingHeight(app: App, room: Room): number {
  const hs = room.wallIds
    .map((id) => app.store.wall(id))
    .filter((w) => !!w && !(wallKindOf(w).hostsOpenings === false && wallKindOf(w).exterior === false))
    .map((w) => w!.height)
    .filter((h): h is number => typeof h === 'number');
  return hs.length ? Math.min(...hs) : app.store.level(room.levelId)?.height ?? 96;
}

// ---------------------------------------------------------------------------
// Entity type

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
  // (name and type) so the tag stays inside the room ('auto:' rooms have none).
  translate(d, id, delta) {
    const t = d.roomTags.find((x) => x.id === id);
    if (t) t.at = { x: t.at.x + delta.x, y: t.at.y + delta.y };
  },
  rotate(d, id, angle, about) {
    const t = d.roomTags.find((x) => x.id === id);
    if (!t) return;
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    const x = t.at.x - about.x;
    const y = t.at.y - about.y;
    t.at = { x: about.x + x * c - y * s, y: about.y + x * s + y * c };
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
});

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
  if (tagId) app.select({ type: 'room', id: tagId });
}

registerProps({
  id: 'room',
  type: 'room',
  order: 0,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const types = roomTypes.sorted();
    return {
      title: 'Room',
      order: 0,
      fields: [
        { kind: 'text', label: 'Name', value: room.tag?.name ?? '', set: (v) => editRoom(app, ref.id, (t) => (t.name = v.trim() || undefined)) },
        {
          kind: 'select',
          label: 'Type',
          value: room.tag?.type && roomTypes.get(room.tag.type) ? room.tag.type : 'unspecified',
          options: types.map((t) => ({ value: t.id, label: t.label })),
          set: (v) =>
            editRoom(app, ref.id, (t, d) => {
              t.type = v === 'unspecified' ? undefined : v;
              roomTypes.get(v)?.apply?.(d, t.id);
            }),
        },
        { kind: 'info', label: 'Area', value: formatArea(room.area) },
        { kind: 'info', label: 'Perimeter', value: formatLength(perimeter(room.inner)) },
        { kind: 'info', label: 'Ceiling height', value: formatLength(roomCeilingHeight(app, room)) },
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
      d.with({ layer: 'rooms', ref: { type: 'room', id: r.id }, pick: 0 }, () => d.polygon(r.inner, { fill: ROOM_FILL }));
    }
  },
});

registerDrawer({
  id: 'room-labels',
  order: 85,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    d.with({ layer: 'room-labels' }, () => {
      for (const r of app.store.rooms(level.id)) {
        if (r.area < 144 * 4) continue;
        const p = labelPoint(r.inner);
        const name = r.tag?.name || typeLabel(r.tag);
        if (name) {
          d.text({ x: p.x, y: p.y - 5 }, name, { size: 9, bold: true, color: LABEL });
          d.text({ x: p.x, y: p.y + 6 }, formatArea(r.area), { size: 7, color: LABEL });
        } else {
          d.text(p, formatArea(r.area), { size: 8, bold: true, color: LABEL });
        }
      }
    });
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

registerBuilder3D({
  id: 'floors',
  order: 20,
  build(ctx) {
    const store = ctx.store;
    for (const level of ctx.plan.levels) {
      const elev = level.elevation;
      const levelHoles = ctx.floorHoles(level.id);
      const hasBelow = !!store.levelBelow(level.id);
      for (const room of store.rooms(level.id)) {
        if (roomKind(room) === 'open-below') continue;
        const cut = holesIn(room.center, levelHoles);
        if (cut.covered) continue;
        const holes = cut.holes;
        const meta = { layer: 'floors', ref: { type: 'room', id: room.id }, levelId: level.id };
        const finish = ctx.mat(`${room.id}:floor`, 'floor-oak');
        if (hasBelow) {
          const structure = ctx.mat(null, 'floor-structure');
          ctx.prism(room.center, elev - level.floorThickness, elev - 0.75, structure, { ...meta, surface: undefined }, holes);
          ctx.prism(room.center, elev - 0.75, elev, finish, { ...meta, surface: `${room.id}:floor` }, holes);
        } else {
          ctx.prism(room.center, elev - 4, elev, finish, { ...meta, surface: `${room.id}:floor` }, holes);
        }
        const poly = room.center;
        ctx.addWalkSurface({
          // Walking falls through any stairwell hole on the level.
          contains: (p) => pointInPolygon(p, poly) && !holes.some((h) => pointInPolygon(p, h)),
          heightAt: () => elev,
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
