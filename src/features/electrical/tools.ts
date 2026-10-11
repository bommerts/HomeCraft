// The Outlet (E), Switch and Light tools. Like Chief Architect's electrical
// tools they choose what to place from where you click:
//   Outlet - on a wall: a duplex at outlet height; over a base cabinet a
//            GFCI at counter height; in baths, laundries and garages a GFCI;
//            on the outside of the building a weatherproof GFCI; away from
//            walls inside a room: a floor outlet.
//   Switch - on a wall at switch height.
//   Light  - near a wall: a wall sconce (an exterior lantern outside);
//            elsewhere in a room: the chosen ceiling fixture hanging from the
//            room's ceiling; outside the building: a path light.
// The tool panel lets you pick a specific type instead of "Automatic".

import type { App } from '../../core/app';
import { drawObjectSymbol } from '../../core/catalog';
import { DrawingBuilder, frame } from '../../core/drawing';
import { add, closestOnSegment, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlacedObject, type Room, type Wall } from '../../core/model';
import { catalog, registerTool, registerToolGroup, roomKind, wallKindOf, type Field, type PropSection, type ToolPointer } from '../../core/registry';
import { formatLength } from '../../core/units';
import { autoRoom, ceilingOf, classifyFixture } from './collect';
import { ID } from './ids';
import { elecMeta } from './items';
import { electricalSettings } from './types';

registerToolGroup({ id: 'electrical', label: 'Electrical', order: 60 });

// ---------------------------------------------------------------------------
// Wall mounting

export interface Mount {
  wall: Wall;
  /** Unit vector along the wall (a -> b). */
  u: Vec2;
  /** Unit normal pointing out of the wall face toward the cursor. */
  n: Vec2;
  /** Distance along the wall from its end a. */
  s: number;
  /** Point on the wall face. */
  face: Vec2;
  faceDist: number;
  room: Room | undefined;
  /** Outside the building, or in an exterior/porch room. */
  exterior: boolean;
}

/** The wall face nearest p (within maxFace of the face) where wall devices can go. */
export function wallMount(app: App, levelId: string, p: Vec2, maxFace: number): Mount | null {
  let best: Mount | null = null;
  for (const w of app.store.wallsOn(levelId)) {
    if (wallKindOf(w).snapsObjects === false) continue;
    const c = closestOnSegment(p, w.a, w.b);
    if (c.t <= 0 || c.t >= 1) continue;
    const u = norm(sub(w.b, w.a));
    const nn = perp(u);
    const off = dot(sub(p, c.point), nn);
    const n = off >= 0 ? nn : scale(nn, -1);
    const faceDist = Math.abs(off) - w.thickness / 2;
    if (faceDist > maxFace || (best && faceDist >= best.faceDist)) continue;
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
    const s = Math.max(1, Math.min(L - 1, Math.round(c.t * L)));
    const onWall = add(w.a, scale(u, s));
    const face = add(onWall, scale(n, w.thickness / 2));
    const room = app.store.roomAt(levelId, add(face, scale(n, 6)));
    const kind = room ? roomKind(room) : null;
    best = { wall: w, u, n, s, face, faceDist, room, exterior: !room || kind === 'exterior' || kind === 'porch' };
  }
  return best;
}

/** Is a device of `width` with its centre at `center` blocked by a door or window in the wall? */
export function openingConflict(app: App, m: Mount, width: number, center: number, height: number): string | null {
  for (const o of app.store.data.openings) {
    if (o.wallId !== m.wall.id) continue;
    if (Math.abs(m.s - o.offset) >= o.width / 2 + width / 2 + 1) continue;
    if (o.kind !== 'window') return 'That spot is in a doorway.';
    const lo = center - height / 2;
    const hi = center + height / 2;
    if (hi > o.sill - 0.5 && lo < o.sill + o.height + 0.5) return 'That spot is in a window.';
  }
  return null;
}

/** Is the face point backed by a base cabinet or vanity (a countertop above it)? */
export function behindCounter(app: App, m: Mount): boolean {
  for (const o of app.store.objectsOn(m.wall.levelId)) {
    const k = classifyFixture(o);
    if (k !== 'base' && k !== 'sink') continue;
    const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
    const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
    if (Math.abs(dot(ux, m.u)) < 0.95 || dot(uy, m.n) < 0.9) continue;
    const back = sub({ x: o.x, y: o.y }, scale(uy, o.depth / 2));
    if (Math.abs(dot(sub(back, m.face), m.n)) > 4) continue;
    if (Math.abs(dot(sub(m.face, back), ux)) <= o.width / 2 + 0.5) return true;
  }
  return false;
}

