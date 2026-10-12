// Room moldings (Chief Architect's base, chair rail and crown moldings
// [M p.462–463, p.970–981]): a list of library profiles per room — each
// with its Type, size and offsets, stacked as needed — over the room type's
// and the floor defaults; swept in 3D along the inside faces of the room's
// walls with mitred corners, broken at doors, cased openings, windows they
// would cross and behind cabinets. Also room wall coverings (wainscot,
// tile), molding polylines and lines, the Moldings library, the Molding
// Report and Interior Trim estimate lines.

import * as THREE from 'three';
import './moldings.css';
import type { App } from '../../core/app';
import { ensureRoomTag, type PlanData, type Room } from '../../core/model';
import {
  registerBuilder3D,
  registerCommand,
  registerDefaultsSection,
  registerEstimator,
  registerLayer,
  registerMigration,
  registerProps,
  roomKind,
  type Field,
  type PropSection,
} from '../../core/registry';
import { openDefaultsSection } from '../../core/ui/defaults-dialog';
import { formatLength } from '../../core/units';
import { planType, typeApplyHooks } from '../room-types/types';
import { copyText, editRoomTag, liveFields, table, tsv } from '../room-types/ui';
import { roomFloorOffset } from '../rooms/structure';
import { moldingListField } from './editor';
import { addToTotals, orderQuantity, roomCeiling, roomMoldingList, roomMoldings, sortTotals, STICK_FEET, typeInfo, type MoldingTotal } from './plan';
import { buildMoldingPolylines, polylineTotals } from './polylines';
import { profileById, profilesOf, type MoldingKind } from './profiles';
import { roomRuns } from './runs';
import {
  describeList,
  legacyToList,
  MOLDING_DEFAULTS,
  moldingDefaults,
  MOLDING_TYPES,
  TYPE_LABEL,
  TYPE_SURFACE,
  typeMoldings,
  validList,
  type MoldingDefaults,
  type MoldingItem,
  type MoldingType,
} from './settings';
import { sweepRuns } from './sweep';
import { COVERING_PRESETS, coveringBand, coveringOutline, roomCoverings, type WallCovering } from './wallcover';
import './corner-trim';
import './replace';

export { roomMoldings, moldingTotals, roomCeiling, roomMoldingList } from './plan';
export { effectiveMoldings, moldingDefaults } from './settings';
export { PROFILES, profileById } from './profiles';
export { moldingListField, pickProfile } from './editor';

registerLayer({ id: 'moldings', name: 'Moldings', group: 'Interior', order: 52, has3d: true });

registerMigration((d) => {
  d.settings.moldings = { ...MOLDING_DEFAULTS, ...(d.settings.moldings ?? {}) };
  // Earlier versions kept one setting per slot (base, chair rail, crown): now a list.
  const defaults = moldingDefaults(d.settings);
  for (const tag of d.roomTags) {
    if (!tag.moldings || typeof tag.moldings !== 'object') {
      delete tag.moldings;
      continue;
    }
    if (!tag.moldingList) {
      const t = planType(d, tag.type);
      const byType = typeMoldings(typeInfo(d, tag.type, t?.kind ?? 'interior'), defaults);
      tag.moldingList = legacyToList(tag.moldings, byType, defaults);
    }
    delete tag.moldings;
  }
  if (Array.isArray(d.moldingPolylines)) d.moldingPolylines = d.moldingPolylines.filter((p) => p && Array.isArray(p.pts) && p.pts.length >= 2 && typeof p.levelId === 'string');
});

// Picking a room type applies its moldings (the room's own list is reset), as in Chief.
typeApplyHooks.push((_d, tag) => {
  delete tag.moldingList;
  delete tag.moldings;
});

// ---------------------------------------------------------------------------
// 3D

