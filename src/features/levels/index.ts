// Floors (levels): add above / below, delete, settings, and moving between
// floors. Adding a floor can copy the exterior walls of the floor below.

import type { App } from '../../core/app';
import { addLevel, copyMaterialOverrides, newId, type Level, type PlanData, type Wall } from '../../core/model';
import { registerCommand } from '../../core/registry';

/** Walls on a level that separate a room from the outside (see PlanStore.exteriorWalls). */
export function exteriorWalls(app: App, levelId: string): Wall[] {
  return app.store.exteriorWalls(levelId);
}

interface LevelForm {
  name: string;
  height: number;
  floorThickness: number;
  copyWalls: boolean;
}

async function levelDialog(app: App, title: string, form: LevelForm, okLabel: string, copyLabel: string | null): Promise<boolean> {
  const r = await app.ui.dialog({
    title,
    width: '420px',
    sections: [
      {
        title: 'Floor',
        fields: [
          { kind: 'text', label: 'Name', value: form.name, set: (v) => (form.name = v) },
          { kind: 'length', label: 'Ceiling height', value: form.height, min: 24, set: (v) => (form.height = v) },
          { kind: 'length', label: 'Floor thickness', value: form.floorThickness, min: 0, set: (v) => (form.floorThickness = v) },
          ...(copyLabel ? [{ kind: 'checkbox' as const, label: copyLabel, value: form.copyWalls, set: (v: boolean) => (form.copyWalls = v) }] : []),
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: okLabel, primary: true },
    ],
  });
  return r === 'ok';
}

function copyWallsTo(d: PlanData, walls: Wall[], levelId: string, height: number): void {
  for (const w of walls) {
    const id = newId('w');
    d.walls.push({ ...JSON.parse(JSON.stringify(w)), id, levelId, height });
    // Painted faces (siding outside, paint inside) carry up to the new floor.
    copyMaterialOverrides(d, w.id, id);
  }
}

registerCommand({
  id: 'levels.addAbove',
  label: 'Add Floor Above…',
  menu: 'Build/Floors',
  order: 1,
  async run(app) {
    const d0 = app.store.data;
    const top = d0.levels[d0.levels.length - 1];
    const floors = d0.levels.filter((l) => l.kind === 'floor').length;
    const form: LevelForm = { name: `Floor ${floors + 1}`, height: d0.settings.ceilingHeight, floorThickness: d0.settings.floorThickness, copyWalls: true };
    if (!(await levelDialog(app, 'Add Floor Above', form, 'Add Floor', `Copy exterior walls from ${top.name}`))) return;
    const walls = form.copyWalls ? exteriorWalls(app, top.id) : [];
    let newLevel: Level | null = null;
    app.store.commit((d) => {
      const l = addLevel(d, 'above');
      l.name = form.name.trim() || l.name;
      l.height = form.height;
      l.floorThickness = form.floorThickness;
      copyWallsTo(d, walls, l.id, form.height);
      newLevel = l;
    });
    if (newLevel) app.setLevel((newLevel as Level).id);
    app.ui.toast(walls.length ? `Added ${form.name} with ${walls.length} exterior walls.` : `Added ${form.name}.`, 'success');
  },
});

registerCommand({
  id: 'levels.addBelow',
  label: 'Add Floor Below (Basement)…',
  menu: 'Build/Floors',
  order: 2,
  async run(app) {
    const d0 = app.store.data;
    const bottom = d0.levels[0];
    const form: LevelForm = { name: 'Basement', height: d0.settings.ceilingHeight, floorThickness: d0.settings.floorThickness, copyWalls: true };
    if (!(await levelDialog(app, 'Add Floor Below', form, 'Add Floor', `Copy exterior walls from ${bottom.name}`))) return;
    const walls = form.copyWalls ? exteriorWalls(app, bottom.id) : [];
    let id: string | null = null;
    app.store.commit((d) => {
      const l = addLevel(d, 'below');
      l.name = form.name.trim() || l.name;
      l.height = form.height;
      l.floorThickness = form.floorThickness;
      copyWallsTo(d, walls, l.id, form.height);
      id = l.id;
    });
    if (id) app.setLevel(id);
  },
});

registerCommand({
  id: 'levels.delete',
  label: 'Delete Current Floor…',
  menu: 'Build/Floors',
  order: 3,
  enabled: (app) => app.store.data.levels.length > 1,
  async run(app) {
    const level = app.level();
    const d0 = app.store.data;
    if (level.kind === 'floor' && d0.levels.filter((l) => l.kind === 'floor').length <= 1) {
      app.ui.toast("The last floor can't be deleted.", 'error');
      return;
    }
    const n = app.store.wallsOn(level.id).length + app.store.objectsOn(level.id).length;
    const ok = await app.ui.confirm(`Delete ${level.name}${n ? ` and everything on it (${n} walls and objects)` : ''}?`, 'Delete Floor');
    if (!ok) return;
    const i = d0.levels.findIndex((l) => l.id === level.id);
    const next = d0.levels[i - 1] ?? d0.levels[i + 1];
    app.store.commit((d) => {
      d.levels = d.levels.filter((l) => l.id !== level.id);
    });
    if (next) app.setLevel(next.id);
  },
});

registerCommand({
  id: 'levels.settings',
  label: 'Floor Settings…',
  menu: 'Build/Floors',
  order: 4,
  async run(app) {
    const level = app.level();
    const oldHeight = level.height;
    const form = { name: level.name, height: level.height, floorThickness: level.floorThickness, copyWalls: true };
    if (!(await levelDialog(app, `${level.name} Settings`, form, 'Apply', 'Also change walls that are at the old ceiling height'))) return;
    app.store.commit((d) => {
      const l = d.levels.find((x) => x.id === level.id);
      if (!l) return;
      l.name = form.name.trim() || l.name;
      l.height = form.height;
      l.floorThickness = form.floorThickness;
      // Only full-height walls follow the ceiling; half walls, knee walls and
      // other custom heights are left alone.
      if (form.copyWalls && Math.abs(form.height - oldHeight) > 1e-6) {
        for (const w of d.walls) if (w.levelId === l.id && Math.abs(w.height - oldHeight) < 1e-6) w.height = form.height;
      }
    });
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
  label: 'Floor Up',
  menu: 'Build/Floors',
  order: 10,
  key: 'PageUp',
  separator: true,
  enabled: (app) => app.store.data.levels.findIndex((l) => l.id === app.levelId) < app.store.data.levels.length - 1,
  run: (app) => step(app, 1),
});

registerCommand({
  id: 'levels.down',
  label: 'Floor Down',
  menu: 'Build/Floors',
  order: 11,
  key: 'PageDown',
  enabled: (app) => app.store.data.levels.findIndex((l) => l.id === app.levelId) > 0,
  run: (app) => step(app, -1),
});
