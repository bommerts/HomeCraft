// Rows of the schedules this feature registers: rooms (with their finishes:
// floor, walls, baseboard, crown and ceiling, as the Room Finish Schedule
// lists them [M p.448]), library objects by category, walls [M p.710] and
// notes (the plan's callout notes).

import type { App } from '../../core/app';
import { dist, labelPoint, type Vec2 } from '../../core/geometry';
import type { Room, Wall } from '../../core/model';
import { catalog, materialDefs, roomKind, roomTypes, wallKinds, type ScheduleColumn } from '../../core/registry';
import { formatLength, unitSystem } from '../../core/units';
import { noteNumbers } from '../annotations/data';
import { expandMacros } from '../annotations/macros';
import type { Annotation } from '../annotations/types';
import { roomMoldingList } from '../moldings/plan';
import { profileById } from '../moldings/profiles';
import type { MoldingType } from '../moldings/settings';
import { paintedFace, wallTopAt } from '../rooms/faces';
import { roomCeilingHeight, roomName } from '../rooms/index';
import { wallHooks } from '../walls/index';
import type { Cell } from './table';

export function perimeter(poly: Vec2[]): number {
  let s = 0;
  for (let i = 0; i < poly.length; i++) s += dist(poly[i], poly[(i + 1) % poly.length]);
  return s;
}

/** Levels bottom to top, with the room-number prefix: 0 for basements, 1, 2... for floors. */
export function orderedLevels(app: App): { id: string; name: string; num: number }[] {
  let floor = 0;
  return app.store.data.levels.map((l) => ({ id: l.id, name: l.name, num: l.kind === 'floor' ? ++floor : 0 }));
}

const matName = (id: string): string => materialDefs.get(id)?.name ?? id;

/** The material of a wall face that looks into a room (`side` faces it): painted for that room or the side, else the wall's own. */
function wallFaceInto(app: App, w: Wall, side: 'left' | 'right', room: Room): string {
  const own = paintedFace(app.store.data, w.id, side, room.id);
  if (own) return own;
  for (const h of wallHooks.faceMaterial) {
    try {
      const m = h(w, side);
      if (m) return m;
    } catch {
      // a hook that fails is skipped
    }
  }
  return 'paint-white';
}

/** Finish names of a room: floor, walls, baseboard, crown and ceiling ('—' where there is none). */
export function roomFinishes(app: App, r: Room): { floor: string; walls: string; base: string; crown: string; ceiling: string } {
  const kind = roomKind(r);
  const none = '—';
  const floor = kind === 'open-below' ? none : matName(app.store.data.materials[`${r.id}:floor`] ?? 'floor-oak');
  const wallMats = new Set<string>();
  if (kind !== 'exterior') {
    // Each edge is the part of a wall around the room, and the side facing it (a wall others tee into faces several rooms).
    for (const e of r.edges) {
      const w = app.store.wall(e.wallId);
      if (w) wallMats.add(matName(wallFaceInto(app, w, e.side, r)));
    }
  }
  const noCeiling = kind === 'exterior' || kind === 'attic' || kind === 'open-below';
  const ceiling = noCeiling ? none : matName(app.store.data.materials[`${r.id}:ceiling`] ?? 'paint-ceiling');
  let base = none;
  let crown = none;
  try {
    // The room's molding list (its own, its type's or the floor defaults); stacked profiles are listed together.
    const list = roomMoldingList(app.store, r);
    const names = (t: MoldingType): string => [...new Set(list.filter((x) => x.type === t).map((x) => profileById(x.profile)?.label ?? x.profile))].join(', ') || none;
    base = names('base');
    crown = names('crown');
  } catch {
    // moldings unavailable
  }
  return { floor, walls: [...wallMats].join(', ') || none, base, crown, ceiling };
}

export const ROOM_COLUMNS: ScheduleColumn[] = [
  { key: 'no', label: 'No.', align: 'center' },
  { key: 'name', label: 'Room' },
  { key: 'type', label: 'Type' },
  { key: 'floor', label: 'Floor' },
  { key: 'area', label: 'Area', align: 'right', format: 'area', total: true },
  { key: 'perimeter', label: 'Perimeter', align: 'right', format: 'length' },
  { key: 'ceiling', label: 'Ceiling Ht.', align: 'right', format: 'length' },
  { key: 'finish', label: 'Floor Finish' },
];

