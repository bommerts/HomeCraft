// Foundations: Build > Foundation. Crawlspace and basement foundations are
// concrete 'foundation' walls with footings on a "Foundation" level below
// Floor 1, aligned with the outer faces of Floor 1's exterior walls; a
// monolithic slab sits under Floor 1 with thickened edges; piers and beams
// carry the floor on a grid of posts. Garages get a lowered slab with a
// curb. With auto rebuild on (the default) the foundation follows Floor 1
// as it is edited. Owns PlanSettings.grade (finished grade, see gradeOf).
// Also the Foundation Wall tool, the Foundation panel of the Wall
// Specification (footings, sill plates, footings under bearing walls) and
// Build > Slab (slabs.ts).

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { migrationSourceVersion, registerWallMergeCheck, registerWallMergeSpec, type PlanData, type Wall } from '../../core/model';
import {
  registerBuilder3D,
  registerCommand,
  registerDefaultsSection,
  registerDrawer,
  registerEntityType,
  registerEstimator,
  registerFloorHoles,
  registerLayer,
  registerMaterial,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerRoomType,
  registerTool,
  registerToolGroup,
  registerWallKind,
  wallKindOf,
  type Field,
  type PropSection,
} from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { openDefaultsSection } from '../../core/ui/defaults-dialog';
import { formatLength } from '../../core/units';
import { buildFoundation, buildFoundationWall, footingSideIn } from './build3d';
import { drawFoundation, drawFoundationWall } from './draw2d';
import { foundationEstimate, sillSize } from './estimate';
import { chainWallTool } from './chain';
import { applyFoundation, classifyRooms, removeFoundation, syncFoundation, wallSides } from './generate';
import './slabs';
import {
  DEFAULT_FOUNDATION,
  SILL_HEIGHT,
  SILL_WIDTH,
  TYPE_LABELS,
  firstFloor,
  footingOffsetOf,
  foundationLevel,
  foundationOf,
  gradeFor,
  hasFooting,
  levelHeightFor,
  usesLevel,
  wallSill,
  withDefaults,
  type FootingAlign,
  type FoundationSettings,
  type FoundationType,
} from './model';

export { gradeFor, foundationOf, firstFloor } from './model';
export { classifyRooms, foundationSegments, footprintLoops, syncFoundation } from './generate';

// ---------------------------------------------------------------------------
// Layers, materials, room type, toolbar group

registerLayer({ id: 'foundation', name: 'Foundation', group: 'Architectural', order: 32, has3d: true });
registerLayer({ id: 'footings', name: 'Footings', group: 'Architectural', order: 33, has3d: true });
registerToolGroup({ id: 'foundation', label: 'Foundation & Decks', order: 40 });

// Simple fallbacks for the non-core ids used here; the Materials feature supplies textured versions.
for (const m of [
  { id: 'gravel', name: 'Gravel', category: 'Site', color: '#a29a8c', roughness: 1, texture: 'noise', textureParams: { spread: 0.35, dots: 9000, seed: 21 }, tile: [24, 24] as [number, number] },
  { id: 'dirt', name: 'Dirt', category: 'Site', color: '#7a6449', roughness: 1, texture: 'noise', textureParams: { spread: 0.22, dots: 7000, seed: 17 }, tile: [48, 48] as [number, number] },
  { id: 'lumber-treated', name: 'Pressure-Treated Lumber', category: 'Wood & Lumber', color: '#9c8a62', roughness: 0.85 },
  { id: 'metal-black', name: 'Black Metal', category: 'Metals', color: '#26272a', roughness: 0.45, metalness: 0.6 },
  { id: 'metal-galvanized', name: 'Galvanized Steel', category: 'Metals', color: '#a9adaf', roughness: 0.5, metalness: 0.7 },
]) {
  registerMaterial(m);
}

registerRoomType({
  id: 'crawlspace',
  label: 'Crawl Space',
  order: 90,
  // Unfinished: no ceiling, not living area.
  kind: 'attic',
  apply(d, tagId) {
    d.materials[`${tagId}:floor`] = 'gravel';
  },
});

// ---------------------------------------------------------------------------
// Data: defaults on load, and the auto rebuild after every edit

