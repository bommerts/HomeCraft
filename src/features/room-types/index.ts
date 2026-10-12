// Room types with automatic labels and defaults (Chief Architect's Room
// Types, Room Labels and Living Area):
// - the plan's room types: the built-in table plus the plan's edits and own
//   types (Default Settings > Floors and Rooms > Room Types), each with a
//   Function and defaults applied when it is picked (finishes, moldings,
//   label content, fill, living and conditioned area);
// - room labels as objects of their own: name, interior dimensions (layer
//   room-dims) and area, which can be selected, dragged, rotated and given a
//   fixed position (Label panel), with per-room toggles and plan defaults;
// - Tools > Area Summary (living and conditioned area per floor, copyable)
//   and Tools > Auto-Name Rooms (types from the rooms' contents);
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
  roomTypes,
  type Field,
} from '../../core/registry';
import { formatArea } from '../../core/units';
import { areaRows, countsAsConditioned, countsAsLiving, floorSummaries, listName, roomStandardArea, totalSummary, typeCountsAsConditioned, typeCountsAsLiving } from './area';
import { autoNameSuggestions } from './autoname';
import { roomLabelAnchor } from './label-entity';
import {
  cleanLabelSpec,
  fitLabel,
  formatRoomDims,
  labelDefaults,
  labelParts,
  layoutLabel,
  migrateLabelDefaults,
  roomFrame,
  setLabelRelative,
  type LabelLine,
  type RoomLabelDefaults,
  type RoomLabelSpec,
} from './labels';
import { registerLabels3D, type Label3D } from './labels3d';
import { isUnspecified, labelName } from './naming';
import './types-dialog';
import { applyTypeDefaults, planType, syncTypeDefaults } from './types';
import { copyText, editRoomTag, table, tsv } from './ui';
import { roomFloorOffset } from '../rooms/structure';

export { applyTypeDefaults, planType, planTypes, typeApplyHooks } from './types';
export { typeDef, trimClassOf, ROOM_TYPE_DEFS } from './defs';
export { labelDefaults, roomFrame, formatRoomDims } from './labels';
export { areaRows, floorSummaries, countsAsLiving, countsAsConditioned, roomStandardArea } from './area';
export { labelName } from './naming';
export { openRoomTypes, openRoomTypeDefaults } from './types-dialog';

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
// Data

registerMigration((d) => {
  d.settings.roomLabels = migrateLabelDefaults(d.settings.roomLabels);
  syncTypeDefaults(d);
});
registerNormalizer(syncTypeDefaults);

// ---------------------------------------------------------------------------
// Labels in the plan

const NAME_COLOR = '#2d2a24';
const SIZE_COLOR = '#5b5446';

function areaFor(app: App, room: Room, defaults: RoomLabelDefaults, ext: () => Set<string>): number {
  return defaults.areaKind === 'standard' ? roomStandardArea(app.store, room, ext()) : room.area;
}

