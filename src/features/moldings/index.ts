// Room moldings (Chief Architect's base, chair rail and crown moldings):
// per-room settings on the room tag over room type and plan defaults, swept
// in 3D along the inside faces of the room's walls with mitred corners,
// broken at doors, cased openings, windows they would cross and behind
// cabinets; a Moldings section on rooms, plan defaults, Interior > Moldings
// commands, a molding report and Interior Trim estimate lines.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { ensureRoomTag, type Room } from '../../core/model';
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
import { formatLength } from '../../core/units';
import { typeApplyHooks } from '../room-types/defs';
import { copyText, editRoomTag, liveFields, table, tsv } from '../room-types/ui';
import { moldingTotals, orderQuantity, placedOutline, roomMoldings, STICK_FEET } from './plan';
import { profileById, profilesOf } from './profiles';
import {
  effectiveMoldings,
  MOLDING_DEFAULTS,
  moldingDefaults,
  SLOT_KIND,
  SLOT_LABEL,
  SLOT_SURFACE,
  typeMoldings,
  type MoldingDefaults,
  type MoldingSlot,
  type MoldingSpec,
  type RoomMoldings,
} from './settings';
import { sweepRuns } from './sweep';

export { roomMoldings, moldingTotals, roomCeiling } from './plan';
export { effectiveMoldings, moldingDefaults } from './settings';
export { PROFILES, profileById } from './profiles';

registerLayer({ id: 'moldings', name: 'Moldings', group: 'Interior', order: 52, has3d: true });

registerMigration((d) => {
  d.settings.moldings = { ...MOLDING_DEFAULTS, ...(d.settings.moldings ?? {}) };
});

// Picking a room type applies its moldings (the room's own settings are reset).
typeApplyHooks.push((_d, tag) => {
  delete tag.moldings;
});

const SLOTS: MoldingSlot[] = ['base', 'chairRail', 'crown'];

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
        for (const m of roomMoldings(store, room)) {
          const geo = sweepRuns(m.runs, placedOutline(m), level.elevation + m.y);
          if (!geo) continue;
          const surface = `${room.id}:${SLOT_SURFACE[m.slot]}`;
          const mesh = new THREE.Mesh(geo, ctx.mat(surface, material));
          ctx.add(mesh, { layer: 'moldings', ref: { type: 'room', id: room.id }, levelId: level.id, surface });
        }
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Room properties: Moldings

/** Short description of a molding for the "Default (…)" option: "Colonial", "Crown 6"", "at 2' 10"", "None". */
function describe(spec: MoldingSpec | null, slot: MoldingSlot): string {
  if (!spec) return 'None';
  const p = profileById(spec.profile);
  if (!p) return 'None';
  if (slot === 'chairRail') return `at ${formatLength(spec.height)}`;
  const name = p.label.replace(/\s[\d\s/]+"$/, '');
  return Math.abs(spec.height - p.size) < 1e-6 ? name : `${name} ${formatLength(spec.height)}`;
}

/** Change one molding of a room (creating its tag if needed). */
function setRoomMolding(app: App, roomId: string, slot: MoldingSlot, value: MoldingSpec | null | undefined): void {
  editRoomTag(app, roomId, (t) => {
    const m: RoomMoldings = { ...(t.moldings ?? {}) };
    if (value === undefined) delete m[slot];
    else m[slot] = value;
    t.moldings = Object.keys(m).length ? m : undefined;
  });
}

function slotFields(app: App, room: Room, slot: MoldingSlot, defaults: MoldingDefaults): Field[] {
  const kind = roomKind(room);
  const byType = typeMoldings(room.tag?.type, kind, defaults)[slot];
  const eff = effectiveMoldings(room.tag, kind, defaults)[slot];
  const own = room.tag?.moldings?.[slot];
  const profiles = profilesOf(SLOT_KIND[slot]);
  const fields: Field[] = [
    {
      kind: 'select',
      label: SLOT_LABEL[slot],
      value: own === undefined ? 'default' : own === null ? 'none' : own.profile,
      options: [{ value: 'default', label: `Default (${describe(byType, slot)})` }, { value: 'none', label: 'None' }, ...profiles.map((p) => ({ value: p.id, label: p.label }))],
      set: (v) => {
        if (v === 'default') return setRoomMolding(app, room.id, slot, undefined);
        if (v === 'none') return setRoomMolding(app, room.id, slot, null);
        const p = profileById(v);
        if (!p) return;
        const height = slot === 'chairRail' ? eff?.height ?? defaults.chairRailHeight : p.size;
        setRoomMolding(app, room.id, slot, { profile: p.id, height });
      },
    },
  ];
  if (eff) {
    fields.push({
      kind: 'length',
      label: slot === 'chairRail' ? 'Height above floor' : 'Height',
      value: eff.height,
      min: slot === 'chairRail' ? 6 : 1,
      max: slot === 'chairRail' ? 120 : 24,
      set: (v) => setRoomMolding(app, room.id, slot, { profile: eff.profile, height: v }),
    });
  }
  return fields;
}

registerProps({
  id: 'moldings',
  type: 'room',
  order: 30,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const kind = roomKind(room);
    const section: PropSection = { title: 'Moldings', order: 30, fields: [] };
    if (kind === 'exterior') {
      section.fields.push({ kind: 'info', label: 'Moldings', value: 'None in exterior rooms' });
      return section;
    }
    const defaults = moldingDefaults(app.store.data.settings);
    const placed = roomMoldings(app.store, room);
    const slots = kind === 'open-below' ? (['crown'] as MoldingSlot[]) : SLOTS;
    for (const slot of slots) section.fields.push(...slotFields(app, room, slot, defaults));
    if (placed.length) {
      section.fields.push({
        kind: 'info',
        label: 'Lengths',
        value: placed.map((m) => `${SLOT_LABEL[m.slot]} ${formatLength(Math.round(m.length))}`).join(' · '),
      });
    }
    if (room.tag?.moldings) section.fields.push({ kind: 'button', label: 'Use room type defaults', run: () => editRoomTag(app, ref.id, (t) => delete t.moldings) });
    return section;
  },
});