/** A device object against a wall face with its centre at `center` above the floor. */
export function wallObject(_app: App, catalogId: string, levelId: string, face: Vec2, n: Vec2, center: number): PlacedObject | null {
  const item = catalog.get(catalogId);
  if (!item) return null;
  const o: PlacedObject = {
    id: 'preview',
    levelId,
    catalogId,
    x: Math.round((face.x + (n.x * item.depth) / 2) * 1000) / 1000,
    y: Math.round((face.y + (n.y * item.depth) / 2) * 1000) / 1000,
    rotation: Math.atan2(-n.x, n.y),
    width: item.width,
    depth: item.depth,
    height: item.height,
    elevation: Math.max(0, Math.round((center - item.height / 2) * 1000) / 1000),
  };
  if (item.defaultProps) o.props = clone(item.defaultProps);
  return o;
}

/** A ceiling or floor object centred at p. */
export function freeObject(app: App, catalogId: string, levelId: string, p: Vec2, rotation: number, room: Room | undefined): PlacedObject | null {
  const item = catalog.get(catalogId);
  if (!item) return null;
  const ceiling = room ? ceilingOf(app.store, room) : app.store.level(levelId)?.height ?? 96;
  const o: PlacedObject = {
    id: 'preview',
    levelId,
    catalogId,
    x: p.x,
    y: p.y,
    rotation,
    width: item.width,
    depth: item.depth,
    height: item.height,
    elevation: item.mount === 'ceiling' ? Math.max(0, ceiling - item.height) : item.elevation ?? 0,
  };
  if (item.defaultProps) o.props = clone(item.defaultProps);
  return o;
}

// ---------------------------------------------------------------------------
// Shared tool machinery

interface Placement {
  o: PlacedObject | null;
  /** Why it can't go here (shown red, click explains). */
  why?: string;
}

interface ToolState {
  preview: Placement | null;
  rotation: number;
}

const WET = new Set(['bath', 'laundry', 'garage', 'utility']);

function snapFree(e: ToolPointer): Vec2 {
  return e.snap({ joints: false, walls: false }).point;
}

function deviceTool(opts: {
  id: string;
  label: string;
  key?: string;
  order: number;
  icon: string;
  hint: string;
  resolve: (app: App, e: ToolPointer, st: ToolState) => Placement;
  props: (app: App) => PropSection[];
}): void {
  const st: ToolState = { preview: null, rotation: 0 };
  registerTool({
    id: opts.id,
    label: opts.label,
    group: 'electrical',
    menu: 'Electrical',
    key: opts.key,
    order: opts.order,
    icon: opts.icon,
    cursor: 'crosshair',
    hint: () => opts.hint,
    deactivate() {
      st.preview = null;
    },
    pointerMove(app, e) {
      st.preview = opts.resolve(app, e, st);
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        app.setTool('select');
        return;
      }
      const r = opts.resolve(app, e, st);
      st.preview = r;
      if (!r.o) {
        app.ui.toast(r.why ?? 'Click near a wall or inside a room.');
        return;
      }
      if (r.why) {
        app.ui.toast(r.why);
        return;
      }
      const o: PlacedObject = { ...r.o, id: newId('obj') };
      app.store.commit((d) => d.objects.push(o));
    },
    keyDown(app, e) {
      if ((e.key === 'r' || e.key === 'R') && !e.ctrlKey && !e.metaKey) {
        st.rotation = (st.rotation + (e.shiftKey ? -1 : 1) * (Math.PI / 2)) % (Math.PI * 2);
        app.editor.requestDraw();
        return true;
      }
      return false;
    },
    overlay(_app, d) {
      const pv = st.preview;
      if (!pv?.o) return;
      const item = catalog.get(pv.o.catalogId);
      const sub2 = new DrawingBuilder('overlay');
      try {
        drawObjectSymbol(sub2, pv.o, item);
      } catch {
        drawObjectSymbol(sub2, pv.o, undefined);
      }
      const ok = !pv.why;
      for (const p of sub2.prims) {
        p.layer = 'overlay';
        if (!ok && 'stroke' in p && p.stroke) p.stroke = { ...p.stroke, color: '#c2412d' };
        d.add(p);
      }
      const L = frame({ x: pv.o.x, y: pv.o.y }, pv.o.rotation);
      const w = Math.max(pv.o.width, 6) / 2 + 2;
      const h = Math.max(pv.o.depth, 6) / 2 + 2;
      d.polygon([L({ x: -w, y: -h }), L({ x: w, y: -h }), L({ x: w, y: h }), L({ x: -w, y: h })], {
        fill: ok ? 'rgba(47,125,225,0.10)' : 'rgba(194,65,45,0.14)',
        stroke: { color: ok ? '#2f7de1' : '#c2412d', width: 1, dash: [4, 3] },
      });
      if (item?.mount === 'wall') {
        const center = pv.o.elevation + pv.o.height / 2;
        d.text(L({ x: 0, y: h + 7 }), `${formatLength(center)} AFF`, { px: 10, color: ok ? '#2f7de1' : '#c2412d', bg: 'rgba(255,255,255,0.9)' });
      }
    },
    idleProps: (app) => opts.props(app),
  });
}