/** The lines of a room's label (none when it is suppressed). */
function labelLines(app: App, room: Room, defaults: RoomLabelDefaults, ext: () => Set<string>, visible: (layer: string) => boolean): LabelLine[] {
  if (room.tag?.labelOptions?.show === false) return [];
  const type = planType(app.store.data, room.tag?.type);
  const parts = labelParts(room.tag, defaults, type?.labelParts);
  const spec = room.tag?.labelSpec;
  const custom = spec?.text?.trim();
  const name = labelName(room);
  const showSize = !!custom || !(isUnspecified(room) && !room.tag?.name && defaults.unspecified === 'none');
  const size = spec?.size ?? defaults.size;
  const small = size * 0.72;
  const lines: LabelLine[] = [];
  if (custom) {
    for (const t of custom.split(/\r?\n/)) if (t.trim()) lines.push({ text: t, size, bold: true, layer: 'room-labels' });
  } else if (parts.name && name) lines.push({ text: defaults.uppercase ? name.toUpperCase() : name, size, bold: true, layer: 'room-labels' });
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
    const spec = r.tag?.labelSpec;
    // A label the user placed keeps its size; an automatic one shrinks to fit its room.
    const raw = labelLines(app, r, defaults, extIds, visible);
    const lines = spec?.x !== undefined || spec?.y !== undefined || spec?.size ? raw : fitLabel(raw, f.width, f.depth);
    if (!lines.length) continue;
    const { lines: placed, box } = layoutLabel(lines, roomLabelAnchor(r), spec?.angle ?? 0);
    const angle = ((spec?.angle ?? 0) * Math.PI) / 180;
    // The label is an object of its own: clicking it selects the label, not what lies under it.
    d.with({ layer: 'room-labels', ref: { type: 'room-label', id: r.id }, pick: 3 }, () => {
      if (spec?.fill || spec?.border) d.polygon(box, { fill: spec.fill || undefined, stroke: spec.border ? { color: NAME_COLOR, width: 1 } : undefined });
      for (const l of placed) d.with({ layer: l.layer }, () => d.text(l.at, l.text, { size: l.size, bold: l.bold, color: l.bold ? NAME_COLOR : SIZE_COLOR, angle: angle || undefined }));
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
    const lines = labelLines(app, room, defaults, extIds, () => true);
    const head = lines.find((l) => l.bold);
    if (!head) continue;
    out.push({ roomId: room.id, levelId, name: head.text, lines: lines.filter((l) => l !== head).map((l) => l.text), at: roomLabelAnchor(room), floor: roomFloorOffset(room.tag) });
  }
  return out;
});

// ---------------------------------------------------------------------------
// Room Specification: LABEL panel

function editSpec(app: App, roomId: string, fn: (s: RoomLabelSpec, center: { x: number; y: number }) => RoomLabelSpec | undefined | void): void {
  editRoomTag(app, roomId, (t) => {
    const room = app.store.room(roomId);
    const center = room ? labelPoint(room.inner) : t.at;
    const s: RoomLabelSpec = { ...(t.labelSpec ?? {}) };
    const r = fn(s, center);
    t.labelSpec = cleanLabelSpec(r === undefined ? s : r ?? {});
  });
}

