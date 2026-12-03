// Wiring: electrical connections between devices (plan.wires), drawn as
// arcs on the 'electrical-wiring' layer like Chief Architect's Electrical
// Connection splines, in the Electrical Connection Defaults' line style. The
// Electrical Connection tool [M p.696] connects a switch to the lights, fans
// and outlets it controls: press on a device, drag to the next and release
// (or click one, then the next: the alternate continuous mode). Switches that
// end up controlling the same loads relabel themselves S3 / S4. Connections
// are selectable ('wire' entity), have a middle handle that changes their
// curvature (Reset Curvature restores the default ratio), an optional label,
// and are removed with either of their devices.

import { getApp, type App } from '../../core/app';
import { frame, type DrawingBuilder } from '../../core/drawing';
import { dist, dot, type Vec2 } from '../../core/geometry';
import { newId, type PlacedObject, type PlanData } from '../../core/model';
import { catalog, registerDrawer, registerEntityType, registerOverlay, registerProps, registerTool, type Field } from '../../core/registry';
import { hitTest, SELECT_COLOR } from '../../core/render2d';
import { formatLength } from '../../core/units';
import { controlledLoads, switchWays, type CircuitDevice } from './circuits';
import { ID } from './ids';
import { elecMeta, setWayResolver, switchText } from './items';
import { anchorLocal, REC_R } from './symbols';
import { electricalSettings, wireDash, type Wire } from './types';

export const WIRE_COLOR = '#3a3732';
const HILITE = '#2f7de1';

export function wiresOf(d: PlanData): Wire[] {
  return d.wires ?? [];
}

/** Can a wire attach to this object? Electrical devices and anything that gives light. */
export function connectable(o: PlacedObject): boolean {
  if (o.catalogId === ID.addedLight) return false;
  return !!elecMeta(o.catalogId) || !!catalog.get(o.catalogId)?.lights;
}

export function wallMounted(o: PlacedObject): boolean {
  const m = elecMeta(o.catalogId);
  return (m?.mount ?? catalog.get(o.catalogId)?.mount) === 'wall';
}

/** Where wires attach to a device in the plan (its symbol's centre). */
export function anchorOf(o: PlacedObject): Vec2 {
  return frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored)(anchorLocal(o, wallMounted(o)));
}

/** Radius of a device's symbol around its anchor (wires stop at it). */
function symbolRadius(o: PlacedObject): number {
  const m = elecMeta(o.catalogId);
  if (wallMounted(o)) return REC_R + 0.8;
  if (m?.kind === 'fan') return 5.4;
  return Math.min(10, Math.max(3, Math.min(o.width, o.depth) / 2)) + 0.8;
}

export function deviceRole(o: PlacedObject): CircuitDevice['role'] {
  const m = elecMeta(o.catalogId);
  if (m?.kind === 'switch') return 'switch';
  if (m?.load || catalog.get(o.catalogId)?.lights) return 'load';
  return 'other';
}

/**
 * A wire's arc from a to b: a quadratic curve bowing to one side by `bow`
 * of its length (the side is fixed by the endpoints, so A->B and B->A match).
 */
export function wireCurve(a: Vec2, b: Vec2, bow = 0.2, steps = 24): Vec2[] {
  const [p, q] = a.x < b.x || (a.x === b.x && a.y <= b.y) ? [a, b] : [b, a];
  const L = dist(p, q);
  const mid = { x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 };
  const n = L > 1e-9 ? { x: -(q.y - p.y) / L, y: (q.x - p.x) / L } : { x: 0, y: 0 };
  const c = { x: mid.x + n.x * L * bow * 2, y: mid.y + n.y * L * bow * 2 };
  const out: Vec2[] = [];
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const u = 1 - t;
    out.push({ x: u * u * p.x + 2 * u * t * c.x + t * t * q.x, y: u * u * p.y + 2 * u * t * c.y + t * t * q.y });
  }
  return p === a ? out : out.reverse();
}

/** Drop the parts of a polyline inside circles around its two ends. */
function trimEnds(pts: Vec2[], ra: number, rb: number): Vec2[] {
  const a = pts[0];
  const b = pts[pts.length - 1];
  const keep = pts.filter((p) => dist(p, a) >= ra && dist(p, b) >= rb);
  return keep.length >= 2 ? keep : pts;
}

export function polylineLength(pts: Vec2[]): number {
  let s = 0;
  for (let i = 1; i < pts.length; i++) s += dist(pts[i - 1], pts[i]);
  return s;
}

