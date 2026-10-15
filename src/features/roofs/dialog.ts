// Build > Roof commands (Build Roof…, Rebuild Roof, Auto Rebuild Roofs, Edit
// All Roof Planes…, Delete Roof Planes, Delete Ceiling Planes); the Roof
// panel of the Wall Specification dialog (Chief's roof directives
// [M p.427-429]); the Change to Gable/Hip Wall(s) edit buttons; and the roof
// defaults in Default Settings. The Build Roof dialog itself is buildroof.ts.

import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { registerEditTool } from '../../core/edit-tools';
import { cross, dist, norm, sub } from '../../core/geometry';
import type { PlanData, Wall } from '../../core/model';
import { registerCommand, registerDefaultsSection, registerProps, type Field, type PropSection } from '../../core/registry';
import { openSpecDialog } from '../../core/ui/spec-dialog';
import { openBuildRoof } from './buildroof';
import { defaultUpperStart, deleteAllRoofPlanes } from './generate';
import { rebuildNow } from './normalize';
import { setRoof } from './styles';
import { pitchField, roofRaise, roofSettings, ROOF_RETURN_DEFAULTS, verticalThickness, type RoofReturn, type WallRoofDirectives } from './types';

export { openBuildRoof } from './buildroof';

// ---------------------------------------------------------------------------
// Commands

registerCommand({ id: 'roofs.build', label: 'Build Roof…', menu: 'Build/Roof', order: 40, separator: true, run: (app) => openBuildRoof(app) });

registerCommand({
  id: 'roofs.rebuild',
  label: 'Rebuild Roof',
  menu: 'Build/Roof',
  order: 41,
  run(app) {
    app.store.commit((d) => rebuildNow(d));
  },
});

registerCommand({
  id: 'roofs.autoRebuild',
  label: 'Auto Rebuild Roofs',
  menu: 'Build/Roof',
  order: 42,
  checked: (app) => roofSettings(app.store.data.settings).autoRoof,
  run(app) {
    const on = !roofSettings(app.store.data.settings).autoRoof;
    app.store.commit((d) => {
      d.settings.autoRoof = on;
      if (on) rebuildNow(d);
    });
  },
});

/** Every roof plane the user can edit (not the little planes of dormers). */
export function editableRoofPlanes(app: App): EntityRef[] {
  return (app.store.data.roofPlanes ?? []).filter((p) => !p.dormerId).map((p) => ({ type: 'roofPlane', id: p.id }));
}

registerCommand({
  id: 'roofs.editAll',
  label: 'Edit All Roof Planes…',
  menu: 'Build/Roof',
  order: 44,
  description: 'Open the Roof Plane Specification dialog for every roof plane in the plan.',
  enabled: (app) => editableRoofPlanes(app).length > 0,
  run(app) {
    const refs = editableRoofPlanes(app);
    if (!refs.length) return;
    app.select(refs);
    openSpecDialog(app, refs);
  },
});

registerCommand({
  id: 'roofs.deleteAuto',
  label: 'Delete Roof Planes',
  menu: 'Build/Roof',
  order: 45,
  description: 'Delete every roof plane in the plan (Auto Rebuild Roofs is turned off so they stay deleted).',
  enabled: (app) => (app.store.data.roofPlanes ?? []).some((p) => !p.dormerId),
  run(app) {
    app.store.commit((d) => {
      deleteAllRoofPlanes(d);
      d.settings.autoRoof = false;
    });
    app.ui.toast('Roof planes deleted (Auto Rebuild Roofs is off).');
  },
});

// ---------------------------------------------------------------------------
// Wall Specification > Roof panel

type WallRoofKind = 'hip' | 'gable' | 'dutch' | 'shed' | 'extend';