function options(ids: string[], auto?: string): { value: string; label: string }[] {
  const out = auto ? [{ value: 'auto', label: auto }] : [];
  for (const id of ids) {
    const item = catalog.get(id);
    if (item) out.push({ value: id, label: item.name });
  }
  return out;
}

function heightsInfo(app: App): Field[] {
  const s = electricalSettings(app.store.data.settings);
  return [
    { kind: 'info', label: 'Outlet height', value: `${formatLength(s.outletHeight)} to centre` },
    { kind: 'info', label: 'Above counters', value: formatLength(s.counterHeight) },
    { kind: 'info', label: 'Switch height', value: formatLength(s.switchHeight) },
    { kind: 'button', label: 'Change default heights…', run: () => app.runCommand('edit.defaults') },
  ];
}

// ---------------------------------------------------------------------------
// Outlet

const outletChoice = { type: 'auto' };
const OUTLET_TYPES = [ID.outletDuplex, ID.outletGfci, ID.outletUsb, ID.outletWp, ID.outletRange, ID.outletDryer, ID.outletFloor, ID.jackData, ID.jackPhone, ID.jackTv];
const STANDARD_HEIGHT = new Set<string>([ID.outletDuplex, ID.outletGfci, ID.outletUsb, ID.jackData, ID.jackPhone, ID.jackTv]);

deviceTool({
  id: 'outlet',
  label: 'Outlet',
  key: 'e',
  order: 10,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 2.5h13" stroke="currentColor" stroke-width="1.6"/><circle cx="8" cy="8.6" r="3.9" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.7 2.5v11.3M9.3 2.5v11.3" stroke="currentColor" stroke-width="1.1"/></svg>',
  hint: 'Click a wall to add an outlet (GFCI over counters and in wet rooms, weatherproof outside); click inside a room away from walls for a floor outlet.',
  resolve(app, e) {
    const levelId = app.levelId;
    const s = electricalSettings(app.store.data.settings);
    const type = outletChoice.type;
    const m = type === ID.outletFloor ? null : wallMount(app, levelId, e.p, 14);
    if (m) {
      const counter = behindCounter(app, m);
      const use = m.room && !m.exterior ? autoRoom(app.store, m.room).use : null;
      let id = type === 'auto' ? ID.outletDuplex : type;
      if (type === 'auto') {
        if (m.exterior) id = ID.outletWp;
        else if (counter || (use && WET.has(use))) id = ID.outletGfci;
      }
      let center = elecMeta(id)?.center ?? s.outletHeight;
      if (STANDARD_HEIGHT.has(id)) center = counter ? s.counterHeight : use === 'garage' && type === 'auto' ? s.garageHeight : s.outletHeight;
      const o = wallObject(app, id, levelId, m.face, m.n, center);
      if (!o) return { o: null };
      return { o, why: openingConflict(app, m, o.width, center, o.height) ?? undefined };
    }
    const p = snapFree(e);
    const room = app.store.roomAt(levelId, p);
    if (type === 'auto' || type === ID.outletFloor || type === ID.outletDuplex) {
      if (!room && type !== ID.outletFloor) return { o: null, why: 'Click on a wall, or inside a room for a floor outlet.' };
      return { o: freeObject(app, ID.outletFloor, levelId, p, 0, room) };
    }
    return { o: null, why: 'That outlet goes on a wall: click near one.' };
  },
  props: (app) => [
    {
      title: 'New outlets',
      fields: [
        {
          kind: 'select',
          label: 'Type',
          value: outletChoice.type,
          options: options(OUTLET_TYPES, 'Automatic (by location)'),
          set: (v) => (outletChoice.type = v),
        },
        ...heightsInfo(app),
        { kind: 'button', label: 'Auto Place Outlets', primary: true, run: () => app.runCommand('electrical.autoOutlets') },
      ],
    },
  ],
});

