// Wall Specification, General and Structure panels [M p.422–427]:
//   General: Foundation Wall / Railing / Invisible, Thickness, Wall Length
//   and Wall Angle with Lock Start / Center / End, the start and end points,
//   Height; for a curved wall its Radius and Facet Angle instead of length
//   and angle.
//   Structure: default top height or the top at the start and end (a raked
//   wall).
// The Wall Type and Pony Wall settings are added by features/wall-types.

import type { App } from '../../core/app';
import { dist } from '../../core/geometry';
import { nonRoomWallKinds, nonRoomWallTests, type PlanData, type Wall } from '../../core/model';
import { registerProps, wallKindOf, wallKinds, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { moveWallEnd } from './anchors';
import { findWall, wallTitle } from './common';
import { curveInfo, setCurve } from './curved';
import { isRaked, resizedEnds, rotatedEnds, wallAngle, type WallLock } from './data';
import { SLAB_FOOTING, slabFootingDefaults } from './footing';

// A wall with No Room Definition checked is left out when rooms are found.
nonRoomWallTests.push((w) => !!w.noRoomDef);

function editWall(app: App, id: string, fn: (w: Wall, d: PlanData) => void): void {
  app.store.commit((d) => {
    const w = findWall(d, id);
    if (w) fn(w, d);
  });
}

/** Move a wall's ends to new points inside a commit (attached walls stretch, their openings stay). */
function setEnds(d: PlanData, w: Wall, ends: { a: { x: number; y: number }; b: { x: number; y: number } }): void {
  const a0 = { ...w.a };
  const b0 = { ...w.b };
  if (dist(a0, ends.a) > 1e-6) moveWallEnd(d, w.levelId, a0, ends.a);
  if (dist(b0, ends.b) > 1e-6) moveWallEnd(d, w.levelId, b0, ends.b);
}

const KIND_FLAGS: { kind: string; label: string; height?: number; sizes?: (d: PlanData) => { thickness: number; height: number } }[] = [
  { kind: 'foundation', label: 'Foundation Wall' },
  { kind: SLAB_FOOTING, label: 'Slab Footing', sizes: slabFootingDefaults },
  { kind: 'railing', label: 'Railing', height: 36 },
  { kind: 'divider', label: 'Invisible (room divider)' },
];

function generalSection(app: App, w: Wall): PropSection {
  const id = w.id;
  const level = app.store.level(w.levelId);
  const fields: Field[] = [];
  // Chief's General check boxes: each is a kind of wall.
  for (const f of KIND_FLAGS) {
    if (!wallKinds.get(f.kind)) continue;
    fields.push({
      kind: 'checkbox',
      label: f.label,
      value: w.kind === f.kind,
      set: (on) =>
        editWall(app, id, (x, d) => {
          const was = x.kind;
          if (on) {
            x.kind = f.kind;
            const def = wallKinds.get(f.kind)?.defaults;
            const sizes = f.sizes?.(d);
            if (sizes) {
              // A slab footing is as wide as the footings and reaches below the floor.
              x.thickness = sizes.thickness;
              x.height = sizes.height;
            } else if (f.height !== undefined || def?.height !== undefined) x.height = def?.height ?? f.height!;
            // Back above the floor from a footing: up to the ceiling.
            else if (was === SLAB_FOOTING && level) x.height = level.height;
            delete x.heightB;
          } else if (x.kind === f.kind) {
            delete x.kind;
            // A railing or footing turned back into a wall reaches the ceiling again.
            if ((was === 'railing' || was === SLAB_FOOTING) && level) x.height = level.height;
          }
        }),
    });
  }
  // Options: No Room Definition (only for walls that would define rooms).
  if (!nonRoomWallKinds.has(w.kind ?? 'wall')) {
    fields.push({
      kind: 'checkbox',
      label: 'No Room Definition',
      value: !!w.noRoomDef,
      set: (on) =>
        editWall(app, id, (x) => {
          if (on) x.noRoomDef = true;
          else delete x.noRoomDef;
        }),
    });
  }
  const other = w.kind && w.kind !== 'wall' && !KIND_FLAGS.some((f) => f.kind === w.kind);
  if (other) fields.push({ kind: 'info', label: 'Kind', value: wallKindOf(w).label });
  const footing = w.kind === SLAB_FOOTING;
  fields.push({ kind: 'length', label: footing ? 'Width' : 'Thickness', value: w.thickness, min: 0.5, set: (t) => editWall(app, id, (x) => (x.thickness = t)) });
  const curve = w.curve ? curveInfo(app.store.data, w.curve.id) : null;
  if (w.curve && curve) {
    fields.push(
      { kind: 'length', label: 'Radius', value: curve.r, min: 6, set: (r) => app.store.commit((d) => setCurve(d, curve.id, { r })) },
      {
        kind: 'number',
        label: 'Facet angle',
        value: curve.facet,
        min: 1,
        max: 45,
        step: 0.5,
        unit: '°',
        set: (facet) => app.store.commit((d) => setCurve(d, curve.id, { facet })),
      },
      { kind: 'info', label: 'Arc length', value: formatLength(curve.arcLength) },
      { kind: 'info', label: 'Arc angle', value: `${Math.round(curve.sweepDeg * 10) / 10}°` },
    );
  } else {
    const lock: WallLock = w.lock ?? 'start';
    fields.push(
      {
        kind: 'length',
        label: 'Wall length',
        value: dist(w.a, w.b),
        min: 1,
        set: (len) => editWall(app, id, (x, d) => setEnds(d, x, resizedEnds(x, len, x.lock ?? 'start'))),
      },
      {
        kind: 'angle',
        label: 'Wall angle',
        value: wallAngle(w),
        set: (deg) => editWall(app, id, (x, d) => setEnds(d, x, rotatedEnds(x, deg, x.lock ?? 'start'))),
      },
      {
        kind: 'select',
        label: 'Lock',
        value: lock,
        options: [
          { value: 'start', label: 'Start' },
          { value: 'center', label: 'Center' },
          { value: 'end', label: 'End' },
        ],
        set: (v) =>
          editWall(app, id, (x) => {
            if (v === 'start') delete x.lock;
            else x.lock = v as WallLock;
          }),
      },
      { kind: 'length', label: 'Start X', value: w.a.x, set: (v) => editWall(app, id, (x, d) => setEnds(d, x, { a: { x: v, y: x.a.y }, b: x.b })) },
      { kind: 'length', label: 'Start Y', value: w.a.y, set: (v) => editWall(app, id, (x, d) => setEnds(d, x, { a: { x: x.a.x, y: v }, b: x.b })) },
      { kind: 'length', label: 'End X', value: w.b.x, set: (v) => editWall(app, id, (x, d) => setEnds(d, x, { a: x.a, b: { x: v, y: x.b.y } })) },
      { kind: 'length', label: 'End Y', value: w.b.y, set: (v) => editWall(app, id, (x, d) => setEnds(d, x, { a: x.a, b: { x: x.b.x, y: v } })) },
    );
  }
  fields.push({
    kind: 'length',
    label: footing ? 'Depth below floor' : 'Height',
    value: w.height,
    min: footing ? 1 : 6,
    set: (h) =>
      editWall(app, id, (x) => {
        // A raked wall keeps its slope: both ends move by the same amount, clamped to valid height.
        if (isRaked(x)) x.heightB = Math.max(footing ? 1 : 6, (x.heightB as number) + h - x.height);
        x.height = h;
      }),
  });
  fields.push({ kind: 'button', label: 'Delete wall', danger: true, run: () => app.editor.deleteSelection() });
  return { title: wallTitle(w), order: 0, fields };
}

/** Structure panel: the wall's top heights (Chief: Default Wall Heights; a different top at each end makes a raked wall). */
function structureSection(app: App, w: Wall): PropSection | null {
  const k = wallKindOf(w);
  if (k.build3d && w.kind !== 'foundation') return null;
  const level = app.store.level(w.levelId);
  const def = level?.height ?? app.store.data.settings.ceilingHeight;
  const id = w.id;
  const raked = isRaked(w);
  const isDefault = !raked && Math.abs(w.height - def) < 0.01;
  const fields: Field[] = [];
  if (w.kind !== 'foundation') {
    fields.push({
      kind: 'checkbox',
      label: `Default top height (${level?.name ?? 'floor'} ceiling, ${formatLength(def)})`,
      value: isDefault,
      set: (on) =>
        editWall(app, id, (x) => {
          if (!on) return;
          x.height = def;
          delete x.heightB;
        }),
    });
  }
  fields.push(
    {
      kind: 'length',
      label: 'Top height at start',
      value: w.height,
      min: 6,
      set: (h) =>
        editWall(app, id, (x) => {
          const end = x.heightB ?? x.height;
          x.height = h;
          if (Math.abs(end - h) > 0.01) x.heightB = end;
          else delete x.heightB;
        }),
    },
    {
      kind: 'length',
      label: 'Top height at end',
      value: w.heightB ?? w.height,
      min: 6,
      set: (h) =>
        editWall(app, id, (x) => {
          if (Math.abs(h - x.height) > 0.01) x.heightB = h;
          else delete x.heightB;
        }),
    },
  );
  if (raked) fields.push({ kind: 'info', label: 'Top', value: `Slopes ${formatLength(Math.abs((w.heightB as number) - w.height))} over ${formatLength(dist(w.a, w.b))}` });
  if (level) {
    const below = app.store.levelBelow(level.id);
    fields.push({ kind: 'info', label: 'Bottom', value: below ? `Runs down through ${level.name}'s ${formatLength(level.floorThickness)} floor platform` : `On ${level.name}'s floor` });
  }
  return { title: 'Wall Heights', order: 3, panel: 'Structure', fields };
}

registerProps({
  id: 'wall',
  type: 'wall',
  order: 0,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    if (!w) return null;
    const out: PropSection[] = [generalSection(app, w)];
    const s = structureSection(app, w);
    if (s) out.push(s);
    return out;
  },
});