/** `w` and the walls continuing it in a straight line (joined end to end) among `walls`. */
export function collinearRun(walls: Wall[], w: Wall): Wall[] {
  const u = norm(sub(w.b, w.a));
  const onLine = (x: Wall): boolean => Math.abs(cross(u, norm(sub(x.b, x.a)))) < 0.01 && Math.abs(cross(u, sub(x.a, w.a))) < 0.5 && Math.abs(cross(u, sub(x.b, w.a))) < 0.5;
  const run: Wall[] = [w];
  let grown = true;
  while (grown) {
    grown = false;
    for (const x of walls) {
      if (x.levelId !== w.levelId || run.includes(x) || !onLine(x)) continue;
      if (run.some((y) => dist(y.a, x.a) < 0.5 || dist(y.a, x.b) < 0.5 || dist(y.b, x.a) < 0.5 || dist(y.b, x.b) < 0.5)) {
        run.push(x);
        grown = true;
      }
    }
  }
  return run;
}

export const kindOfRoof = (r: WallRoofDirectives): WallRoofKind => (r.gable ? 'gable' : r.dutch ? 'dutch' : r.shedHigh ? 'shed' : r.extendDown ? 'extend' : 'hip');

/** Commit an edit to a wall's roof directives, applied to the whole straight run it belongs to. */
function editRoof(app: App, w: Wall, runIds: Set<string>, fn: (x: WallRoofDirectives, wall: Wall) => void): void {
  app.store.commit((d) => {
    const x = d.walls.find((y) => y.id === w.id);
    if (!x) return;
    const next: WallRoofDirectives = { ...(x.roof ?? {}) };
    fn(next, x);
    for (const k of Object.keys(next) as (keyof WallRoofDirectives)[]) if (next[k] === undefined || next[k] === false) delete next[k];
    for (const y of d.walls) if (runIds.has(y.id)) setRoof(y, { ...next });
  });
}

/** The Knee Wall option (Chief: only for an interior wall; here for the stretches of a wall that are not exterior). */
function kneeFields(app: App, w: Wall, note: string): Field[] {
  return [
    {
      kind: 'checkbox',
      label: 'Knee Wall',
      value: !!w.roof?.knee,
      set: (v) => editRoof(app, w, new Set([w.id]), (x) => (x.knee = v || undefined)),
    },
    { kind: 'info', label: 'Note', value: note },
  ];
}

function interiorRoofPanel(app: App, w: Wall): PropSection {
  return { title: 'Roof Options', order: 40, panel: 'Roof', fields: kneeFields(app, w, 'A knee wall rises to the roof above instead of the ceiling.') };
}