registerMigration((d) => {
  if (d.foundation && typeof d.foundation === 'object') {
    d.foundation = withDefaults(d.foundation);
    return;
  }
  // Older plans and new ones get a crawlspace that follows Floor 1, unless
  // something already sits below Floor 1 (a basement drawn by hand).
  const floor1 = d.levels.findIndex((l) => l.kind === 'floor');
  // A file from the oldest format opens unchanged, as in Chief (Build Foundation adds one).
  const hasBelow = floor1 > 0 || migrationSourceVersion() === 1;
  d.foundation = { ...DEFAULT_FOUNDATION, built: !hasBelow, auto: !hasBelow };
});

registerNormalizer((d) => {
  const f = d.foundation;
  if (!f) return;
  if (f.built && f.auto) syncFoundation(d);
  else if (f.built && f.levelId && !d.levels.some((l) => l.id === f.levelId) && usesLevel(f.type)) {
    // The foundation floor was deleted by hand.
    f.built = false;
    delete f.levelId;
    if (f.gradeAuto) delete d.settings.grade;
  }
});

// The rebuild keeps its generated walls in step with Floor 1 itself (one wall
// per straight run through a T, wholeRuns): merged further, they would only
// be rebuilt (with new ids) after every edit.
registerWallMergeSpec((w) => (w.foundationAuto ? false : undefined));

// A footing moved off its wall's centre goes toward the wall's inside, its right side where neither face (or both)
// is outside the rooms (footingShift): walls whose footings go opposite ways (one turned around to merge, with no
// outside face to fix its side) stay apart, so no footing crosses to the other face.
registerWallMergeCheck((d, kept, other) => {
  if (kept.kind !== 'foundation') return true;
  const f = foundationOf(d);
  if (!hasFooting(kept, f) || Math.abs(footingOffsetOf(kept, f, d.wallTypes)) < 1e-9) return true;
  const a = footingSideIn(d, kept);
  const b = footingSideIn(d, other);
  return a.x * b.x + a.y * b.y > 0;
});

// ---------------------------------------------------------------------------
// Foundation walls

registerWallKind({
  id: 'foundation',
  label: 'Foundation Wall',
  boundsRooms: true,
  hostsOpenings: true,
  snapsObjects: true,
  exterior: true,
  defaults: { thickness: DEFAULT_FOUNDATION.wallThickness },
  draw2d: drawFoundationWall,
  build3d: buildFoundationWall,
});

// ---------------------------------------------------------------------------
// 2D / 3D

registerDrawer({ id: 'foundation', order: 29, draw: drawFoundation });
registerBuilder3D({ id: 'foundation', order: 15, build: buildFoundation });

// Garages get their own lowered slab: cut them out of Floor 1's framed floor.
const holeCache = { rev: -1, data: null as PlanData | null, holes: [] as Vec2[][] };
registerFloorHoles({
  id: 'foundation-garage',
  holes(app, level) {
    const d = app.store.data;
    if (!d.foundation?.built || firstFloor(d)?.id !== level.id) return [];
    if (holeCache.rev !== app.store.revision || holeCache.data !== d) {
      holeCache.rev = app.store.revision;
      holeCache.data = d;
      holeCache.holes = classifyRooms(d, level.id)
        .filter((r) => r.side === 'garage')
        .map((r) => r.center);
    }
    return holeCache.holes;
  },
});

registerEstimator({ id: 'foundations', estimate: (app) => foundationEstimate(app.store.data) });

// ---------------------------------------------------------------------------
// The foundation as a selectable thing (slab edges, piers): its settings

registerEntityType({
  id: 'foundation',
  title: (app) => `Foundation (${typeName(foundationOf(app.store.data).type)})`,
  exists: (app) => !!app.store.data.foundation?.built,
  levelOf: (app) => foundationLevel(app.store.data)?.id ?? firstFloor(app.store.data)?.id,
  remove: (d) => removeFoundation(d),
  open: (app) => void openFoundationDialog(app),
});

function typeName(t: FoundationType): string {
  return { crawlspace: 'Crawlspace', basement: 'Basement', slab: 'Monolithic Slab', piers: 'Piers and Beams' }[t];
}