// ---------------------------------------------------------------------------
// Plan defaults: Moldings

function setDefaults(app: App, fn: (s: MoldingDefaults) => void): void {
  app.store.commit((d) => {
    const s = moldingDefaults(d.settings);
    fn(s);
    d.settings.moldings = s;
  });
}

function defaultFields(app: App, refresh: () => void): Field[] {
  const s = moldingDefaults(app.store.data.settings);
  const set = (fn: (x: MoldingDefaults) => void): void => {
    setDefaults(app, fn);
    refresh();
  };
  const profileSelect = (label: string, kind: 'base' | 'crown' | 'chair', value: string, apply: (x: MoldingDefaults, id: string, size: number) => void): Field => ({
    kind: 'select',
    label,
    value: profileById(value) ? value : 'none',
    options: [{ value: 'none', label: 'None' }, ...profilesOf(kind).map((p) => ({ value: p.id, label: p.label }))],
    set: (v) => set((x) => apply(x, v, profileById(v)?.size ?? 0)),
  });
  const fields: Field[] = [
    profileSelect('Baseboard', 'base', s.baseProfile, (x, id, size) => {
      x.baseProfile = id;
      if (size) x.baseHeight = size;
    }),
  ];
  if (profileById(s.baseProfile)) fields.push({ kind: 'length', label: 'Baseboard height', value: s.baseHeight, min: 1, max: 24, set: (v) => set((x) => (x.baseHeight = v)) });
  fields.push(
    profileSelect('Crown', 'crown', s.crownProfile, (x, id, size) => {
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
    profileSelect('Chair rail', 'chair', s.chairRailProfile, (x, id) => {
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

registerDefaultsSection({ id: 'moldings', title: 'Moldings', order: 46, fields: (app) => [liveFields(app, (refresh) => defaultFields(app, refresh))] });

// ---------------------------------------------------------------------------
// Interior > Moldings

const selectedRooms = (app: App): Room[] =>
  app.selection
    .filter((r) => r.type === 'room')
    .map((r) => app.store.room(r.id))
    .filter((r): r is Room => !!r);

function moldingDefaultsDialog(app: App): void {
  void app.ui.dialog({
    title: 'Molding Defaults',
    width: '460px',
    body: (el) => {
      const p = document.createElement('p');
      p.className = 'muted';
      p.textContent = 'Moldings for rooms that use their room type’s defaults. Exterior rooms get none; open-below rooms get crown only.';
      const host = document.createElement('div');
      app.ui.renderFields(host, [liveFields(app, (refresh) => defaultFields(app, refresh))]);
      el.append(p, host);
    },
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

async function editSelectedRooms(app: App): Promise<void> {
  const rooms = selectedRooms(app);
  if (!rooms.length) return;
  type Choice = 'keep' | 'default' | 'none' | string;
  const form: Record<MoldingSlot, Choice> = { base: 'keep', chairRail: 'keep', crown: 'keep' };
  const fields: Field[] = SLOTS.map((slot) => ({
    kind: 'select' as const,
    label: SLOT_LABEL[slot],
    value: 'keep',
    options: [
      { value: 'keep', label: 'No change' },
      { value: 'default', label: 'Room type default' },
      { value: 'none', label: 'None' },
      ...profilesOf(SLOT_KIND[slot]).map((p) => ({ value: p.id, label: p.label })),
    ],
    set: (v: string) => (form[slot] = v),
  }));
  const r = await app.ui.dialog({
    title: rooms.length === 1 ? 'Room Moldings' : `Moldings of ${rooms.length} Rooms`,
    width: '420px',
    sections: [{ title: 'Moldings', fields }],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Apply', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const defaults = moldingDefaults(app.store.data.settings);
  app.store.commit((d) => {
    for (const room of rooms) {
      const tag = ensureRoomTag(d, room);
      const m: RoomMoldings = { ...(tag.moldings ?? {}) };
      for (const slot of SLOTS) {
        const c = form[slot];
        if (c === 'keep') continue;
        if (c === 'default') delete m[slot];
        else if (c === 'none') m[slot] = null;
        else {
          const p = profileById(c);
          if (p) m[slot] = { profile: p.id, height: slot === 'chairRail' ? m.chairRail?.height ?? defaults.chairRailHeight : p.size };
        }
      }
      tag.moldings = Object.keys(m).length ? m : undefined;
    }
  });
}

function resetSelectedRooms(app: App): void {
  const tagIds = selectedRooms(app)
    .map((r) => r.tag?.id)
    .filter((id): id is string => !!id);
  app.store.commit((d) => {
    for (const t of d.roomTags) if (tagIds.includes(t.id)) delete t.moldings;
  });
}

const SLOT_ITEM: Record<MoldingSlot, string> = { base: 'Base molding', chairRail: 'Chair rail', crown: 'Crown molding' };

function totalsTable(app: App): { headers: string[]; rows: (string | number)[][] } {
  const headers = ['Molding', 'Profile', 'Rooms', 'Length', 'Order (+10%)', `${STICK_FEET}' pieces`];
  const rows = moldingTotals(app.store).map((t) => {
    const q = orderQuantity(t.length);
    const profile = t.slot === 'chairRail' || Math.abs(t.size - t.profile.size) < 1e-6 ? t.profile.label : `${t.profile.label} at ${formatLength(t.size)}`;
    return [SLOT_ITEM[t.slot], profile, t.rooms, formatLength(Math.round(t.length)), `${q.lf} lf`, q.sticks];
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
        p.textContent = 'No rooms have moldings. Set them in a room’s Moldings section or in Interior › Moldings › Molding Defaults.';
        box.append(p);
      } else {
        box.append(table(headers.map((label, i) => ({ label, num: i >= 2 })), rows.map((cells) => ({ cells }))));
        const actions = document.createElement('div');
        actions.className = 'rt-actions';
        const note = document.createElement('span');
        note.className = 'muted';
        note.textContent = `Lengths along the wall faces of every floor, less doors, openings and cabinets; ordered in ${STICK_FEET}' lengths with 10% waste.`;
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

registerCommand({ id: 'moldings.defaults', label: 'Molding Defaults…', menu: 'Interior/Moldings', order: 1, run: (app) => moldingDefaultsDialog(app) });
registerCommand({ id: 'moldings.editSelected', label: 'Moldings of Selected Rooms…', menu: 'Interior/Moldings', order: 2, enabled: roomsSelected, run: (app) => editSelectedRooms(app) });
registerCommand({ id: 'moldings.resetSelected', label: 'Reset Selected Rooms to Default Moldings', menu: 'Interior/Moldings', order: 3, enabled: roomsSelected, run: (app) => resetSelectedRooms(app) });
registerCommand({ id: 'moldings.report', label: 'Molding Report…', menu: 'Interior/Moldings', order: 10, separator: true, run: (app) => moldingReport(app) });

// ---------------------------------------------------------------------------
// Estimating: Interior Trim

registerEstimator({
  id: 'moldings',
  estimate(app) {
    return moldingTotals(app.store).map((t) => {
      const q = orderQuantity(t.length);
      const sized = t.slot !== 'chairRail' && Math.abs(t.size - t.profile.size) > 1e-6;
      return {
        category: 'Interior Trim',
        item: `${SLOT_ITEM[t.slot]}, ${t.profile.label}${sized ? ` at ${formatLength(t.size)}` : ''}`,
        code: `trim-${t.profile.id}${sized ? `-${t.size}` : ''}`,
        qty: q.lf,
        unit: 'lf' as const,
        unitCost: t.profile.unitCost,
        notes: `${formatLength(Math.round(t.length))} net + 10% waste; ${q.sticks} pcs @ ${STICK_FEET}'`,
      };
    });
  },
});