registerProps({
  id: 'room-label',
  type: 'room',
  order: 20,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const defaults = labelDefaults(app.store.data.settings);
    const type = planType(app.store.data, room.tag?.type);
    const parts = labelParts(room.tag, defaults, type?.labelParts);
    const spec = room.tag?.labelSpec ?? {};
    const center = labelPoint(room.inner);
    const anchor = roomLabelAnchor(room);
    const relative = !spec.absolute;
    const toggle = (key: 'name' | 'dims' | 'area', label: string): Field => ({
      kind: 'checkbox',
      label,
      value: parts[key],
      set: (v) =>
        editRoomTag(app, ref.id, (t) => {
          const o = { ...(t.labelOptions ?? {}) };
          const byType = type?.labelParts[key] ?? defaults[key];
          if (v === byType) delete o[key];
          else o[key] = v;
          t.labelOptions = Object.keys(o).length ? o : undefined;
        }),
    });
    const display: Field[] = [
      {
        kind: 'checkbox',
        label: 'Suppress label in all views',
        value: room.tag?.labelOptions?.show === false,
        set: (v) =>
          editRoomTag(app, ref.id, (t) => {
            const o = { ...(t.labelOptions ?? {}) };
            if (v) o.show = false;
            else delete o.show;
            t.labelOptions = Object.keys(o).length ? o : undefined;
          }),
      },
      toggle('name', 'Show room name'),
      toggle('dims', 'Show interior dimensions'),
      toggle('area', `Show ${defaults.areaKind === 'standard' ? 'standard' : 'interior'} area`),
    ];
    const content: Field[] = [
      {
        kind: 'select',
        label: 'Label',
        value: spec.text ? 'specify' : 'auto',
        options: [
          { value: 'auto', label: 'Automatic label' },
          { value: 'specify', label: 'Specify label' },
        ],
        set: (v) => editSpec(app, ref.id, (s) => void (s.text = v === 'specify' ? s.text || labelName(app.store.room(ref.id) ?? room) || 'Room' : undefined)),
      },
    ];
    if (spec.text) content.push({ kind: 'text', label: 'Text', value: spec.text, multiline: true, set: (v) => editSpec(app, ref.id, (s) => void (s.text = v)) });
    const appearance: Field[] = [
      { kind: 'checkbox', label: 'Display border', value: !!spec.border, set: (v) => editSpec(app, ref.id, (s) => void (s.border = v)) },
      {
        kind: 'select',
        label: 'Fill',
        value: spec.fill ? 'color' : 'none',
        options: [
          { value: 'none', label: 'No Fill' },
          { value: 'color', label: 'Solid Color' },
        ],
        set: (v) => editSpec(app, ref.id, (s) => void (s.fill = v === 'color' ? s.fill || '#ffffff' : undefined)),
      },
    ];
    if (spec.fill) appearance.push({ kind: 'color', label: 'Fill color', value: spec.fill, set: (v) => editSpec(app, ref.id, (s) => void (s.fill = v)) });
    appearance.push(
      { kind: 'checkbox', label: 'Use text style (Room Labels default size)', value: !spec.size, set: (v) => editSpec(app, ref.id, (s) => void (s.size = v ? undefined : defaults.size)) },
    );
    if (spec.size) appearance.push({ kind: 'length', label: 'Character height', value: spec.size, min: 1, max: 96, set: (v) => editSpec(app, ref.id, (s) => void (s.size = v)) });
    const position: Field[] = [
      {
        kind: 'checkbox',
        label: 'Relative (to the room’s centre)',
        value: relative,
        set: (v) => editSpec(app, ref.id, (s, c) => setLabelRelative(s, c, v) ?? {}),
      },
      {
        kind: 'length',
        label: relative ? 'X offset' : 'X position',
        value: relative ? anchor.x - center.x : anchor.x,
        set: (v) => editSpec(app, ref.id, (s) => void (s.x = v)),
      },
      {
        kind: 'length',
        label: relative ? 'Y offset' : 'Y position',
        value: relative ? anchor.y - center.y : anchor.y,
        set: (v) => editSpec(app, ref.id, (s) => void (s.y = v)),
      },
      { kind: 'angle', label: 'Angle', value: spec.angle ?? 0, set: (v) => editSpec(app, ref.id, (s) => void (s.angle = ((((v + 180) % 360) + 360) % 360) - 180)) },
    ];
    if (spec.x !== undefined || spec.y !== undefined || spec.absolute || spec.angle)
      position.push({ kind: 'button', label: 'Automatic position (room centre)', run: () => editSpec(app, ref.id, (s) => void (delete s.x, delete s.y, delete s.absolute, delete s.angle)) });
    const f = roomFrame(room.inner);
    const ext = new Set(app.store.exteriorWalls(room.levelId).map((w) => w.id));
    return [
      { title: 'Display Options', order: 20, panel: 'Label', fields: display },
      { title: 'Label Content', order: 20.1, panel: 'Label', fields: content },
      { title: 'Appearance', order: 20.2, panel: 'Label', fields: appearance },
      { title: 'Position and Orientation', order: 20.3, panel: 'Label', fields: position },
      {
        title: 'Room Size',
        order: 20.4,
        panel: 'Label',
        fields: [
          { kind: 'info', label: 'Interior dimensions', value: formatRoomDims(f.width, f.depth) },
          { kind: 'info', label: 'Interior area', value: formatArea(room.area) },
          { kind: 'info', label: 'Standard area', value: formatArea(roomStandardArea(app.store, room, ext)) },
        ],
      },
    ];
  },
});