/** A connection's curvature: its own (edited with the middle handle) or the Connection Defaults ratio. */
export function wireBow(d: PlanData, w: Wire): number {
  return w.bow ?? electricalSettings(d.settings).curvature;
}

/** The point at the middle of a connection's arc. */
export function wireMid(a: Vec2, b: Vec2, bow: number): Vec2 {
  const [p, q] = a.x < b.x || (a.x === b.x && a.y <= b.y) ? [a, b] : [b, a];
  const L = dist(p, q);
  const n = L > 1e-9 ? { x: -(q.y - p.y) / L, y: (q.x - p.x) / L } : { x: 0, y: 0 };
  return { x: (p.x + q.x) / 2 + n.x * L * bow, y: (p.y + q.y) / 2 + n.y * L * bow };
}

/** The curvature that puts the middle of the arc from a to b nearest to m. */
export function bowThrough(a: Vec2, b: Vec2, m: Vec2): number {
  const [p, q] = a.x < b.x || (a.x === b.x && a.y <= b.y) ? [a, b] : [b, a];
  const L = dist(p, q);
  if (L < 1e-9) return 0;
  const n = { x: -(q.y - p.y) / L, y: (q.x - p.x) / L };
  const bow = dot({ x: m.x - (p.x + q.x) / 2, y: m.y - (p.y + q.y) / 2 }, n) / L;
  return Math.max(-1, Math.min(1, Math.round(bow * 1000) / 1000));
}

/** Length of a wire along its arc, in inches (0 if an end is missing). */
export function wireLength(d: PlanData, w: Wire, from?: PlacedObject, to?: PlacedObject): number {
  const a = from ?? d.objects.find((o) => o.id === w.from);
  const b = to ?? d.objects.find((o) => o.id === w.to);
  return a && b ? polylineLength(wireCurve(anchorOf(a), anchorOf(b), wireBow(d, w))) : 0;
}

// ---------------------------------------------------------------------------
// Circuits and automatic switch types (cached per plan revision)

interface CircuitCache {
  rev: number;
  data: PlanData | null;
  ways: Map<string, 1 | 3 | 4>;
  loads: Map<string, Set<string>>;
}
const cache: CircuitCache = { rev: -1, data: null, ways: new Map(), loads: new Map() };

function circuits(app: App): CircuitCache {
  const d = app.store.data;
  if (cache.rev === app.store.revision && cache.data === d) return cache;
  const wires = wiresOf(d);
  const used = new Set<string>();
  for (const w of wires) used.add(w.from).add(w.to);
  const devices: CircuitDevice[] = [];
  for (const o of d.objects) {
    if (!used.has(o.id) && elecMeta(o.catalogId)?.kind !== 'switch') continue;
    devices.push({ id: o.id, role: deviceRole(o), at: anchorOf(o) });
  }
  cache.rev = app.store.revision;
  cache.data = d;
  cache.ways = switchWays(devices, wires);
  cache.loads = controlledLoads(devices, wires);
  return cache;
}

/** Loads a switch controls (empty for other devices). */
export function loadsOf(app: App, switchId: string): Set<string> {
  return circuits(app).loads.get(switchId) ?? new Set();
}

/** Switches that control a load. */
export function switchesOf(app: App, loadId: string): string[] {
  const out: string[] = [];
  for (const [s, loads] of circuits(app).loads) if (loads.has(loadId)) out.push(s);
  return out;
}

export function waysOf(app: App, switchId: string): 1 | 3 | 4 {
  return circuits(app).ways.get(switchId) ?? 1;
}

setWayResolver((o) => {
  try {
    const app = getApp();
    return app.store.object(o.id) ? waysOf(app, o.id) : null;
  } catch {
    return null;
  }
});

// ---------------------------------------------------------------------------
// Editing helpers

/** Connect two devices (one undo step). Returns false if they already are. */
export function addWire(app: App, from: string, to: string): boolean {
  if (from === to) return false;
  const a = app.store.object(from);
  const b = app.store.object(to);
  if (!a || !b || a.levelId !== b.levelId) return false;
  const exists = wiresOf(app.store.data).some((w) => (w.from === from && w.to === to) || (w.from === to && w.to === from));
  if (exists) return false;
  app.store.commit((d) => {
    d.wires ??= [];
    d.wires.push({ id: newId('wire'), levelId: a.levelId, from, to });
  });
  return true;
}

/** Wires touching a device. */
export function wiresAt(d: PlanData, objectId: string): Wire[] {
  return wiresOf(d).filter((w) => w.from === objectId || w.to === objectId);
}