/** Commit a change to the foundation settings (rebuilding it). */
function editFoundation(app: App, fn: (f: FoundationSettings) => void): void {
  app.store.commit((d) => {
    const next = { ...foundationOf(d) };
    fn(next);
    applyFoundation(d, next);
  });
}

/** The settings fields, live (properties / defaults) or on a form (the dialog). */
function settingsFields(app: App, f: FoundationSettings, set: (fn: (x: FoundationSettings) => void) => void, opts: { all?: boolean; dialog?: boolean } = {}): PropSection[] {
  const show = (...types: FoundationType[]): boolean => !!opts.all || types.includes(f.type);
  const floor1 = firstFloor(app.store.data);
  const ft = floor1?.floorThickness ?? 12;
  const general: Field[] = [
    {
      kind: 'select',
      label: 'Type',
      value: f.type,
      options: (Object.keys(TYPE_LABELS) as FoundationType[]).map((t) => ({ value: t, label: TYPE_LABELS[t] })),
      set: (v) => set((x) => (x.type = v as FoundationType)),
    },
    { kind: 'checkbox', label: 'Rebuild automatically when Floor 1 changes', value: f.auto, set: (v) => set((x) => (x.auto = v)) },
  ];
  const walls: Field[] = [];
  if (show('crawlspace'))
    walls.push({ kind: 'length', label: 'Stem wall height', value: f.stemHeight, min: 6, max: 240, set: (v) => set((x) => (x.stemHeight = v)) });
  if (show('basement'))
    walls.push({ kind: 'length', label: 'Basement wall height', value: f.basementHeight, min: 24, max: 240, set: (v) => set((x) => (x.basementHeight = v)) });
  if (show('crawlspace', 'basement')) {
    walls.push(
      { kind: 'length', label: 'Wall thickness', value: f.wallThickness, min: 2, max: 48, set: (v) => set((x) => (x.wallThickness = v)) },
      { kind: 'length', label: 'Footing width', value: f.footingWidth, min: 2, max: 96, set: (v) => set((x) => (x.footingWidth = v)) },
      { kind: 'length', label: 'Footing depth', value: f.footingDepth, min: 1, max: 48, set: (v) => set((x) => (x.footingDepth = v)) },
      { kind: 'checkbox', label: 'Treated sill plate on the walls', value: f.sillPlate, set: (v) => set((x) => (x.sillPlate = v)) },
    );
  }
  if (show('crawlspace')) walls.push({ kind: 'checkbox', label: 'Crawlspace vents', value: f.vents, set: (v) => set((x) => (x.vents = v)) });
  const slab: Field[] = [];
  if (show('basement', 'slab')) slab.push({ kind: 'length', label: 'Slab thickness', value: f.slabThickness, min: 1, max: 24, set: (v) => set((x) => (x.slabThickness = v)) });
  if (show('slab')) {
    slab.push(
      { kind: 'length', label: 'Thickened edge depth', value: f.slabEdgeDepth, min: 2, max: 96, set: (v) => set((x) => (x.slabEdgeDepth = v)) },
      ...(opts.all ? [] : [{ kind: 'length' as const, label: 'Thickened edge width', value: f.footingWidth, min: 2, max: 96, set: (v: number) => set((x) => (x.footingWidth = v)) }]),
      { kind: 'checkbox', label: 'Add chamfer on monolithic slab', value: f.slabChamfer, set: (v) => set((x) => (x.slabChamfer = v)) },
    );
    if (f.slabChamfer || opts.all) {
      slab.push(
        { kind: 'length', label: 'Chamfer width', value: f.chamferWidth, min: 0, max: 48, set: (v) => set((x) => (x.chamferWidth = v)) },
        { kind: 'length', label: 'Chamfer height', value: f.chamferHeight, min: 0, max: 48, set: (v) => set((x) => (x.chamferHeight = v)) },
      );
    }
  }
  slab.push({ kind: 'length', label: 'Garage floor drop', value: f.garageDrop, min: 0, max: 48, set: (v) => set((x) => (x.garageDrop = v)) });
  const piers: Field[] = [];
  if (show('piers')) {
    piers.push(
      { kind: 'length', label: 'Pier height', value: f.pierHeight, min: 12, max: 240, set: (v) => set((x) => (x.pierHeight = v)) },
      { kind: 'length', label: 'Maximum pier spacing', value: f.pierSpacing, min: 24, max: 240, set: (v) => set((x) => (x.pierSpacing = v)) },
      { kind: 'length', label: 'Pier diameter', value: f.pierDiameter, min: 4, max: 48, set: (v) => set((x) => (x.pierDiameter = v)) },
      ...(opts.all ? [] : [{ kind: 'length' as const, label: 'Pad depth', value: f.footingDepth, min: 1, max: 48, set: (v: number) => set((x) => (x.footingDepth = v)) }]),
    );
  }
  const grade = gradeFor({ ...f, gradeAuto: true }, ft);
  const gradeFields: Field[] = [
    { kind: 'checkbox', label: 'Automatic grade (follows the foundation)', value: f.gradeAuto, set: (v) => set((x) => {
      x.gradeAuto = v;
      if (!v) x.grade = gradeFor({ ...x, gradeAuto: true }, ft);
    }) },
  ];
  if (f.gradeAuto) gradeFields.push({ kind: 'info', label: 'Finished grade', value: `${formatLength(-grade)} below Floor 1` });
  else gradeFields.push({ kind: 'length', label: 'Finished grade (relative to Floor 1)', value: f.grade, min: -2400, max: 240, set: (v) => set((x) => (x.grade = v)) });
  const sections: PropSection[] = [{ title: opts.dialog ? 'Foundation type' : 'Foundation', fields: general, order: 0 }];
  if (walls.length) sections.push({ title: f.type === 'basement' && !opts.all ? 'Basement walls and footings' : 'Stem walls and footings', fields: walls, order: 1 });
  if (piers.length) sections.push({ title: 'Piers and beams', fields: piers, order: 1 });
  sections.push({ title: 'Slabs', fields: slab, order: 2 });
  sections.push({ title: 'Grade', fields: gradeFields, order: 3 });
  return sections;
}

