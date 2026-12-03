// Chief commands that work on the whole plan and had no owner yet
// (docs/UI-REFERENCE.md §2): Edit > Delete Objects…, Tools > Floor/Reference
// Display > Reference Display (F9) and Change Floor/Reference…, View > Line
// Weights, and CAD > Lines > Input Line….

import type { App } from '../app';
import type { Vec2 } from '../geometry';
import { pointInPolygon } from '../geometry';
import { isNonHistoryKey, newId, type PlanData } from '../model';
import { entityTypes, layers, registerCommand, registerDrawer, registerFeature, type Field } from '../registry';
import { formatLength } from '../units';
import { dialogButton, openFrame } from './dialog';
import { renderFields } from './fields';
import { planInventory, type EntityUse } from './plan-inventory';
import type { CadShape } from '../../features/cad-tools/types';
import { azimuthToVector, parseBearing } from '../../features/site/bearings';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

const planShowing = (app: App): boolean => app.layout === 'plan' || app.layout === 'split' || app.layout === '3d';

// ---------------------------------------------------------------------------
// Reference Display [M p.89]: the reference floor drawn faded under the
// current one. Off by default, like Chief; F9 toggles it. Automatic uses the
// floor below (the floor above on the lowest floor).

function applyReference(app: App): void {
  app.editor.reference = { show: !!app.prefs.get('referenceDisplay'), levelId: referenceLevel(app) };
  app.editor.invalidate();
}

let chosenReference: string | null = null;

function referenceLevel(app: App): string | null {
  return chosenReference && app.store.level(chosenReference) ? chosenReference : null;
}

registerCommand({
  id: 'levels.reference',
  label: 'Reference Display',
  menu: 'Tools/Floor/Reference Display',
  order: 40,
  description: 'Show the reference floor (the floor below, or the one chosen in Change Floor/Reference) faded under the current floor.',
  checked: (app) => !!app.prefs.get('referenceDisplay'),
  run: (app) => {
    app.prefs.set('referenceDisplay', !app.prefs.get('referenceDisplay'));
    applyReference(app);
  },
});

registerCommand({
  id: 'levels.change',
  label: 'Change Floor/Reference…',
  menu: 'Tools/Floor/Reference Display',
  order: 41,
  description: 'Choose the current floor and the reference floor shown with Reference Display.',
  run: (app) => changeFloorDialog(app),
});

function changeFloorDialog(app: App): void {
  const levels = app.store.data.levels;
  const state = { current: app.levelId, show: !!app.prefs.get('referenceDisplay'), ref: referenceLevel(app) ?? '' };
  const frame = openFrame({ title: 'Change Floor/Reference', width: 380, className: 'cdlg-small', onCancel: () => frame.close() });
  const body = h('div', 'cdlg-fields');
  const render = (): void => {
    body.replaceChildren();
    const opts = levels.map((l) => ({ value: l.id, label: l.name }));
    const fields: Field[] = [
      { kind: 'select', label: 'Current Floor', value: state.current, options: opts, set: (v) => (state.current = v) },
      { kind: 'checkbox', label: 'Show Reference Floor', value: state.show, set: (v) => ((state.show = v), render()) },
    ];
    if (state.show)
      fields.push({
        kind: 'select',
        label: 'Reference Floor',
        value: state.ref,
        options: [{ value: '', label: 'Automatic (the floor below)' }, ...opts],
        set: (v) => (state.ref = v),
      });
    renderFields(body, fields);
  };
  render();
  const group = h('fieldset', 'cdlg-group');
  group.append(h('legend', '', 'Floor and Reference Display'), body);
  frame.body.append(group);
  const ok = (): void => {
    (document.activeElement as HTMLElement | null)?.blur();
    frame.close();
    chosenReference = state.ref || null;
    app.prefs.set('referenceDisplay', state.show);
    if (state.current !== app.levelId) app.setLevel(state.current);
    applyReference(app);
  };
  frame.footerRight.append(dialogButton('OK', ok, { primary: true }), dialogButton('Cancel', () => frame.close()));
  frame.onKey = (e) => {
    if (e.key !== 'Enter' || (e.target as HTMLElement | null)?.tagName === 'SELECT') return false;
    ok();
    return true;
  };
}