registerProps({
  id: 'roofs-wall',
  type: 'wall',
  order: 40,
  sections(app, ref): PropSection[] | null {
    const w = app.store.wall(ref.id);
    if (!w) return null;
    // By stretch: a wall a wing or a garage tees into is exterior along part of its length only (Chief keeps it whole).
    const exterior = app.store.exteriorStretches(w.levelId).get(w.id)?.length ?? 0;
    if (!exterior) return [interiorRoofPanel(app, w)];
    const interior = (app.store.wallStretches(w.levelId).get(w.id)?.length ?? 0) > exterior;
    const rs = roofSettings(app.store.data.settings);
    const r = w.roof ?? {};
    const kind = kindOfRoof(r);
    // Exterior walls continuing this one in a straight line share the roof settings (older plans split a wall at every T).
    const run = new Set(collinearRun(app.store.exteriorWalls(w.levelId), w).map((x) => x.id));
    const edit = (fn: (x: WallRoofDirectives, wall: Wall) => void): void => editRoof(app, w, run, fn);
    const deg = rs.pitchDegrees;
    const pitch = r.pitch ?? rs.roofPitch;
    // Roof top over the wall's outer face, above the floor (where "In from Baseline" is measured from).
    const baseAbove = w.height + verticalThickness(rs.roofThickness, rs.roofPitch) + roofRaise(rs);
    const sections: PropSection[] = [];
    let fields: Field[] = [];
    const head = (title: string): void => {
      fields = [];
      sections.push({ title, order: 40 + sections.length, panel: 'Roof', fields });
    };
    head('Roof Options');
    fields.push(
      {
        kind: 'select',
        label: 'Roof over wall',
        value: kind,
        options: [
          { value: 'hip', label: 'Hip Wall' },
          { value: 'gable', label: 'Full Gable Wall' },
          { value: 'dutch', label: 'Dutch Gable Wall' },
          { value: 'shed', label: 'High Shed/Gable Wall' },
          { value: 'extend', label: 'Extend Slope Downward' },
        ],
        set: (v) =>
          edit((x) => {
            x.gable = v === 'gable' || undefined;
            x.dutch = v === 'dutch' || undefined;
            x.shedHigh = v === 'shed' || undefined;
            x.extendDown = v === 'extend' || undefined;
            if (v !== 'gable') x.roofReturn = undefined;
          }),
      },
      { kind: 'checkbox', label: 'Include Frieze', value: !r.noFrieze, set: (v) => edit((x) => (x.noFrieze = !v || undefined)) },
    );
    if (kind === 'extend') fields.push({ kind: 'info', label: 'Note', value: 'The walls at both sides of the bump-out should be Full Gable Walls.' });
    if (interior) fields.push(...kneeFields(app, w, 'Where this wall is interior (between rooms), a knee wall rises to the roof above instead of the ceiling.'));
    head('Pitch Options');
    if (kind === 'hip' || kind === 'dutch' || kind === 'extend') {
      fields.push(pitchField('Pitch', pitch, deg, (v) => edit((x) => (x.pitch = v))));
    }
    if (kind === 'hip' || kind === 'gable' || kind === 'dutch') {
      const on = !!r.upperPitch || kind === 'dutch';
      if (kind !== 'dutch') {
        fields.push({
          kind: 'checkbox',
          label: kind === 'gable' ? 'Upper Pitch (half hip)' : 'Upper Pitch',
          value: on,
          set: (v) =>
            edit((x, wall) => {
              // Half hip: a steep little hip near the top of the gable. Gambrel/mansard: a flatter upper roof.
              if (v) {
                x.upperPitch = kind === 'gable' ? Math.min(24, rs.roofPitch * 2) : Math.max(1, (x.pitch ?? rs.roofPitch) / 2);
                x.upperStart = wall.height + (kind === 'gable' ? 60 : 36);
              } else {
                x.upperPitch = undefined;
                x.upperStart = undefined;
              }
            }),
        });
      }
      if (on) {
        if (kind !== 'dutch') fields.push(pitchField('Upper Pitch', r.upperPitch ?? rs.roofPitch, deg, (v) => edit((x) => (x.upperPitch = Math.max(0.25, v))), { min: 0.25 }));
        const start = r.upperStart ?? defaultUpperStart(w.height);
        fields.push({ kind: 'length', label: kind === 'dutch' ? 'Gable Starts at Height' : 'Starts at Height', value: start, min: 0, set: (v) => edit((x) => (x.upperStart = v)) });
        if (kind !== 'gable' && pitch > 0.01) {
          // Chief: Height and In from Baseline are the same setting two ways.
          const inFrom = ((start - baseAbove) * 12) / pitch;
          fields.push({
            kind: 'length',
            label: 'In from Baseline',
            value: Math.max(0, Math.round(inFrom * 1000) / 1000),
            min: 0,
            set: (v) => edit((x) => (x.upperStart = Math.round((baseAbove + (v * pitch) / 12) * 1000) / 1000)),
          });
        }
      }
    }
    head('Overhang Length');
    fields.push({
      kind: 'length',
      label: 'Overhang',
      value: r.overhang ?? (kind === 'gable' ? rs.gableOverhang : rs.eaveOverhang),
      min: 0,
      max: 120,
      set: (v) => edit((x) => (x.overhang = v)),
    });
    if (kind !== 'gable' && rs.sameHeight && r.overhang === undefined && Math.abs(pitch - rs.roofPitch) > 0.01) {
      fields.push({ kind: 'info', label: 'Note', value: 'Same Roof Height at Exterior Walls adjusts this overhang so the eaves line up.' });
    }
    if (kind === 'gable') {
      const ret = r.roofReturn;
      const setRet = (fn: (x: RoofReturn) => void): void =>
        edit((x) => {
          const next = { ...(x.roofReturn ?? ROOF_RETURN_DEFAULTS) };
          fn(next);
          x.roofReturn = next;
        });
      head('Auto Roof Return');
      fields.push({ kind: 'checkbox', label: 'Auto Roof Return', value: !!ret, set: (v) => edit((x) => (x.roofReturn = v ? { ...ROOF_RETURN_DEFAULTS } : undefined)) });
      if (ret) {
        fields.push({ kind: 'length', label: 'Length', value: ret.length, min: 6, max: 240, set: (v) => setRet((x) => (x.length = v)) });
        fields.push({ kind: 'length', label: 'Extend', value: ret.extend, min: 0, max: 48, set: (v) => setRet((x) => (x.extend = v)) });
        fields.push({
          kind: 'select',
          label: 'Type',
          value: ret.style,
          options: [
            { value: 'gable', label: 'Gable' },
            { value: 'hip', label: 'Hip' },
            { value: 'full', label: 'Full' },
          ],
          set: (v) => setRet((x) => (x.style = v === 'gable' ? 'gable' : v === 'full' ? 'full' : 'hip')),
        });
        fields.push({
          kind: 'select',
          label: 'Slope',
          value: ret.sloping ? 'sloping' : 'flat',
          options: [
            { value: 'sloping', label: 'Sloping' },
            { value: 'flat', label: 'Flat' },
          ],
          set: (v) => setRet((x) => (x.sloping = v !== 'flat')),
        });
        fields.push(
          { kind: 'checkbox', label: 'Include Shadow Boards', value: ret.shadowBoards ?? rs.shadowBoards, set: (v) => setRet((x) => (x.shadowBoards = v)) },
          { kind: 'checkbox', label: 'Include Ridge Caps', value: ret.ridgeCaps ?? rs.ridgeCaps, set: (v) => setRet((x) => (x.ridgeCaps = v)) },
          { kind: 'checkbox', label: 'Include Gutters', value: !!ret.gutters, set: (v) => setRet((x) => (x.gutters = v)) },
        );
      }
    }
    // Bay/Box/Bow: for the walls of a bump-out (select them all and open the specification).
    head('Bay/Box/Bow Roof');
    fields.push(
      {
        kind: 'select',
        label: 'Roof Over Bump-out',
        value: r.bayRoof ?? '',
        options: [
          { value: '', label: 'Treat as Part of Bay/Box/Bow (hip)' },
          { value: 'existing', label: 'Use Existing Roof' },
          { value: 'extend', label: 'Extend Existing Roof Over' },
          { value: 'rect', label: 'Rectangular Roof Over' },
        ],
        set: (v) => edit((x) => (x.bayRoof = v === 'existing' || v === 'extend' || v === 'rect' ? v : undefined)),
      },
      { kind: 'info', label: 'Note', value: 'Applies to a run of walls standing out from a straight wall; give every wall of the bump-out the same option.' },
    );
    const first = sections[0].fields;
    if (w.roof) first.push({ kind: 'button', label: 'Reset to Roof Defaults', run: () => edit((x) => Object.keys(x).forEach((k) => delete x[k as keyof WallRoofDirectives])) });
    if (!rs.autoRoof) {
      first.push({ kind: 'info', label: 'Auto Rebuild Roofs', value: 'Off — rebuild the roof to see changes' });
      first.push({ kind: 'button', label: 'Rebuild Roof', run: () => app.runCommand('roofs.rebuild') });
    }
    return sections.filter((x) => x.fields.length);
  },
});

