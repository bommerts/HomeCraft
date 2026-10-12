// 3D > Lighting > Adjust Lights… [M p.1211-1214]: every light fixture in the
// plan in one table (On, Name, Count, Room, Floor, Type, Intensity, Color,
// Brightness, Show Position), All On / All Off, Adjust Light… (its LIGHT
// DATA panel), and the Light Settings: Lighting Mode Automatic (the closest,
// brightest lights, up to Maximum Lights) or a Light Set (named On/Off and
// Brightness states saved with the plan: New Set, Copy Set, Rename Set,
// Delete Set, Modify All Light Sets, Reset Brightness). OK keeps the changes
// as one undo step; Cancel puts everything back.

import type { App } from '../../core/app';
import { newId, type PlacedObject, type PlanData } from '../../core/model';
import { catalog, registerCommand } from '../../core/registry';
import { openSpecDialog } from '../../core/ui/spec-dialog';
import { dialogButton, openFrame } from '../../core/ui/dialog';
import { lightingPrefs } from './lighting';
import { activeLightSet, fixtureKelvin, fixtureLumens, fixtureSources, lightState, setFixtureKelvin, setFixtureLumens } from './lightsources';
import { KELVIN_PRESETS, kelvinToHex } from './photometry';
import { electricalSettings, type LightSet } from './types';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** Light fixtures in the plan (anything whose library item gives light). */
export function lightFixtures(d: PlanData): PlacedObject[] {
  return d.objects.filter((o) => !!catalog.get(o.catalogId)?.lights);
}

/** Name of a fixture in lists: its label, else its library name. */
function fixtureName(o: PlacedObject): string {
  return o.label || catalog.get(o.catalogId)?.name || 'Light';
}

function setMode(d: PlanData, setId: string | null): void {
  d.settings.electrical = { ...electricalSettings(d.settings), lightSet: setId };
}

/** A new Light Set: a copy of `from` (another set, or the Default Set's On/Off), or all lights off. */
export function newLightSet(d: PlanData, name: string, from: LightSet | 'default' | null): LightSet {
  const set: LightSet = { id: newId('lset'), name, on: {}, brightness: {} };
  if (from === 'default') {
    for (const o of lightFixtures(d)) {
      set.on[o.id] = o.props?.on !== false;
      const b = Number(o.props?.brightness);
      if (Number.isFinite(b) && b !== 100) set.brightness![o.id] = b;
    }
  } else if (from) {
    set.on = { ...from.on };
    set.brightness = { ...(from.brightness ?? {}) };
  }
  d.lightSets ??= [];
  d.lightSets.push(set);
  return set;
}

function uniqueName(d: PlanData, base: string): string {
  const names = new Set((d.lightSets ?? []).map((s) => s.name));
  if (!names.has(base)) return base;
  for (let i = 2; ; i++) if (!names.has(`${base} ${i}`)) return `${base} ${i}`;
}

let open = false;