// ---------------------------------------------------------------------------
// View > Line Weights: lines in the plan drawn at their line weights (on, the
// default) or all one pixel wide. Printing and export always use the weights.

registerCommand({
  id: 'view.lineWeights',
  label: 'Line Weights',
  menu: 'View',
  order: 34,
  description: 'Show line weights in plan view (off draws every line one pixel wide; printing always uses the weights).',
  checked: (app) => app.prefs.get('showLineWeights') !== false,
  run: (app) => {
    app.prefs.set('showLineWeights', app.prefs.get('showLineWeights') === false);
    app.editor.invalidate();
  },
});

registerDrawer({
  id: 'line-weights',
  order: 1e9 - 1,
  draw(app, d, _level, opts) {
    if (opts.print || app.prefs.get('showLineWeights') !== false) return;
    for (let i = 0; i < d.prims.length; i++) {
      const p = d.prims[i];
      if (!('stroke' in p) || !p.stroke) continue;
      // A copy: drawers may reuse their primitive objects between frames.
      d.prims[i] = { ...p, stroke: { ...p.stroke, width: 1, planWidth: undefined } } as typeof p;
    }
  },
});

// ---------------------------------------------------------------------------
// Edit > Delete Objects [M p.313-315]: delete categories of objects on the
// current floor, in selected rooms or on all floors, in one undoable step.

type Scope = 'room' | 'floor' | 'all';

interface Category {
  /** Layer group ("Architectural", "Annotation"...). */
  group: string;
  /** Layer id and name. */
  layer: string;
  label: string;
  refs: EntityUse[];
}

function selectedRoomPolys(app: App): Vec2[][] {
  const ids = new Set(app.selection.filter((r) => r.type === 'room').map((r) => r.id));
  if (!ids.size) return [];
  return app.store
    .rooms(app.levelId)
    .filter((r) => ids.has(r.id))
    .map((r) => r.center);
}

/** Deletable objects in a scope, by their primary layer. */
export function deleteCategories(app: App, scope: Scope, rooms: Vec2[][] = []): Category[] {
  const inv = planInventory(app);
  const locks = (app.store.data as PlanData & { layerLocks?: Record<string, boolean> }).layerLocks;
  const byLayer = new Map<string, Category>();
  for (const e of inv.entities.values()) {
    const t = entityTypes.get(e.ref.type);
    if (!t?.remove || e.ref.type === 'room') continue;
    if (locks && e.layers.some((l) => locks[l])) continue;
    if (scope !== 'all' && !e.levels.has(app.levelId)) continue;
    if (scope === 'room') {
      const b = e.bounds.get(app.levelId);
      if (!b || !Number.isFinite(b.minX)) continue;
      const c = { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 };
      if (!rooms.some((poly) => pointInPolygon(c, poly))) continue;
    }
    const layerId = e.layers[0] ?? 'other';
    const layer = layers.get(layerId);
    let cat = byLayer.get(layerId);
    if (!cat) {
      cat = { group: layer?.group ?? 'Other', layer: layerId, label: layer?.name ?? layerId, refs: [] };
      byLayer.set(layerId, cat);
    }
    cat.refs.push(e);
  }
  return [...byLayer.values()].sort((a, b) => a.group.localeCompare(b.group) || a.label.localeCompare(b.label));
}

registerCommand({
  id: 'edit.deleteObjects',
  label: 'Delete Objects…',
  menu: 'Edit',
  order: 15,
  description: 'Delete categories of objects on this floor, in the selected rooms or on all floors.',
  enabled: planShowing,
  run: (app) => deleteObjectsDialog(app),
});

