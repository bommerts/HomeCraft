// The "Ceiling" section of a room's properties, and the Build > Ceilings
// commands that apply a ceiling type to the selected rooms.

import type { App } from '../../core/app';
import { ensureRoomTag, type PlanData, type RoomTag } from '../../core/model';
import { registerCommand, registerProps, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { resolveCeiling } from './resolve';
import { adjustWallsToCeiling } from './walls';
import { CEILING_TYPES, type CeilingSpec, type CeilingType } from './spec';

/**
 * Edit a room's ceiling settings in one undoable step (creating the room's
 * tag if needed) and keep the room selected.
 */
export function editCeiling(app: App, roomId: string, fn: (spec: CeilingSpec, tag: RoomTag, d: PlanData) => void): void {
  const room = app.store.room(roomId);
  if (!room) return;
  let tagId: string | null = null;
  app.store.commit((d) => {
    const tag = ensureRoomTag(d, room);
    if (!tag.ceiling) tag.ceiling = { type: 'flat' };
    fn(tag.ceiling, tag, d);
    tagId = tag.id;
  });
  const wasSelected = app.selection.some((r) => r.type === 'room' && r.id === roomId);
  if (tagId && tagId !== roomId && wasSelected) app.select(app.selection.map((r) => (r.type === 'room' && r.id === roomId ? { type: 'room', id: tagId! } : r)));
}

/** Set a room's ceiling height, moving its walls when the room asks for that. */
function setHeight(app: App, roomId: string, h: number | undefined): void {
  const room = app.store.room(roomId);
  if (!room) return;
  editCeiling(app, roomId, (spec, _tag, d) => {
    if (h === undefined) delete spec.height;
    else spec.height = h;
    if (h !== undefined && spec.adjustWalls !== false) adjustWallsToCeiling(app, d, room, h);
  });
}

const DIRECTIONS = [
  { value: 'auto', label: 'Long side (auto)' },
  { value: 'x', label: 'Horizontal (X)' },
  { value: 'y', label: 'Vertical (Y)' },
];

function ceilingSection(app: App, roomId: string): PropSection | null {
  const room = app.store.room(roomId);
  if (!room) return null;
  const r = resolveCeiling(app, room);
  const s = r.spec;
  const edit = (fn: (spec: CeilingSpec) => void): void => editCeiling(app, roomId, (spec) => fn(spec));
  const fields: Field[] = [];
  if (r.noCeilingReason) {
    fields.push({ kind: 'info', label: 'Ceiling', value: 'None' });
    fields.push({ kind: 'info', label: '', value: r.noCeilingReason });
    return { title: 'Ceiling', order: 10, fields };
  }
  fields.push({
    kind: 'select',
    label: 'Type',
    value: s.type,
    options: CEILING_TYPES,
    set: (v) => edit((spec) => (spec.type = v as CeilingType)),
  });
  if (s.type !== 'none') {
    const sloped = s.type === 'vaulted' || s.type === 'cathedral';
    fields.push({
      kind: 'length',
      label: sloped ? 'Height at walls' : 'Ceiling height',
      value: r.base,
      min: 24,
      max: 600,
      set: (h) => setHeight(app, roomId, h),
    });
    fields.push({
      kind: 'checkbox',
      label: 'Height from walls',
      value: !r.explicit,
      set: (v) => setHeight(app, roomId, v ? undefined : r.base),
    });
    fields.push({
      kind: 'checkbox',
      label: 'Adjust wall heights to the ceiling',
      value: s.adjustWalls,
      set: (v) =>
        editCeiling(app, roomId, (spec, _t, d) => {
          if (v) {
            delete spec.adjustWalls;
            if (spec.height !== undefined) adjustWallsToCeiling(app, d, room, spec.height);
          } else spec.adjustWalls = false;
        }),
    });
  }
  if (s.type === 'vaulted' || s.type === 'cathedral') {
    if (s.type === 'cathedral') {
      fields.push({ kind: 'checkbox', label: 'Follow the roof above', value: s.followRoof, set: (v) => edit((spec) => (spec.followRoof = v)) });
      if (s.followRoof && !r.hasRoof) fields.push({ kind: 'info', label: 'Note', value: 'No roof over this room yet: the ceiling uses its own pitch until a roof is built.' });
    }
    if (!r.followsRoof) {
      fields.push({ kind: 'number', label: 'Pitch', value: s.pitch, min: 0, max: 24, step: 0.5, unit: 'in 12', set: (v) => edit((spec) => (spec.pitch = v)) });
      fields.push({
        kind: 'select',
        label: s.type === 'cathedral' ? 'Ridge runs along' : 'Low wall runs along',
        value: s.direction,
        options: DIRECTIONS,
        set: (v) => edit((spec) => (spec.direction = v as CeilingSpec['direction'])),
      });
      if (s.type === 'vaulted') fields.push({ kind: 'checkbox', label: 'Reverse slope', value: s.flip, set: (v) => edit((spec) => (spec.flip = v)) });
    }
    fields.push({ kind: 'info', label: 'Peak height', value: formatLength(r.peak) });
    if (r.capped === 'roof') fields.push({ kind: 'info', label: 'Note', value: 'Held under the roof: where its own slope would pass through the roof, the ceiling follows the roof.' });
    else if (r.capped === 'floor') fields.push({ kind: 'info', label: 'Note', value: 'Held under the floor structure of the rooms above.' });
  }
  if (s.type === 'tray') {
    fields.push({ kind: 'length', label: 'Tray inset', value: s.trayInset, min: 1, max: 240, set: (v) => edit((spec) => (spec.trayInset = v)) });
    fields.push({ kind: 'length', label: 'Tray depth', value: s.trayRise, min: 1, max: 72, set: (v) => edit((spec) => (spec.trayRise = v)) });
    fields.push({
      kind: 'select',
      label: 'Sides',
      value: s.traySides,
      options: [
        { value: 'vertical', label: 'Vertical' },
        { value: 'sloped', label: 'Sloped (45°)' },
      ],
      set: (v) => edit((spec) => (spec.traySides = v === 'sloped' ? 'sloped' : 'vertical')),
    });
    fields.push({ kind: 'checkbox', label: 'Recess into ceiling', value: s.trayRecess, set: (v) => edit((spec) => (spec.trayRecess = v)) });
    if (s.traySides === 'vertical') fields.push({ kind: 'checkbox', label: 'Crown molding', value: s.trayCrown, set: (v) => edit((spec) => (spec.trayCrown = v)) });
    if (!r.tray) fields.push({ kind: 'info', label: 'Note', value: 'The room is too small for this inset: the ceiling is flat.' });
    else if (r.trayDropped) fields.push({ kind: 'info', label: 'Note', value: 'Rooms above: the perimeter drops instead of the tray rising.' });
    else if (s.traySides === 'sloped' && !r.tray.sloped) fields.push({ kind: 'info', label: 'Note', value: 'Too narrow for sloped sides: the sides are vertical.' });
  }
  if (s.type === 'coffered') {
    fields.push({ kind: 'length', label: 'Beam spacing', value: s.cofferSpacing, min: 12, max: 240, set: (v) => edit((spec) => (spec.cofferSpacing = v)) });
    fields.push({ kind: 'length', label: 'Beam width', value: s.beamWidth, min: 1, max: 24, set: (v) => edit((spec) => (spec.beamWidth = v)) });
    fields.push({ kind: 'length', label: 'Beam depth', value: s.beamDepth, min: 1, max: 36, set: (v) => edit((spec) => (spec.beamDepth = v)) });
    const c = r.coffers;
    fields.push({ kind: 'info', label: 'Coffers', value: c?.band ? `${c.nu} × ${c.nv}` : 'Room too small' });
  }
  if (s.type !== 'none') {
    const tagId = room.tag?.id;
    fields.push({
      kind: 'material',
      label: 'Ceiling finish',
      value: tagId ? app.store.data.materials[`${tagId}:ceiling`] ?? null : null,
      set: (m) =>
        editCeiling(app, roomId, (_spec, tag, d) => {
          if (m) d.materials[`${tag.id}:ceiling`] = m;
          else delete d.materials[`${tag.id}:ceiling`];
        }),
    });
  }
  return { title: 'Ceiling', order: 10, fields };
}

registerProps({
  id: 'ceilings',
  type: 'room',
  order: 10,
  sections: (app, ref) => ceilingSection(app, ref.id),
});

// ---------------------------------------------------------------------------
// Build > Ceilings

const selectedRooms = (app: App): string[] => app.selection.filter((r) => r.type === 'room').map((r) => r.id);

/** Give every selected room a ceiling type (one undo step). */
export function applyCeilingType(app: App, type: CeilingType): number {
  const ids = selectedRooms(app);
  if (!ids.length) return 0;
  const rooms = ids.map((id) => app.store.room(id)).filter((r): r is NonNullable<typeof r> => !!r);
  const newSel: { type: string; id: string }[] = [];
  app.store.commit((d) => {
    for (const room of rooms) {
      const tag = ensureRoomTag(d, room);
      tag.ceiling = { ...(tag.ceiling ?? {}), type };
      newSel.push({ type: 'room', id: tag.id });
    }
  });
  app.select(newSel);
  return rooms.length;
}

const commandTypes: { type: CeilingType; label: string }[] = [
  { type: 'flat', label: 'Flat Ceiling' },
  { type: 'vaulted', label: 'Vaulted Ceiling' },
  { type: 'cathedral', label: 'Cathedral Ceiling' },
  { type: 'tray', label: 'Tray Ceiling' },
  { type: 'coffered', label: 'Coffered Ceiling' },
  { type: 'none', label: 'No Ceiling' },
];

commandTypes.forEach((c, i) =>
  registerCommand({
    id: `ceilings.${c.type}`,
    label: c.label,
    menu: 'Build/Ceilings',
    order: 10 + i,
    separator: c.type === 'none',
    enabled: (app) => selectedRooms(app).length > 0,
    checked: (app) => {
      const ids = selectedRooms(app);
      if (!ids.length) return false;
      return ids.every((id) => {
        const room = app.store.room(id);
        return !!room && resolveCeiling(app, room).spec.type === c.type;
      });
    },
    run: (app) => {
      if (!applyCeilingType(app, c.type)) app.ui.toast('Select one or more rooms first (click inside a room).');
    },
  }),
);

