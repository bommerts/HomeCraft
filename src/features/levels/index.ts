// Floors (Build > Floor) the Chief Architect way [M p.762–773]:
//   Build New Floor…        New Floor dialog (derive from the floor below, or a
//                           blank plan), then the new floor's Floor Defaults
//   Insert New Floor…       a living floor below the current floor (never below
//                           the foundation: that is Build Foundation's job)
//   Exchange With Floor Above / Below, Delete Current Floor
//   Floor Defaults…         the current floor's "Floor N Defaults" dialog
//                           (also Default Settings > Floors and Rooms)
//   Rebuild Walls/Floors/Ceilings
// Floor heights follow the floor below: Floor 2's floor = Floor 1's ceiling +
// Floor 2's floor structure. When walls on a floor are raised into the floor
// platform above (a room's ceiling raised), the floor above is offered to
// move up so it rests on them.

import type { App } from '../../core/app';
import type { Level, PlanData, Wall } from '../../core/model';
import { pointInPolygon, scale, add } from '../../core/geometry';
import { commands, registerCommand, registerDefaultsSection, registerFeature, wallKindOf, type Field } from '../../core/registry';
import { PaneledDialog, type PanelDef } from '../../core/ui/paneled';
import { formatLength } from '../../core/units';
import {
  buildNewFloor,
  deleteFloor,
  exchangeFloors,
  exchangePartner,
  floorNumber,
  insertBlocked,
  insertNewFloor,
  exteriorParts,
  livingFloors,
  setCeilingHeight,
  setFloorElevation,
} from './logic';
import './levels.css';

export { floorNumber, livingFloors, renumberFloors } from './logic';

/** The parts of a level's walls that separate a room from the outside, for deriving a floor (see exteriorParts). */
export function exteriorWalls(app: App, levelId: string): Wall[] {
  return exteriorParts(app.store, levelId);
}

// ---------------------------------------------------------------------------
// Floor N Defaults

/** "Floor 2 Defaults", "Floor 0 Defaults" (foundation). */
function defaultsTitle(d: PlanData, l: Level): string {
  return /^Floor \d+$/.test(l.name) ? `${l.name} Defaults` : `Floor ${floorNumber(d, l.id)} Defaults (${l.name})`;
}

function structureGroups(app: App, levelId: string): PanelDef['groups'] {
  const d = app.store.data;
  const i = d.levels.findIndex((l) => l.id === levelId);
  const l = d.levels[i];
  if (!l) return [];
  const below = d.levels[i - 1];
  const above = d.levels[i + 1];
  const edit = (fn: (d: PlanData) => void): void => app.store.commit(fn);
  const isFloor1 = l.kind === 'floor' && !livingFloors(d).some((f) => d.levels.indexOf(f) < i);
  const general: Field[] = [{ kind: 'text', label: 'Name', value: l.name, set: (v) => edit((dd) => {
    const x = dd.levels.find((q) => q.id === levelId);
    if (x && v.trim()) x.name = v.trim();
  }) }];
  const absolute: Field[] = [];
  if (l.kind === 'floor' && below?.kind === 'floor') {
    absolute.push({ kind: 'length', label: 'Floor', value: l.elevation, set: (v) => edit((dd) => void setFloorElevation(dd, levelId, v)) });
  } else {
    absolute.push({
      kind: 'info',
      label: 'Floor',
      value: isFloor1 ? `${formatLength(0)} (Floor 1 is the datum)` : `${formatLength(l.elevation)} (set by the foundation)`,
    });
  }
  absolute.push({
    kind: 'length',
    label: 'Ceiling',
    value: l.elevation + l.height,
    set: (v) => edit((dd) => setCeilingHeight(dd, levelId, Math.max(24, v - l.elevation))),
  });
  const relative: Field[] = [
    { kind: 'length', label: 'Rough ceiling', value: l.height, min: 24, set: (v) => edit((dd) => setCeilingHeight(dd, levelId, v)) },
  ];
  if (below?.kind === 'floor' && l.kind === 'floor') {
    relative.push({ kind: 'length', label: `Ceiling below (${below.name})`, value: below.height, min: 24, set: (v) => edit((dd) => setCeilingHeight(dd, below.id, v)) });
  }
  if (above) relative.push({ kind: 'info', label: 'Floor above', value: `${above.name} at ${formatLength(above.elevation)}` });
  const platform: Field[] = [
    {
      kind: 'length',
      label: l.kind === 'floor' ? 'Floor structure' : 'Slab',
      value: l.floorThickness,
      min: 0,
      max: 48,
      set: (v) =>
        edit((dd) => {
          const x = dd.levels.find((q) => q.id === levelId);
          if (x) x.floorThickness = v;
        }),
    },
    {
      kind: 'info',
      label: 'Walls',
      value: 'New walls on this floor are drawn to the rough ceiling; walls and rooms at the default height follow changes here.',
    },
  ];
  return [
    { title: 'General', fields: general },
    { title: 'Absolute Elevations', fields: absolute },
    { title: 'Relative Heights', fields: relative },
    { title: 'Floor Platform', fields: platform },
  ];
}

