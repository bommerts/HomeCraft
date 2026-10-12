// Electrical menu commands: Auto Place Outlets (Chief's click-in-a-room
// tool [M p.695], plus "on This Floor" for the selected rooms or the whole
// floor), Auto Place Lights, switching all lights on or off, deleting the
// floor's wiring, and the Electrical Schedule. Each placement is one undo step.

import type { App } from '../../core/app';
import { dist, pointInPolygon, type Vec2 } from '../../core/geometry';
import type { Prim, TextPrim } from '../../core/drawing';
import { newId, type PlacedObject, type Room } from '../../core/model';
import { catalog, registerCommand, registerTool, roomKind, schedules } from '../../core/registry';
import {
  clearOfLabel,
  planCeilingLights,
  planExteriorOutlets,
  planRoomOutlets,
  planSinkLights,
  planSwitches,
  planVanityLights,
  roomEdges,
  withoutExisting,
  type AutoSpot,
  type PlanBox,
} from './autoplace';
import { chainOrder } from './circuits';
import { autoFixtures, autoOpenings, autoRoom, autoWalls, existingFaces, exteriorWallsOf } from './collect';
import { ID } from './ids';
import { allElecMeta, elecMeta } from './items';
import { textBox } from './labelmask';
import { lightState, setLightsOn } from './lightsources';
import { applyLibraryProps, freeObject, libraryItem, wallObject } from './tools';
import { electricalSettings } from './types';
import { anchorOf, wiresOf } from './wiring';

/** Selected rooms (all on one level), else every room on the current level. */
function scope(app: App): { levelId: string; rooms: Room[]; whole: boolean } {
  const picked = app.selection
    .filter((r) => r.type === 'room')
    .map((r) => app.store.room(r.id))
    .filter((r): r is Room => !!r);
  if (picked.length) {
    const levelId = picked[0].levelId;
    return { levelId, rooms: picked.filter((r) => r.levelId === levelId), whole: false };
  }
  return { levelId: app.levelId, rooms: app.store.rooms(app.levelId), whole: true };
}

const OUTLET_IDS = new Set(allElecMeta().filter((m) => m.kind === 'outlet').map((m) => m.id));

function toObjects(app: App, levelId: string, spots: AutoSpot[]): PlacedObject[] {
  const out: PlacedObject[] = [];
  for (const s of spots) {
    const o = wallObject(app, s.catalogId, levelId, s.at, s.inward, s.center);
    if (o) out.push({ ...o, id: newId('obj') });
  }
  return out;
}

/** Ceiling-mounted light fixtures on a level, as plan points. */
function ceilingLights(app: App, levelId: string): Vec2[] {
  return app.store
    .objectsOn(levelId)
    .filter((o) => {
      const item = catalog.get(o.catalogId);
      return !!item?.lights && item.mount === 'ceiling';
    })
    .map((o) => ({ x: o.x, y: o.y }));
}

/**
 * Place outlets around rooms (and the sink lights), one undo step. `exterior`
 * adds the weatherproof outlets outside the ground floor. Returns how many
 * objects were placed.
 */