registerProps({
  id: 'foundation',
  type: 'foundation',
  order: 0,
  sections(app) {
    const f = foundationOf(app.store.data);
    if (!f.built) return null;
    const sections = settingsFields(app, f, (fn) => editFoundation(app, fn));
    sections.push({
      title: 'Actions',
      order: 10,
      fields: [
        { kind: 'button', label: 'Rebuild foundation', primary: true, run: () => rebuild(app) },
        { kind: 'button', label: 'Delete foundation', danger: true, run: () => void deleteFoundation(app) },
      ],
    });
    return sections;
  },
});

// Foundation walls: the Wall Specification's Foundation panel (Chief [M
// p.430]): Footing (width, height, offset, centred on the main layer or
// aligned on the outside) and Sill Plate (width, height, count).
registerProps({
  id: 'foundation-wall',
  type: 'wall',
  order: 5,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    if (!w || w.kind !== 'foundation') return null;
    const d = app.store.data;
    const f = foundationOf(d);
    const edit = (fn: (x: Wall) => void): void =>
      app.store.commit((data) => {
        const x = data.walls.find((q) => q.id === w.id);
        if (x) fn(x);
      });
    /** Store a value, or drop it when it is the default. */
    const put = <K extends 'footingWidth' | 'footingDepth' | 'sillWidth' | 'sillHeight' | 'sillCount'>(k: K, v: number, def: number): void =>
      edit((x) => {
        if (Math.abs(v - def) < 1e-6) delete x[k];
        else x[k] = v;
      });
    const sections: PropSection[] = [];

    const general: Field[] = [];
    if (w.foundationAuto && f.auto && f.built) {
      general.push({ kind: 'info', label: 'Generated', value: "Follows Floor 1's walls (auto rebuild is on)" });
      general.push({ kind: 'button', label: 'Foundation settings…', run: () => void openFoundationDialog(app) });
    } else if (w.foundationAuto) {
      general.push({ kind: 'button', label: 'Rebuild foundation', run: () => rebuild(app) });
    }
    if (general.length) sections.push({ title: 'Foundation', order: 5, panel: 'Foundation', fields: general });

    const footing: Field[] = [
      { kind: 'checkbox', label: 'Footing', value: w.footing !== false, set: (v) => edit((x) => (v ? delete x.footing : (x.footing = false))) },
    ];
    if (w.footing !== false) {
      footing.push(
        { kind: 'length', label: 'Width', value: w.footingWidth ?? f.footingWidth, min: 1, max: 120, set: (v) => put('footingWidth', v, f.footingWidth) },
        { kind: 'length', label: 'Height', value: w.footingDepth ?? f.footingDepth, min: 1, max: 60, set: (v) => put('footingDepth', v, f.footingDepth) },
      );
      if (w.footingAlign) footing.push({ kind: 'info', label: 'Footing offset', value: formatLength(footingOffsetOf(w, f, d.wallTypes)) });
      else
        footing.push({
          kind: 'length',
          label: 'Footing offset',
          value: w.footingOffset ?? 0,
          min: -48,
          max: 48,
          set: (v) => edit((x) => (v ? (x.footingOffset = v) : delete x.footingOffset)),
        });
      const align = (mode: FootingAlign) => (v: boolean): void =>
        edit((x) => {
          if (v) x.footingAlign = mode;
          else if (x.footingAlign === mode) delete x.footingAlign;
        });
      footing.push(
        { kind: 'checkbox', label: 'Center footing on main layer', value: w.footingAlign === 'main', set: align('main') },
        { kind: 'checkbox', label: 'Align footing on outside', value: w.footingAlign === 'outside', set: align('outside') },
      );
    }
    sections.push({ title: 'Footing', order: 6, panel: 'Foundation', fields: footing });

    const s = wallSill(w, f);
    const sillOn = w.sillPlate ?? f.sillPlate;
    const sill: Field[] = [
      { kind: 'checkbox', label: 'Sill plate', value: sillOn, set: (v) => edit((x) => (v === f.sillPlate ? delete x.sillPlate : (x.sillPlate = v))) },
    ];
    if (sillOn) {
      sill.push(
        { kind: 'length', label: 'Width', value: s.width, min: 0.5, max: 48, set: (v) => put('sillWidth', v, SILL_WIDTH) },
        { kind: 'length', label: 'Height', value: s.height, min: 0, max: 12, set: (v) => put('sillHeight', v, SILL_HEIGHT) },
        { kind: 'number', label: 'Count', value: s.count, min: 1, max: 4, step: 1, set: (v) => put('sillCount', Math.round(v), 1) },
        {
          kind: 'info',
          label: 'Sill plates',
          value: s.height > 0 ? `Treated ${sillSize(s.width)}, ${formatLength(s.total)} on top of the concrete, flush with the outside` : 'None (the height is zero)',
        },
      );
    }
    sections.push({ title: 'Sill Plate', order: 7, panel: 'Foundation', fields: sill });
    return sections;
  },
});