let defaultsOpen = false;

/**
 * The Floor Defaults dialog of one floor (Chief: Structure, Moldings, Fill
 * Style and Materials panels). OK keeps the changes as one undo step,
 * Cancel restores the floor.
 */
export function openFloorDefaults(app: App, levelId: string = app.levelId): Promise<void> {
  const level = app.store.level(levelId);
  if (!level || defaultsOpen) return Promise.resolve();
  defaultsOpen = true;
  const store = app.store;
  if (store.previewing) app.editor.cancelPending();
  store.beginTransaction();
  return new Promise((resolve) => {
    let done = false;
    const finish = (ok: boolean): void => {
      if (done) return;
      done = true;
      defaultsOpen = false;
      dlg.close();
      stop();
      if (ok) store.commitTransaction();
      else store.rollbackTransaction();
      app.editor.requestDraw();
      app.ui.refreshPanels();
      resolve();
    };
    const dlg = new PaneledDialog({
      title: defaultsTitle(store.data, level),
      key: 'floor-defaults',
      className: 'levels-defaults-dialog',
      width: 620,
      height: 500,
      initialPanel: 'Structure',
      panels: () => [
        { name: 'Structure', groups: structureGroups(app, levelId) },
        { name: 'Moldings', disabled: true, note: 'Base, chair rail and crown moldings are set per room type and per room (Room Specification > Moldings).' },
        { name: 'Fill Style', disabled: true },
        { name: 'Materials', disabled: true, note: 'Floor and ceiling finishes come from each room’s type and the Material Painter.' },
      ],
      onOk: () => finish(true),
      onCancel: () => finish(false),
      onHelp: () =>
        void app.ui.dialog({
          title: `Help: ${defaultsTitle(store.data, level)}`,
          body:
            'Each floor has its own defaults. The rough ceiling is the default height of the floor’s walls and rooms; the floor above rests on it (its floor = this ceiling + its floor structure), so raising a ceiling moves every floor above.\n\nFloor 1’s floor is the datum (0). The floor of a higher floor can be typed here: the ceiling of the floor below changes to match.\n\nOK keeps your changes as one undo step; Cancel discards them.',
        }),
    });
    const stop = store.onChange(() => !done && dlg.refresh());
  });
}

// ---------------------------------------------------------------------------
// New Floor / Insert New Floor dialogs

type Method = 'derive' | 'blank';