// ---------------------------------------------------------------------------
// Edit Toolbar: Change to Gable Wall(s) / Change to Hip Wall(s) [M p.407]

function exteriorRefs(app: App, refs: EntityRef[]): Wall[] {
  const out: Wall[] = [];
  if (typeof app.store?.exteriorWalls !== 'function') return out;
  for (const r of refs) {
    if (r.type !== 'wall') return [];
    const w = app.store.data.walls.find((x) => x.id === r.id);
    if (!w || !app.store.exteriorWalls(w.levelId).some((x) => x.id === w.id)) return [];
    out.push(w);
  }
  return out;
}

function setGable(app: App, refs: EntityRef[], gable: boolean): void {
  const walls = exteriorRefs(app, refs);
  if (!walls.length) return;
  const ids = new Set<string>();
  for (const w of walls) for (const x of collinearRun(app.store.exteriorWalls(w.levelId), w)) ids.add(x.id);
  app.store.commit((d: PlanData) => {
    for (const y of d.walls) {
      if (!ids.has(y.id)) continue;
      const next: WallRoofDirectives = { ...(y.roof ?? {}) };
      delete next.dutch;
      delete next.shedHigh;
      delete next.extendDown;
      if (gable) next.gable = true;
      else {
        delete next.gable;
        delete next.roofReturn;
      }
      setRoof(y, next);
    }
  });
  if (!roofSettings(app.store.data.settings).autoRoof) app.ui.toast('Rebuild the roof (Build > Roof > Rebuild Roof) to see the change.');
}

