// Electrical: outlets, switches and light fixtures (library items with CAD
// plan symbols and 3D models), the Outlet (E) / Switch / Light / Wire tools,
// Auto Place Outlets and Auto Place Lights, wiring connections with
// automatic 3-way / 4-way switch labels, interior lighting in 3D (Kelvin
// colour, lumens, capped light pool), the Electrical Schedule and the
// Electrical materials estimate.
//
// Data: devices are PlacedObjects (catalog ids in ids.ts); plan.wires holds
// the connections and settings.electrical the tool defaults (types.ts).

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { MeshMeta } from '../../core/registry';
import { catalog, registerDefaultsSection, registerFeature, registerLayer, registerMigration, registerNormalizer } from '../../core/registry';
import './electrical.css';
import './items';
import './lighting';
import './tools';
import './wiring';
import './commands';
import './schedule';
import './props';
import { elecMeta } from './items';
import { lightingFrame } from './lighting';
import { wrapObjectEntity } from './props';
import { ELECTRICAL_DEFAULTS, electricalSettings, type ElectricalSettings, type Wire } from './types';
import { loadsOf } from './wiring';

registerLayer({ id: 'electrical', name: 'Electrical', group: 'Electrical', order: 60, has3d: true });
registerLayer({ id: 'electrical-wiring', name: 'Electrical Connections', group: 'Electrical', order: 61 });

/** The layer set for electrical plans: devices and wiring over the architecture, without furniture. */
export const ELECTRICAL_LAYER_SET = { id: 'electrical-plan', name: 'Electrical Plan' };

// ---------------------------------------------------------------------------
// Data defaults and consistency

registerMigration((d) => {
  const raw = Array.isArray(d.wires) ? (d.wires as Partial<Wire>[]) : [];
  d.wires = raw
    .filter((w) => w && typeof w === 'object' && w.from && w.to)
    .map((w) => ({ id: String(w.id ?? `wire${Math.random().toString(36).slice(2, 9)}`), levelId: String(w.levelId ?? ''), from: String(w.from), to: String(w.to) }));
  d.settings.electrical = { ...electricalSettings(d.settings) };
  if (!d.layerSets.some((s) => s.id === ELECTRICAL_LAYER_SET.id)) {
    d.layerSets.push({
      ...ELECTRICAL_LAYER_SET,
      overrides: { objects: false, electrical: true, 'electrical-wiring': true, rooms: true, 'room-labels': true },
    });
  }
});

registerNormalizer((d) => {
  if (!d.wires?.length) return;
  const objs = new Map(d.objects.map((o) => [o.id, o]));
  const seen = new Set<string>();
  d.wires = d.wires.filter((w) => {
    const a = objs.get(w.from);
    const b = objs.get(w.to);
    if (!a || !b || w.from === w.to || a.levelId !== b.levelId) return false;
    const key = w.from < w.to ? `${w.from}|${w.to}` : `${w.to}|${w.from}`;
    if (seen.has(key)) return false;
    seen.add(key);
    if (w.levelId !== a.levelId) w.levelId = a.levelId;
    return true;
  });
});

// ---------------------------------------------------------------------------
// Default Settings > Electrical

function setDefault(app: App, patch: Partial<ElectricalSettings>): void {
  app.store.commit((d) => {
    d.settings.electrical = { ...electricalSettings(d.settings), ...patch };
  });
}

registerDefaultsSection({
  id: 'electrical',
  title: 'Electrical',
  order: 60,
  fields: (app) => {
    const s = electricalSettings(app.store.data.settings);
    return [
      { kind: 'length', label: 'Outlet height (to centre)', value: s.outletHeight, min: 2, set: (v) => setDefault(app, { outletHeight: v }) },
      { kind: 'length', label: 'Outlets above counters', value: s.counterHeight, min: 2, set: (v) => setDefault(app, { counterHeight: v }) },
      { kind: 'length', label: 'Garage outlets', value: s.garageHeight, min: 2, set: (v) => setDefault(app, { garageHeight: v }) },
      { kind: 'length', label: 'Switch height (to centre)', value: s.switchHeight, min: 2, set: (v) => setDefault(app, { switchHeight: v }) },
      { kind: 'checkbox', label: 'Auto Place Lights adds switches and wiring', value: s.autoSwitches, set: (v) => setDefault(app, { autoSwitches: v }) },
      {
        kind: 'button',
        label: 'Reset electrical defaults',
        run: () => setDefault(app, { ...ELECTRICAL_DEFAULTS }),
      },
    ];
  },
});

// ---------------------------------------------------------------------------
// Walk-through: click a switch to toggle the lights it controls

function shown(o: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
  return true;
}

function switchAtPointer(app: App, e: PointerEvent): string | null {
  const v = app.view3d;
  const el = v.renderer.domElement;
  const rect = el.getBoundingClientRect();
  const ndc = v.look.isLocked
    ? new THREE.Vector2(0, 0)
    : new THREE.Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
  const ray = new THREE.Raycaster();
  ray.setFromCamera(ndc, v.camera);
  ray.far = 150;
  const hit = ray.intersectObject(v.root, true).find((h) => (h.object as THREE.Mesh).isMesh && shown(h.object));
  const ref = (hit?.object.userData as MeshMeta | undefined)?.ref;
  if (ref?.type !== 'object') return null;
  const o = app.store.object(ref.id);
  return o && elecMeta(o.catalogId)?.kind === 'switch' ? o.id : null;
}

function toggleSwitch(app: App, switchId: string): void {
  const loads = [...loadsOf(app, switchId)].filter((id) => {
    const o = app.store.object(id);
    return !!o && !!catalog.get(o.catalogId)?.lights;
  });
  if (!loads.length) {
    app.ui.toast('This switch is not wired to any lights yet: connect it with Electrical > Wire.');
    return;
  }
  const anyOn = loads.some((id) => app.store.object(id)?.props?.on !== false);
  app.store.commit((d) => {
    for (const o of d.objects) if (loads.includes(o.id)) o.props = { ...(o.props ?? {}), on: !anyOn };
  });
  app.ui.toast(anyOn ? 'Lights off' : 'Lights on');
}

function walkSwitches(app: App): void {
  const el = app.view3d.renderer.domElement;
  let down: { x: number; y: number } | null = null;
  el.addEventListener('pointerdown', (e) => {
    down = app.view3d.mode === 'walk' && e.button === 0 ? { x: e.clientX, y: e.clientY } : null;
  });
  el.addEventListener('pointerup', (e) => {
    const start = down;
    down = null;
    if (!start || app.view3d.mode !== 'walk' || e.button !== 0) return;
    if (Math.hypot(e.clientX - start.x, e.clientY - start.y) > 4) return;
    const id = switchAtPointer(app, e);
    if (id) toggleSwitch(app, id);
  });
}

registerFeature({
  id: 'electrical',
  init(app) {
    wrapObjectEntity();
    app.view3d.frameHooks.push(() => lightingFrame(app));
    walkSwitches(app);
  },
});
