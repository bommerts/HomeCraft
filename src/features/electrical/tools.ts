// The Electrical tools [M p.693-695]: 110V Outlet (Outlet), GFCI Outlet,
// 220V Outlet, Switch and Light. Like Chief Architect's they choose the
// object (from Electrical Defaults > Default Library Objects) and its height
// from where you click, in plan and in camera views:
//   Outlets  - on a wall at the outlet height; over a base cabinet at the
//              countertop plus Above Base Cabinet (a sink base keeps the
//              standard height); on a cabinet side at On Cabinet Side;
//              outside or in exterior rooms weatherproof; in the middle of
//              a room on the floor (110V in a garage: on the ceiling). In
//              3D views a click on a ceiling gives a ceiling outlet.
//   Switch   - on a wall at the switch height (weatherproof outside).
//   Light    - near a wall: the wall fixture (exterior fixture outside);
//              elsewhere in a room: the ceiling fixture hanging from the
//              room's ceiling; outside the building: a path light.
// In 3D, a wall click snaps to the default height when the pointer is near
// it, else the device goes where you clicked.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { drawObjectSymbol } from '../../core/catalog';
import { DrawingBuilder, frame } from '../../core/drawing';
import { add, closestOnSegment, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlacedObject, type Room, type Wall } from '../../core/model';
import {
  catalog,
  registerFeature,
  registerPick3D,
  registerTool,
  registerToolGroup,
  roomKind,
  wallKindOf,
  type CatalogItem,
  type Field,
  type MeshMeta,
  type PropSection,
  type ToolPointer,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import { autoRoom, ceilingOf, classifyFixture } from './collect';
import { ID } from './ids';
import { elecMeta } from './items';
import { counterOutletHeight, DEFAULT_LIBRARY, electricalSettings, type ElectricalSettings, type LibrarySlot } from './types';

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

/** The base cabinet or vanity backing a wall face point (a countertop above it), with its top height. */
export function counterAt(app: App, m: Mount): { top: number; sink: boolean } | null {
  for (const o of app.store.objectsOn(m.wall.levelId)) {
    const k = classifyFixture(o);
    if (k !== 'base' && k !== 'sink') continue;
    const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
    const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
    if (Math.abs(dot(ux, m.u)) < 0.95 || dot(uy, m.n) < 0.9) continue;
    const back = sub({ x: o.x, y: o.y }, scale(uy, o.depth / 2));
    if (Math.abs(dot(sub(back, m.face), m.n)) > 4) continue;
    if (Math.abs(dot(sub(m.face, back), ux)) <= o.width / 2 + 0.5) return { top: o.elevation + o.height, sink: k === 'sink' };
  }
  return null;
}

/** Is the face point backed by a base cabinet or vanity (a countertop above it)? */
export function behindCounter(app: App, m: Mount): boolean {
  return !!counterAt(app, m);
}

/** A cabinet side (or exposed back) the pointer is near: Chief's cabinet-side mounting [M p.695]. */
export interface SideMount {
  cabinet: PlacedObject;
  /** Point on the cabinet face. */
  face: Vec2;
  /** Outward normal of the face. */
  n: Vec2;
}

export function cabinetSideMount(app: App, levelId: string, p: Vec2, maxDist = 8): SideMount | null {
  let best: (SideMount & { d: number }) | null = null;
  const objs = app.store.objectsOn(levelId);
  for (const o of objs) {
    const k = classifyFixture(o);
    if (k !== 'base' && k !== 'sink' && k !== 'tall') continue;
    const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
    const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
    const c = { x: o.x, y: o.y };
    // Sides (+-x) and back (-y); the front has doors and drawers.
    const faces: { n: Vec2; half: number; off: number; along: Vec2 }[] = [
      { n: ux, half: o.depth / 2, off: o.width / 2, along: uy },
      { n: scale(ux, -1), half: o.depth / 2, off: o.width / 2, along: uy },
      { n: scale(uy, -1), half: o.width / 2, off: o.depth / 2, along: ux },
    ];
    for (const f of faces) {
      const mid = add(c, scale(f.n, f.off));
      const out = dot(sub(p, mid), f.n);
      if (out < -0.5 || out > maxDist) continue;
      const t = dot(sub(p, mid), f.along);
      if (Math.abs(t) > f.half - 1) continue;
      const face = add(mid, scale(f.along, Math.max(-f.half + 2, Math.min(f.half - 2, Math.round(t)))));
      // Not against a wall or a neighbouring cabinet.
      const wm = wallMount(app, levelId, add(face, scale(f.n, 0.5)), 1.5);
      if (wm && dot(wm.n, f.n) < -0.9) continue;
      const probe = add(face, scale(f.n, 1.5));
      if (objs.some((q) => q !== o && classifyFixture(q) && insideBox(q, probe))) continue;
      if (!best || out < best.d) best = { cabinet: o, face, n: f.n, d: out };
    }
  }
  return best;
}

function insideBox(o: PlacedObject, p: Vec2): boolean {
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
  const d = sub(p, { x: o.x, y: o.y });
  return Math.abs(dot(d, ux)) <= o.width / 2 + 0.25 && Math.abs(dot(d, uy)) <= o.depth / 2 + 0.25;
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
// Default Library Objects

/** Which catalog items can be the default for a slot of Electrical Defaults. */
export function slotAccepts(slot: LibrarySlot, item: CatalogItem): boolean {
  const m = elecMeta(item.id);
  const mount = item.mount ?? 'floor';
  // Light fixtures only (a range hood's lamp doesn't make it a ceiling light).
  if (slot.startsWith('light') && !m && !/^lighting/i.test(item.category)) return false;
  switch (slot) {
    case 'outlet110':
    case 'outletGfci':
    case 'outlet220':
    case 'outletExterior':
      return (m?.kind === 'outlet' || m?.kind === 'jack') && mount === 'wall';
    case 'outletFloor':
      return m?.kind === 'outlet' && mount === 'floor';
    case 'switch':
    case 'switchExterior':
      return m?.kind === 'switch' || (!!m && m.kind === 'device' && mount === 'wall' && /doorbell|thermostat/.test(item.id));
    case 'lightCeiling':
    case 'lightSink':
      return !!item.lights && mount === 'ceiling';
    case 'lightWall':
    case 'lightExterior':
      return !!item.lights && mount === 'wall';
    case 'lightPath':
      return !!item.lights && mount !== 'wall' && mount !== 'ceiling';
  }
}

/** The default object for a slot (falls back to the built-in default if the chosen one is missing or wrong). */
export function libraryItem(s: ElectricalSettings, slot: LibrarySlot, fallback: string): string {
  const id = s.library[slot];
  const item = catalog.get(id);
  return item && slotAccepts(slot, item) ? id : fallback;
}

/** The built-in default of each slot. */
export const FALLBACK: Record<LibrarySlot, string> = { ...DEFAULT_LIBRARY };

/** Give a new object the settings saved with its Default Library Object (Edit… / Set as Default). */
export function applyLibraryProps(app: App, o: PlacedObject, slot: LibrarySlot | undefined): void {
  if (!slot) return;
  const s = electricalSettings(app.store.data.settings);
  const extra = s.libraryProps[slot];
  if (!extra || s.library[slot] !== o.catalogId) return;
  o.props = { ...(o.props ?? {}), ...clone(extra) };
}

/** Wall device height to centre: the defaults (Use Default Heights) or the symbol's own height. */
function ownCenter(catalogId: string): number {
  const item = catalog.get(catalogId);
  const m = elecMeta(catalogId);
  if (m?.center !== undefined) return m.center;
  return item ? (item.elevation ?? 0) + item.height / 2 : 14;
}

// ---------------------------------------------------------------------------
// Placement rules (shared by plan and 3D)

export interface Placement {
  o: PlacedObject | null;
  /** Why it can't go here (shown red, a click explains). */
  why?: string;
  /** The Default Library Objects slot the object came from (its default settings are applied). */
  slot?: LibrarySlot;
}

export type DeviceToolKind = 'outlet' | 'outlet-gfci' | 'outlet-220' | 'switch' | 'light';

/** Where the click landed, in plan terms. */
export interface PlaceAt {
  levelId: string;
  /** Plan point (just in front of the face for wall clicks). */
  p: Vec2;
  /** Free placement point (grid-snapped in plan). */
  free: Vec2;
  rotation: number;
  /** 3D clicks: the surface that was clicked and the height of the click above the floor. */
  surface?: 'wall' | 'ceiling' | 'floor';
  clickHeight?: number;
}

const WET = new Set(['bath', 'laundry', 'garage', 'utility']);

/** 3D: snap to the default height when the click is near it [M p.695]. */
function heightFor(at: PlaceAt, def: number, half: number): number {
  if (at.clickHeight === undefined) return def;
  if (Math.abs(at.clickHeight - def) <= 8) return def;
  return Math.max(half + 0.5, at.clickHeight);
}

function onWall(app: App, at: PlaceAt, m: Mount, catalogId: string, center: number, slot?: LibrarySlot): Placement {
  const o = wallObject(app, catalogId, at.levelId, m.face, m.n, center);
  if (!o) return { o: null };
  return { o, why: openingConflict(app, m, o.width, center, o.height) ?? undefined, slot };
}

function onCabinetSide(app: App, at: PlaceAt, side: SideMount, catalogId: string, s: ElectricalSettings, slot?: LibrarySlot): Placement {
  const item = catalog.get(catalogId);
  if (!item) return { o: null };
  const cab = side.cabinet;
  const want = cab.elevation + (s.useDefaultHeights ? s.cabinetSide : ownCenter(catalogId));
  const lo = cab.elevation + item.height / 2 + 0.5;
  const hi = cab.elevation + cab.height - item.height / 2 - 0.5;
  const center = hi < lo ? cab.elevation + cab.height / 2 : Math.max(lo, Math.min(hi, heightFor(at, want, item.height / 2)));
  return { o: wallObject(app, catalogId, at.levelId, side.face, side.n, center), slot };
}

function resolveOutlet(app: App, at: PlaceAt, kind: 'outlet' | 'outlet-gfci' | 'outlet-220'): Placement {
  const s = electricalSettings(app.store.data.settings);
  const lib = (slot: LibrarySlot, fb: string): string => libraryItem(s, slot, fb);
  const levelId = at.levelId;
  if (at.surface === 'ceiling') {
    const room = app.store.roomAt(levelId, at.p);
    if (kind !== 'outlet') return { o: null, why: 'Only 110V outlets go on ceilings.' };
    return { o: freeObject(app, ID.outletCeiling, levelId, at.p, at.rotation, room) };
  }
  const m = at.surface === 'floor' ? null : wallMount(app, levelId, at.p, at.surface === 'wall' ? 6 : 14);
  if (m) {
    const counter = counterAt(app, m);
    const use = m.room && !m.exterior ? autoRoom(app.store, m.room).use : null;
    const slot: LibrarySlot =
      kind === 'outlet-220'
        ? 'outlet220'
        : m.exterior
          ? 'outletExterior'
          : kind === 'outlet-gfci' || (counter && !counter.sink) || (use && WET.has(use))
            ? 'outletGfci'
            : 'outlet110';
    const id = lib(slot, FALLBACK[slot]);
    const item = catalog.get(id);
    const half = (item?.height ?? 4.5) / 2;
    let center: number;
    if (!s.useDefaultHeights) center = ownCenter(id);
    else if (counter && !counter.sink) center = counterOutletHeight(s, counter.top);
    else if (use === 'garage' && kind === 'outlet') center = s.garageHeight;
    else center = s.outletHeight;
    return onWall(app, at, m, id, heightFor(at, center, half), slot);
  }
  if (at.surface !== 'floor') {
    const side = cabinetSideMount(app, levelId, at.p);
    const slot: LibrarySlot = kind === 'outlet-220' ? 'outlet220' : kind === 'outlet-gfci' ? 'outletGfci' : 'outlet110';
    if (side) return onCabinetSide(app, at, side, lib(slot, FALLBACK[slot]), s, slot);
    if (at.surface === 'wall') return { o: null, why: 'Click on a wall, a cabinet side, a ceiling or the floor.' };
  }
  const p = at.free;
  const room = app.store.roomAt(levelId, p);
  const rk = room ? roomKind(room) : null;
  if (!room || rk === 'exterior') return { o: null, why: 'Click on a wall (outside, outlets are weatherproof), or inside a room for a floor outlet.' };
  // Chief: 110V outlets clicked in the middle of a garage go on its ceiling.
  if (kind === 'outlet' && rk === 'garage' && at.surface !== 'floor') return { o: freeObject(app, ID.outletCeiling, levelId, p, at.rotation, room) };
  return { o: freeObject(app, lib('outletFloor', ID.outletFloor), levelId, p, at.rotation, room), slot: 'outletFloor' };
}

function resolveSwitch(app: App, at: PlaceAt): Placement {
  const s = electricalSettings(app.store.data.settings);
  if (at.surface === 'ceiling' || at.surface === 'floor') return { o: null, why: 'Switches go on walls and cabinet sides.' };
  const m = wallMount(app, at.levelId, at.p, at.surface === 'wall' ? 6 : 14);
  if (m) {
    const slot: LibrarySlot = m.exterior ? 'switchExterior' : 'switch';
    const id = libraryItem(s, slot, FALLBACK[slot]);
    const counter = counterAt(app, m);
    const half = (catalog.get(id)?.height ?? 4.5) / 2;
    let center = s.useDefaultHeights ? s.switchHeight : ownCenter(id);
    if (s.useDefaultHeights && counter && !counter.sink) center = counterOutletHeight(s, counter.top);
    return onWall(app, at, m, id, heightFor(at, center, half), slot);
  }
  const side = cabinetSideMount(app, at.levelId, at.p);
  if (side) return onCabinetSide(app, at, side, libraryItem(s, 'switch', ID.switch1), s, 'switch');
  return { o: null, why: 'Switches go on walls: click near one.' };
}

function resolveLight(app: App, at: PlaceAt): Placement {
  const s = electricalSettings(app.store.data.settings);
  const levelId = at.levelId;
  const m = at.surface === 'ceiling' || at.surface === 'floor' ? null : wallMount(app, levelId, at.p, at.surface === 'wall' ? 6 : 8);
  if (m) {
    const slot: LibrarySlot = m.exterior ? 'lightExterior' : 'lightWall';
    const id = libraryItem(s, slot, FALLBACK[slot]);
    const item = catalog.get(id);
    const center = heightFor(at, ownCenter(id), (item?.height ?? 8) / 2);
    return onWall(app, at, m, id, center, slot);
  }
  const p = at.surface ? at.p : at.free;
  const room = app.store.roomAt(levelId, p);
  const kind = room ? roomKind(room) : null;
  if (!room || kind === 'exterior') return { o: freeObject(app, libraryItem(s, 'lightPath', ID.pathLight), levelId, p, at.rotation, room), slot: 'lightPath' };
  return { o: freeObject(app, libraryItem(s, 'lightCeiling', ID.flush), levelId, p, at.rotation, room), slot: 'lightCeiling' };
}

export function resolveDevice(app: App, kind: DeviceToolKind, at: PlaceAt): Placement {
  if (kind === 'switch') return resolveSwitch(app, at);
  if (kind === 'light') return resolveLight(app, at);
  return resolveOutlet(app, at, kind);
}

// ---------------------------------------------------------------------------
// The tools

interface ToolState {
  preview: Placement | null;
  rotation: number;
}

function snapFree(e: ToolPointer): Vec2 {
  return e.snap({ joints: false, walls: false }).point;
}

const DEVICE_TOOLS = new Map<string, DeviceToolKind>();

/** Is a tool one of the electrical device tools (they also work in camera views)? */
export function deviceToolKind(toolId: string): DeviceToolKind | undefined {
  return DEVICE_TOOLS.get(toolId);
}

function place(app: App, r: Placement): boolean {
  if (!r.o) {
    app.ui.toast(r.why ?? 'Click near a wall or inside a room.');
    return false;
  }
  if (r.why) {
    app.ui.toast(r.why);
    return false;
  }
  const o: PlacedObject = { ...r.o, id: newId('obj') };
  applyLibraryProps(app, o, r.slot);
  // Chief: a light fixture is always created turned on [M p.695].
  if (catalog.get(o.catalogId)?.lights) o.props = { ...(o.props ?? {}), on: true };
  app.store.commit((d) => d.objects.push(o));
  return true;
}

function deviceTool(opts: { id: string; kind: DeviceToolKind; label: string; description: string; key?: string; order: number; icon: string; hint: string; props: (app: App) => PropSection[] }): void {
  const st: ToolState = { preview: null, rotation: 0 };
  DEVICE_TOOLS.set(opts.id, opts.kind);
  const resolve = (app: App, e: ToolPointer): Placement => resolveDevice(app, opts.kind, { levelId: app.levelId, p: e.p, free: snapFree(e), rotation: st.rotation });
  registerTool({
    id: opts.id,
    label: opts.label,
    description: opts.description,
    group: 'electrical',
    menu: 'Electrical',
    key: opts.key,
    order: opts.order,
    icon: opts.icon,
    cursor: 'crosshair',
    views: ['plan', '3d'],
    hint: () => opts.hint,
    deactivate() {
      st.preview = null;
    },
    pointerMove(app, e) {
      st.preview = resolve(app, e);
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        app.setTool('select');
        return;
      }
      const r = resolve(app, e);
      st.preview = r;
      place(app, r);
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

function options(app: App, slot: LibrarySlot): { value: string; label: string }[] {
  const out: { value: string; label: string }[] = [];
  const s = electricalSettings(app.store.data.settings);
  for (const item of catalog.all()) if (slotAccepts(slot, item)) out.push({ value: item.id, label: item.name });
  out.sort((a, b) => a.label.localeCompare(b.label));
  if (!out.some((o) => o.value === s.library[slot])) out.unshift({ value: s.library[slot], label: catalog.get(s.library[slot])?.name ?? s.library[slot] });
  return out;
}

/** A select bound to a Default Library Objects slot (saved with the plan, one undo step). */
export function slotField(app: App, slot: LibrarySlot, label: string): Field {
  const s = electricalSettings(app.store.data.settings);
  return {
    kind: 'select',
    label,
    value: s.library[slot],
    options: options(app, slot),
    set: (v) =>
      app.store.commit((d) => {
        const cur = electricalSettings(d.settings);
        d.settings.electrical = { ...cur, library: { ...cur.library, [slot]: v } };
      }),
  };
}

function heightsInfo(app: App, which: 'outlet' | 'switch'): Field[] {
  const s = electricalSettings(app.store.data.settings);
  const out: Field[] = [];
  if (which === 'outlet') out.push({ kind: 'info', label: 'Outlet height', value: `${formatLength(s.outletHeight)} to centre` });
  else out.push({ kind: 'info', label: 'Switch height', value: `${formatLength(s.switchHeight)} to centre` });
  out.push(
    { kind: 'info', label: 'Above base cabinet', value: `${formatLength(s.aboveCabinet)} above the countertop` },
    { kind: 'button', label: 'Electrical Defaults…', run: () => app.runCommand('electrical.defaults') },
  );
  return out;
}

const OUTLET_ICON =
  '<svg viewBox="0 0 16 16"><path d="M1.5 2.5h13" stroke="currentColor" stroke-width="1.6"/><circle cx="8" cy="8.6" r="3.9" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.7 2.5v11.3M9.3 2.5v11.3" stroke="currentColor" stroke-width="1.1"/></svg>';

deviceTool({
  id: 'outlet',
  kind: 'outlet',
  label: 'Outlet',
  description: '110V Outlet: click a wall, a cabinet side or the middle of a room to place an outlet.',
  key: 'e',
  order: 10,
  icon: OUTLET_ICON,
  hint: 'Click a wall to add a 110V outlet (GFCI over counters and in wet rooms, weatherproof outside, above the countertop over base cabinets); click a cabinet side, or inside a room away from walls for a floor outlet.',
  props: (app) => [
    {
      title: 'New outlets',
      fields: [
        slotField(app, 'outlet110', 'On walls'),
        slotField(app, 'outletGfci', 'Over counters / wet rooms'),
        slotField(app, 'outletExterior', 'Outside'),
        slotField(app, 'outletFloor', 'Middle of a room'),
        ...heightsInfo(app, 'outlet'),
        { kind: 'button', label: 'Auto Place Outlets', primary: true, run: () => app.runCommand('electrical.autoOutlets') },
      ],
    },
  ],
});

deviceTool({
  id: 'outlet-gfci',
  kind: 'outlet-gfci',
  label: 'GFCI Outlet',
  description: 'GFCI Outlet: place ground fault circuit interrupter outlets.',
  order: 11,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 2.5h13" stroke="currentColor" stroke-width="1.6"/><circle cx="8" cy="7.4" r="3.4" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.9 2.5v8.2M9.1 2.5v8.2" stroke="currentColor" stroke-width="1"/><text x="8" y="15.6" text-anchor="middle" font-size="5" font-family="system-ui, sans-serif" font-weight="700" fill="currentColor">GFI</text></svg>',
  hint: 'Click a wall to add a GFCI outlet (weatherproof outside, above the countertop over base cabinets); click a cabinet side, or inside a room for a floor outlet.',
  props: (app) => [{ title: 'New GFCI outlets', fields: [slotField(app, 'outletGfci', 'GFCI outlet'), slotField(app, 'outletExterior', 'Outside'), ...heightsInfo(app, 'outlet')] }],
});

deviceTool({
  id: 'outlet-220',
  kind: 'outlet-220',
  label: '220V Outlet',
  description: '220V Outlet: place 220 volt outlets for ranges, dryers and other large appliances.',
  order: 12,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 2.5h13" stroke="currentColor" stroke-width="1.6"/><circle cx="8" cy="8.6" r="4" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M8 2.5v2.1" stroke="currentColor" stroke-width="1.1"/><path d="M8 5.9l2.6 4.4H5.4z" fill="currentColor"/></svg>',
  hint: 'Click a wall to add a 220V outlet; click inside a room away from walls for a floor outlet.',
  props: (app) => [{ title: 'New 220V outlets', fields: [slotField(app, 'outlet220', '220V outlet'), ...heightsInfo(app, 'outlet')] }],
});

deviceTool({
  id: 'switch',
  kind: 'switch',
  label: 'Switch',
  description: 'Switch: click a wall or a cabinet side to place a switch.',
  order: 20,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 2.5h13M8 2.5v2.2" stroke="currentColor" stroke-width="1.5"/><text x="8" y="14.2" text-anchor="middle" font-size="9.5" font-family="system-ui, sans-serif" font-weight="600" fill="currentColor">S</text></svg>',
  hint: 'Click a wall to add a switch (weatherproof outside), then connect it to the lights it controls with Electrical Connection. Two switches on the same lights become 3-way.',
  props: (app) => [
    {
      title: 'New switches',
      fields: [
        slotField(app, 'switch', 'Switch'),
        slotField(app, 'switchExterior', 'Outside'),
        { kind: 'info', label: 'Note', value: 'Wired switches become 3-way / 4-way automatically.' },
        ...heightsInfo(app, 'switch'),
      ],
    },
  ],
});

deviceTool({
  id: 'light',
  kind: 'light',
  label: 'Light',
  description: 'Light: click near a wall for a wall light, away from walls for a ceiling light, outside for a path light.',
  order: 30,
  icon: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="3.6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M8 1.3v2.2M8 12.5v2.2M1.3 8h2.2M12.5 8h2.2M3.3 3.3l1.5 1.5M11.2 11.2l1.5 1.5M12.7 3.3l-1.5 1.5M4.8 11.2l-1.5 1.5" stroke="currentColor" stroke-width="1.1"/></svg>',
  hint: 'Click near a wall for a wall light (an exterior fixture outside), elsewhere in a room for a ceiling light, outside for a path light. R rotates.',
  props: (app) => [
    {
      title: 'New lights',
      fields: [
        slotField(app, 'lightCeiling', 'Ceiling fixture'),
        slotField(app, 'lightWall', 'Wall fixture'),
        slotField(app, 'lightExterior', 'Exterior wall fixture'),
        slotField(app, 'lightPath', 'Outside, away from walls'),
        { kind: 'button', label: 'Electrical Defaults…', run: () => app.runCommand('electrical.defaults') },
      ],
    },
  ],
});

// ---------------------------------------------------------------------------
// 3D > Lighting > Add Lights: a light source with no fixture, a foot below
// the ceiling in plan, a foot off the clicked surface in camera views.

/** An Added Light whose centre is `center` above the floor at plan point p. */
export function addedLightAt(app: App, levelId: string, p: Vec2, center?: number): PlacedObject | null {
  const room = app.store.roomAt(levelId, p);
  const o = freeObject(app, ID.addedLight, levelId, { x: Math.round(p.x * 10) / 10, y: Math.round(p.y * 10) / 10 }, 0, room);
  if (!o) return null;
  const ceiling = room ? ceilingOf(app.store, room) : app.store.level(levelId)?.height ?? 96;
  const c = center ?? Math.max(12, ceiling - 12);
  o.elevation = Math.max(0, Math.round((c - o.height / 2) * 10) / 10);
  return o;
}

const addLightState = { preview: null as PlacedObject | null };

registerTool({
  id: 'add-light',
  label: 'Add Lights',
  description: 'Add Lights: click to add a light source with no fixture (a foot below the ceiling in plan, a foot off the surface you click in camera views).',
  cursor: 'crosshair',
  views: ['plan', '3d'],
  icon: '<svg viewBox="0 0 16 16"><circle cx="7" cy="8" r="2.4" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M7 2v2.2M7 11.8V14M1 8h2.2M10.8 8H13M2.8 3.8l1.5 1.5M9.7 10.7l1.5 1.5M11.2 3.8l-1.5 1.5M4.3 10.7l-1.5 1.5" stroke="currentColor"/><path d="M13 10.5v5M10.5 13h5" stroke="currentColor" stroke-width="1.4"/></svg>',
  hint: () => 'Click to add a light source (no fixture). Edit it like a fixture: LIGHT DATA panel, Adjust Lights.',
  deactivate() {
    addLightState.preview = null;
  },
  pointerMove(app, e) {
    addLightState.preview = addedLightAt(app, app.levelId, snapFree(e));
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      app.setTool('select');
      return;
    }
    const o = addedLightAt(app, app.levelId, snapFree(e));
    if (o) place(app, { o });
  },
  overlay(_app, d) {
    const o = addLightState.preview;
    if (!o) return;
    const sub2 = new DrawingBuilder('overlay');
    drawObjectSymbol(sub2, o, catalog.get(o.catalogId));
    for (const p of sub2.prims) d.add({ ...p, layer: 'overlay' });
  },
});

// ---------------------------------------------------------------------------
// Camera views: a click on a wall, ceiling or floor places the device there.

/** Turn a 3D hit into a placement point. */
export function placeAt3D(app: App, hit: THREE.Intersection): PlaceAt | null {
  const mesh = hit.object as THREE.Mesh;
  const meta = (mesh.userData ?? {}) as MeshMeta;
  const ref = meta.ref;
  let levelId = meta.levelId ?? (ref ? app.store.levelIdOf(ref.id) : undefined) ?? app.levelId;
  const n = hit.face ? hit.face.normal.clone().transformDirection(mesh.matrixWorld) : new THREE.Vector3(0, 1, 0);
  let surface: PlaceAt['surface'];
  if (n.y < -0.6) surface = 'ceiling';
  else if (n.y > 0.6) surface = 'floor';
  else surface = 'wall';
  let p: Vec2 = { x: hit.point.x, y: hit.point.z };
  if (surface === 'wall') {
    const h = Math.hypot(n.x, n.z) || 1;
    p = { x: p.x + (n.x / h) * 2, y: p.y + (n.z / h) * 2 };
  }
  // A ceiling belongs to the floor below it: use the level whose floor is just under the click.
  if (surface === 'ceiling' || surface === 'floor') {
    const y = hit.point.y + (surface === 'ceiling' ? -1 : 1);
    let best: string | null = null;
    let bestElev = -Infinity;
    for (const l of app.store.data.levels) {
      if (l.elevation <= y && l.elevation > bestElev) {
        bestElev = l.elevation;
        best = l.id;
      }
    }
    if (best) levelId = best;
  }
  const clickHeight = hit.point.y - app.store.elevation(levelId);
  return { levelId, p, free: { x: Math.round(p.x), y: Math.round(p.y) }, rotation: 0, surface, clickHeight: surface === 'wall' ? clickHeight : undefined };
}

registerPick3D({
  id: 'electrical.addLight',
  pick(app, hit) {
    if (app.tool !== 'add-light') return false;
    const mesh = hit.object as THREE.Mesh;
    const at = placeAt3D(app, hit);
    if (!at) return true;
    const n = hit.face ? hit.face.normal.clone().transformDirection(mesh.matrixWorld) : new THREE.Vector3(0, 1, 0);
    const pt = hit.point.clone().add(n.multiplyScalar(12));
    const elev = app.store.elevation(at.levelId);
    const o = addedLightAt(app, at.levelId, { x: pt.x, y: pt.z }, Math.max(3, pt.y - elev));
    if (o && place(app, { o })) app.ui.toast('Light added.', 'success');
    return true;
  },
});

registerPick3D({
  id: 'electrical.place',
  pick(app, hit) {
    const kind = deviceToolKind(app.tool);
    if (!kind) return false;
    const at = placeAt3D(app, hit);
    if (!at) return true;
    const r = resolveDevice(app, kind, at);
    if (place(app, r)) app.ui.toast(`${catalog.get(r.o!.catalogId)?.name ?? 'Device'} placed.`, 'success');
    return true;
  },
});

registerFeature({
  id: 'electrical-tools-3d',
  init(app) {
    // The crosshair over camera views while an electrical tool is active.
    const el = app.view3d.renderer.domElement;
    const update = (): void => {
      const mine = !!deviceToolKind(app.tool) || app.tool === 'add-light';
      if (mine) el.style.cursor = 'crosshair';
      else if (el.style.cursor === 'crosshair') el.style.cursor = '';
    };
    app.editor.onToolChange(update);
    update();
  },
});