function deleteObjectsDialog(app: App): void {
  const rooms = selectedRoomPolys(app);
  let scope: Scope = rooms.length ? 'room' : 'floor';
  const checked = new Set<string>();
  const frame = openFrame({ title: 'Delete Objects', width: 440, height: 520, resizable: true, className: 'delobj-dialog', onCancel: () => frame.close() });
  const scopeBox = h('fieldset', 'cdlg-group');
  scopeBox.append(h('legend', '', 'Delete Scope'));
  const scopes: [Scope, string][] = [
    ['room', 'Single Room (the selected rooms)'],
    ['floor', 'All Rooms on This Floor'],
    ['all', 'All Floors'],
  ];
  const radios = h('div', 'delobj-scopes');
  for (const [id, label] of scopes) {
    const l = h('label', 'delobj-radio');
    const r = h('input');
    r.type = 'radio';
    r.name = 'delobj-scope';
    r.checked = scope === id;
    r.disabled = id === 'room' && !rooms.length;
    r.addEventListener('change', () => {
      scope = id;
      render();
    });
    l.append(r, h('span', '', label));
    if (r.disabled) l.title = 'Select one or more rooms first.';
    radios.append(l);
  }
  const allBtns = h('div', 'delobj-all');
  allBtns.append(
    dialogButton('Select All', () => {
      for (const c of cats) checked.add(c.layer);
      render();
    }),
    dialogButton('Clear All', () => {
      checked.clear();
      render();
    }),
  );
  scopeBox.append(radios, allBtns);
  const listBox = h('fieldset', 'cdlg-group delobj-list');
  listBox.append(h('legend', '', 'Objects'));
  const list = h('div', 'delobj-tree');
  listBox.append(list);
  const summary = h('div', 'delobj-summary');
  frame.body.append(scopeBox, listBox, summary);

  let cats: Category[] = [];
  const okBtn = dialogButton('OK', () => run(), { primary: true });
  const render = (): void => {
    cats = deleteCategories(app, scope, rooms);
    for (const k of [...checked]) if (!cats.some((c) => c.layer === k)) checked.delete(k);
    list.replaceChildren();
    if (!cats.length) list.append(h('p', 'cdlg-note', scope === 'room' ? 'The selected rooms hold no objects that can be deleted.' : 'There is nothing to delete here.'));
    let group = '';
    let groupBox: HTMLElement | null = null;
    for (const c of cats) {
      if (c.group !== group) {
        group = c.group;
        const inGroup = cats.filter((x) => x.group === group);
        const head = h('label', 'delobj-head');
        const cb = h('input');
        cb.type = 'checkbox';
        cb.checked = inGroup.every((x) => checked.has(x.layer));
        cb.indeterminate = !cb.checked && inGroup.some((x) => checked.has(x.layer));
        cb.addEventListener('change', () => {
          for (const x of inGroup) {
            if (cb.checked) checked.add(x.layer);
            else checked.delete(x.layer);
          }
          render();
        });
        head.append(cb, h('span', '', group));
        groupBox = h('div', 'delobj-group');
        list.append(head, groupBox);
      }
      const row = h('label', 'delobj-row');
      const cb = h('input');
      cb.type = 'checkbox';
      cb.checked = checked.has(c.layer);
      cb.addEventListener('change', () => {
        if (cb.checked) checked.add(c.layer);
        else checked.delete(c.layer);
        render();
      });
      row.append(cb, h('span', 'delobj-name', c.label), h('span', 'delobj-count', String(c.refs.length)));
      groupBox?.append(row);
    }
    const n = cats.filter((c) => checked.has(c.layer)).reduce((s, c) => s + c.refs.length, 0);
    summary.textContent = n ? `${n} object${n === 1 ? '' : 's'} will be deleted. Edit › Undo brings them back.` : 'Check the categories of objects to delete.';
    okBtn.disabled = !n;
  };
  const run = (): void => {
    const refs = cats.filter((c) => checked.has(c.layer)).flatMap((c) => c.refs.map((e) => e.ref));
    frame.close();
    if (!refs.length) return;
    if (app.store.previewing) app.editor.cancelPending();
    app.store.commit((d) => {
      for (const r of refs) {
        try {
          entityTypes.get(r.type)?.remove?.(d, r.id);
        } catch (err) {
          console.warn(`Delete Objects: ${r.type} ${r.id} could not be deleted`, err);
        }
      }
    });
    const gone = new Set(refs.map((r) => `${r.type}:${r.id}`));
    app.select(app.selection.filter((r) => !gone.has(`${r.type}:${r.id}`)));
    app.ui.toast(`Deleted ${refs.length} object${refs.length === 1 ? '' : 's'}.`, 'success');
  };
  frame.footerRight.append(okBtn, dialogButton('Cancel', () => frame.close()));
  render();
}