registerBuilder3D({
  id: 'moldings',
  order: 35,
  build(ctx) {
    const store = ctx.store;
    const material = moldingDefaults(ctx.plan.settings).material;
    for (const level of ctx.plan.levels) {
      for (const room of store.rooms(level.id)) {
        const floor = roomFloorOffset(room.tag);
        const ceiling = roomCeiling(store, room);
        // Wall coverings (wainscot, tile) on every wall of the room.
        const bands: { y0: number; y1: number; t: number }[] = [];
        roomCoverings(room.tag).forEach((c, i) => {
          const band = coveringBand(c, ceiling - floor);
          if (!band) return;
          const y0 = floor + band.y0;
          const y1 = floor + band.y1;
          const runs = roomRuns(store, room, y0, y1);
          const geo = runs.length ? sweepRuns(runs, coveringOutline(c, y1 - y0), level.elevation + y0) : null;
          if (!geo) return;
          bands.push({ y0, y1, t: c.thickness ?? 0 });
          const surface = `${room.id}:wall-covering${i ? `-${i}` : ''}`;
          ctx.add(new THREE.Mesh(geo, ctx.mat(surface, c.material)), { layer: 'moldings', ref: { type: 'room', id: room.id }, levelId: level.id, surface });
        });
        for (const m of roomMoldings(store, room)) {
          // A molding over a wall covering stands on the covering's face.
          const t = Math.max(0, ...bands.filter((b) => b.y1 > m.y0 + 0.01 && b.y0 < m.y1 - 0.01).map((b) => b.t));
          const outline = t ? m.outline.map((q) => ({ x: q.x + t, y: q.y })) : m.outline;
          const geo = sweepRuns(m.runs, outline, level.elevation + m.y);
          if (!geo) continue;
          const surface = `${room.id}:${TYPE_SURFACE[m.type]}`;
          const mesh = new THREE.Mesh(geo, ctx.mat(surface, material));
          // Which profile of the room's list this is (Replace Moldings).
          mesh.userData.moldingIndex = m.index;
          ctx.add(mesh, { layer: 'moldings', ref: { type: 'room', id: room.id }, levelId: level.id, surface });
        }
      }
      buildMoldingPolylines(ctx, level.id, level.elevation, material);
    }
  },
});

// ---------------------------------------------------------------------------
// Room Specification: MOLDINGS panel

const multiRooms = (app: App): boolean => (app.selection ?? []).filter((r) => r.type === 'room').length > 1;

registerProps({
  id: 'moldings',
  type: 'room',
  order: 30,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const kind = roomKind(room);
    const defaults = moldingDefaults(app.store.data.settings);
    const info = typeInfo(app.store.data, room.tag?.type, kind);
    const section: PropSection = { title: 'Moldings', order: 30, panel: 'Moldings', fields: [] };
    const typeLabel = planType(app.store.data, room.tag?.type)?.label ?? 'Unspecified';
    if (multiRooms(app)) {
      // Several rooms: the list is per room, so offer Use Floor Default only.
      section.fields.push(
        { kind: 'checkbox', label: 'Use Floor Default', value: !room.tag?.moldingList, set: (v) => editRoomTag(app, ref.id, (t) => (t.moldingList = v ? undefined : typeMoldings(info, defaults))) },
        { kind: 'info', label: 'Moldings', value: describeList(roomMoldingList(app.store, room)) },
      );
      return section;
    }
    section.fields.push(
      moldingListField(app, {
        key: `room:${ref.id}`,
        own: () => app.store.room(ref.id)?.tag?.moldingList,
        fallback: () => typeMoldings(info, defaults),
        defaultLabel: 'Use Floor Default',
        defaultNote:
          info.moldings !== undefined
            ? `The ${typeLabel} room type has its own moldings (Room Types).`
            : kind === 'exterior'
              ? 'Exterior rooms get no moldings by default.'
              : `Moldings follow the floor defaults for ${typeLabel} rooms (Default Settings › Floors and Rooms › Moldings).`,
        set: (list) =>
          editRoomTag(app, ref.id, (t) => {
            t.moldingList = list;
            delete t.moldings;
          }),
        defaults,
      }),
    );
    const placed = roomMoldings(app.store, room);
    if (placed.length) {
      section.fields.push({
        kind: 'info',
        label: 'Lengths',
        value: placed.map((m) => `${TYPE_LABEL[m.type]} ${formatLength(Math.round(m.length))}`).join(' · '),
      });
    }
    return section;
  },
});