// Floor 1 walls: a bearing wall inside the house can get its own footing (Chief
// builds footings only under exterior walls; interior bearing walls need one).
registerProps({
  id: 'foundation-bearing',
  type: 'wall',
  order: 6,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    const d = app.store.data;
    const f = foundationOf(d);
    if (!w || !f.built || w.kind === 'foundation' || firstFloor(d)?.id !== w.levelId) return null;
    const k = wallKindOf(w);
    if (k.hostsOpenings === false || k.build3d) return null;
    // Only stretches with house rooms on both sides: the foundation already runs under those next to the
    // outside, a garage, deck or porch. A wall kept whole at a T can have both (Chief), per stretch between T's.
    const stretches = wallSides(d, w.levelId, classifyRooms(d, w.levelId)).get(w.id) ?? [];
    const bearing = stretches.filter((s) => s.left === 'house' && s.right === 'house');
    const fields: Field[] = [];
    if (!bearing.length) {
      if (!stretches.length) return null;
      fields.push({ kind: 'info', label: 'Footing', value: 'The foundation runs under this wall.' });
    } else {
      if (bearing.length < stretches.length) fields.push({ kind: 'info', label: 'Footing', value: 'The foundation runs under part of this wall.' });
      fields.push({
        kind: 'checkbox',
        label: 'Create wall/footing below',
        value: !!w.bearingFooting,
        set: (v) =>
          app.store.commit((x) => {
            const ww = x.walls.find((q) => q.id === w.id);
            if (!ww) return;
            if (v) ww.bearingFooting = true;
            else delete ww.bearingFooting;
            if (!x.foundation?.auto) applyFoundation(x, foundationOf(x));
          }),
      });
      fields.push({ kind: 'info', label: 'Note', value: f.type === 'slab' ? 'A thickened footing is cast under the slab.' : 'A foundation wall with a footing is built below it.' });
    }
    return { title: 'Foundation', order: 6, panel: 'Foundation', fields };
  },
});

