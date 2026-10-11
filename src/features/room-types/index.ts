// Room types with automatic labels and defaults (Chief Architect's Room
// Types, Room Labels and Living Area):
// - the full room type list, each with a function (RoomKind) and defaults
//   applied when it is picked (floor and ceiling finishes, moldings);
// - room labels: name, interior dimensions (layer room-dims) and area, with
//   per-room toggles (Label section) and plan defaults (Room Labels);
// - Tools > Area Summary (living area per floor, copyable) and
//   Tools > Auto-Name Rooms (types from the rooms' contents);
// - optional 3D room labels (layer room-labels-3d).

import './room-types.css';
import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { labelPoint } from '../../core/geometry';
import { ensureRoomTag, type Level, type PlanData, type Room } from '../../core/model';
import {
  registerCommand,
  registerDefaultsSection,
  registerDrawer,
  registerFeature,
  registerLayer,
  registerMaterial,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerRoomType,
  roomKind,
  roomTypes,
  type Field,
} from '../../core/registry';
import { formatArea } from '../../core/units';
import { areaRows, countsAsLiving, floorSummaries, listName, roomStandardArea, totalSummary } from './area';
import { autoNameSuggestions } from './autoname';
import { applyTypeDefaults, CORE_TYPE_IDS, ROOM_TYPE_DEFS, syncTypeDefaults, type RoomTypeDef } from './defs';
import { fitLabel, formatRoomDims, LABEL_DEFAULTS, labelDefaults, labelParts, roomFrame, type LabelLine, type RoomLabelDefaults } from './labels';
import { registerLabels3D, type Label3D } from './labels3d';
import { copyText, editRoomTag, table, tsv } from './ui';

export { applyTypeDefaults, typeDef, trimClassOf, ROOM_TYPE_DEFS } from './defs';
export { labelDefaults, roomFrame, formatRoomDims } from './labels';
export { areaRows, floorSummaries, countsAsLiving, roomStandardArea } from './area';

registerLayer({ id: 'room-dims', name: 'Room Dimensions', group: 'Annotation', order: 86 });
registerLayer({ id: 'room-labels-3d', name: 'Room Labels (3D)', group: 'Annotation', order: 87, has3d: true, visible3d: false });

// ---------------------------------------------------------------------------
// Fallback finishes used by room type defaults (the Materials feature
// replaces them with textured versions).

const FINISHES: { id: string; name: string; category: string; color: string; roughness: number; texture?: string; textureParams?: Record<string, unknown>; tile?: [number, number] }[] = [
  { id: 'carpet-beige', name: 'Carpet, Beige', category: 'Flooring/Carpet', color: '#cbbb9f', roughness: 1, texture: 'noise', textureParams: { spread: 0.1, dots: 14000, seed: 21 }, tile: [24, 24] },
  { id: 'carpet-gray', name: 'Carpet, Gray', category: 'Flooring/Carpet', color: '#9e9b95', roughness: 1, texture: 'noise', textureParams: { spread: 0.1, dots: 14000, seed: 22 }, tile: [24, 24] },
  { id: 'tile-white-12', name: 'Tile, White 12"', category: 'Flooring/Tile', color: '#ecebe6', roughness: 0.35 },
  { id: 'tile-gray-24', name: 'Tile, Gray 24"', category: 'Flooring/Tile', color: '#a9a7a1', roughness: 0.4 },
  { id: 'tile-beige-18', name: 'Tile, Beige 18"', category: 'Flooring/Tile', color: '#d6cab3', roughness: 0.4 },
  { id: 'tile-hex-white', name: 'Tile, White Hex', category: 'Flooring/Tile', color: '#f0efeb', roughness: 0.35 },
  { id: 'tile-marble', name: 'Tile, Marble', category: 'Flooring/Tile', color: '#e9e6e0', roughness: 0.25 },
  { id: 'tile-slate', name: 'Tile, Slate', category: 'Flooring/Tile', color: '#63666a', roughness: 0.7 },
  { id: 'vinyl-plank-gray', name: 'Vinyl Plank, Gray', category: 'Flooring/Resilient', color: '#a49e95', roughness: 0.6 },
  { id: 'concrete-broom', name: 'Concrete, Broom Finish', category: 'Paving', color: '#bdb8ae', roughness: 0.95, texture: 'noise', textureParams: { spread: 0.14 }, tile: [48, 48] },
  { id: 'decking-cedar', name: 'Decking, Cedar', category: 'Wood/Decking', color: '#e2b48b', roughness: 0.8, texture: 'wood-planks', textureParams: { planks: 12, base: 140, seed: 5 }, tile: [66, 66] },
  { id: 'decking-composite-gray', name: 'Decking, Composite Gray', category: 'Wood/Decking', color: '#8f8a83', roughness: 0.75 },
  { id: 'pavers-gray', name: 'Pavers, Gray', category: 'Paving', color: '#9c9a95', roughness: 0.9, texture: 'noise', textureParams: { spread: 0.16, seed: 31 }, tile: [36, 36] },
  { id: 'plywood', name: 'Plywood', category: 'Wood', color: '#d3b78b', roughness: 0.85 },
  { id: 'wood-cedar', name: 'Cedar', category: 'Wood', color: '#e0b088', roughness: 0.8, texture: 'wood-planks', textureParams: { planks: 16, base: 150, seed: 9 }, tile: [72, 72] },
];
for (const m of FINISHES) registerMaterial(m);

