// Room Specification > Structure (Chief [M p.466-469]): absolute elevations,
// relative (rough / finished) ceiling heights, Roof Over This Room, Flat
// Ceiling Over This Room and our ceiling types, ceiling and floor finishes
// with their Default boxes, the floor height (sunken / step-up rooms) and a
// cross-section diagram; and the Build > Ceilings commands that apply a
// ceiling type to the selected rooms.

import type { App } from '../../core/app';
import { ensureRoomTag, type PlanData, type Room, type RoomTag } from '../../core/model';
import { registerCommand, registerProps, roomKind, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { ceilingLimit, resolveCeiling, type ResolvedCeiling } from './resolve';
import { sectionDiagram, type SectionInput } from './section-diagram';
import { CEILING_FINISH, CEILING_TYPES, FLOOR_FINISH, roomStructure, sanitizeStructure, type CeilingSpec, type CeilingType, type RoomStructure } from './spec';
import { adjustWallsToCeiling } from './walls';

/**
 * Edit a room's tag in one undoable step (creating the tag if needed) and
 * keep the room selected under its (possibly new) tag id.
 */
export function editRoomTag(app: App, roomId: string, fn: (tag: RoomTag, d: PlanData) => void): void {
  const room = app.store.room(roomId);
  if (!room) return;
  let tagId: string | null = null;
  app.store.commit((d) => {
    const tag = ensureRoomTag(d, room);
    fn(tag, d);
    tagId = tag.id;
  });
  const wasSelected = app.selection.some((r) => r.type === 'room' && r.id === roomId);
  if (tagId && tagId !== roomId && wasSelected) app.select(app.selection.map((r) => (r.type === 'room' && r.id === roomId ? { type: 'room', id: tagId! } : r)));
}

/**
 * Edit a room's ceiling settings in one undoable step (creating the room's
 * tag if needed) and keep the room selected.
 */
export function editCeiling(app: App, roomId: string, fn: (spec: CeilingSpec, tag: RoomTag, d: PlanData) => void): void {
  editRoomTag(app, roomId, (tag, d) => {
    if (!tag.ceiling) tag.ceiling = { type: 'flat' };
    fn(tag.ceiling, tag, d);
  });
}

/** Edit a room's structure settings (floor height and floor finish) in one undoable step. */
export function editStructure(app: App, roomId: string, fn: (st: RoomStructure, tag: RoomTag, d: PlanData) => void): void {
  editRoomTag(app, roomId, (tag, d) => {
    const st: RoomStructure = { ...(tag.structure ?? {}) };
    fn(st, tag, d);
    if (sanitizeStructure(st)) tag.structure = st;
    else delete tag.structure;
  });
}

/**
 * Set a room's ceiling height (above its level's floor), moving its walls
 * when the room asks for that. Under rooms on the floor above, the ceiling
 * stops at the underside of that floor's structure (our floors above don't
 * step up for it as Chief's do), with a toast saying how to raise it.
 */
export function setHeight(app: App, roomId: string, h: number | undefined): void {
  const room = app.store.room(roomId);
  if (!room) return;
  const limit = h === undefined ? undefined : ceilingLimit(app, room);
  if (h !== undefined && limit !== undefined && h > limit + 0.01) {
    const above = app.store.levelAbove(room.levelId);
    const level = app.store.level(room.levelId);
    app.ui?.toast(
      `${above?.name ?? 'The floor above'} is over this room, so its ceiling stops under that floor at ${formatLength(limit).replace(/ /g, ' ')}. ` +
        `To raise it, raise ${level?.name ?? 'this floor'}'s ceiling height in Build > Floor > Floor Defaults.`,
    );
    h = limit;
  }
  editCeiling(app, roomId, (spec, _tag, d) => {
    if (h === undefined) delete spec.height;
    else spec.height = Math.round(h * 1000) / 1000;
    if (spec.height !== undefined && spec.adjustWalls !== false) adjustWallsToCeiling(app, d, room, spec.height);
  });
}

const DIRECTIONS = [
  { value: 'auto', label: 'Long side (auto)' },
  { value: 'x', label: 'Horizontal (X)' },
  { value: 'y', label: 'Vertical (Y)' },
];

/** Roof Over This Room by default: every room but exterior ones (decks, balconies). */
export const roofOverDefault = (room: Room): boolean => roomKind(room) !== 'exterior';

/** Depth of 2x lumber by nominal size. */
const LUMBER_DEPTH: Record<string, number> = { '2x4': 3.5, '2x6': 5.5, '2x8': 7.25, '2x10': 9.25, '2x12': 11.25 };

/** The ceiling structure over a room, for display: the floor platform above, the roof framing, or ceiling joists. */
export function ceilingStructureOf(app: App, room: Room, r: ResolvedCeiling): { depth: number; text: string } {
  const above = app.store.levelAbove(room.levelId);
  if (r.floorAbove && above) {
    const depth = Math.max(0, above.floorThickness - FLOOR_FINISH);
    return { depth, text: `${formatLength(depth)} (floor above)` };
  }
  const size = String((app.store.data.settings as { ceilingJoistSize?: unknown }).ceilingJoistSize ?? '2x6');
  const depth = LUMBER_DEPTH[size] ?? 5.5;
  if (r.followsRoof && r.ceilingPlanes) return { depth, text: 'Ceiling plane framing' };
  if (r.followsRoof || r.type === 'none') return { depth, text: 'Roof framing above' };
  return { depth, text: `${formatLength(depth)} (${size} ceiling joists)` };
}

/** The ceiling settings of the Ceiling group (type, slope, tray, coffers, finish). */
function ceilingFields(app: App, room: Room, roomId: string, r: ResolvedCeiling): Field[] {
  const s = r.spec;
  const edit = (fn: (spec: CeilingSpec) => void): void => editCeiling(app, roomId, (spec) => fn(spec));
  const fields: Field[] = [];
  const sloped = s.type === 'vaulted' || s.type === 'cathedral';
  fields.push({
    kind: 'checkbox',
    label: 'Flat Ceiling Over This Room',
    value: !sloped && s.type !== 'none',
    set: (v) =>
      edit((spec) => {
        if (v) spec.type = 'flat';
        else {
          // Chief: without a flat ceiling the ceiling follows the underside of the roof.
          spec.type = 'cathedral';
          delete spec.followRoof;
        }
      }),
  });
  fields.push({ kind: 'select', label: 'Ceiling Type', value: s.type, options: CEILING_TYPES, set: (v) => edit((spec) => (spec.type = v as CeilingType)) });
  if (s.type === 'cathedral') {
    fields.push({ kind: 'checkbox', label: 'Follow the roof above', value: s.followRoof, set: (v) => edit((spec) => (spec.followRoof = v)) });
    if (r.ceilingPlanes) {
      const planes = r.ceilingPlanes === 1 ? 'the ceiling plane' : `${r.ceilingPlanes} ceiling planes`;
      fields.push({ kind: 'info', label: 'Note', value: `Follows ${planes} over this room${r.hasRoof ? ' and the roof' : ''}.` });
    } else if (s.followRoof && !r.hasRoof) {
      fields.push({ kind: 'info', label: 'Note', value: 'No roof or ceiling plane over this room yet: the ceiling uses its own pitch until one is built.' });
    }
  }
  if (sloped && !r.followsRoof) {
    fields.push({ kind: 'number', label: 'Pitch (in 12)', value: s.pitch, min: 0, max: 24, step: 0.5, set: (v) => edit((spec) => (spec.pitch = v)) });
    fields.push({
      kind: 'select',
      label: s.type === 'cathedral' ? 'Ridge runs along' : 'Low wall runs along',
      value: s.direction,
      options: DIRECTIONS,
      set: (v) => edit((spec) => (spec.direction = v as CeilingSpec['direction'])),
    });
    if (s.type === 'vaulted') fields.push({ kind: 'checkbox', label: 'Reverse slope', value: s.flip, set: (v) => edit((spec) => (spec.flip = v)) });
  }
  if (sloped) {
    fields.push({ kind: 'info', label: 'Peak height', value: formatLength(r.peak) });
    if (r.capped === 'roof') fields.push({ kind: 'info', label: 'Note', value: 'Held under the roof: where its own slope would pass through the roof, the ceiling follows the roof.' });
    else if (r.capped === 'floor') fields.push({ kind: 'info', label: 'Note', value: 'Held under the floor structure of the rooms above.' });
  } else if (r.capped === 'floor') {
    fields.push({ kind: 'info', label: 'Note', value: `Held under the floor structure of the rooms above (${formatLength(ceilingLimit(app, room) ?? r.base)}).` });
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
    fields.push({ kind: 'info', label: 'Ceiling Structure', value: ceilingStructureOf(app, room, r).text });
    fields.push({ kind: 'length', label: 'Ceiling Finish', value: s.finish, min: 0, max: 48, set: (v) => edit((spec) => (spec.finish = v)) });
    fields.push({
      kind: 'checkbox',
      label: `Default ceiling finish (${formatLength(CEILING_FINISH)})`,
      value: room.tag?.ceiling?.finish === undefined,
      set: (v) => edit((spec) => (v ? delete spec.finish : (spec.finish = s.finish))),
    });
  }
  return fields;
}

/** The room's Room Specification > Structure sections. */
export function structureSections(app: App, roomId: string): PropSection[] | null {
  const room = app.store.room(roomId);
  const level = room ? app.store.level(room.levelId) : undefined;
  if (!room || !level) return null;
  const r = resolveCeiling(app, room);
  const s = r.spec;
  const st = roomStructure(room.tag?.structure);
  const elev = level.elevation;
  const above = app.store.levelAbove(room.levelId);
  const below = app.store.levelBelow(room.levelId);
  const hasCeiling = !r.noCeilingReason && r.type !== 'none';
  const P = 'Structure';
  const sections: PropSection[] = [];

  // Absolute elevations, measured from Floor 1's floor (0").
  const abs: Field[] = [{ kind: 'info', label: 'Floor Above', value: above ? formatLength(above.elevation) : 'None' }];
  if (hasCeiling) abs.push({ kind: 'length', label: 'Ceiling', value: elev + r.base, min: elev + 24, max: elev + 600, set: (h) => setHeight(app, roomId, h - elev) });
  abs.push({
    kind: 'length',
    label: 'Floor',
    value: elev + st.floorOffset,
    min: elev - 120,
    max: elev + 120,
    set: (v) => editStructure(app, roomId, (x) => (x.floorOffset = Math.round((v - elev) * 1000) / 1000)),
  });
  abs.push({ kind: 'info', label: 'Floor Below', value: below ? formatLength(below.elevation) : 'None' });
  sections.push({ title: 'Absolute Elevations', panel: P, order: 1, fields: abs });

  // Relative heights: R from the subfloor to the ceiling framing, F from the finished floor to the finished ceiling.
  const subfloor = st.floorOffset - st.floorFinish;
  if (hasCeiling) {
    sections.push({
      title: 'Relative Heights',
      panel: P,
      order: 2,
      fields: [
        { kind: 'length', label: 'Rough Ceiling (R)', value: r.base - subfloor, min: 24, max: 600, set: (h) => setHeight(app, roomId, h + subfloor) },
        { kind: 'length', label: 'Finished Ceiling (F)', value: r.base - s.finish - st.floorOffset, min: 24, max: 600, set: (h) => setHeight(app, roomId, h + s.finish + st.floorOffset) },
        { kind: 'checkbox', label: 'Height from walls', value: !r.explicit, set: (v) => setHeight(app, roomId, v ? undefined : r.base) },
        {
          kind: 'checkbox',
          label: 'Adjust wall heights to the ceiling',
          value: s.adjustWalls,
          set: (v) =>
            editCeiling(app, roomId, (spec, _t, d) => {
              if (v) {
                delete spec.adjustWalls;
                if (spec.height !== undefined) adjustWallsToCeiling(app, d, room, Math.min(spec.height, ceilingLimit(app, room) ?? Infinity));
              } else spec.adjustWalls = false;
            }),
        },
      ],
    });
  }

  // Ceiling.
  const ceil: Field[] = [
    {
      kind: 'checkbox',
      label: 'Roof Over This Room',
      value: room.tag?.roofOver ?? roofOverDefault(room),
      set: (v) =>
        editRoomTag(app, roomId, (tag) => {
          if (v === roofOverDefault(room)) delete tag.roofOver;
          else tag.roofOver = v;
        }),
    },
  ];
  if (r.noCeilingReason) {
    ceil.push({ kind: 'info', label: 'Ceiling', value: 'None' });
    ceil.push({ kind: 'info', label: '', value: r.noCeilingReason });
  } else ceil.push(...ceilingFields(app, room, roomId, r));
  sections.push({ title: 'Ceiling', panel: P, order: 3, fields: ceil });

  // Floor.
  const floorStructure = below ? Math.max(0, level.floorThickness - st.floorFinish) : 0;
  const floor: Field[] = [
    { kind: 'length', label: 'Floor Finish', value: st.floorFinish, min: 0, max: 12, set: (v) => editStructure(app, roomId, (x) => (x.floorFinish = v)) },
    {
      kind: 'checkbox',
      label: `Default floor finish (${formatLength(FLOOR_FINISH)})`,
      value: room.tag?.structure?.floorFinish === undefined,
      set: (v) => editStructure(app, roomId, (x) => (v ? delete x.floorFinish : (x.floorFinish = st.floorFinish))),
    },
    { kind: 'info', label: 'Floor Structure', value: below ? `${formatLength(floorStructure)} (Floor Defaults)` : 'Slab on grade' },
  ];
  if (Math.abs(st.floorOffset) > 1e-6) {
    floor.push({ kind: 'info', label: 'Note', value: st.floorOffset < 0 ? `Sunken ${formatLength(-st.floorOffset)} below this floor.` : `Raised ${formatLength(st.floorOffset)} above this floor.` });
  }
  sections.push({ title: 'Floor', panel: P, order: 4, fields: floor });

  // The cross-section diagram.
  const input: SectionInput = {
    type: hasCeiling ? r.type : 'none',
    floorOffset: st.floorOffset,
    floorFinish: st.floorFinish,
    floorStructure,
    ceiling: r.base,
    ceilingFinish: s.finish,
    ceilingStructure: ceilingStructureOf(app, room, r).depth,
    peak: r.peak,
    above: above ? { floor: above.elevation - elev, structure: Math.max(above.floorThickness, 1) } : null,
    below: !!below,
    rough: formatLength(r.base - subfloor),
    finished: formatLength(r.base - s.finish - st.floorOffset),
  };
  sections.push({
    title: 'Section',
    panel: P,
    order: 5,
    fields: [
      {
        kind: 'custom',
        render: (el) => {
          el.classList.add('clg-section-box');
          el.innerHTML = sectionDiagram(input);
        },
      },
    ],
  });
  return sections;
}

registerProps({
  id: 'ceilings',
  type: 'room',
  order: 10,
  sections: (app, ref) => structureSections(app, ref.id),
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