// ---------------------------------------------------------------------------
// CAD > Lines > Input Line [M p.329-331]: the New CAD Line dialog draws CAD
// lines from typed coordinates: an absolute end point, one relative to the
// start (X/Y or polar distance and angle), or one relative to the previous
// line. Angles are degrees counter-clockwise from east, or bearings
// ("N 20d 30' E"). Next draws the line and keeps the dialog open for the
// next one, which starts where this one ended.

type EndMethod = 'absolute' | 'relative' | 'previous';

const inputState = {
  start: null as Vec2 | null,
  /** Direction (radians, counter-clockwise from east on screen) of the last line drawn. */
  lastAngle: 0,
  method: 'relative' as EndMethod,
  polar: true,
  x: 0,
  y: 0,
  distance: 120,
  angle: '0',
};

/** Screen direction (plan y runs down) of a typed angle: degrees CCW from east, or a bearing. */
export function angleDirection(text: string, northAngle: number, previous: number | null): Vec2 | null {
  const t = text.trim();
  if (!t) return null;
  if (/[NSEW]/i.test(t) && !/^[-+]?\d/.test(t)) {
    const az = parseBearing(t);
    if (az === null) return null;
    return azimuthToVector(az, northAngle);
  }
  const deg = Number(t.replace(/°|deg(rees)?$/i, '').trim());
  if (!Number.isFinite(deg)) return null;
  const a = (deg * Math.PI) / 180 + (previous ?? 0);
  return { x: Math.cos(a), y: -Math.sin(a) };
}

/** The end point of the next line (null while the input is incomplete). */
export function inputLineEnd(s: typeof inputState, start: Vec2, northAngle: number): Vec2 | null {
  if (s.method === 'absolute') return { x: s.x, y: s.y };
  if (s.method === 'relative' && !s.polar) return { x: start.x + s.x, y: start.y + s.y };
  const dir = angleDirection(s.angle, northAngle, s.method === 'previous' ? s.lastAngle : null);
  if (!dir || !(s.distance > 0)) return null;
  return { x: start.x + dir.x * s.distance, y: start.y + dir.y * s.distance };
}

registerCommand({
  id: 'cad.inputLine',
  label: 'Input Line…',
  menu: 'CAD/Lines',
  order: 5,
  description: 'Draw CAD lines from typed coordinates, distances and angles or bearings (New CAD Line dialog).',
  enabled: planShowing,
  run: (app) => inputLineDialog(app),
});