// ---------------------------------------------------------------------------
// Switch

const switchChoice = { type: ID.switch1 as string };
const SWITCH_TYPES = [ID.switch1, ID.switch3, ID.switch4, ID.switchDimmer, ID.switchTimer];

deviceTool({
  id: 'switch',
  label: 'Switch',
  order: 20,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 2.5h13M8 2.5v2.2" stroke="currentColor" stroke-width="1.5"/><text x="8" y="14.2" text-anchor="middle" font-size="9.5" font-family="system-ui, sans-serif" font-weight="600" fill="currentColor">S</text></svg>',
  hint: 'Click a wall to add a switch, then use the Wire tool to connect it to the lights it controls.',
  resolve(app, e) {
    const levelId = app.levelId;
    const s = electricalSettings(app.store.data.settings);
    const m = wallMount(app, levelId, e.p, 14);
    if (!m) return { o: null, why: 'Switches go on walls: click near one.' };
    const o = wallObject(app, switchChoice.type, levelId, m.face, m.n, s.switchHeight);
    if (!o) return { o: null };
    return { o, why: openingConflict(app, m, o.width, s.switchHeight, o.height) ?? undefined };
  },
  props: (app) => [
    {
      title: 'New switches',
      fields: [
        { kind: 'select', label: 'Type', value: switchChoice.type, options: options(SWITCH_TYPES), set: (v) => (switchChoice.type = v) },
        { kind: 'info', label: 'Note', value: 'Wired switches become 3-way / 4-way automatically.' },
        ...heightsInfo(app).slice(2),
      ],
    },
  ],
});

// ---------------------------------------------------------------------------
// Light

const lightChoice = { ceiling: ID.flush as string, wall: 'auto' };
const CEILING_TYPES = [ID.flush, ID.semiFlush, ID.recessed4, ID.recessed6, ID.pendant, ID.chandelier, ID.island, ID.track, ID.fanLight, ID.panelLight];
const WALL_TYPES = [ID.sconce, ID.vanity, ID.lantern, ID.flood, ID.underCabinet];

deviceTool({
  id: 'light',
  label: 'Light',
  order: 30,
  icon: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="3.6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M8 1.3v2.2M8 12.5v2.2M1.3 8h2.2M12.5 8h2.2M3.3 3.3l1.5 1.5M11.2 11.2l1.5 1.5M12.7 3.3l-1.5 1.5M4.8 11.2l-1.5 1.5" stroke="currentColor" stroke-width="1.1"/></svg>',
  hint: 'Click near a wall for a wall light (a lantern outside), elsewhere in a room for a ceiling light, outside for a path light. R rotates.',
  resolve(app, e, st) {
    const levelId = app.levelId;
    const m = wallMount(app, levelId, e.p, 8);
    if (m) {
      const id = lightChoice.wall === 'auto' ? (m.exterior ? ID.lantern : ID.sconce) : lightChoice.wall;
      const center = elecMeta(id)?.center ?? 66;
      const o = wallObject(app, id, levelId, m.face, m.n, center);
      if (!o) return { o: null };
      return { o, why: openingConflict(app, m, o.width, center, o.height) ?? undefined };
    }
    const p = snapFree(e);
    const room = app.store.roomAt(levelId, p);
    const kind = room ? roomKind(room) : null;
    if (!room || kind === 'exterior') return { o: freeObject(app, ID.pathLight, levelId, p, st.rotation, room) };
    return { o: freeObject(app, lightChoice.ceiling, levelId, p, st.rotation, room) };
  },
  props: () => [
    {
      title: 'New lights',
      fields: [
        { kind: 'select', label: 'Ceiling fixture', value: lightChoice.ceiling, options: options(CEILING_TYPES), set: (v) => (lightChoice.ceiling = v) },
        { kind: 'select', label: 'Wall fixture', value: lightChoice.wall, options: options(WALL_TYPES, 'Automatic (sconce / exterior lantern)'), set: (v) => (lightChoice.wall = v) },
        { kind: 'info', label: 'Tip', value: 'More fixtures are in the Library under Lighting.' },
      ],
    },
  ],
});