// ---------------------------------------------------------------------------
// Room types

function registerType(def: RoomTypeDef): void {
  registerRoomType({ id: def.id, label: def.label, order: def.order, kind: def.kind, apply: (d, tagId) => applyTypeDefaults(d, tagId, def.id) });
}
// New ids register now, unless a feature that loaded earlier already owns
// one (e.g. a decks or stairs feature); init() registers the core ids again
// so these richer versions win whatever order feature folders load in.
for (const def of ROOM_TYPE_DEFS) if (CORE_TYPE_IDS.includes(def.id) || !roomTypes.get(def.id)) registerType(def);

registerMigration((d) => {
  d.settings.roomLabels = { ...LABEL_DEFAULTS, ...(d.settings.roomLabels ?? {}) };
  syncTypeDefaults(d);
});
registerNormalizer(syncTypeDefaults);

// ---------------------------------------------------------------------------
// Labels in the plan

const NAME_COLOR = '#2d2a24';
const SIZE_COLOR = '#5b5446';

function isUnspecified(room: Room): boolean {
  return !room.tag?.type || room.tag.type === 'unspecified';
}

/** The name a room's label shows ('' for an unnamed Unspecified room). */
export function labelName(room: Room): string {
  if (room.tag?.name) return room.tag.name;
  if (isUnspecified(room)) return '';
  return roomTypes.get(room.tag!.type!)?.label ?? '';
}

function areaFor(app: App, room: Room, defaults: RoomLabelDefaults, ext: () => Set<string>): number {
  return defaults.areaKind === 'standard' ? roomStandardArea(app.store, room, ext()) : room.area;
}

function labelLines(app: App, room: Room, defaults: RoomLabelDefaults, ext: () => Set<string>, visible: (layer: string) => boolean): LabelLine[] {
  const parts = labelParts(room.tag, defaults);
  const name = labelName(room);
  const showSize = !(isUnspecified(room) && !room.tag?.name && defaults.unspecified === 'none');
  const small = defaults.size * 0.72;
  const lines: LabelLine[] = [];
  if (parts.name && name) lines.push({ text: defaults.uppercase ? name.toUpperCase() : name, size: defaults.size, bold: true, layer: 'room-labels' });
  if (showSize && parts.dims && visible('room-dims')) {
    const f = roomFrame(room.inner);
    lines.push({ text: formatRoomDims(f.width, f.depth), size: small, bold: false, layer: 'room-dims' });
  }
  if (showSize && parts.area) lines.push({ text: formatArea(areaFor(app, room, defaults, ext)), size: small, bold: false, layer: 'room-labels' });
  return lines;
}