/** Chief's New Floor / Insert New Floor dialog: derive the plan from a floor, or a blank plan (radio buttons). */
async function newFloorDialog(app: App, title: string, deriveLabel: string, blankLabel: string, note: string): Promise<Method | null> {
  const saved = app.prefs.get('levels.newFloorMethod');
  let method: Method = saved === 'blank' ? 'blank' : 'derive';
  const r = await app.ui.dialog({
    title,
    width: '440px',
    body: (el) => {
      const box = document.createElement('fieldset');
      box.className = 'levels-method';
      const legend = document.createElement('legend');
      legend.textContent = 'New Floor';
      box.append(legend);
      const name = `levels-method-${Math.random().toString(36).slice(2)}`;
      for (const [value, label] of [
        ['derive', deriveLabel],
        ['blank', blankLabel],
      ] as const) {
        const row = document.createElement('label');
        row.className = 'levels-radio';
        const input = document.createElement('input');
        input.type = 'radio';
        input.name = name;
        input.value = value;
        input.checked = method === value;
        input.addEventListener('change', () => {
          if (input.checked) method = value;
        });
        const text = document.createElement('span');
        text.textContent = label;
        row.append(input, text);
        box.append(row);
      }
      const p = document.createElement('p');
      p.className = 'levels-note';
      p.textContent = note;
      el.append(box, p);
    },
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return null;
  app.prefs.set('levels.newFloorMethod', method);
  return method;
}

/** Add the floor (one undo step together with its Floor Defaults), make it current, open its defaults. */
async function addFloorThen(app: App, create: (d: PlanData) => Level | null, message: (l: Level, walls: number) => string): Promise<void> {
  const store = app.store;
  if (store.previewing) app.editor.cancelPending();
  store.beginTransaction();
  let created: Level | null = null;
  try {
    store.commit((d) => {
      created = create(d);
    });
  } catch (err) {
    store.rollbackTransaction();
    throw err;
  }
  const level = created as Level | null;
  if (!level) {
    store.rollbackTransaction();
    return;
  }
  app.setLevel(level.id);
  app.ui.toast(message(level, store.wallsOn(level.id).length), 'success');
  // Chief: the Floor Defaults dialog of the new floor opens next.
  await openFloorDefaults(app, level.id);
  store.commitTransaction();
}

registerCommand({
  id: 'levels.addAbove',
  label: 'Build New Floor…',
  menu: 'Build/Floors',
  order: 1,
  async run(app) {
    const d0 = app.store.data;
    const floors = livingFloors(d0);
    const top = floors[floors.length - 1] ?? d0.levels[d0.levels.length - 1];
    const n = floors.length + 1;
    const method = await newFloorDialog(
      app,
      'Build New Floor',
      `Derive new Floor ${n} plan from the ${top.name} plan`,
      `Make new (blank) plan for Floor ${n}`,
      `Deriving copies ${top.name}’s exterior walls, with their wall types and roof settings; interior walls are not copied.`,
    );
    if (!method) return;
    const walls = method === 'derive' ? exteriorWalls(app, top.id) : [];
    await addFloorThen(
      app,
      (d) => buildNewFloor(d, { deriveFrom: method === 'derive' ? top.id : null }, walls),
      (l, k) => (k ? `Built ${l.name} with ${k} exterior walls from ${top.name}.` : `Built ${l.name}.`),
    );
  },
});

registerCommand({
  id: 'levels.addBelow',
  label: 'Insert New Floor…',
  menu: 'Build/Floors',
  order: 2,
  async run(app) {
    const current = app.level();
    const blocked = insertBlocked(app.store.data, current.id);
    if (blocked) {
      const canBuild = !!commands.get('foundation.build');
      const r = await app.ui.dialog({
        title: 'Insert New Floor',
        body: blocked,
        buttons: [
          ...(canBuild ? [{ id: 'foundation', label: 'Build Foundation…' }] : []),
          { id: 'ok', label: 'OK', primary: true },
        ],
      });
      if (r === 'foundation') app.runCommand('foundation.build');
      return;
    }
    const n = floorNumber(app.store.data, current.id);
    const method = await newFloorDialog(
      app,
      'Insert New Floor',
      `Derive the new floor plan from the ${current.name} plan`,
      'Make new (blank) plan',
      `The new floor goes below ${current.name}, which moves up with every floor above it.${n === 1 ? ' A foundation follows the new Floor 1.' : ''}`,
    );
    if (!method) return;
    const walls = method === 'derive' ? exteriorWalls(app, current.id) : [];
    await addFloorThen(
      app,
      (d) => insertNewFloor(d, current.id, { deriveFrom: method === 'derive' ? current.id : null }, walls),
      (l, k) => (k ? `Inserted ${l.name} with ${k} exterior walls.` : `Inserted ${l.name}.`),
    );
  },
});

registerCommand({
  id: 'levels.delete',
  label: 'Delete Current Floor',
  menu: 'Build/Floors',
  order: 3,
  // Greyed, as in Chief, when it could only refuse: one floor, or the current floor is the last living floor.
  enabled: (app) => app.store.data.levels.length > 1 && !(app.level().kind === 'floor' && livingFloors(app.store.data).length <= 1),
  async run(app) {
    const level = app.level();
    const d0 = app.store.data;
    if (level.kind === 'floor' && livingFloors(d0).length <= 1) {
      app.ui.toast("The last floor can't be deleted.", 'error');
      return;
    }
    const n = app.store.wallsOn(level.id).length + app.store.objectsOn(level.id).length;
    const ok = await app.ui.confirm(`Delete ${level.name}${n ? ` and everything on it (${n} walls and objects)` : ''}?`, 'Delete Floor');
    if (!ok) return;
    let next: string | null = null;
    app.store.commit((d) => {
      next = deleteFloor(d, level.id);
    });
    if (next) app.setLevel(next);
  },
});

for (const [dir, id, label] of [
  [1, 'levels.exchangeAbove', 'Exchange With Floor Above'],
  [-1, 'levels.exchangeBelow', 'Exchange With Floor Below'],
] as const) {
  registerCommand({
    id,
    label,
    menu: 'Build/Floors',
    order: dir > 0 ? 2.5 : 2.6,
    enabled: (app) => !!exchangePartner(app.store.data, app.levelId, dir),
    run(app) {
      const current = app.levelId;
      const other = exchangePartner(app.store.data, current, dir);
      if (!other) return;
      const otherId = other.id;
      app.store.commit((d) => void exchangeFloors(d, current, dir));
      // The moved floor stays the Current Floor at its new place.
      app.setLevel(current);
      app.ui.toast(`${app.level().name} is now ${dir > 0 ? 'above' : 'below'} ${app.store.level(otherId)?.name ?? 'the other floor'}.`, 'success');
    },
  });
}

registerCommand({
  id: 'levels.settings',
  label: 'Floor Defaults…',
  menu: 'Build/Floors',
  order: 4,
  run: (app) => openFloorDefaults(app, app.levelId),
});

registerCommand({
  id: 'build.rebuild',
  label: 'Rebuild Walls/Floors/Ceilings',
  menu: 'Build/Floors',
  order: 20,
  run(app) {
    // Restack the floors and re-run every feature's consistency pass (one undo step if anything changed), then rebuild 3D.
    app.store.commit(() => undefined);
    app.editor.invalidate();
    app.editor.requestDraw();
    app.view3d.requestRebuild();
    app.ui.toast('Rebuilt walls, floors and ceilings.', 'success');
  },
});

// ---------------------------------------------------------------------------
// Reference Display (F9) and Change Floor/Reference [M p.89]: the floor below
// drawn faded under the current floor (the 'walls-ghost' layer of the
// active Saved Plan View; a view setting, not an undo step).

function referenceOn(app: App): boolean {
  return app.isLayerVisible('walls-ghost');
}

function setReference(app: App, on: boolean): void {
  const before = app.store.revision;
  app.store.mutateWithoutHistory((d) => {
    const set = d.layerSets.find((s) => s.id === d.activeLayerSet) ?? d.layerSets[0];
    if (set) set.overrides['walls-ghost'] = on;
  });
  app.view3d.acceptRevision(before);
  app.editor.invalidate();
  app.editor.requestDraw();
}

registerCommand({
  id: 'levels.reference',
  label: 'Reference Display',
  menu: 'View',
  order: 12,
  run(app) {
    const on = !referenceOn(app);
    setReference(app, on);
    app.ui.toast(on ? 'Reference Display on: the floor below shows under this floor.' : 'Reference Display off.');
  },
});

registerCommand({
  id: 'levels.change',
  label: 'Change Floor/Reference…',
  menu: 'View',
  order: 11.5,
  async run(app) {
    const d = app.store.data;
    let floor = app.levelId;
    let reference = referenceOn(app);
    const r = await app.ui.dialog({
      title: 'Change Floor/Reference',
      width: '400px',
      sections: [
        {
          title: 'Floors',
          fields: [
            {
              kind: 'select',
              label: 'Current floor',
              value: floor,
              options: [...d.levels].reverse().map((l) => ({ value: l.id, label: `${l.name}${l.kind === 'floor' ? '' : ' (Floor 0)'}` })),
              set: (v) => (floor = v),
            },
            { kind: 'checkbox', label: 'Reference Display (the floor below)', value: reference, set: (v) => (reference = v) },
          ],
        },
      ],
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (r !== 'ok') return;
    if (floor !== app.levelId) app.setLevel(floor);
    if (reference !== referenceOn(app)) setReference(app, reference);
  },
});

function step(app: App, dir: number): void {
  const levels = app.store.data.levels;
  const i = levels.findIndex((l) => l.id === app.levelId);
  const next = levels[i + dir];
  if (next) app.setLevel(next.id);
}

registerCommand({
  id: 'levels.up',
  label: 'Up One Floor',
  menu: 'Build/Floors',
  order: 10,
  key: 'PageUp',
  separator: true,
  enabled: (app) => app.store.data.levels.findIndex((l) => l.id === app.levelId) < app.store.data.levels.length - 1,
  run: (app) => step(app, 1),
});

registerCommand({
  id: 'levels.down',
  label: 'Down One Floor',
  menu: 'Build/Floors',
  order: 11,
  key: 'PageDown',
  enabled: (app) => app.store.data.levels.findIndex((l) => l.id === app.levelId) > 0,
  run: (app) => step(app, -1),
});

// ---------------------------------------------------------------------------
// Default Settings > Floors and Rooms > Floor Defaults

function floorList(app: App): Field {
  return {
    kind: 'custom',
    label: 'Floor levels',
    render(el) {
      const d = app.store.data;
      const table = document.createElement('div');
      table.className = 'levels-list';
      for (const l of [...d.levels].reverse()) {
        const row = document.createElement('div');
        row.className = 'levels-row';
        const name = document.createElement('span');
        name.className = 'levels-name';
        name.textContent = `${l.name}${l.kind === 'floor' ? '' : ' (Floor 0)'}`;
        const info = document.createElement('span');
        info.className = 'levels-info';
        // The floor is absolute; the ceiling is the rough ceiling height above that floor.
        info.textContent = `Floor at ${formatLength(l.elevation)} · Rough ceiling ${formatLength(l.height)}`;
        info.title = `Floor ${formatLength(l.elevation)}, rough ceiling ${formatLength(l.height)}, floor structure ${formatLength(l.floorThickness)}`;
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'fld-button levels-edit';
        btn.textContent = 'Edit…';
        btn.title = `Open ${defaultsTitle(d, l)}`;
        btn.addEventListener('click', () => void openFloorDefaults(app, l.id));
        row.append(name, info, btn);
        table.append(row);
      }
      el.append(table);
    },
  };
}

registerFeature({
  id: 'levels',
  init(app) {
    // Replaces the core "Floors & Ceilings" section: each floor has its own defaults.
    registerDefaultsSection({
      id: 'floors',
      title: 'Floor Defaults',
      order: 10,
      path: ['Floors and Rooms', 'Floor Defaults'],
      keywords: ['floor', 'ceiling', 'height', 'level', 'story', 'floor structure', 'floor defaults'],
      fields: (a) => {
        const s = a.store.data.settings;
        return [
          floorList(a),
          {
            kind: 'length',
            label: 'Ceiling height (new floors)',
            value: s.ceilingHeight,
            min: 24,
            set: (v) => a.store.commit((d) => (d.settings.ceilingHeight = v)),
          },
          {
            kind: 'length',
            label: 'Floor structure (new floors)',
            value: s.floorThickness,
            min: 0,
            set: (v) => a.store.commit((d) => (d.settings.floorThickness = v)),
          },
        ];
      },
    });
    // Only in the running app (a store with history and a UI to ask with).
    if (typeof app.store?.onLoad === 'function' && typeof app.ui?.dialog === 'function') watchRaisedCeilings(app);
  },
});

// ---------------------------------------------------------------------------
// A floor rests on the ceiling below it: walls raised into the floor above

/** Wall heights by id, for spotting walls that were raised by an edit. */
function heightMap(d: PlanData): Map<string, number> {
  const m = new Map<string, number>();
  for (const w of d.walls) m.set(w.id, Math.max(w.height, w.heightB ?? w.height));
  return m;
}

export interface RaisedWalls {
  level: Level;
  above: Level;
  /** The tallest raised wall's top. */
  top: number;
  count: number;
}

/**
 * Walls on a living floor that this edit raised above the floor's ceiling,
 * under the floor above (they now run into its floor platform).
 */
export function raisedIntoFloorAbove(app: App, before: Map<string, number>): RaisedWalls | null {
  const d = app.store.data;
  for (let i = 0; i + 1 < d.levels.length; i++) {
    const level = d.levels[i];
    const above = d.levels[i + 1];
    if (level.kind !== 'floor' || above.kind !== 'floor') continue;
    const regions = [...app.store.rooms(above.id).map((r) => r.center), ...app.store.footprints(above.id)];
    if (!regions.length) continue;
    let top = 0;
    let count = 0;
    for (const w of d.walls) {
      if (w.levelId !== level.id) continue;
      const k = wallKindOf(w);
      if (k.build3d && w.kind !== 'foundation') continue;
      const h = Math.max(w.height, w.heightB ?? w.height);
      const was = before.get(w.id);
      if (was === undefined || h <= was + 0.01 || h <= level.height + 0.5) continue;
      const mid = scale(add(w.a, w.b), 0.5);
      if (!regions.some((poly) => pointInPolygon(mid, poly))) continue;
      top = Math.max(top, h);
      count += 1;
    }
    if (count) return { level, above, top, count };
  }
  return null;
}

function watchRaisedCeilings(app: App): void {
  const store = app.store;
  let base = heightMap(store.data);
  let restoring = false;
  let asking = false;
  // Undo and redo restore earlier states: never ask about those.
  for (const k of ['undo', 'redo'] as const) {
    const fn = store[k].bind(store);
    store[k] = () => {
      restoring = true;
      try {
        fn();
      } finally {
        restoring = false;
        base = heightMap(store.data);
      }
    };
  }
  store.onLoad(() => (base = heightMap(store.data)));
  store.onChange(() => {
    if (store.previewing || store.inTransaction || restoring) return;
    const before = base;
    base = heightMap(store.data);
    if (asking) return;
    let hit: RaisedWalls | null = null;
    try {
      hit = raisedIntoFloorAbove(app, before);
    } catch (err) {
      console.error(err);
    }
    if (!hit) return;
    asking = true;
    const { level, above, top, count } = hit;
    setTimeout(() => {
      void app.ui
        .dialog({
          title: `${above.name} Is Above`,
          body: `${count === 1 ? 'A wall' : `${count} walls`} on ${level.name} now ${count === 1 ? 'rises' : 'rise'} to ${formatLength(top)}, above ${level.name}’s ${formatLength(level.height)} ceiling, into ${above.name}’s floor platform.\n\nA floor rests on the ceiling of the floor below. Raise ${above.name} so that ${level.name}’s ceiling is ${formatLength(top)} (walls and rooms at the old default height go up too, and every floor above moves up ${formatLength(top - level.height)})?`,
          buttons: [
            { id: 'raise', label: `Raise ${above.name}`, primary: true },
            { id: 'undo', label: 'Undo the Change' },
            { id: 'keep', label: 'Keep As Is' },
          ],
        })
        .then((r) => {
          asking = false;
          if (r === 'raise') {
            const id = level.id;
            store.commit((d) => setCeilingHeight(d, id, top));
            app.ui.toast(`${above.name} moved up ${formatLength(top - level.height)}.`, 'success');
          } else if (r === 'undo') store.undo();
        });
    }, 0);
  });
}