registerEditTool({
  id: 'roofs.gableWalls',
  label: 'Change to Gable Wall(s)',
  icon: 'roof.gableLine',
  order: 320,
  types: ['wall'],
  views: ['plan', '3d'],
  appliesTo: (app, refs) => exteriorRefs(app, refs).length > 0,
  checked: (app, refs) => exteriorRefs(app, refs).every((w) => !!w.roof?.gable),
  description: 'Make the selected exterior walls Full Gable Walls (a gable end over each) when the roof is built.',
  run: (app, refs) => setGable(app, refs, true),
});

registerEditTool({
  id: 'roofs.hipWalls',
  label: 'Change to Hip Wall(s)',
  icon: 'roofs.build',
  order: 321,
  types: ['wall'],
  views: ['plan', '3d'],
  appliesTo: (app, refs) => exteriorRefs(app, refs).some((w) => !!w.roof?.gable || !!w.roof?.dutch || !!w.roof?.shedHigh || !!w.roof?.extendDown),
  description: 'Make the selected exterior walls bear a hip roof plane again when the roof is built.',
  run: (app, refs) => setGable(app, refs, false),
});

// ---------------------------------------------------------------------------
// Default Settings > Roofs and Custom Ceilings > Build Roof

registerDefaultsSection({
  id: 'roofs',
  title: 'Roofs',
  order: 35,
  fields(app) {
    const rs = roofSettings(app.store.data.settings);
    const set = (fn: (d: PlanData) => void): void => app.store.commit(fn);
    return [
      pitchField('Pitch', rs.roofPitch, rs.pitchDegrees, (v) => set((d) => (d.settings.roofPitch = Math.max(0, v)))),
      { kind: 'checkbox', label: 'Pitch in Degrees', value: rs.pitchDegrees, set: (v) => set((d) => (d.settings.roofPitchDegrees = v)) },
      { kind: 'length', label: 'Eave overhang', value: rs.eaveOverhang, min: 0, set: (v) => set((d) => (d.settings.eaveOverhang = v)) },
      { kind: 'length', label: 'Gable overhang', value: rs.gableOverhang, min: 0, set: (v) => set((d) => (d.settings.gableOverhang = v)) },
      { kind: 'length', label: 'Roof thickness', value: rs.roofThickness, min: 1, set: (v) => set((d) => (d.settings.roofThickness = v)) },
      { kind: 'length', label: 'Rafter depth', value: rs.rafterDepth, min: 3.5, set: (v) => set((d) => (d.settings.rafterDepth = v)) },
      { kind: 'material', label: 'Roofing', value: rs.roofMaterial, set: (v) => set((d) => (d.settings.roofMaterial = v ?? 'roof-shingle-charcoal')) },
      { kind: 'material', label: 'Low-slope roofing (under 2/12)', value: rs.lowSlopeMaterial, set: (v) => set((d) => (d.settings.roofLowSlopeMaterial = v ?? 'roof-membrane-white')) },
      { kind: 'length', label: 'Fascia height', value: rs.fasciaHeight, min: 1, set: (v) => set((d) => (d.settings.fasciaHeight = v)) },
      { kind: 'checkbox', label: 'Boxed eaves', value: rs.soffit === 'boxed', set: (v) => set((d) => (d.settings.soffit = v ? 'boxed' : 'sloped')) },
      { kind: 'checkbox', label: 'Gutters', value: rs.gutters, set: (v) => set((d) => (d.settings.gutters = v)) },
      { kind: 'checkbox', label: 'Auto rebuild roofs', value: rs.autoRoof, set: (v) => set((d) => (d.settings.autoRoof = v)) },
    ];
  },
});