let cachedDevicePrims: { primsRef: App['editor']['prims'] | null; rev: number; list: App['editor']['prims'] } = {
  primsRef: null,
  rev: -1,
  list: [],
};

/** The connectable device under plan point p on the current level (by its plan symbol). */
export function deviceAt(app: App, p: Vec2): string | null {
  const zoom = app.editor.zoom;
  if (cachedDevicePrims.primsRef !== app.editor.prims || cachedDevicePrims.rev !== app.store.revision) {
    cachedDevicePrims = {
      primsRef: app.editor.prims,
      rev: app.store.revision,
      list: app.editor.prims.filter((pr) => {
        if (pr.ref?.type !== 'object') return false;
        const o = app.store.object(pr.ref.id);
        return !!o && connectable(o);
      }),
    };
  }
  const hit = hitTest(cachedDevicePrims.list, p, 5 / zoom, zoom);
  if (hit?.ref) return hit.ref.id;
  let best: string | null = null;
  let bestD = 14 / zoom;
  for (const o of app.store.objectsOn(app.levelId)) {
    if (!connectable(o)) continue;
    const d = dist(anchorOf(o), p);
    if (d < bestD) {
      bestD = d;
      best = o.id;
    }
  }
  return best;
}

function deviceName(app: App, id: string): string {
  const o = app.store.object(id);
  if (!o) return '—';
  if (o.label) return o.label;
  const m = elecMeta(o.catalogId);
  if (m?.kind === 'switch') return `Switch (${switchText(o)})`;
  return catalog.get(o.catalogId)?.name ?? 'Object';
}

// ---------------------------------------------------------------------------
// Plan drawing

registerDrawer({
  id: 'electrical-wiring',
  order: 52,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const data = app.store.data;
    const s = electricalSettings(data.settings);
    const dash = wireDash(s.lineStyle);
    for (const w of wiresOf(data)) {
      if (w.levelId !== level.id) continue;
      const a = app.store.object(w.from);
      const b = app.store.object(w.to);
      if (!a || !b) continue;
      const bow = wireBow(data, w);
      const pts = trimEnds(wireCurve(anchorOf(a), anchorOf(b), bow), symbolRadius(a), symbolRadius(b));
      d.with({ layer: 'electrical-wiring', ref: { type: 'wire', id: w.id }, pick: 1 }, () => {
        d.poly(pts, { stroke: { color: s.lineColor, width: 0.9, ...(dash ? { dash } : {}) } });
        if (s.showLabels && w.label) d.text(wireMid(anchorOf(a), anchorOf(b), bow), w.label, { size: 4.5, color: s.lineColor, bg: '#ffffff' });
      });
    }
  },
});

// ---------------------------------------------------------------------------
// Entity

registerEntityType({
  id: 'wire',
  title: () => 'Electrical Connection',
  exists: (app, id) => wiresOf(app.store.data).some((w) => w.id === id),
  levelOf: (app, id) => wiresOf(app.store.data).find((w) => w.id === id)?.levelId,
  remove(d, id) {
    if (d.wires) d.wires = d.wires.filter((w) => w.id !== id);
  },
  // Chief: a connection's vertex handle bends it (the ends stay on their devices).
  handles(app, id) {
    const w = wiresOf(app.store.data).find((x) => x.id === id);
    const a = w && app.store.object(w.from);
    const b = w && app.store.object(w.to);
    if (!w || !a || !b) return [];
    return [
      {
        p: wireMid(anchorOf(a), anchorOf(b), wireBow(app.store.data, w)),
        kind: 'edge',
        cursor: 'move',
        drag: (app2) => ({
          move(p) {
            const d = app2.store.data;
            const x = wiresOf(d).find((q) => q.id === id);
            const xa = x && d.objects.find((o) => o.id === x.from);
            const xb = x && d.objects.find((o) => o.id === x.to);
            if (!x || !xa || !xb) return;
            x.bow = bowThrough(anchorOf(xa), anchorOf(xb), p);
          },
        }),
      },
    ];
  },
  overlay(app, id, d) {
    const w = wiresOf(app.store.data).find((x) => x.id === id);
    const a = w && app.store.object(w.from);
    const b = w && app.store.object(w.to);
    if (!a || !b) return;
    const px = 1 / Math.max(app.editor.zoom, 0.05);
    for (const o of [a, b]) d.circle(anchorOf(o), symbolRadius(o) + 2 * px, { stroke: { color: SELECT_COLOR, width: 1.5 } });
  },
});