export function autoPlaceOutletsIn(app: App, levelId: string, rooms: Room[], exterior: boolean): number {
  const store = app.store;
  const level = store.level(levelId);
  const s = electricalSettings(store.data.settings);
  const walls = autoWalls(store, levelId);
  const openings = autoOpenings(store, levelId);
  const fixtures = autoFixtures(store, levelId);
  const spots: AutoSpot[] = [];
  const lights: PlacedObject[] = [];
  const lit = ceilingLights(app, levelId);
  const sinkLight = libraryItem(s, 'lightSink', ID.recessed4);
  for (const room of rooms) {
    const ar = autoRoom(store, room);
    const edges = roomEdges(ar, walls, openings, fixtures);
    spots.push(...planRoomOutlets(ar, edges, s));
    for (const c of planSinkLights(ar, edges, sinkLight)) {
      if (lit.some((p) => dist(p, c.at) < 18)) continue;
      const o = freeObject(app, c.catalogId, levelId, c.at, 0, room);
      if (!o) continue;
      const placed: PlacedObject = { ...o, id: newId('obj') };
      applyLibraryProps(app, placed, 'lightSink');
      lights.push(placed);
      lit.push(c.at);
    }
  }
  const groundFloor = store.data.levels.find((l) => l.kind === 'floor');
  if (exterior && groundFloor?.id === levelId) spots.push(...planExteriorOutlets(exteriorWallsOf(store, levelId, walls, openings), s));
  const fresh = withoutExisting(spots, existingFaces(store, levelId, OUTLET_IDS), 24);
  const objs = toObjects(app, levelId, fresh);
  if (!objs.length && !lights.length) {
    app.ui.toast(spots.length ? 'Those walls already have the outlets they need.' : 'No walls here need outlets (closets, porches and exterior rooms are skipped).');
    return 0;
  }
  store.commit((d) => d.objects.push(...objs, ...lights));
  const gfci = fresh.filter((x) => x.catalogId === ID.outletGfci || x.catalogId === ID.outletWp).length;
  const where = rooms.length === 1 && !exterior ? (rooms[0].tag?.name ?? 'the room') : (level?.name ?? 'this floor');
  const parts = [`${objs.length} outlet${objs.length === 1 ? '' : 's'}${gfci ? ` (${gfci} GFCI)` : ''}`];
  if (lights.length) parts.push(`${lights.length} sink light${lights.length === 1 ? '' : 's'}`);
  app.ui.toast(`Placed ${parts.join(' and ')} in ${where}.`, 'success');
  return objs.length + lights.length;
}

/** Auto Place Outlets on This Floor: the selected rooms, else every room of the floor and the outside walls. */
export function autoPlaceOutlets(app: App): void {
  const { levelId, rooms, whole } = scope(app);
  if (!rooms.length) {
    app.ui.toast('There are no rooms on this floor yet: draw walls that enclose rooms first.');
    return;
  }
  autoPlaceOutletsIn(app, levelId, rooms, whole);
}

// Chief: select Auto Place Outlets, then click in a room.
const autoTool = { hover: null as Room | null };

registerTool({
  id: 'electrical.autoOutlets',
  label: 'Auto Place Outlets',
  description: "Auto Place Outlets: click in a room to place outlets around it (no point of wall more than 6' from one), outlets behind large appliances and a light above each sink.",
  order: 50,
  cursor: 'crosshair',
  icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="1.5" width="13" height="13" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="4.5" cy="4.5" r="1.5" fill="none" stroke="currentColor"/><circle cx="11.5" cy="4.5" r="1.5" fill="none" stroke="currentColor"/><circle cx="4.5" cy="11.5" r="1.5" fill="none" stroke="currentColor"/><circle cx="11.5" cy="11.5" r="1.5" fill="none" stroke="currentColor"/></svg>',
  hint: () => 'Click in a room to place outlets around it, outlets behind large appliances and a light above each sink. Build > Electrical > Auto Place Outlets on This Floor does every room at once.',
  deactivate() {
    autoTool.hover = null;
  },
  pointerMove(app, e) {
    autoTool.hover = app.store.roomAt(app.levelId, e.p) ?? null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      app.setTool('select');
      return;
    }
    const room = app.store.roomAt(app.levelId, e.p);
    if (!room) {
      app.ui.toast('Click inside a room. Outside, place weatherproof outlets with the Outlet tool.');
      return;
    }
    const k = roomKind(room);
    if (k === 'exterior' || k === 'open-below') {
      app.ui.toast('Auto Place Outlets does not work in exterior rooms: place them with the Outlet tool.');
      return;
    }
    autoPlaceOutletsIn(app, room.levelId, [room], false);
  },
  overlay(_app, d) {
    const r = autoTool.hover;
    if (!r) return;
    d.polygon(r.inner, { fill: 'rgba(47,125,225,0.10)', stroke: { color: '#2f7de1', width: 1.5, dash: [6, 4] } });
  },
});

/** Ceiling lights already in a room. */
function roomHasCeilingLight(app: App, room: Room): boolean {
  return app.store.objectsOn(room.levelId).some((o) => {
    const item = catalog.get(o.catalogId);
    return !!item?.lights && item.mount === 'ceiling' && pointInPolygon({ x: o.x, y: o.y }, room.inner);
  });
}

function roomHasSwitch(app: App, room: Room): boolean {
  return app.store.objectsOn(room.levelId).some((o) => elecMeta(o.catalogId)?.kind === 'switch' && pointInPolygon({ x: o.x, y: o.y }, room.inner));
}