function drawRoomLabels(app: App, d: DrawingBuilder, level: Level, opts: { ghost: boolean }): void {
  if (opts.ghost) return;
  const defaults = labelDefaults(app.store.data.settings);
  let ext: Set<string> | null = null;
  const extIds = (): Set<string> => (ext ??= new Set(app.store.exteriorWalls(level.id).map((w) => w.id)));
  const visible = (layer: string): boolean => app.isLayerVisible(layer);
  for (const r of app.store.rooms(level.id)) {
    if (r.area < 144 * 2) continue;
    const f = roomFrame(r.inner);
    const lines = fitLabel(labelLines(app, r, defaults, extIds, visible), f.width, f.depth);
    if (!lines.length) continue;
    const p = labelPoint(r.inner);
    const heights = lines.map((l) => l.size * 1.35);
    let y = p.y - heights.reduce((s, h) => s + h, 0) / 2;
    lines.forEach((l, i) => {
      const at = { x: p.x, y: y + heights[i] / 2 };
      y += heights[i];
      d.with({ layer: l.layer }, () => d.text(at, l.text, { size: l.size, bold: l.bold, color: l.bold ? NAME_COLOR : SIZE_COLOR }));
    });
  }
}

// ---------------------------------------------------------------------------
// 3D labels

registerLabels3D((app, levelId) => {
  const defaults = labelDefaults(app.store.data.settings);
  let ext: Set<string> | null = null;
  const extIds = (): Set<string> => (ext ??= new Set(app.store.exteriorWalls(levelId).map((w) => w.id)));
  const out: Label3D[] = [];
  for (const room of app.store.rooms(levelId)) {
    const name = labelName(room);
    const parts = labelParts(room.tag, defaults);
    if (!name || !parts.name) continue;
    const f = roomFrame(room.inner);
    const lines: string[] = [];
    if (parts.dims) lines.push(formatRoomDims(f.width, f.depth));
    if (parts.area) lines.push(formatArea(areaFor(app, room, defaults, extIds)));
    out.push({ roomId: room.id, levelId, name: defaults.uppercase ? name.toUpperCase() : name, lines });
  }
  return out;
});

// ---------------------------------------------------------------------------
// Properties: Label section

registerProps({
  id: 'room-label',
  type: 'room',
  order: 20,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const defaults = labelDefaults(app.store.data.settings);
    const parts = labelParts(room.tag, defaults);
    const f = roomFrame(room.inner);
    const ext = new Set(app.store.exteriorWalls(room.levelId).map((w) => w.id));
    const livingByKind = roomKind(room) === 'interior';
    const toggle = (key: 'name' | 'dims' | 'area', label: string): Field => ({
      kind: 'checkbox',
      label,
      value: parts[key],
      set: (v) =>
        editRoomTag(app, ref.id, (t) => {
          const o = { ...(t.labelOptions ?? {}) };
          if (v === defaults[key]) delete o[key];
          else o[key] = v;
          t.labelOptions = Object.keys(o).length ? o : undefined;
        }),
    });
    return {
      title: 'Label',
      order: 20,
      fields: [
        toggle('name', 'Show name'),
        toggle('dims', 'Show interior dimensions'),
        toggle('area', `Show ${defaults.areaKind === 'standard' ? 'standard' : 'interior'} area`),
        {
          kind: 'checkbox',
          label: 'Include in living area',
          value: countsAsLiving(app.store, room),
          set: (v) => editRoomTag(app, ref.id, (t) => (t.livingArea = v === livingByKind ? undefined : v)),
        },
        { kind: 'info', label: 'Interior size', value: formatRoomDims(f.width, f.depth) },
        { kind: 'info', label: 'Interior area', value: formatArea(room.area) },
        { kind: 'info', label: 'Standard area', value: formatArea(roomStandardArea(app.store, room, ext)) },
      ],
    };
  },
});

// ---------------------------------------------------------------------------
// Default Settings: Room Labels

function setLabelDefaults(app: App, fn: (s: RoomLabelDefaults) => void): void {
  app.store.commit((d: PlanData) => {
    const s = labelDefaults(d.settings);
    fn(s);
    d.settings.roomLabels = s;
  });
}