// ---------------------------------------------------------------------------
// Room Specification: WALL COVERING panel

function setCoverings(app: App, roomId: string, fn: (list: WallCovering[]) => void): void {
  editRoomTag(app, roomId, (t) => {
    const list = roomCoverings(t);
    fn(list);
    t.wallCoverings = list.length ? list : undefined;
  });
}

registerProps({
  id: 'moldings-wall-covering',
  type: 'room',
  order: 35,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const coverings = roomCoverings(room.tag);
    const ceiling = roomCeiling(app.store, room) - roomFloorOffset(room.tag);
    const out: PropSection[] = [];
    coverings.forEach((c, i) => {
      const band = coveringBand(c, ceiling);
      const edit = (fn: (x: WallCovering) => void): void =>
        setCoverings(app, ref.id, (l) => {
          if (l[i]) fn(l[i]);
        });
      out.push({
        title: `Wall Covering ${i + 1}${c.name ? `: ${c.name}` : ''}`,
        order: 35 + i * 0.01,
        panel: 'Wall Covering',
        fields: [
          { kind: 'material', label: 'Material', value: c.material, set: (v) => edit((x) => (x.material = v ?? 'paint-white')) },
          { kind: 'length', label: 'Floor to bottom', value: c.bottom, min: 0, max: 600, set: (v) => edit((x) => (x.bottom = v)) },
          { kind: 'length', label: 'Height', value: band ? band.y1 - band.y0 : c.height ?? 0, min: 0.25, max: 600, set: (v) => edit((x) => ((x.height = v), delete x.toCeiling)) },
          {
            kind: 'length',
            label: 'Top to ceiling',
            value: band ? Math.max(0, ceiling - band.y1) : c.toCeiling ?? 0,
            min: 0,
            max: 600,
            set: (v) => edit((x) => ((x.toCeiling = v), delete x.height)),
          },
          { kind: 'length', label: 'Thickness', value: c.thickness ?? 0.375, min: 0.0625, max: 4, set: (v) => edit((x) => (x.thickness = v)) },
          { kind: 'button', label: 'Remove this wall covering', run: () => setCoverings(app, ref.id, (l) => l.splice(i, 1)) },
        ],
      });
    });
    out.unshift({
      title: 'Wall Covering',
      order: 34.9,
      panel: 'Wall Covering',
      fields: [
        {
          kind: 'select',
          label: 'Add new',
          value: '',
          options: [{ value: '', label: coverings.length ? 'Add another wall covering…' : 'Add a wall covering…' }, ...COVERING_PRESETS.map((p) => ({ value: p.id, label: p.label }))],
          set: (v) => {
            const p = COVERING_PRESETS.find((x) => x.id === v);
            if (p) setCoverings(app, ref.id, (l) => l.push({ ...p.covering }));
          },
        },
        {
          kind: 'info',
          label: 'Applies to',
          value: coverings.length ? 'Every wall of this room, broken at doors and windows' : 'No wall coverings. Add wainscot, tile or paneling to every wall of the room.',
        },
      ],
    });
    return out;
  },
});

// ---------------------------------------------------------------------------
// Room Specification: molding materials (MATERIALS panel)