function inputLineDialog(app: App): void {
  const s = inputState;
  // Chief starts at the Current Point, else at 0,0.
  const start: Vec2 = s.start ? { ...s.start } : { x: 0, y: 0 };
  let drawn = 0;
  let lastId: string | null = null;
  if (app.tool !== 'select') app.setTool('select');
  app.views.activate('plan');
  const frame = openFrame({ title: 'New CAD Line', width: 420, className: 'cdlg-small inputline-dialog', onCancel: () => frame.close() });
  const startBox = h('fieldset', 'cdlg-group');
  const endBox = h('fieldset', 'cdlg-group');
  const status = h('div', 'cdlg-note inputline-status');
  frame.body.append(startBox, endBox, status);
  const north = (): number => app.store.data.settings.northAngle ?? 0;
  const render = (): void => {
    startBox.replaceChildren(h('legend', '', 'Start Point'));
    const sf = h('div', 'cdlg-fields');
    // Positions use the plan's axes, as the status bar and the axes indicator show them (Y down).
    renderFields(sf, [
      { kind: 'length', label: 'X Position', value: start.x, set: (v) => ((start.x = v), update()) },
      { kind: 'length', label: 'Y Position', value: start.y, set: (v) => ((start.y = v), update()) },
    ]);
    startBox.append(sf);
    endBox.replaceChildren(h('legend', '', 'End Point'));
    const ef = h('div', 'cdlg-fields');
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Location',
        value: s.method,
        options: [
          { value: 'absolute', label: 'Absolute Location' },
          { value: 'relative', label: 'Relative to Start Point' },
          { value: 'previous', label: 'Relative to Previous Line' },
        ],
        set: (v) => ((s.method = v as EndMethod), render()),
      },
    ];
    if (s.method === 'relative') fields.push({ kind: 'checkbox', label: 'Polar', value: s.polar, set: (v) => ((s.polar = v), render()) });
    if (s.method === 'absolute' || (s.method === 'relative' && !s.polar)) {
      fields.push(
        { kind: 'length', label: 'X Position', value: s.x, set: (v) => ((s.x = v), update()) },
        { kind: 'length', label: 'Y Position', value: s.y, set: (v) => ((s.y = v), update()) },
      );
    } else {
      fields.push(
        { kind: 'length', label: 'Distance', value: s.distance, min: 0, set: (v) => ((s.distance = v), update()) },
        { kind: 'text', label: s.method === 'previous' ? 'Angle (from previous line)' : 'Angle or Bearing', value: s.angle, set: (v) => ((s.angle = v), update()) },
      );
    }
    renderFields(ef, fields);
    endBox.append(ef);
    update();
  };
  const update = (): void => {
    const end = inputLineEnd(s, start, north());
    if (!end) status.textContent = 'Enter a distance greater than zero and an angle (e.g. 90, or N 20d 30\' E).';
    else {
      const len = Math.hypot(end.x - start.x, end.y - start.y);
      status.textContent = `Line ${formatLength(len)} to X ${formatLength(end.x)}, Y ${formatLength(end.y)}${drawn ? ` · ${drawn} line${drawn === 1 ? '' : 's'} drawn` : ''}`;
    }
  };
  /** Draw the line; returns false when the input is incomplete. */
  const draw = (): boolean => {
    (document.activeElement as HTMLElement | null)?.blur();
    const end = inputLineEnd(s, start, north());
    if (!end || Math.hypot(end.x - start.x, end.y - start.y) < 0.01) {
      app.ui.toast('The line needs an end point away from its start point.', 'error');
      return false;
    }
    const shape: CadShape = {
      id: newId('cad'),
      levelId: app.levelId,
      kind: 'line',
      pts: [
        { x: Math.round(start.x * 1000) / 1000, y: Math.round(start.y * 1000) / 1000 },
        { x: Math.round(end.x * 1000) / 1000, y: Math.round(end.y * 1000) / 1000 },
      ],
    };
    app.store.commit((d) => (d.cadShapes ??= []).push(shape));
    lastId = shape.id;
    drawn++;
    s.lastAngle = Math.atan2(-(end.y - start.y), end.x - start.x);
    // The end of this line is the Current Point: the next line starts there.
    start.x = end.x;
    start.y = end.y;
    s.start = { ...start };
    if (s.method === 'absolute') {
      s.x = end.x;
      s.y = end.y;
    }
    return true;
  };
  const ok = (): void => {
    if (!draw()) return;
    frame.close();
    if (lastId && entityTypes.get('cad')?.exists(app, lastId)) app.select([{ type: 'cad', id: lastId }]);
  };
  frame.footerRight.append(
    dialogButton('OK', ok, { primary: true }),
    dialogButton('Next', () => {
      if (draw()) render();
    }, { title: 'Draw this line and enter the next one from its end' }),
    dialogButton('Cancel', () => frame.close()),
  );
  frame.onKey = (e) => {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (e.key !== 'Enter' || tag === 'SELECT' || tag === 'BUTTON') return false;
    setTimeout(ok, 0);
    return true;
  };
  render();
}