function labelDefaultFields(app: App): Field[] {
  const s = labelDefaults(app.store.data.settings);
  return [
    { kind: 'checkbox', label: 'Show room names', value: s.name, set: (v) => setLabelDefaults(app, (x) => (x.name = v)) },
    { kind: 'checkbox', label: 'Show interior dimensions', value: s.dims, set: (v) => setLabelDefaults(app, (x) => (x.dims = v)) },
    { kind: 'checkbox', label: 'Show room area', value: s.area, set: (v) => setLabelDefaults(app, (x) => (x.area = v)) },
    {
      kind: 'select',
      label: 'Area reported',
      value: s.areaKind,
      options: [
        { value: 'interior', label: 'Interior area (inside wall faces)' },
        { value: 'standard', label: 'Standard area (to exterior faces)' },
      ],
      set: (v) => setLabelDefaults(app, (x) => (x.areaKind = v === 'standard' ? 'standard' : 'interior')),
    },
    {
      kind: 'select',
      label: 'Unspecified rooms',
      value: s.unspecified,
      options: [
        { value: 'size', label: 'Show size only' },
        { value: 'none', label: 'No label' },
      ],
      set: (v) => setLabelDefaults(app, (x) => (x.unspecified = v === 'none' ? 'none' : 'size')),
    },
    { kind: 'checkbox', label: 'Names in capitals', value: s.uppercase, set: (v) => setLabelDefaults(app, (x) => (x.uppercase = v)) },
    { kind: 'length', label: 'Name text size', value: s.size, min: 2, max: 48, set: (v) => setLabelDefaults(app, (x) => (x.size = v)) },
  ];
}

registerDefaultsSection({ id: 'room-labels', title: 'Room Labels', order: 45, fields: labelDefaultFields });

// ---------------------------------------------------------------------------
// Tools > Area Summary