// The Foundation Wall tool (Build > Wall > Straight Foundation Wall): concrete
// walls with footings, drawn like walls (e.g. under interior bearing walls).
registerTool(
  chainWallTool({
    id: 'foundation-wall',
    label: 'Foundation Wall',
    group: 'walls',
    menu: 'Build/Walls',
    order: 6,
    icon: '<svg viewBox="0 0 16 16"><rect x="4" y="2" width="8" height="9" fill="none" stroke="currentColor" stroke-width="1.2"/><rect x="1.5" y="11" width="13" height="3.5" fill="currentColor"/></svg>',
    description: 'Draw concrete foundation walls with footings (usually on the foundation floor).',
    noun: 'a foundation wall',
    thickness: (app) => foundationOf(app.store.data).wallThickness,
    height: (app) => app.level().height,
    extra: () => ({ kind: 'foundation' }),
    idleProps: (app) => {
      const f = foundationOf(app.store.data);
      return [
        {
          title: 'New foundation walls',
          fields: [
            { kind: 'info', label: 'Thickness', value: formatLength(f.wallThickness) },
            { kind: 'info', label: 'Footing', value: `${formatLength(f.footingWidth)} wide, ${formatLength(f.footingDepth)} deep` },
            { kind: 'info', label: 'Height', value: `${formatLength(app.level().height)} (the floor's height)` },
            { kind: 'button', label: 'Foundation defaults…', run: () => void openDefaultsSection('foundation', app) },
          ],
        },
      ];
    },
  }),
);

registerDefaultsSection({
  id: 'foundation',
  title: 'Foundation',
  order: 15,
  fields(app) {
    const f = foundationOf(app.store.data);
    return settingsFields(app, f, (fn) => editFoundation(app, fn), { all: true }).flatMap((s) => s.fields);
  },
});

// ---------------------------------------------------------------------------
// Commands and the Build Foundation dialog

function rebuild(app: App): void {
  editFoundation(app, (x) => (x.built = true));
  app.ui.toast(summary(app), 'success');
}

function summary(app: App): string {
  const d = app.store.data;
  const f = foundationOf(d);
  if (!f.built) return 'No foundation.';
  const level = foundationLevel(d);
  const walls = level ? d.walls.filter((w) => w.levelId === level.id && w.kind === 'foundation').length : 0;
  const grade = `grade ${formatLength(-gradeOf(d.settings))} below Floor 1`;
  if (f.type === 'slab') return `Built a monolithic slab foundation; ${grade}.`;
  if (f.type === 'piers') return `Built a pier and beam foundation; ${grade}.`;
  if (!walls) return `${typeName(f.type)} foundation set up: it is built once Floor 1 has rooms.`;
  return `Built a ${typeName(f.type).toLowerCase()} foundation with ${walls} foundation walls; ${grade}.`;
}

/** Content on a level that Build Foundation did not make (walls, objects, rooms). */
function userContent(d: PlanData, levelId: string): number {
  return (
    d.walls.filter((w) => w.levelId === levelId && !w.foundationAuto).length +
    d.objects.filter((o) => o.levelId === levelId).length +
    d.roomTags.filter((t) => t.levelId === levelId && !t.foundationAuto).length
  );
}

