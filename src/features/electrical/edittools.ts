// Chief's Edit Toolbar buttons for electrical objects [M p.700, p.1209-1214]:
// Change to GFCI Outlet / Change to 110V Outlet, Turn Light(s) On / Off in
// 3D, Adjust Brightness, Create/Edit Light Set from Selection, Set as
// Default (the selected object becomes its tool's Default Library Object in
// Electrical Defaults; a connection's curvature becomes the Connection
// Defaults' ratio) and Reset Curvature for Electrical Connections. They also
// appear in the right-click menu.

import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { registerEditTool } from '../../core/edit-tools';
import { add, scale } from '../../core/geometry';
import { clone, type PlacedObject, type PlanData } from '../../core/model';
import { catalog, roomKind } from '../../core/registry';
import { newLightSet } from './adjustlights';
import { setElectricalDefault, slotFor, SLOT_LABELS } from './defaults';
import { ID } from './ids';
import { elecMeta } from './items';
import { lightState, setBrightness, setLightsOn } from './lightsources';
import { libraryItem } from './tools';
import { electricalSettings, type LightSet } from './types';
import { frontOf } from './wallattach';
import { wiresOf } from './wiring';

const objectsOf = (app: App, refs: EntityRef[]): PlacedObject[] =>
  refs
    .filter((r) => r.type === 'object')
    .map((r) => app.store.object(r.id))
    .filter((o): o is PlacedObject => !!o);

const isLight = (o: PlacedObject): boolean => !!catalog.get(o.catalogId)?.lights;
const isWallOutlet = (o: PlacedObject): boolean => elecMeta(o.catalogId)?.kind === 'outlet' && elecMeta(o.catalogId)?.mount === 'wall' && !elecMeta(o.catalogId)?.circuit;
const isGfci = (o: PlacedObject): boolean => o.catalogId === ID.outletGfci || o.catalogId === ID.outletWp || /gfci/.test(o.catalogId);

/** Swap a device for another library object, keeping its back on the wall and its height to centre. */
function swapDevice(o: PlacedObject, catalogId: string): void {
  const item = catalog.get(catalogId);
  if (!item || o.catalogId === catalogId) return;
  const f = frontOf(o);
  const back = add({ x: o.x, y: o.y }, scale(f, -o.depth / 2));
  const center = o.elevation + o.height / 2;
  const c = add(back, scale(f, item.depth / 2));
  o.catalogId = catalogId;
  o.x = Math.round(c.x * 1000) / 1000;
  o.y = Math.round(c.y * 1000) / 1000;
  o.width = item.width;
  o.depth = item.depth;
  o.height = item.height;
  o.elevation = Math.max(0, Math.round((center - item.height / 2) * 1000) / 1000);
  const keep = o.props?.autoType;
  o.props = item.defaultProps ? clone(item.defaultProps) : undefined;
  if (keep !== undefined) o.props = { ...(o.props ?? {}), autoType: keep };
}

function changeOutlets(app: App, refs: EntityRef[], toGfci: boolean): void {
  const s = electricalSettings(app.store.data.settings);
  const target = toGfci ? libraryItem(s, 'outletGfci', ID.outletGfci) : libraryItem(s, 'outlet110', ID.outletDuplex);
  const ids = new Set(objectsOf(app, refs).filter((o) => isWallOutlet(o) && isGfci(o) !== toGfci).map((o) => o.id));
  if (!ids.size) return;
  app.store.commit((d) => {
    for (const o of d.objects) if (ids.has(o.id)) swapDevice(o, target);
  });
}