registerProps({
  id: 'moldings-materials',
  type: 'room',
  order: 91,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const types = new Set(roomMoldingList(app.store, room).map((m) => m.type));
    if (!types.size) return null;
    const plan = app.store.data;
    const fields: Field[] = MOLDING_TYPES.filter((t) => types.has(t.value)).map((t) => ({
      kind: 'material',
      label: t.label,
      value: plan.materials[`${ref.id}:${TYPE_SURFACE[t.value]}`] ?? null,
      set: (v: string | null) =>
        editRoomTag(app, ref.id, (tag, d) => {
          const key = `${tag.id}:${TYPE_SURFACE[t.value]}`;
          if (v) d.materials[key] = v;
          else delete d.materials[key];
        }),
    }));
    return { title: 'Trim', order: 91, panel: 'Materials', fields };
  },
});

// ---------------------------------------------------------------------------
// Default Settings > Floors and Rooms > Moldings (the floor defaults)

function setDefaults(app: App, fn: (s: MoldingDefaults) => void): void {
  app.store.commit((d) => {
    const s = moldingDefaults(d.settings);
    fn(s);
    d.settings.moldings = s;
  });
}

function profileOptions(kinds: MoldingKind[]): { value: string; label: string }[] {
  return [{ value: 'none', label: 'None' }, ...kinds.flatMap((k) => profilesOf(k)).map((p) => ({ value: p.id, label: p.label }))];
}

function defaultFields(app: App, refresh: () => void): Field[] {
  const s = moldingDefaults(app.store.data.settings);
  const set = (fn: (x: MoldingDefaults) => void): void => {
    setDefaults(app, fn);
    refresh();
  };
  const profileSelect = (label: string, kinds: MoldingKind[], value: string, apply: (x: MoldingDefaults, id: string, size: number) => void): Field => ({
    kind: 'select',
    label,
    value: profileById(value) ? value : 'none',
    options: profileOptions(kinds),
    set: (v) => set((x) => apply(x, v, profileById(v)?.size ?? 0)),
  });
  const fields: Field[] = [
    profileSelect('Baseboard', ['base', 'board'], s.baseProfile, (x, id, size) => {
      x.baseProfile = id;
      if (size) x.baseHeight = size;
    }),
  ];
  if (profileById(s.baseProfile)) fields.push({ kind: 'length', label: 'Baseboard height', value: s.baseHeight, min: 1, max: 24, set: (v) => set((x) => (x.baseHeight = v)) });
  fields.push(
    profileSelect('Crown', ['crown'], s.crownProfile, (x, id, size) => {
      x.crownProfile = id;
      if (size) x.crownHeight = size;
    }),
  );
  if (profileById(s.crownProfile)) {
    fields.push(
      { kind: 'length', label: 'Crown height', value: s.crownHeight, min: 1, max: 24, set: (v) => set((x) => (x.crownHeight = v)) },
      {
        kind: 'select',
        label: 'Crown in',
        value: s.crownIn,
        options: [
          { value: 'none', label: 'No rooms' },
          { value: 'formal', label: 'Formal rooms (living, dining, foyer…)' },
          { value: 'all', label: 'All finished rooms' },
        ],
        set: (v) => set((x) => (x.crownIn = v === 'all' || v === 'none' ? v : 'formal')),
      },
    );
  }
  fields.push(
    profileSelect('Chair rail', ['chair'], s.chairRailProfile, (x, id) => {
      x.chairRailProfile = id;
    }),
  );
  if (profileById(s.chairRailProfile)) {
    fields.push(
      { kind: 'length', label: 'Chair rail height', value: s.chairRailHeight, min: 6, max: 120, set: (v) => set((x) => (x.chairRailHeight = v)) },
      {
        kind: 'select',
        label: 'Chair rail in',
        value: s.chairRailIn,
        options: [
          { value: 'none', label: 'No rooms' },
          { value: 'dining', label: 'Dining rooms' },
          { value: 'formal', label: 'Dining and formal rooms' },
        ],
        set: (v) => set((x) => (x.chairRailIn = v === 'formal' || v === 'none' ? v : 'dining')),
      },
    );
  }
  fields.push({
    kind: 'material',
    label: 'Material',
    value: s.material === MOLDING_DEFAULTS.material ? null : s.material,
    set: (v) => set((x) => (x.material = v ?? MOLDING_DEFAULTS.material)),
  });
  return fields;
}