// ---------------------------------------------------------------------------
// Room Specification: GENERAL panel (Living and Conditioned Area)

registerProps({
  id: 'room-areas',
  type: 'room',
  order: 5,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const living = typeCountsAsLiving(app.store, room);
    const conditioned = typeCountsAsConditioned(app.store, room);
    const tri = (v: boolean | undefined): string => (v === undefined ? 'default' : v ? 'yes' : 'no');
    const from = (v: string): boolean | undefined => (v === 'default' ? undefined : v === 'yes');
    return {
      title: 'Living Area',
      order: 5,
      panel: 'General',
      fields: [
        {
          kind: 'select',
          label: 'Living area',
          value: tri(room.tag?.livingArea),
          options: [
            { value: 'default', label: `Use Default for Room Type (${living ? 'Included' : 'Excluded'})` },
            { value: 'yes', label: 'Include in Total Living Area Calculation' },
            { value: 'no', label: 'Exclude from Total Living Area Calculation' },
          ],
          set: (v) => editRoomTag(app, ref.id, (t) => (t.livingArea = from(v))),
        },
        {
          kind: 'select',
          label: 'Conditioned',
          value: tri(room.tag?.conditioned),
          options: [
            { value: 'default', label: `Use Default for Room Type (${conditioned ? 'Conditioned' : 'Unconditioned'})` },
            { value: 'yes', label: 'Conditioned' },
            { value: 'no', label: 'Unconditioned' },
          ],
          set: (v) => editRoomTag(app, ref.id, (t) => (t.conditioned = from(v))),
        },
        { kind: 'info', label: 'In living area', value: countsAsLiving(app.store, room) ? 'Yes' : 'No' },
        { kind: 'info', label: 'In conditioned area', value: countsAsConditioned(app.store, room) ? 'Yes' : 'No' },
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
        { value: 'none', label: 'No label (Chief default)' },
        { value: 'size', label: 'Show size only' },
      ],
      set: (v) => setLabelDefaults(app, (x) => (x.unspecified = v === 'size' ? 'size' : 'none')),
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
  const summaryHeaders = ['Floor', 'Living Area', 'Garage', 'Porches', 'Decks & Patios', 'Other', 'Conditioned', 'Interior (all rooms)'];
  const summaryRows = floors.map((f) => [f.levelName, sf(f.living), sf(f.garage), sf(f.porch), sf(f.exterior), sf(f.other), sf(f.conditioned), sf(f.interior)]);
  const totalRow = ['Total', sf(total.living), sf(total.garage), sf(total.porch), sf(total.exterior), sf(total.other), sf(total.conditioned), sf(total.interior)];
  const roomHeaders = ['Room', 'Type', 'Interior Size', 'Interior Area', 'Standard Area', 'Living', 'Conditioned'];
  void app.ui.dialog({
    title: 'Area Summary',
    width: '780px',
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
                cells: [r.name, r.type, r.dims, formatArea(r.interior), r.kind === 'open-below' ? '—' : formatArea(r.standard), r.living ? 'Yes' : '', r.conditioned ? 'Yes' : ''],
                className: r.living ? undefined : 'rt-muted',
              })),
          ),
        );
      }
      const actions = document.createElement('div');
      actions.className = 'rt-actions';
      const note = document.createElement('span');
      note.className = 'muted';
      note.textContent = 'Room types set Living and Conditioned Area (Room Types); change a room on its General panel.';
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
              list.map((r) => [r.name, r.type, r.dims, formatArea(r.interior), formatArea(r.standard), r.living ? 'Yes' : 'No', r.conditioned ? 'Yes' : 'No']),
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
      { id: 'ok', label: 'OK', primary: true },
      { id: 'undo', label: 'Undo' },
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
    registerDrawer({ id: 'room-labels', order: 85, draw: (a, d, level, opts) => drawRoomLabels(a, d, level, opts) });
  },
});

/** Exposed for other features: the display name of a room in lists and schedules. */
export { listName };