const ICON = {
  gfci: '<svg viewBox="0 0 16 16"><circle cx="8" cy="6.5" r="3.6" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.9 4.6v3.8M9.1 4.6v3.8" stroke="currentColor"/><text x="8" y="15.4" text-anchor="middle" font-size="5" font-weight="700" font-family="system-ui, sans-serif" fill="currentColor">GFI</text></svg>',
  v110: '<svg viewBox="0 0 16 16"><circle cx="8" cy="6.5" r="3.6" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.9 4.6v3.8M9.1 4.6v3.8" stroke="currentColor"/><text x="8" y="15.4" text-anchor="middle" font-size="5" font-weight="700" font-family="system-ui, sans-serif" fill="currentColor">110</text></svg>',
  on: '<svg viewBox="0 0 16 16"><path d="M8 2.2a4 4 0 0 0-2.4 7.2c.5.4.8 1 .8 1.6v.7h3.2V11c0-.6.3-1.2.8-1.6A4 4 0 0 0 8 2.2z" fill="#ffd34d" stroke="currentColor"/><path d="M6.4 13.4h3.2M6.9 14.8h2.2" stroke="currentColor"/></svg>',
  off: '<svg viewBox="0 0 16 16"><path d="M8 2.2a4 4 0 0 0-2.4 7.2c.5.4.8 1 .8 1.6v.7h3.2V11c0-.6.3-1.2.8-1.6A4 4 0 0 0 8 2.2z" fill="none" stroke="currentColor"/><path d="M6.4 13.4h3.2M6.9 14.8h2.2M2.5 2.5l11 11" stroke="currentColor"/></svg>',
  bright: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="3" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M8 8V5a3 3 0 0 1 0 6z" fill="currentColor"/><path d="M8 1.5v1.8M8 12.7v1.8M1.5 8h1.8M12.7 8h1.8M3.4 3.4l1.3 1.3M11.3 11.3l1.3 1.3M12.6 3.4l-1.3 1.3M4.7 11.3l-1.3 1.3" stroke="currentColor"/></svg>',
  lightSet: '<svg viewBox="0 0 16 16"><rect x="1.5" y="3" width="13" height="10" rx="1" fill="none" stroke="currentColor"/><circle cx="5" cy="8" r="1.6" fill="#ffd34d" stroke="currentColor" stroke-width=".8"/><circle cx="11" cy="8" r="1.6" fill="none" stroke="currentColor" stroke-width=".8"/><path d="M8 5v6" stroke="currentColor" stroke-dasharray="1 1"/></svg>',
  setDefault: '<svg viewBox="0 0 16 16"><rect x="2" y="2" width="9" height="11" rx="1" fill="none" stroke="currentColor"/><path d="M4 5h5M4 7.5h5M4 10h3" stroke="currentColor"/><path d="M12 8.5l1.2 2.4 2.3.3-1.7 1.6.4 2.3-2.2-1.2-2.2 1.2.4-2.3-1.7-1.6 2.3-.3z" fill="#f5b800" stroke="currentColor" stroke-width=".6"/></svg>',
  resetCurve: '<svg viewBox="0 0 16 16"><circle cx="2.8" cy="12.5" r="1.6" fill="none" stroke="currentColor"/><circle cx="13.2" cy="12.5" r="1.6" fill="none" stroke="currentColor"/><path d="M4.4 12.5Q8 4 11.6 12.5" fill="none" stroke="currentColor" stroke-dasharray="1.6 1.2"/><path d="M6.5 3.2a3 3 0 1 1 0 4.2" fill="none" stroke="currentColor"/><path d="M6.4 1.4v2h2" fill="none" stroke="currentColor"/></svg>',
};

registerEditTool({
  id: 'electrical.toGfci',
  label: 'Change to GFCI Outlet',
  description: 'Change the selected 110V outlets to the GFCI Outlet set in Electrical Defaults.',
  icon: ICON.gfci,
  order: 240,
  types: ['object'],
  appliesTo: (app, refs) => objectsOf(app, refs).some((o) => isWallOutlet(o) && !isGfci(o)) && objectsOf(app, refs).every((o) => isWallOutlet(o)),
  run: (app, refs) => changeOutlets(app, refs, true),
});

registerEditTool({
  id: 'electrical.to110',
  label: 'Change to 110V Outlet',
  description: 'Change the selected GFCI outlets to the 110V Outlet set in Electrical Defaults.',
  icon: ICON.v110,
  order: 241,
  types: ['object'],
  appliesTo: (app, refs) => objectsOf(app, refs).some((o) => isWallOutlet(o) && isGfci(o)) && objectsOf(app, refs).every((o) => isWallOutlet(o)),
  run: (app, refs) => changeOutlets(app, refs, false),
});

const lightsIn = (app: App, refs: EntityRef[]): PlacedObject[] => objectsOf(app, refs).filter(isLight);

registerEditTool({
  id: 'electrical.lightsOn',
  label: 'Turn Light(s) On in 3D',
  description: 'Turn the selected light fixtures on in 3D views (in the Light Set in use).',
  icon: ICON.on,
  order: 250,
  types: ['object'],
  appliesTo: (app, refs) => {
    const l = lightsIn(app, refs);
    return l.length > 0 && l.some((o) => !lightState(app.store.data, o).on);
  },
  run: (app, refs) => {
    const ids = lightsIn(app, refs).map((o) => o.id);
    app.store.commit((d) => setLightsOn(d, ids, true));
    if (!app.view3d.interiorLights) app.runCommand('electrical.interiorLights');
  },
});