/** Room finish columns every room schedule can include (Columns to Include). */
export const FINISH_COLUMNS: ScheduleColumn[] = [
  { key: 'base', label: 'Baseboard' },
  { key: 'wallFinish', label: 'Wall Finish' },
  { key: 'crown', label: 'Crown' },
  { key: 'ceilingFinish', label: 'Ceiling Finish' },
  { key: 'volume', label: 'Volume', align: 'right', format: 'number', total: true },
];

export const ROOM_FINISH_COLUMNS: ScheduleColumn[] = [
  { key: 'no', label: 'No.', align: 'center' },
  { key: 'name', label: 'Room' },
  { key: 'floor', label: 'Floor' },
  { key: 'area', label: 'Area', align: 'right', format: 'area', total: true },
  { key: 'finish', label: 'Floor Finish' },
  { key: 'base', label: 'Baseboard' },
  { key: 'wallFinish', label: 'Wall Finish' },
  { key: 'ceilingFinish', label: 'Ceiling Finish' },
  { key: 'ceiling', label: 'Ceiling Ht.', align: 'right', format: 'length' },
];

export function roomRows(app: App): Record<string, Cell>[] {
  const rows: Record<string, Cell>[] = [];
  for (const level of orderedLevels(app)) {
    const rooms = app.store
      .rooms(level.id)
      .filter((r) => r.area >= 144)
      .map((r) => ({ r, p: labelPoint(r.inner) }))
      .sort((a, b) => a.p.y - b.p.y || a.p.x - b.p.x);
    rooms.forEach(({ r }, i) => {
      const t = r.tag?.type && r.tag.type !== 'unspecified' ? roomTypes.get(r.tag.type)?.label ?? '' : '';
      const kind = roomKind(r);
      const fin = roomFinishes(app, r);
      const ceil = kind === 'exterior' || kind === 'attic' ? null : roomCeilingHeight(app, r);
      rows.push({
        no: `${level.num}${String(i + 1).padStart(2, '0')}`,
        name: roomName(r),
        type: t,
        floor: level.name,
        area: r.area,
        perimeter: perimeter(r.inner),
        ceiling: ceil === null ? '—' : ceil,
        finish: fin.floor,
        base: fin.base,
        wallFinish: fin.walls,
        crown: fin.crown,
        ceilingFinish: fin.ceiling,
        // Cubic metres in metric units, cubic feet in imperial units.
        volume:
          ceil === null
            ? '\u2014'
            : unitSystem() === 'mm' || unitSystem() === 'cm' || unitSystem() === 'm'
              ? Math.round(((r.area * ceil) / 61023.744094732284) * 10) / 10
              : Math.round((r.area * ceil) / 1728),
      });
    });
  }
  return rows;
}

// ---------------------------------------------------------------------------
// Library objects

export const OBJECT_COLUMNS: ScheduleColumn[] = [
  { key: 'no', label: 'No.', align: 'center' },
  { key: 'name', label: 'Description' },
  { key: 'category', label: 'Category' },
  { key: 'size', label: 'Size (W × D × H)' },
  { key: 'floor', label: 'Floor' },
  { key: 'room', label: 'Room' },
];

/** Rows for library objects whose top-level category is one of `cats`. */
export function objectRows(app: App, cats: string[], prefix: string): Record<string, Cell>[] {
  const want = new Set(cats.map((c) => c.toLowerCase()));
  const rows: Record<string, Cell>[] = [];
  let n = 0;
  for (const level of orderedLevels(app)) {
    const objs = app.store
      .objectsOn(level.id)
      .map((o) => ({ o, item: catalog.get(o.catalogId) }))
      .filter(({ item }) => !!item && want.has(item.category.split('/')[0].trim().toLowerCase()))
      .sort((a, b) => (a.o.label || a.item!.name).localeCompare(b.o.label || b.item!.name));
    for (const { o, item } of objs) {
      n += 1;
      const parts = item!.category.split('/').map((s) => s.trim());
      const room = app.store.roomAt(level.id, { x: o.x, y: o.y });
      rows.push({
        no: `${prefix}${String(n).padStart(2, '0')}`,
        name: o.label || item!.name,
        category: parts.slice(1).join(' / ') || parts[0],
        size: `${formatLength(o.width)} × ${formatLength(o.depth)} × ${formatLength(o.height)}`,
        floor: level.name,
        room: room ? roomName(room) : '',
      });
    }
  }
  return rows;
}