// ---------------------------------------------------------------------------
// Build > Floor > Rebuild Walls/Floors/Ceilings: recompute the plan display
// and the 3D model from the walls now (they otherwise follow every edit).

registerCommand({
  id: 'build.rebuild',
  label: 'Rebuild Walls/Floors/Ceilings',
  menu: 'Build/Floor',
  order: 60,
  description: 'Recalculate wall connections, rooms, floors and ceilings and rebuild the 3D model now.',
  run: (app) => {
    app.editor.invalidate();
    app.view3d.requestRebuild();
    app.ui.refreshPanels();
    app.ui.toast('Walls, floors and ceilings rebuilt.', 'success');
  },
});

// ---------------------------------------------------------------------------
// Edit > Find/Replace Text [M p.567]: find words in text, callouts, labels,
// room names and other notes on this floor or all floors; select what was
// found, or replace it everywhere in one undoable step.

/** Plan fields that hold text the user typed. */
const TEXT_FIELDS = ['text', 'label', 'name', 'title', 'note', 'notes', 'caption', 'description', 'comment'];
/** Plan collections that are not drawing objects. */
const NOT_OBJECTS = new Set(['levels', 'layerSets', 'userLayers', 'textures', 'wallTypes', 'roomTypes', 'renderBackdrops', 'layoutImages', 'cadImports']);

export interface TextMatch {
  /** Collection key in PlanData and the object's id. */
  key: string;
  id: string;
  field: string;
  value: string;
  levelId?: string;
}

/** Text fields of plan objects that contain `find`. */
export function findText(d: Record<string, unknown>, find: string, matchCase: boolean): TextMatch[] {
  if (!find) return [];
  const needle = matchCase ? find : find.toLowerCase();
  const out: TextMatch[] = [];
  for (const [key, v] of Object.entries(d)) {
    if (NOT_OBJECTS.has(key) || isNonHistoryKey(key) || !Array.isArray(v)) continue;
    for (const o of v) {
      if (!o || typeof o !== 'object' || typeof (o as { id?: unknown }).id !== 'string') continue;
      const rec = o as Record<string, unknown>;
      for (const f of TEXT_FIELDS) {
        const s = rec[f];
        if (typeof s !== 'string' || !s) continue;
        if ((matchCase ? s : s.toLowerCase()).includes(needle)) out.push({ key, id: rec.id as string, field: f, value: s, levelId: typeof rec.levelId === 'string' ? rec.levelId : undefined });
      }
    }
  }
  return out;
}

/** Replace every occurrence (case-insensitive unless matchCase). */
export function replaceText(s: string, find: string, repl: string, matchCase: boolean): string {
  if (!find) return s;
  const esc = find.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return s.replace(new RegExp(esc, matchCase ? 'g' : 'gi'), () => repl);
}

registerCommand({
  id: 'edit.findReplace',
  label: 'Find/Replace Text…',
  menu: 'Edit',
  order: 80,
  description: 'Find text in text objects, callouts, labels and room names, and replace it.',
  run: (app) => findReplaceDialog(app),
});

