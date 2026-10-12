// Electrical: outlets, switches and light fixtures (library items with CAD
// plan symbols and 3D models), Chief's Electrical tools (110V / GFCI / 220V
// Outlet, Switch, Light, Electrical Connection; in plan and camera views),
// Auto Place Outlets (click in a room) and Auto Place Lights, wiring
// connections with automatic 3-way / 4-way switch labels, Electrical
// Defaults (Default Library Objects, heights) and Electrical Connection
// Defaults, the LIGHT DATA panel, Adjust Lights with Light Sets, the
// electrical Edit Toolbar buttons, interior lighting in 3D (Kelvin colour,
// lumens, capped light pool), the Electrical Schedule and the Electrical
// materials estimate.
//
// Data: devices are PlacedObjects (catalog ids in ids.ts); wall-mounted ones
// remember their wall (elecWall, wallattach.ts) so they move and are deleted
// with it. plan.wires holds the connections, plan.lightSets the Light Sets
// and settings.electrical the defaults (types.ts); a fixture's edited light
// sources are in its props (lightsources.ts).

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { MeshMeta } from '../../core/registry';
import { catalog, registerFeature, registerLayer, registerMigration, registerNormalizer, wallKindOf } from '../../core/registry';
import './electrical.css';
import './items';
import './lighting';
import './tools';
import './wiring';
import './commands';
import './schedule';
import './props';
import './defaults';
import './labelmask';
import './lightdata';
import './adjustlights';
import './edittools';
import { elecMeta } from './items';
import { lightingFrame } from './lighting';
import { wrapObjectEntity } from './props';
import { electricalSettings, type LightSet, type Wire } from './types';
import { lightState, setLightsOn } from './lightsources';
import { followWalls } from './wallattach';
import { loadsOf } from './wiring';

registerLayer({ id: 'electrical', name: 'Electrical', group: 'Electrical', order: 60, has3d: true });
registerLayer({ id: 'electrical-wiring', name: 'Electrical Connections', group: 'Electrical', order: 61 });
registerLayer({ id: 'light-sources', name: 'Light Sources', group: 'Electrical', order: 62, has3d: true });

/** The layer set for electrical plans: devices and wiring over the architecture, without furniture. */
export const ELECTRICAL_LAYER_SET = { id: 'electrical-plan', name: 'Electrical Plan' };

// ---------------------------------------------------------------------------
// Data defaults and consistency

registerMigration((d) => {
  const raw = Array.isArray(d.wires) ? (d.wires as Partial<Wire>[]) : [];
  d.wires = raw
    .filter((w) => w && typeof w === 'object' && w.from && w.to)
    .map((w) => {
      const out: Wire = { id: String(w.id ?? `wire${Math.random().toString(36).slice(2, 9)}`), levelId: String(w.levelId ?? ''), from: String(w.from), to: String(w.to) };
      if (Number.isFinite(Number(w.bow)) && w.bow !== undefined) out.bow = Math.max(-1, Math.min(1, Number(w.bow)));
      if (typeof w.label === 'string' && w.label) out.label = w.label;
      return out;
    });
  d.settings.electrical = { ...electricalSettings(d.settings) };
  const sets = Array.isArray(d.lightSets) ? (d.lightSets as Partial<LightSet>[]) : [];
  d.lightSets = sets
    .filter((x) => x && typeof x === 'object' && x.id)
    .map((x) => ({ id: String(x.id), name: String(x.name ?? 'Light Set'), on: { ...(x.on ?? {}) }, brightness: { ...(x.brightness ?? {}) } }));
  if (d.settings.electrical.lightSet && !d.lightSets.some((x) => x.id === d.settings.electrical?.lightSet)) d.settings.electrical.lightSet = null;
  if (!d.layerSets.some((s) => s.id === ELECTRICAL_LAYER_SET.id)) {
    d.layerSets.push({
      ...ELECTRICAL_LAYER_SET,
      overrides: { objects: false, electrical: true, 'electrical-wiring': true, rooms: true, 'room-labels': true },
    });
  }
});

// Wall-mounted devices hang on their walls (wallattach.ts); runs before the wiring clean-up below.
registerNormalizer((d) => {
  followWalls(d, {
    isWallDevice: (o) => elecMeta(o.catalogId)?.mount === 'wall',
    hosts: (w) => wallKindOf(w).snapsObjects !== false,
  });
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
    app.ui.toast('This switch is not wired to any lights yet: connect it with Build > Electrical > Electrical Connection.');
    return;
  }
  const anyOn = loads.some((id) => {
    const o = app.store.object(id);
    return !!o && lightState(app.store.data, o).on;
  });
  app.store.commit((d) => setLightsOn(d, loads, !anyOn));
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