// ---------------------------------------------------------------------------
// Walls

export const WALL_COLUMNS: ScheduleColumn[] = [
  { key: 'no', label: 'No.', align: 'center' },
  { key: 'type', label: 'Wall Type' },
  { key: 'kind', label: 'Kind' },
  { key: 'thickness', label: 'Thickness', align: 'right' },
  { key: 'height', label: 'Height', align: 'right' },
  { key: 'length', label: 'Length', align: 'right', format: 'length', total: true },
  { key: 'area', label: 'Area', align: 'right', format: 'area', total: true },
  { key: 'location', label: 'Int/Ext', align: 'center' },
  { key: 'floor', label: 'Floor' },
];

/**
 * One row per wall: its type, size, length and one-side area (under a raked
 * top, its mean height). A wall kept whole where others tee into it is one
 * row, as in Chief; it is exterior when any stretch of it is.
 */
export function wallRows(app: App): Record<string, Cell>[] {
  const rows: Record<string, Cell>[] = [];
  const types = new Map((app.store.data.wallTypes ?? []).map((t) => [t.id, t.name]));
  let n = 0;
  for (const level of orderedLevels(app)) {
    const ext = new Set(app.store.exteriorWalls(level.id).map((w) => w.id));
    const walls = [...app.store.wallsOn(level.id)].sort((a, b) => (types.get(a.typeId ?? '') ?? '').localeCompare(types.get(b.typeId ?? '') ?? '') || b.thickness - a.thickness);
    for (const w of walls) {
      n += 1;
      const len = dist(w.a, w.b);
      const kind = wallKinds.get(w.kind ?? 'wall');
      rows.push({
        no: `W${String(n).padStart(2, '0')}`,
        type: types.get(w.typeId ?? '') ?? (kind?.label ?? 'Wall'),
        kind: kind?.label ?? 'Wall',
        thickness: formatLength(w.thickness),
        height: formatLength(w.height),
        length: len,
        area: (len * (wallTopAt(w, 0) + wallTopAt(w, len))) / 2,
        location: ext.has(w.id) ? 'Exterior' : 'Interior',
        floor: level.name,
      });
    }
  }
  return rows;
}

// ---------------------------------------------------------------------------
// Notes

export const NOTE_COLUMNS: ScheduleColumn[] = [
  { key: 'no', label: 'No.', align: 'center' },
  { key: 'note', label: 'Note' },
  { key: 'floor', label: 'Floor' },
  { key: 'room', label: 'Room' },
];

interface NoteLike {
  id: string;
  kind: string;
  levelId: string;
  at?: Vec2;
  text?: string;
}

/**
 * The plan's Notes (the annotations feature's numbered Note objects) in
 * number order, as the Note Schedule placed in the plan lists them. A plan
 * without Notes lists its callouts with text, numbered in reading order per
 * floor.
 */
export function noteRows(app: App): Record<string, Cell>[] {
  const all = (app.store.data as { annotations?: NoteLike[] }).annotations ?? [];
  const notes = all.filter((a) => a && a.kind === 'note' && typeof a.text === 'string' && a.at);
  if (notes.length) {
    const nums = noteNumbers(all as unknown as Annotation[]);
    const levelName = new Map(app.store.data.levels.map((l) => [l.id, l.name]));
    return notes
      .map((a) => ({ a, n: nums.get(a.id) ?? 0 }))
      .sort((x, y) => x.n - y.n)
      .map(({ a, n }) => {
        const room = app.store.roomAt(a.levelId, a.at!);
        return { no: String(n), note: expandMacros(a.text!, a.levelId).replace(/\s*\n\s*/g, ' '), floor: levelName.get(a.levelId) ?? '', room: room ? roomName(room) : '' };
      });
  }
  const rows: Record<string, Cell>[] = [];
  let n = 0;
  for (const level of orderedLevels(app)) {
    const notes = all
      .filter((a) => a && a.kind === 'callout' && a.levelId === level.id && a.text && a.at)
      .sort((a, b) => a.at!.y - b.at!.y || a.at!.x - b.at!.x);
    for (const a of notes) {
      n += 1;
      const room = app.store.roomAt(level.id, a.at!);
      rows.push({ no: String(n), note: a.text!.replace(/\s*\n\s*/g, ' '), floor: level.name, room: room ? roomName(room) : '' });
    }
  }
  return rows;
}