export async function openFoundationDialog(app: App): Promise<void> {
  const d0 = app.store.data;
  const cur = foundationOf(d0);
  const form: FoundationSettings = { ...cur, built: true };
  const floor1 = firstFloor(d0);
  if (!floor1) return;
  const r = await app.ui.dialog({
    title: 'Build Foundation',
    width: '520px',
    body: (el) => {
      const intro = document.createElement('p');
      intro.className = 'muted';
      intro.textContent =
        "The foundation is built under Floor 1's exterior walls, lined up with their outside faces. Wall and pier heights run from the top of the footing to the underside of Floor 1's floor framing. Garages get a slab set lower than the floor, with a curb around it; decks, porches and patios carry their own supports.";
      const host = document.createElement('div');
      el.append(intro, host);
      const render = (): void => {
        host.replaceChildren();
        for (const s of settingsFields(app, form, (fn) => {
          const key = (): string => `${form.type}|${form.gradeAuto}|${form.slabChamfer}`;
          const before = key();
          fn(form);
          // Different types (and check boxes) show different fields.
          if (before !== key()) setTimeout(render, 0);
        }, { dialog: true })) {
          const h = document.createElement('h4');
          h.textContent = s.title;
          h.style.margin = '12px 0 4px';
          host.append(h);
          app.ui.renderFields(host, s.fields);
        }
      };
      render();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: cur.built ? 'Rebuild Foundation' : 'Build Foundation', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const d = app.store.data;
  const oldLevel = cur.built && cur.levelId ? d.levels.find((l) => l.id === cur.levelId) : undefined;
  if (oldLevel && !usesLevel(form.type)) {
    const n = userContent(d, oldLevel.id);
    if (n && !(await app.ui.confirm(`A ${typeName(form.type).toLowerCase()} foundation has no foundation floor. Delete "${oldLevel.name}" and the ${n} things drawn on it?`, 'Delete and rebuild'))) return;
  }
  if (!oldLevel && usesLevel(form.type)) {
    const below = d.levels[d.levels.indexOf(floor1) - 1];
    if (below && !(await app.ui.confirm(`Build the foundation on "${below.name}", the floor below ${floor1.name}? Its height becomes ${formatLength(levelHeightFor(form))}; what is already drawn there stays.`, 'Build on it'))) return;
  }
  app.store.commit((x) => applyFoundation(x, form));
  app.ui.toast(summary(app), 'success');
}

async function deleteFoundation(app: App): Promise<void> {
  const d = app.store.data;
  const level = foundationLevel(d);
  const n = level ? userContent(d, level.id) : 0;
  const msg = level
    ? `Delete the foundation and its floor "${level.name}"${n ? ` (and the ${n} things drawn on it)` : ''}?`
    : 'Delete the foundation?';
  if (!(await app.ui.confirm(msg, 'Delete Foundation'))) return;
  app.select(null);
  app.store.commit((x) => removeFoundation(x));
  app.ui.toast('Foundation deleted. Build > Foundation > Build Foundation brings it back.');
}

registerCommand({
  id: 'foundation.build',
  label: 'Build Foundation…',
  menu: 'Build/Foundation',
  order: 1,
  run: (app) => openFoundationDialog(app),
});

registerCommand({
  id: 'foundation.auto',
  label: 'Auto Rebuild Foundation',
  menu: 'Build/Foundation',
  order: 2,
  checked: (app) => !!app.store.data.foundation?.built && !!app.store.data.foundation.auto,
  enabled: (app) => !!app.store.data.foundation?.built,
  run: (app) => editFoundation(app, (x) => (x.auto = !x.auto)),
});

registerCommand({
  id: 'foundation.select',
  label: 'Select Foundation',
  menu: 'Build/Foundation',
  order: 3,
  enabled: (app) => !!app.store.data.foundation?.built,
  run: (app) => {
    const d = app.store.data;
    const level = foundationLevel(d);
    if (level && app.levelId !== level.id) app.setLevel(level.id);
    app.select({ type: 'foundation', id: 'foundation' });
    app.ui.showPanel('properties');
  },
});

registerCommand({
  id: 'foundation.delete',
  label: 'Delete Foundation…',
  menu: 'Build/Foundation',
  order: 4,
  separator: true,
  enabled: (app) => !!app.store.data.foundation?.built,
  run: (app) => deleteFoundation(app),
});