/** Each room's label block (name, size, area) as drawn on the plan. */
function roomLabelBoxes(app: App, levelId: string, rooms: Room[]): Map<string, PlanBox> {
  const out = new Map<string, PlanBox>();
  let prims: Prim[] = [];
  try {
    prims = app.editor.buildDisplayList(levelId);
  } catch {
    return out;
  }
  const texts = prims.filter((p): p is TextPrim => p.k === 'text' && (p.layer === 'room-labels' || p.layer === 'room-dims') && !p.ref);
  for (const r of rooms) {
    for (const t of texts) {
      if (!pointInPolygon(t.at, r.inner)) continue;
      const b = textBox(t);
      const cur = out.get(r.id);
      out.set(r.id, cur ? { minX: Math.min(cur.minX, b.minX), minY: Math.min(cur.minY, b.minY), maxX: Math.max(cur.maxX, b.maxX), maxY: Math.max(cur.maxY, b.maxY) } : b);
    }
  }
  return out;
}

export function autoPlaceLights(app: App): void {
  const { levelId, rooms } = scope(app);
  const store = app.store;
  const level = store.level(levelId);
  if (!rooms.length) {
    app.ui.toast('There are no rooms on this floor yet: draw walls that enclose rooms first.');
    return;
  }
  const s = electricalSettings(store.data.settings);
  const walls = autoWalls(store, levelId);
  const openings = autoOpenings(store, levelId);
  const fixtures = autoFixtures(store, levelId);
  const objects: PlacedObject[] = [];
  const wires: { id: string; levelId: string; from: string; to: string }[] = [];
  const labels = roomLabelBoxes(app, levelId, rooms);
  let lights = 0;
  let switches = 0;
  for (const room of rooms) {
    const ar = autoRoom(store, room);
    if (ar.use === 'skip' || roomHasCeilingLight(app, room)) continue;
    const edges = roomEdges(ar, walls, openings, fixtures);
    const loads: PlacedObject[] = [];
    const spots = planCeilingLights(ar);
    for (const c of spots) {
      let at = c.at;
      // A single small fixture moves just off the room's label (a fan stays centred: the label is masked over it).
      const item = catalog.get(c.catalogId);
      if (spots.length === 1 && item && Math.max(item.width, item.depth) < 24) at = clearOfLabel(at, Math.max(item.width, item.depth) / 2 + 4, labels.get(room.id) ?? null, room.inner);
      const o = freeObject(app, c.catalogId, levelId, at, 0, room);
      if (o) loads.push({ ...o, id: newId('obj') });
    }
    loads.push(...toObjects(app, levelId, planVanityLights(ar, edges)));
    if (!loads.length) continue;
    objects.push(...loads);
    lights += loads.length;
    if (!s.autoSwitches || roomHasSwitch(app, room)) continue;
    const sws = toObjects(app, levelId, planSwitches(ar, edges, walls, s));
    if (!sws.length) continue;
    objects.push(...sws);
    switches += sws.length;
    // The first switch daisy-chains through the room's lights; others (more doors) join at the nearest light: 3-way.
    const order = chainOrder(anchorOf(sws[0]), loads.map((o) => ({ o, at: anchorOf(o) })));
    let prev = sws[0].id;
    for (const { o } of order) {
      wires.push({ id: newId('wire'), levelId, from: prev, to: o.id });
      prev = o.id;
    }
    for (const sw of sws.slice(1)) {
      const near = chainOrder(anchorOf(sw), order)[0];
      if (near) wires.push({ id: newId('wire'), levelId, from: sw.id, to: near.o.id });
    }
  }
  if (!objects.length) {
    app.ui.toast('Every room here already has a ceiling light.');
    return;
  }
  store.commit((d) => {
    d.objects.push(...objects);
    d.wires ??= [];
    d.wires.push(...wires);
  });
  app.ui.toast(`Placed ${lights} light${lights === 1 ? '' : 's'}${switches ? ` and ${switches} switch${switches === 1 ? '' : 'es'}` : ''} on ${level?.name ?? 'this floor'}.`, 'success');
}

function setAllLights(app: App, on: boolean): void {
  // In the Light Set in use (or each fixture's own On in the Default Set).
  const ids = app.store
    .objectsOn(app.levelId)
    .filter((o) => !!catalog.get(o.catalogId)?.lights && lightState(app.store.data, o).on !== on)
    .map((o) => o.id);
  if (!ids.length) return;
  app.store.commit((d) => setLightsOn(d, ids, on));
  if (on && !app.view3d.interiorLights) app.runCommand('electrical.interiorLights');
}