function findReplaceDialog(app: App): void {
  const st = { find: '', repl: '', matchCase: false, all: true };
  const frame = openFrame({ title: 'Find/Replace Text', width: 460, className: 'findtext-dialog', onCancel: () => frame.close() });
  const form = h('div', 'cdlg-fields');
  const results = h('div', 'findtext-results');
  frame.body.append(form, results);
  const matches = (): TextMatch[] => findText(app.store.data as unknown as Record<string, unknown>, st.find, st.matchCase).filter((m) => st.all || !m.levelId || m.levelId === app.levelId);
  const refOf = (m: TextMatch): { type: string; id: string } | undefined => {
    for (const e of planInventory(app).entities.values()) if (e.ref.id === m.id) return e.ref;
    return undefined;
  };
  const showResults = (): void => {
    results.replaceChildren();
    const list = matches();
    if (!st.find) results.append(h('p', 'cdlg-note', 'Type the text to find.'));
    else if (!list.length) results.append(h('p', 'cdlg-note', 'No text matches.'));
    for (const m of list.slice(0, 200)) {
      const row = h('button', 'findtext-row');
      row.type = 'button';
      const lv = m.levelId ? app.store.level(m.levelId)?.name : undefined;
      row.append(h('span', 'findtext-value', m.value), h('span', 'findtext-where', `${m.field}${lv ? ` · ${lv}` : ''}`));
      row.addEventListener('click', () => {
        const ref = refOf(m);
        if (!ref) {
          app.ui.toast('That text is not drawn in the plan.');
          return;
        }
        app.views.activate('plan');
        if (m.levelId && m.levelId !== app.levelId) app.setLevel(m.levelId);
        app.select([ref]);
      });
      results.append(row);
    }
    replBtn.disabled = !list.length;
    findBtn.disabled = !list.length;
  };
  renderFields(form, [
    { kind: 'text', label: 'Find', value: st.find, set: (v) => ((st.find = v), showResults()) },
    { kind: 'text', label: 'Replace With', value: st.repl, set: (v) => (st.repl = v) },
    { kind: 'checkbox', label: 'Match Case', value: st.matchCase, set: (v) => ((st.matchCase = v), showResults()) },
    { kind: 'checkbox', label: 'All Floors', value: st.all, set: (v) => ((st.all = v), showResults()) },
  ]);
  // Search as the user types.
  form.querySelector('input')?.addEventListener('input', (e) => {
    st.find = (e.target as HTMLInputElement).value;
    showResults();
  });
  const findBtn = dialogButton('Select Found', () => {
    const refs = matches()
      .filter((m) => !m.levelId || m.levelId === app.levelId)
      .map(refOf)
      .filter((r): r is { type: string; id: string } => !!r);
    if (!refs.length) {
      app.ui.toast('Nothing found on this floor.');
      return;
    }
    app.views.activate('plan');
    app.select(refs);
  });
  const replBtn = dialogButton(
    'Replace All',
    () => {
      (document.activeElement as HTMLElement | null)?.blur();
      const list = matches();
      if (!list.length) return;
      app.store.commit((d) => {
        const data = d as unknown as Record<string, unknown>;
        for (const m of list) {
          const arr = data[m.key] as Record<string, unknown>[];
          const o = arr.find((x) => x.id === m.id);
          if (o && typeof o[m.field] === 'string') o[m.field] = replaceText(o[m.field] as string, st.find, st.repl, st.matchCase);
        }
      });
      app.ui.toast(`Replaced ${list.length} occurrence${list.length === 1 ? '' : 's'}.`, 'success');
      showResults();
    },
    { primary: true },
  );
  frame.footerRight.append(replBtn, findBtn, dialogButton('Close', () => frame.close()));
  showResults();
}

// ---------------------------------------------------------------------------

registerFeature({
  id: 'plan-commands',
  init(app) {
    applyReference(app);
    app.prefs.onChange(() => {
      const show = !!app.prefs.get('referenceDisplay');
      if (app.editor.reference.show !== show) applyReference(app);
    });
    // A new plan has other floors: an explicitly chosen reference floor no longer applies.
    let levelsKey = '';
    app.store.onChange(() => {
      const k = app.store.data.levels.map((l) => l.id).join(',');
      if (k === levelsKey) return;
      levelsKey = k;
      if (chosenReference && !app.store.level(chosenReference)) {
        chosenReference = null;
        applyReference(app);
      }
    });
  },
});