export function adjustLights(app: App): void {
  if (open) return;
  open = true;
  const store = app.store;
  if (store.previewing) app.editor.cancelPending();
  store.beginTransaction();
  const prefsBefore = lightingPrefs(app);
  const ui = { selected: null as string | null, modifyAll: false };
  let done = false;
  const finish = (ok: boolean): void => {
    if (done) return;
    done = true;
    open = false;
    frame.close();
    unsubscribe();
    if (ok) store.commitTransaction();
    else {
      store.rollbackTransaction();
      app.prefs.set('electrical.lighting', prefsBefore);
      app.view3d.requestRebuild();
    }
    app.editor.requestDraw();
    app.ui.refreshPanels();
  };
  const frame = openFrame({
    title: 'Adjust Lights',
    key: 'electrical-adjust-lights',
    className: 'elec-adjust-dialog',
    width: 860,
    height: 600,
    resizable: true,
    onCancel: () => finish(false),
    onHelp: () =>
      void app.ui.dialog({
        title: 'Help: Adjust Lights',
        body:
          'Every light fixture in the plan is listed. Check On to light it in 3D, and change its Intensity, Color and Brightness. Intensity and Color belong to the fixture; On and Brightness belong to the Light Set in use.\n\nLighting Mode: Automatic uses the On settings of the Default Set and the Maximum Lights closest to the camera. Light Set uses only the lights that are On in the chosen set, in every 3D view.\n\nClick OK to keep your changes (one undo step) or Cancel to discard them.',
      }),
  });
  frame.footerLeft.append(dialogButton('All On', () => setAll(true)), dialogButton('All Off', () => setAll(false)));
  const adjustBtn = dialogButton('Adjust Light…', () => adjustSelected());
  frame.footerLeft.append(adjustBtn);
  frame.footerRight.append(dialogButton('OK', () => finish(true), { primary: true }), dialogButton('Cancel', () => finish(false)));

  const commit = (fn: (d: PlanData) => void): void => store.commit(fn);

  /** Apply an On change to the set in use, or to every set (Modify All Light Sets). */
  const setOn = (d: PlanData, ids: string[], on: boolean): void => {
    const sets = ui.modifyAll ? [null, ...(d.lightSets ?? [])] : [activeLightSet(d)];
    for (const set of sets) {
      for (const id of ids) {
        if (set) set.on = { ...set.on, [id]: on };
        else {
          const o = d.objects.find((x) => x.id === id);
          if (o) o.props = { ...(o.props ?? {}), on };
        }
      }
    }
  };
  const setBright = (d: PlanData, id: string, pct: number): void => {
    const set = activeLightSet(d);
    const p = Math.max(0, Math.min(1000, Math.round(pct)));
    if (set) set.brightness = { ...(set.brightness ?? {}), [id]: p };
    else {
      const o = d.objects.find((x) => x.id === id);
      if (o) o.props = { ...(o.props ?? {}), brightness: p };
    }
  };
  const setAll = (on: boolean): void => commit((d) => setOn(d, lightFixtures(d).map((o) => o.id), on));
  const adjustSelected = (): void => {
    const id = ui.selected;
    if (!id || !store.object(id)) return;
    finish(true);
    app.select({ type: 'object', id });
    openSpecDialog(app, [{ type: 'object', id }]);
  };

  const render = (): void => {
    const d = store.data;
    const set = activeLightSet(d);
    const scrollTop = frame.body.querySelector('.elec-adjust-table-wrap')?.scrollTop ?? 0;
    frame.body.replaceChildren();

    // Light Settings
    const settings = h('fieldset', 'elec-adjust-settings');
    settings.append(h('legend', undefined, 'Light Settings'));
    const modeRow = h('div', 'elec-adjust-row');
    modeRow.append(h('span', 'elec-adjust-label', 'Lighting Mode'));
    for (const [value, label] of [
      ['auto', 'Automatic'],
      ['set', 'Light Set'],
    ] as const) {
      const lab = h('label', 'elec-radio');
      const r = h('input');
      r.type = 'radio';
      r.name = 'elec-light-mode';
      r.checked = value === 'auto' ? !set : !!set;
      r.addEventListener('change', () => {
        if (!r.checked) return;
        commit((dd) => {
          if (value === 'auto') return setMode(dd, null);
          const first = dd.lightSets?.[0] ?? newLightSet(dd, uniqueName(dd, 'Light Set'), 'default');
          setMode(dd, first.id);
        });
      });
      lab.append(r, document.createTextNode(` ${label}`));
      modeRow.append(lab);
    }
    settings.append(modeRow);

    const maxRow = h('div', 'elec-adjust-row');
    const max = h('input', 'fld-input elec-num');
    max.type = 'number';
    max.min = '0';
    max.max = '32';
    max.value = String(lightingPrefs(app).maxLights);
    max.disabled = !!set;
    max.addEventListener('change', () => {
      const v = Math.max(0, Math.min(32, Math.round(Number(max.value) || 0)));
      app.prefs.set('electrical.lighting', { ...lightingPrefs(app), maxLights: v });
      app.view3d.requestRebuild();
    });
    maxRow.append(h('span', 'elec-adjust-label', 'Maximum Lights'), max, h('span', 'muted', 'used in Automatic mode, closest to the camera first'));
    settings.append(maxRow);

    const setRow = h('div', 'elec-adjust-row');
    const sel = h('select', 'fld-input');
    sel.setAttribute('aria-label', 'Light Set');
    if (!set) {
      // Automatic mode uses the Default Set (each fixture's own On and Brightness).
      const opt = h('option', undefined, 'Default Set');
      opt.value = '';
      sel.append(opt);
    }
    for (const ls of d.lightSets ?? []) {
      const opt = h('option', undefined, ls.name);
      opt.value = ls.id;
      sel.append(opt);
    }
    sel.value = set?.id ?? '';
    sel.disabled = !set;
    sel.addEventListener('change', () => commit((dd) => setMode(dd, sel.value || null)));
    const btn = (label: string, run: () => void | Promise<void>, enabled: boolean): HTMLButtonElement => {
      const b = dialogButton(label, () => void run());
      b.disabled = !enabled;
      return b;
    };
    setRow.append(
      h('span', 'elec-adjust-label', 'Light Set'),
      sel,
      btn('New Set', () => commit((dd) => setMode(dd, newLightSet(dd, uniqueName(dd, 'Light Set'), null).id)), true),
      btn('Copy Set', () => commit((dd) => setMode(dd, newLightSet(dd, uniqueName(dd, `${set?.name ?? 'Default Set'} copy`), set ?? 'default').id)), true),
      btn(
        'Rename Set',
        async () => {
          if (!set) return;
          const name = await app.ui.prompt('Light Set name', set.name);
          if (!name?.trim()) return;
          commit((dd) => {
            const x = dd.lightSets?.find((q) => q.id === set.id);
            if (x) x.name = name.trim();
          });
        },
        !!set,
      ),
      btn(
        'Delete Set',
        () =>
          commit((dd) => {
            if (!set) return;
            dd.lightSets = (dd.lightSets ?? []).filter((q) => q.id !== set.id);
            setMode(dd, null);
          }),
        !!set,
      ),
    );
    settings.append(setRow);

    const optRow = h('div', 'elec-adjust-row');
    const allLab = h('label', 'elec-check');
    const all = h('input');
    all.type = 'checkbox';
    all.checked = ui.modifyAll;
    all.addEventListener('change', () => (ui.modifyAll = all.checked));
    allLab.append(all, document.createTextNode(' Modify All Light Sets'));
    optRow.append(
      h('span', 'elec-adjust-label', ''),
      allLab,
      btn(
        'Reset Brightness',
        () =>
          commit((dd) => {
            const x = activeLightSet(dd);
            if (x) x.brightness = {};
            else for (const o of lightFixtures(dd)) if (o.props && o.props.brightness !== undefined) o.props = { ...o.props, brightness: 100 };
          }),
        true,
      ),
    );
    settings.append(optRow);
    frame.body.append(settings);

    // Light Source Properties
    const fixtures = lightFixtures(d);
    const levels = d.levels;
    const levelIdx = new Map(levels.map((l, i) => [l.id, i]));
    const rows = fixtures
      .map((o) => {
        const room = store.roomAt(o.levelId, { x: o.x, y: o.y });
        const roomName = room ? room.tag?.name || 'Room' : 'Outside';
        return { o, roomName };
      })
      .sort((a, b) => (levelIdx.get(a.o.levelId) ?? 0) - (levelIdx.get(b.o.levelId) ?? 0) || a.roomName.localeCompare(b.roomName) || fixtureName(a.o).localeCompare(fixtureName(b.o)));
    let sources = 0;
    let onCount = 0;
    for (const { o } of rows) {
      const n = fixtureSources(o, catalog.get(o.catalogId)).length;
      sources += n;
      if (lightState(d, o, set).on) onCount += 1;
    }
    const summary = h(
      'div',
      'elec-adjust-summary',
      `${rows.length} light object${rows.length === 1 ? '' : 's'} · ${sources} light source${sources === 1 ? '' : 's'} · ${onCount} on${set ? ` in "${set.name}"` : ''}`,
    );
    frame.body.append(summary);
    if (!rows.length) {
      frame.body.append(h('p', 'muted', 'There are no light fixtures in this plan yet: place them with Build > Electrical > Light or Auto Place Lights.'));
      adjustBtn.disabled = true;
      return;
    }
    const wrap = h('div', 'elec-adjust-table-wrap');
    const table = h('table', 'elec-adjust-table');
    const head = h('tr');
    for (const t of ['On', 'Name', 'Count', 'Room', 'Floor', 'Type', 'Intensity', 'Color', 'Brightness', 'Show Position']) head.append(h('th', undefined, t));
    table.append(head);
    for (const { o, roomName } of rows) {
      const item = catalog.get(o.catalogId);
      const st = lightState(d, o, set);
      const srcs = fixtureSources(o, item);
      const tr = h('tr');
      if (ui.selected === o.id) tr.classList.add('sel');
      tr.addEventListener('click', () => {
        ui.selected = o.id;
        for (const r of table.querySelectorAll('tr.sel')) r.classList.remove('sel');
        tr.classList.add('sel');
        adjustBtn.disabled = false;
      });
      tr.addEventListener('dblclick', (e) => {
        if ((e.target as HTMLElement).closest('input, select')) return;
        ui.selected = o.id;
        adjustSelected();
      });
      const onCell = h('td', 'c');
      const on = h('input');
      on.type = 'checkbox';
      on.checked = st.on;
      on.setAttribute('aria-label', `${fixtureName(o)} on`);
      on.addEventListener('change', () => commit((dd) => setOn(dd, [o.id], on.checked)));
      onCell.append(on);
      const lum = h('input', 'fld-input elec-num');
      lum.type = 'number';
      lum.min = '0';
      lum.step = '50';
      lum.value = String(Math.round(fixtureLumens(o, item)));
      lum.setAttribute('aria-label', `${fixtureName(o)} intensity in lumens`);
      lum.addEventListener('change', () =>
        commit((dd) => {
          const x = dd.objects.find((q) => q.id === o.id);
          if (x) setFixtureLumens(x, item, Math.max(0, Number(lum.value) || 0));
        }),
      );
      const lumCell = h('td', 'num');
      lumCell.append(lum, h('span', 'muted', ' lm'));
      const k = fixtureKelvin(o, item);
      const colorCell = h('td');
      const sw = h('span', 'elec-swatch');
      sw.style.background = k === null ? srcs[0]?.color ?? '#ffffff' : kelvinToHex(k);
      const ksel = h('select', 'fld-input');
      ksel.setAttribute('aria-label', `${fixtureName(o)} colour temperature`);
      if (k === null) {
        const opt = h('option', undefined, 'Custom color');
        opt.value = '';
        ksel.append(opt);
      } else if (!KELVIN_PRESETS.some((p) => p.value === k)) {
        const opt = h('option', undefined, `${k} K`);
        opt.value = String(k);
        ksel.append(opt);
      }
      for (const p of KELVIN_PRESETS) {
        const opt = h('option', undefined, `${p.value} K`);
        opt.value = String(p.value);
        ksel.append(opt);
      }
      ksel.value = k === null ? '' : String(k);
      ksel.addEventListener('change', () => {
        if (!ksel.value) return;
        commit((dd) => {
          const x = dd.objects.find((q) => q.id === o.id);
          if (x) setFixtureKelvin(x, item, Number(ksel.value));
        });
      });
      colorCell.append(sw, ksel);
      const bri = h('input', 'fld-input elec-num');
      bri.type = 'number';
      bri.min = '0';
      bri.max = '200';
      bri.step = '5';
      bri.value = String(Math.round(st.brightness * 100));
      bri.setAttribute('aria-label', `${fixtureName(o)} brightness in percent`);
      bri.addEventListener('change', () => commit((dd) => setBright(dd, o.id, Number(bri.value) || 0)));
      const briCell = h('td', 'num');
      briCell.append(bri, h('span', 'muted', ' %'));
      const posCell = h('td', 'c');
      const pos = h('input');
      pos.type = 'checkbox';
      pos.checked = srcs.length > 0 && srcs.every((x) => x.showPosition);
      pos.indeterminate = !pos.checked && srcs.some((x) => x.showPosition);
      pos.setAttribute('aria-label', `${fixtureName(o)} show position`);
      pos.addEventListener('change', () =>
        commit((dd) => {
          const x = dd.objects.find((q) => q.id === o.id);
          if (!x) return;
          const list = fixtureSources(x, item);
          for (const src of list) src.showPosition = pos.checked;
          x.props = { ...(x.props ?? {}), lightSources: list };
          delete x.props.lumens;
          delete x.props.kelvin;
        }),
      );
      posCell.append(pos);
      const types = new Set(srcs.map((x) => (x.type === 'spot' ? 'Spot' : 'Point')));
      tr.append(
        onCell,
        h('td', 'name', fixtureName(o)),
        h('td', 'num', String(srcs.length)),
        h('td', undefined, roomName),
        h('td', undefined, store.level(o.levelId)?.name ?? ''),
        h('td', undefined, [...types].join(', ') || '—'),
        lumCell,
        colorCell,
        briCell,
        posCell,
      );
      table.append(tr);
    }
    wrap.append(table);
    frame.body.append(wrap);
    wrap.scrollTop = scrollTop;
    adjustBtn.disabled = !ui.selected || !store.object(ui.selected);
  };
  const unsubscribe = store.onChange(() => {
    if (!done) render();
  });
  render();
}

registerCommand({
  id: 'electrical.adjustLights',
  label: 'Adjust Lights…',
  menu: '3D/Lighting',
  order: 39,
  icon: '<svg viewBox="0 0 16 16"><path d="M5.5 1.8a3.4 3.4 0 0 0-2 6.1c.4.3.6.8.6 1.3v.6h2.8v-.6c0-.5.2-1 .6-1.3a3.4 3.4 0 0 0-2-6.1z" fill="#ffd34d" stroke="currentColor" stroke-width=".9"/><path d="M4.2 11.6h2.6M4.6 12.9h1.8" stroke="currentColor"/><path d="M10.5 3v10M13.5 3v10" stroke="currentColor"/><rect x="9.3" y="5" width="2.4" height="1.8" rx=".4" fill="currentColor"/><rect x="12.3" y="9" width="2.4" height="1.8" rx=".4" fill="currentColor"/></svg>',
  description: 'Adjust Lights: turn the plan\'s light fixtures on and off, change their intensity, colour and brightness, and manage Light Sets.',
  run: (app) => adjustLights(app),
});