registerCommand({
  id: 'electrical.autoOutlets',
  label: 'Auto Place Outlets',
  menu: 'Electrical',
  order: 50,
  separator: true,
  description: 'Auto Place Outlets: click in a room to place outlets around it.',
  checked: (app) => app.tool === 'electrical.autoOutlets',
  run: (app) => app.setTool('electrical.autoOutlets'),
});

registerCommand({
  id: 'electrical.autoOutletsFloor',
  label: 'Auto Place Outlets on This Floor',
  menu: 'Electrical',
  order: 50.5,
  icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="1.5" width="13" height="13" rx="1" fill="none" stroke="currentColor"/><path d="M8 1.5v13M1.5 8h13" stroke="currentColor" stroke-width=".7"/><circle cx="4.7" cy="4.7" r="1.3" fill="currentColor"/><circle cx="11.3" cy="4.7" r="1.3" fill="currentColor"/><circle cx="4.7" cy="11.3" r="1.3" fill="currentColor"/><circle cx="11.3" cy="11.3" r="1.3" fill="currentColor"/></svg>',
  description: 'Place outlets in the selected rooms, else in every room of the current floor (and weatherproof outlets outside).',
  run: (app) => autoPlaceOutlets(app),
});

registerCommand({
  id: 'electrical.autoLights',
  label: 'Auto Place Lights',
  menu: 'Electrical',
  order: 51,
  run: (app) => autoPlaceLights(app),
});

registerCommand({
  id: 'electrical.lightsOn',
  label: 'Turn On All Lights on This Floor',
  menu: 'Electrical',
  order: 60,
  separator: true,
  run: (app) => setAllLights(app, true),
});

registerCommand({
  id: 'electrical.lightsOff',
  label: 'Turn Off All Lights on This Floor',
  menu: 'Electrical',
  order: 61,
  run: (app) => setAllLights(app, false),
});

registerCommand({
  id: 'electrical.deleteWiring',
  label: 'Delete Wiring on This Floor',
  menu: 'Electrical',
  order: 70,
  enabled: (app) => wiresOf(app.store.data).some((w) => w.levelId === app.levelId),
  run: async (app) => {
    const n = wiresOf(app.store.data).filter((w) => w.levelId === app.levelId).length;
    if (!(await app.ui.confirm(`Delete all ${n} electrical connection${n === 1 ? '' : 's'} on ${app.level().name}?`, 'Delete wiring'))) return;
    app.store.commit((d) => {
      if (d.wires) d.wires = d.wires.filter((w) => w.levelId !== app.levelId);
    });
  },
});

registerCommand({
  id: 'electrical.schedule',
  label: 'Electrical Schedule…',
  menu: 'Electrical',
  order: 80,
  separator: true,
  run: (app) => showSchedule(app),
});

function showSchedule(app: App): void {
  const sched = schedules.get('electrical-schedule');
  if (!sched) return;
  const rows = sched.rows(app);
  void app.ui.dialog({
    title: sched.title,
    width: '720px',
    body: (el) => {
      if (!rows.length) {
        const p = document.createElement('p');
        p.className = 'muted';
        p.textContent = 'There are no electrical devices or light fixtures in this plan yet.';
        el.append(p);
        return;
      }
      const wrap = document.createElement('div');
      wrap.className = 'elec-schedule';
      const table = document.createElement('table');
      const head = document.createElement('tr');
      for (const c of sched.columns) {
        const th = document.createElement('th');
        th.textContent = c.label;
        th.style.textAlign = c.align ?? 'left';
        head.append(th);
      }
      table.append(head);
      for (const r of rows) {
        const tr = document.createElement('tr');
        for (const c of sched.columns) {
          const td = document.createElement('td');
          const v = r[c.key];
          td.textContent = v === undefined || v === 0 ? (c.key === 'description' || c.key === 'symbol' ? '' : '—') : String(v);
          td.style.textAlign = c.align ?? 'left';
          if (c.key === 'symbol') td.className = 'sym';
          tr.append(td);
        }
        table.append(tr);
      }
      wrap.append(table);
      el.append(wrap);
    },
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}
