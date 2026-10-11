// Electrical menu commands: Auto Place Outlets and Auto Place Lights (for
// the selected rooms, else the whole current floor; one undo step each),
// switching all lights on or off, deleting the floor's wiring, and the
// Electrical Schedule.

import type { App } from '../../core/app';
import { pointInPolygon } from '../../core/geometry';
import { newId, type PlacedObject, type Room } from '../../core/model';
import { catalog, registerCommand, schedules } from '../../core/registry';
import {
  planCeilingLights,
  planExteriorOutlets,
  planRoomOutlets,
  planSwitches,
  planVanityLights,
  roomEdges,
  withoutExisting,
  type AutoSpot,
} from './autoplace';
import { chainOrder } from './circuits';
import { autoFixtures, autoOpenings, autoRoom, autoWalls, existingFaces, exteriorWallsOf } from './collect';
import { ID } from './ids';
import { allElecMeta, elecMeta } from './items';
import { freeObject, wallObject } from './tools';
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

export function autoPlaceOutlets(app: App): void {
  const { levelId, rooms, whole } = scope(app);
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
  const spots: AutoSpot[] = [];
  for (const room of rooms) {
    const ar = autoRoom(store, room);
    spots.push(...planRoomOutlets(ar, roomEdges(ar, walls, openings, fixtures), s));
  }
  const groundFloor = store.data.levels.find((l) => l.kind === 'floor');
  if (whole && groundFloor?.id === levelId) spots.push(...planExteriorOutlets(exteriorWallsOf(store, levelId, walls, openings), s));
  const fresh = withoutExisting(spots, existingFaces(store, levelId, OUTLET_IDS), 24);
  if (!fresh.length) {
    app.ui.toast(spots.length ? 'Those walls already have the outlets they need.' : 'No walls here need outlets (closets, porches and exterior rooms are skipped).');
    return;
  }
  const objs = toObjects(app, levelId, fresh);
  store.commit((d) => d.objects.push(...objs));
  const gfci = fresh.filter((x) => x.catalogId === ID.outletGfci || x.catalogId === ID.outletWp).length;
  app.ui.toast(`Placed ${objs.length} outlet${objs.length === 1 ? '' : 's'}${gfci ? ` (${gfci} GFCI)` : ''} on ${level?.name ?? 'this floor'}.`, 'success');
}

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
  let lights = 0;
  let switches = 0;
  for (const room of rooms) {
    const ar = autoRoom(store, room);
    if (ar.use === 'skip' || roomHasCeilingLight(app, room)) continue;
    const edges = roomEdges(ar, walls, openings, fixtures);
    const loads: PlacedObject[] = [];
    for (const c of planCeilingLights(ar)) {
      const o = freeObject(app, c.catalogId, levelId, c.at, 0, room);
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
  const ids = app.store
    .objectsOn(app.levelId)
    .filter((o) => !!catalog.get(o.catalogId)?.lights && (o.props?.on !== false) !== on)
    .map((o) => o.id);
  if (!ids.length) return;
  app.store.commit((d) => {
    for (const o of d.objects) if (ids.includes(o.id)) o.props = { ...(o.props ?? {}), on };
  });
  if (on && !app.view3d.interiorLights) app.runCommand('electrical.interiorLights');
}

registerCommand({
  id: 'electrical.autoOutlets',
  label: 'Auto Place Outlets',
  menu: 'Electrical',
  order: 50,
  separator: true,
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