registerProps({
  id: 'wire',
  type: 'wire',
  order: 0,
  sections(app, ref) {
    const w = wiresOf(app.store.data).find((x) => x.id === ref.id);
    if (!w) return null;
    const edit = (fn: (x: Wire) => void): void =>
      app.store.commit((d) => {
        const x = wiresOf(d).find((q) => q.id === w.id);
        if (x) fn(x);
      });
    const fields: Field[] = [
      { kind: 'info', label: 'From', value: deviceName(app, w.from) },
      { kind: 'info', label: 'To', value: deviceName(app, w.to) },
      { kind: 'info', label: 'Length (plan)', value: formatLength(wireLength(app.store.data, w)) },
      { kind: 'button', label: 'Delete connection', danger: true, run: () => app.editor.deleteSelection() },
    ];
    const spline: Field[] = [
      { kind: 'number', label: 'Curvature Ratio', value: Math.round(wireBow(app.store.data, w) * 100) / 100, min: -1, max: 1, step: 0.05, set: (v) => edit((x) => (x.bow = v)) },
      { kind: 'button', label: 'Reset Curvature', run: () => edit((x) => delete x.bow) },
    ];
    const label: Field[] = [
      { kind: 'text', label: 'Label', value: w.label ?? '', set: (v) => edit((x) => (v.trim() ? (x.label = v.trim()) : delete x.label)) },
      {
        kind: 'info',
        label: 'Shown',
        value: electricalSettings(app.store.data.settings).showLabels ? 'At the middle of the connection' : 'Hidden (Electrical Connection Defaults > Show Labels)',
      },
    ];
    return [
      { title: 'Electrical Connection', order: 0, fields },
      { title: 'Spline', order: 1, panel: 'Spline', fields: spline },
      { title: 'Label', order: 2, panel: 'Label', fields: label },
    ];
  },
});

// ---------------------------------------------------------------------------
// The Electrical Connection tool

const tool = {
  first: null as string | null,
  from: null as string | null,
  hover: null as string | null,
  mouse: null as Vec2 | null,
  star: false,
  /** The device the mouse was pressed on, and whether the chain was already running then. */
  press: null as { id: string; at: Vec2; chained: boolean } | null,
};

function resetTool(): void {
  tool.first = null;
  tool.from = null;
  tool.hover = null;
  tool.press = null;
}

/** Start the Electrical Connection tool with a chain already begun at a device. */
export function startWiringFrom(app: App, objectId: string): void {
  app.setTool('wire');
  tool.first = objectId;
  tool.from = objectId;
  app.editor.requestDraw();
  app.ui.refreshPanels();
}

function ring(d: DrawingBuilder, app: App, id: string, color: string): void {
  const o = app.store.object(id);
  if (!o) return;
  d.circle(anchorOf(o), symbolRadius(o) + 2 / Math.max(app.editor.zoom, 0.05), { stroke: { color, width: 2 } });
}

/** Connect `to` from the chain's current device (or its first one, home-run style). */
function connectNext(app: App, to: string, star: boolean): void {
  if (!tool.from || to === tool.from) return;
  const src = star ? tool.first ?? tool.from : tool.from;
  if (!addWire(app, src, to)) app.ui.toast('Those are already connected.');
  if (!star) tool.from = to;
  app.ui.refreshPanels();
}