function areaSummary(app: App): void {
  const rows = areaRows(app.store);
  const floors = floorSummaries(app.store, rows);
  const total = totalSummary(floors);
  const sf = (sqin: number): string => (sqin > 0 ? formatArea(sqin) : '—');
  const summaryHeaders = ['Floor', 'Living Area', 'Garage', 'Porches', 'Decks & Patios', 'Other', 'Interior (all rooms)'];
  const summaryRows = floors.map((f) => [f.levelName, sf(f.living), sf(f.garage), sf(f.porch), sf(f.exterior), sf(f.other), sf(f.interior)]);
  const totalRow = ['Total', sf(total.living), sf(total.garage), sf(total.porch), sf(total.exterior), sf(total.other), sf(total.interior)];
  const roomHeaders = ['Room', 'Type', 'Interior Size', 'Interior Area', 'Standard Area', 'Living'];
  void app.ui.dialog({
    title: 'Area Summary',
    width: '720px',
    body: (el) => {
      const box = document.createElement('div');
      box.className = 'rt-summary';
      const h = (text: string, sub?: string): void => {
        const e = document.createElement('h3');
        e.textContent = text;
        if (sub) {
          const s = document.createElement('span');
          s.className = 'rt-sub';
          s.textContent = sub;
          e.append(s);
        }
        box.append(e);
      };
      h('Living area by floor', 'Standard area: to the outside of exterior walls and the centre of interior walls');
      box.append(
        table(
          summaryHeaders.map((label, i) => ({ label, num: i > 0 })),
          [...summaryRows.map((cells) => ({ cells })), { cells: totalRow, className: 'rt-total' }],
        ),
      );
      for (const f of floors) {
        const list = rows.filter((r) => r.levelId === f.levelId);
        h(f.levelName, list.length ? `${list.length} room${list.length === 1 ? '' : 's'} · living area ${sf(f.living)}` : 'no rooms');
        if (!list.length) continue;
        box.append(
          table(
            roomHeaders.map((label, i) => ({ label, num: i >= 3 && i <= 4 })),
            list
              .slice()
              .sort((a, b) => b.standard - a.standard)
              .map((r) => ({
                cells: [r.name, r.type, r.dims, formatArea(r.interior), r.kind === 'open-below' ? '—' : formatArea(r.standard), r.living ? 'Yes' : ''],
                className: r.living ? undefined : 'rt-muted',
              })),
          ),
        );
      }
      const actions = document.createElement('div');
      actions.className = 'rt-actions';
      const note = document.createElement('span');
      note.className = 'muted';
      note.textContent = 'Interior rooms count as living area; garages, porches, decks and open-below rooms do not. Change a room in its Label section.';
      const copy = document.createElement('button');
      copy.type = 'button';
      copy.textContent = 'Copy as Text';
      copy.addEventListener('click', () => {
        const parts = [tsv(summaryHeaders, [...summaryRows, totalRow])];
        for (const f of floors) {
          const list = rows.filter((r) => r.levelId === f.levelId);
          if (!list.length) continue;
          parts.push(
            `${f.levelName}\n${tsv(
              roomHeaders,
              list.map((r) => [r.name, r.type, r.dims, formatArea(r.interior), formatArea(r.standard), r.living ? 'Yes' : 'No']),
            )}`,
          );
        }
        void copyText(app, parts.join('\n\n'), 'Area summary');
      });
      actions.append(note, copy);
      box.append(actions);
      el.append(box);
    },
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

registerCommand({ id: 'rooms.areaSummary', label: 'Area Summary…', menu: 'Tools', order: 40, run: (app) => areaSummary(app) });

// ---------------------------------------------------------------------------
// Tools > Auto-Name Rooms

async function autoNameRooms(app: App): Promise<void> {
  const found = autoNameSuggestions(app.store);
  if (!found.length) {
    const unspecified = app.store.allRooms().filter(isUnspecified).length;
    app.ui.toast(
      unspecified
        ? `None of the ${unspecified} Unspecified room${unspecified === 1 ? '' : 's'} could be identified from ${unspecified === 1 ? 'its' : 'their'} contents.`
        : 'Every room already has a type.',
    );
    return;
  }
  const levelName = (id: string): string => app.store.level(id)?.name ?? '';
  const described = found.map((s) => {
    const f = roomFrame(s.room.inner);
    return { where: `${levelName(s.room.levelId)}, ${formatRoomDims(f.width, f.depth)} room`, type: roomTypes.get(s.type)?.label ?? s.type, reason: s.reason };
  });
  app.store.commit((d) => {
    for (const s of found) {
      const tag = ensureRoomTag(d, s.room);
      tag.type = s.type;
      applyTypeDefaults(d, tag.id, s.type);
    }
  });
  const r = await app.ui.dialog({
    title: 'Auto-Name Rooms',
    width: '480px',
    body: (el) => {
      const p = document.createElement('p');
      p.textContent = `Named ${found.length} Unspecified room${found.length === 1 ? '' : 's'} from ${found.length === 1 ? 'its' : 'their'} contents:`;
      const ul = document.createElement('ul');
      ul.className = 'rt-list';
      for (const x of described) {
        const li = document.createElement('li');
        const b = document.createElement('strong');
        b.textContent = x.type;
        const reason = document.createElement('span');
        reason.className = 'rt-reason';
        reason.textContent = ` (${x.reason})`;
        li.append(`${x.where} → `, b, reason);
        ul.append(li);
      }
      el.append(p, ul);
    },
    buttons: [
      { id: 'undo', label: 'Undo' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  if (r === 'undo') app.store.undo();
}

registerCommand({ id: 'rooms.autoName', label: 'Auto-Name Rooms', menu: 'Tools', order: 41, run: (app) => autoNameRooms(app) });

// ---------------------------------------------------------------------------
// Startup

registerFeature({
  id: 'room-types',
  init() {
    for (const def of ROOM_TYPE_DEFS) if (CORE_TYPE_IDS.includes(def.id)) registerType(def);
    registerDrawer({ id: 'room-labels', order: 85, draw: (a, d, level, opts) => drawRoomLabels(a, d, level, opts) });
  },
});

/** Exposed for other features: the display name of a room in lists and schedules. */
export { listName };