registerEditTool({
  id: 'electrical.lightsOff',
  label: 'Turn Light(s) Off in 3D',
  description: 'Turn the selected light fixtures off in 3D views (in the Light Set in use).',
  icon: ICON.off,
  order: 251,
  types: ['object'],
  appliesTo: (app, refs) => {
    const l = lightsIn(app, refs);
    return l.length > 0 && l.some((o) => lightState(app.store.data, o).on);
  },
  run: (app, refs) => {
    const ids = lightsIn(app, refs).map((o) => o.id);
    app.store.commit((d) => setLightsOn(d, ids, false));
  },
});

registerEditTool({
  id: 'electrical.adjustBrightness',
  label: 'Adjust Brightness',
  description: 'Dim or brighten the selected light fixtures in the Light Set in use, without changing their intensity.',
  icon: ICON.bright,
  order: 252,
  types: ['object'],
  appliesTo: (app, refs) => lightsIn(app, refs).length > 0,
  run: async (app, refs) => {
    const lights = lightsIn(app, refs);
    const first = lightState(app.store.data, lights[0]);
    let pct = Math.round(first.brightness * 100);
    let on = first.on;
    const res = await app.ui.dialog({
      title: 'Adjust Brightness',
      width: '380px',
      body: (el) => {
        const row = document.createElement('div');
        row.className = 'elec-brightness';
        const range = document.createElement('input');
        range.type = 'range';
        range.min = '0';
        range.max = '200';
        range.step = '5';
        range.value = String(pct);
        range.setAttribute('aria-label', 'Brightness');
        const num = document.createElement('input');
        num.type = 'number';
        num.className = 'fld-input elec-num';
        num.min = '0';
        num.max = '200';
        num.value = String(pct);
        num.setAttribute('aria-label', 'Brightness in percent');
        range.addEventListener('input', () => ((pct = Number(range.value)), (num.value = range.value)));
        num.addEventListener('change', () => ((pct = Math.max(0, Math.min(200, Number(num.value) || 0))), (range.value = String(pct))));
        const unit = document.createElement('span');
        unit.textContent = '%';
        row.append(range, num, unit);
        const lab = document.createElement('label');
        lab.className = 'elec-check';
        const cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.checked = on;
        cb.addEventListener('change', () => (on = cb.checked));
        lab.append(cb, document.createTextNode(` On (${lights.length} fixture${lights.length === 1 ? '' : 's'})`));
        el.append(row, lab);
      },
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (res !== 'ok') return;
    const ids = lights.map((o) => o.id);
    app.store.commit((d) => {
      setBrightness(d, ids, pct);
      setLightsOn(d, ids, on);
    });
  },
});

registerEditTool({
  id: 'electrical.lightSetFromSelection',
  label: 'Create/Edit Light Set from Selection',
  description: 'Make a new Light Set in which only the selected lights are on, or turn them on or off in an existing set.',
  icon: ICON.lightSet,
  order: 253,
  types: ['object'],
  appliesTo: (app, refs) => lightsIn(app, refs).length > 0,
  run: async (app, refs) => {
    const ids = lightsIn(app, refs).map((o) => o.id);
    const sets = app.store.data.lightSets ?? [];
    const st = { mode: 'new' as 'new' | 'existing', name: `Light Set ${sets.length + 1}`, set: sets[0]?.id ?? '', off: false };
    const res = await app.ui.dialog({
      title: 'Create/Edit Light Set from Selection',
      width: '420px',
      body: (el) => {
        const render = (): void => {
          el.replaceChildren();
          app.ui.renderFields(el, [
            {
              kind: 'select',
              label: 'Light Set',
              value: st.mode,
              options: [
                { value: 'new', label: 'New Light Set' },
                ...(sets.length ? [{ value: 'existing', label: 'Existing Light Set' }] : []),
              ],
              set: (v) => ((st.mode = v === 'existing' ? 'existing' : 'new'), render()),
            },
            st.mode === 'new'
              ? { kind: 'text', label: 'Name', value: st.name, set: (v) => (st.name = v) }
              : { kind: 'select', label: 'Set', value: st.set, options: sets.map((s) => ({ value: s.id, label: s.name })), set: (v) => (st.set = v) },
            ...(st.mode === 'existing' ? [{ kind: 'checkbox' as const, label: 'Turn Selected Lights Off', value: st.off, set: (v: boolean) => (st.off = v) }] : []),
          ]);
        };
        render();
      },
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (res !== 'ok') return;
    app.store.commit((d: PlanData) => {
      let set: LightSet | undefined;
      if (st.mode === 'new') {
        set = newLightSet(d, st.name.trim() || `Light Set ${(d.lightSets ?? []).length + 1}`, null);
        for (const id of ids) set.on[id] = true;
      } else {
        set = d.lightSets?.find((s) => s.id === st.set);
        if (!set) return;
        for (const id of ids) set.on = { ...set.on, [id]: !st.off };
      }
      // Use it in 3D views right away.
      d.settings.electrical = { ...electricalSettings(d.settings), lightSet: set.id };
    });
    app.ui.toast(`Light Set in use in 3D views: ${st.mode === 'new' ? st.name : sets.find((s) => s.id === st.set)?.name ?? ''} (3D > Lighting > Adjust Lights).`, 'success');
  },
});

/** Is a device outside the building (its front faces no room, or an exterior room)? */
function exteriorDevice(app: App, o: PlacedObject): boolean {
  const f = frontOf(o);
  const p = add({ x: o.x, y: o.y }, scale(f, o.depth / 2 + 6));
  const room = app.store.roomAt(o.levelId, elecMeta(o.catalogId)?.mount === 'wall' || catalog.get(o.catalogId)?.mount === 'wall' ? p : { x: o.x, y: o.y });
  const k = room ? roomKind(room) : null;
  return !room || k === 'exterior' || k === 'porch';
}

registerEditTool({
  id: 'electrical.setDefault',
  label: 'Set as Default',
  description: "Make the selected electrical object its tool's default (Electrical Defaults > Default Library Objects), or a connection's curvature the default ratio.",
  icon: ICON.setDefault,
  order: 260,
  multi: false,
  types: ['object', 'wire'],
  appliesTo: (app, refs) => {
    const r = refs[0];
    if (r.type === 'wire') return true;
    const o = app.store.object(r.id);
    return !!o && !!slotFor(app, o.catalogId, false);
  },
  run: (app, refs) => {
    const r = refs[0];
    if (r.type === 'wire') {
      const w = wiresOf(app.store.data).find((x) => x.id === r.id);
      if (!w) return;
      const bow = w.bow ?? electricalSettings(app.store.data.settings).curvature;
      setElectricalDefault(app, { curvature: Math.abs(bow) });
      app.ui.toast(`Electrical Connection Defaults: Curvature Ratio ${Math.abs(bow).toFixed(2)}.`, 'success');
      return;
    }
    const o = app.store.object(r.id);
    if (!o) return;
    const slot = slotFor(app, o.catalogId, exteriorDevice(app, o));
    if (!slot) return;
    const keep: Record<string, unknown> = {};
    for (const k of ['lumens', 'kelvin', 'autoType', 'lightSources', 'brightness']) if (o.props?.[k] !== undefined) keep[k] = clone(o.props[k]);
    const cur = electricalSettings(app.store.data.settings);
    setElectricalDefault(app, { library: { ...cur.library, [slot]: o.catalogId }, libraryProps: { ...cur.libraryProps, [slot]: keep } });
    const label = SLOT_LABELS.find(([k]) => k === slot)?.[1] ?? slot;
    app.ui.toast(`${label} default: ${catalog.get(o.catalogId)?.name ?? o.catalogId}.`, 'success');
  },
});

registerEditTool({
  id: 'electrical.resetCurvature',
  label: 'Reset Curvature',
  description: 'Restore the selected Electrical Connections to the Curvature Ratio set in Electrical Connection Defaults.',
  icon: ICON.resetCurve,
  order: 245,
  types: ['wire'],
  enabled: (app, refs) => refs.some((r) => wiresOf(app.store.data).find((w) => w.id === r.id)?.bow !== undefined),
  run: (app, refs) => {
    const ids = new Set(refs.map((r) => r.id));
    app.store.commit((d) => {
      for (const w of d.wires ?? []) if (ids.has(w.id)) delete w.bow;
    });
  },
});