registerDefaultsSection({
  id: 'moldings',
  title: 'Moldings',
  order: 46,
  keywords: ['baseboard', 'crown', 'chair rail', 'trim', 'floor default'],
  fields: (app) => [liveFields(app, (refresh) => defaultFields(app, refresh))],
});

// ---------------------------------------------------------------------------
// Build > Trim

const selectedRooms = (app: App): Room[] =>
  app.selection
    .filter((r) => r.type === 'room')
    .map((r) => app.store.room(r.id))
    .filter((r): r is Room => !!r);

async function editSelectedRooms(app: App): Promise<void> {
  const rooms = selectedRooms(app);
  if (!rooms.length) return;
  type Choice = 'keep' | 'default' | 'none' | string;
  const types: MoldingType[] = ['base', 'chair', 'crown'];
  const form: Record<MoldingType, Choice> = { base: 'keep', chair: 'keep', crown: 'keep' };
  const kindsOf: Record<MoldingType, MoldingKind[]> = { base: ['base', 'board'], chair: ['chair'], crown: ['crown'] };
  const fields: Field[] = types.map((type) => ({
    kind: 'select' as const,
    label: TYPE_LABEL[type],
    value: 'keep',
    options: [
      { value: 'keep', label: 'No change' },
      { value: 'default', label: 'Room type default' },
      { value: 'none', label: 'None' },
      ...kindsOf[type].flatMap((k) => profilesOf(k)).map((p) => ({ value: p.id, label: p.label })),
    ],
    set: (v: string) => (form[type] = v),
  }));
  const r = await app.ui.dialog({
    title: rooms.length === 1 ? 'Room Moldings' : `Moldings of ${rooms.length} Rooms`,
    width: '420px',
    sections: [{ title: 'Moldings', fields }],
    buttons: [
      { id: 'ok', label: 'Apply', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  const defaults = moldingDefaults(app.store.data.settings);
  app.store.commit((d: PlanData) => {
    for (const room of rooms) {
      const tag = ensureRoomTag(d, room);
      const info = typeInfo(d, tag.type, roomKind(room));
      const byType = typeMoldings(info, defaults);
      let list: MoldingItem[] = tag.moldingList ? validList(tag.moldingList, defaults) : byType.map((m) => ({ ...m }));
      for (const type of types) {
        const c = form[type];
        if (c === 'keep') continue;
        const others = list.filter((m) => m.type !== type);
        if (c === 'default') list = [...others, ...byType.filter((m) => m.type === type)];
        else if (c === 'none') list = others;
        else {
          const p = profileById(c);
          if (!p) continue;
          const old = list.find((m) => m.type === type);
          list = [...others, { profile: p.id, type, height: p.size, vOffset: old?.vOffset ?? (type === 'chair' ? defaults.chairRailHeight : 0) }];
        }
      }
      const order: Record<MoldingType, number> = { base: 0, chair: 1, crown: 2 };
      tag.moldingList = list.sort((a, b) => order[a.type] - order[b.type]);
      delete tag.moldings;
    }
  });
}

function resetSelectedRooms(app: App): void {
  const tagIds = selectedRooms(app)
    .map((r) => r.tag?.id)
    .filter((id): id is string => !!id);
  app.store.commit((d) => {
    for (const t of d.roomTags)
      if (tagIds.includes(t.id)) {
        delete t.moldingList;
        delete t.moldings;
      }
  });
}

function allTotals(app: App): MoldingTotal[] {
  const map = new Map<string, MoldingTotal>();
  for (const room of app.store.allRooms()) addToTotals(map, roomMoldings(app.store, room));
  polylineTotals(app.store.data, map);
  return sortTotals(map);
}

function totalsTable(app: App): { headers: string[]; rows: (string | number)[][] } {
  const headers = ['Molding', 'Profile', 'Rooms', 'Length', 'Order (+10%)', `${STICK_FEET}' pieces`];
  const rows = allTotals(app).map((t) => {
    const q = orderQuantity(t.length);
    const profile = Math.abs(t.size - t.profile.size) < 1e-6 ? t.profile.label : `${t.profile.label} at ${formatLength(t.size)}`;
    return [TYPE_LABEL[t.type], profile, t.rooms, formatLength(Math.round(t.length)), `${q.lf} lf`, q.sticks];
  });
  return { headers, rows };
}

function moldingReport(app: App): void {
  const { headers, rows } = totalsTable(app);
  void app.ui.dialog({
    title: 'Molding Report',
    width: '640px',
    body: (el) => {
      const box = document.createElement('div');
      box.className = 'rt-summary';
      if (!rows.length) {
        const p = document.createElement('p');
        p.textContent = 'No rooms or molding polylines have moldings. Set them on the Moldings panel of a room, in Room Types, or in Default Settings › Floors and Rooms › Moldings.';
        box.append(p);
      } else {
        box.append(table(headers.map((label, i) => ({ label, num: i >= 2 })), rows.map((cells) => ({ cells }))));
        const actions = document.createElement('div');
        actions.className = 'rt-actions';
        const note = document.createElement('span');
        note.className = 'muted';
        note.textContent = `Lengths along the wall faces of every floor, less doors, openings and cabinets, plus molding polylines; ordered in ${STICK_FEET}' lengths with 10% waste.`;
        const copy = document.createElement('button');
        copy.type = 'button';
        copy.textContent = 'Copy as Text';
        copy.addEventListener('click', () => void copyText(app, tsv(headers, rows), 'Molding report'));
        actions.append(note, copy);
        box.append(actions);
      }
      el.append(box);
    },
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

const roomsSelected = (app: App): boolean => selectedRooms(app).length > 0;

registerCommand({
  id: 'moldings.defaults',
  label: 'Molding Defaults…',
  menu: 'Interior/Moldings',
  order: 1,
  // One dialog: the same Floors and Rooms > Moldings defaults as Default Settings (OK / Cancel).
  run: (app) => openDefaultsSection('moldings', app),
});
registerCommand({ id: 'moldings.editSelected', label: 'Moldings of Selected Rooms…', menu: 'Interior/Moldings', order: 2, enabled: roomsSelected, run: (app) => editSelectedRooms(app) });
registerCommand({ id: 'moldings.resetSelected', label: 'Reset Selected Rooms to Default Moldings', menu: 'Interior/Moldings', order: 3, enabled: roomsSelected, run: (app) => resetSelectedRooms(app) });
registerCommand({ id: 'moldings.report', label: 'Molding Report…', menu: 'Interior/Moldings', order: 10, separator: true, run: (app) => moldingReport(app) });

// ---------------------------------------------------------------------------
// Estimating: Interior Trim

registerEstimator({
  id: 'moldings',
  estimate(app) {
    return allTotals(app).map((t) => {
      const q = orderQuantity(t.length);
      const sized = Math.abs(t.size - t.profile.size) > 1e-6;
      return {
        category: 'Interior Trim',
        item: `${TYPE_LABEL[t.type]}, ${t.profile.label}${sized ? ` at ${formatLength(t.size)}` : ''}`,
        code: `trim-${t.profile.id}${sized ? `-${t.size}` : ''}`,
        qty: q.lf,
        unit: 'lf' as const,
        unitCost: t.profile.unitCost,
        notes: `${formatLength(Math.round(t.length))} net + 10% waste; ${q.sticks} pcs @ ${STICK_FEET}'`,
      };
    });
  },
});