registerTool({
  id: 'wire',
  label: 'Electrical Connection',
  description: 'Electrical Connection: press on a switch, outlet or light, drag to the next object and release to connect them; or click one, then click the next.',
  group: 'electrical',
  menu: 'Electrical',
  order: 40,
  cursor: 'crosshair',
  icon: '<svg viewBox="0 0 16 16"><circle cx="3" cy="12" r="2" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="13" cy="5" r="2" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4.6 10.8Q6 3.5 11.2 4.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-dasharray="2 1.4"/></svg>',
  hint: () =>
    tool.from
      ? 'Click (or drag to) each light, fan or outlet to connect it (Shift+click wires from the first device). Click empty space, right-click or Esc to finish.'
      : 'Press on a switch, outlet or light, drag to the next object and release to connect them. Or click one, then click each object it controls (continuous). Two switches on the same lights become 3-way.',
  activate: () => {
    if (!tool.from) resetTool();
  },
  deactivate: () => resetTool(),
  pointerMove(app, e) {
    tool.mouse = e.p;
    tool.hover = deviceAt(app, e.p);
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      resetTool();
      return;
    }
    const hit = deviceAt(app, e.p);
    tool.press = null;
    if (!hit) {
      resetTool();
      return;
    }
    const chained = !!tool.from;
    if (!tool.from) {
      tool.first = hit;
      tool.from = hit;
    } else if (hit !== tool.from) connectNext(app, hit, e.shift || tool.star);
    tool.press = { id: hit, at: e.p, chained };
  },
  pointerUp(app, e) {
    const press = tool.press;
    tool.press = null;
    if (!press || e.button !== 0) return;
    // A click (no drag): the chain goes on from the device clicked (alternate continuous mode).
    if (dist(press.at, e.p) * app.editor.zoom < 5) return;
    const hit = deviceAt(app, e.p);
    if (!hit || hit === press.id) return;
    // Chief: press on a device, drag to the next object and release.
    tool.first ??= press.id;
    tool.from = press.id;
    connectNext(app, hit, e.shift || tool.star);
    if (!press.chained) {
      // One drag, one connection: the next press starts a new one.
      tool.first = null;
      tool.from = null;
    }
    app.ui.refreshPanels();
  },
  keyDown(app, e) {
    if (e.key === 'Escape' && tool.from) {
      resetTool();
      app.ui.refreshPanels();
      return true;
    }
    return false;
  },
  overlay(app, d) {
    if (tool.hover && tool.hover !== tool.from) ring(d, app, tool.hover, HILITE);
    if (!tool.from) return;
    ring(d, app, tool.from, SELECT_COLOR);
    const from = app.store.object(tool.from);
    if (!from || !tool.mouse) return;
    const target = tool.hover ? app.store.object(tool.hover) : undefined;
    const end = target ? anchorOf(target) : tool.mouse;
    d.poly(wireCurve(anchorOf(from), end, electricalSettings(app.store.data.settings).curvature), { stroke: { color: HILITE, width: 1.2, dash: [5, 3] } });
  },
  idleProps(app) {
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Each click connects from',
        value: tool.star ? 'star' : 'chain',
        options: [
          { value: 'chain', label: 'The previous device (daisy chain)' },
          { value: 'star', label: 'The first device (home run)' },
        ],
        set: (v) => (tool.star = v === 'star'),
      },
      { kind: 'info', label: 'Started at', value: tool.from ? deviceName(app, tool.first ?? tool.from) : '— press on a switch' },
      { kind: 'button', label: 'Electrical Connection Defaults…', run: () => app.runCommand('electrical.defaults') },
    ];
    if (tool.from) fields.push({ kind: 'button', label: 'Finish (Esc)', run: () => (resetTool(), app.ui.refreshPanels()) });
    return [{ title: 'Electrical Connection', fields }];
  },
});

// ---------------------------------------------------------------------------
// Dragging a connection from a selected device's diamond handle

export const connectDrag = { active: false, from: null as string | null, to: null as Vec2 | null, target: null as string | null };

registerOverlay({
  id: 'electrical-connect-drag',
  order: 60,
  draw(app, d) {
    if (!connectDrag.active || !connectDrag.from || !connectDrag.to) return;
    // A cancelled drag (Esc) never reaches end(): stop drawing it.
    if (!app.editor.dragging) {
      connectDrag.active = false;
      return;
    }
    const from = app.store.object(connectDrag.from);
    if (!from) return;
    const target = connectDrag.target ? app.store.object(connectDrag.target) : undefined;
    if (target) ring(d, app, target.id, HILITE);
    d.poly(wireCurve(anchorOf(from), target ? anchorOf(target) : connectDrag.to, electricalSettings(app.store.data.settings).curvature), { stroke: { color: HILITE, width: 1.2, dash: [5, 3] } });
  },
});

/** Highlight a switch's circuit (its loads and partner switches) while it is selected. */
export function drawCircuit(app: App, id: string, d: DrawingBuilder): void {
  const o = app.store.object(id);
  if (!o) return;
  const px = 1 / Math.max(app.editor.zoom, 0.05);
  const role = deviceRole(o);
  const loads = role === 'switch' ? loadsOf(app, id) : new Set<string>();
  const switches = role === 'load' ? switchesOf(app, id) : [];
  for (const lid of loads) {
    const l = app.store.object(lid);
    if (l) d.circle(anchorOf(l), symbolRadius(l) + 2.5 * px, { stroke: { color: '#d97706', width: 1.5, dash: [3, 2] } });
  }
  for (const sid of switches) {
    const s = app.store.object(sid);
    if (s) d.circle(anchorOf(s), symbolRadius(s) + 2.5 * px, { stroke: { color: '#d97706', width: 1.5, dash: [3, 2] } });
  }
}

