// The 'cad-import' entity: imported DXF/DWG drawings placed on a level.
// Drawn on the 'cad-import' layer (Imported CAD), or with Layer Mapping on
// plan layers chosen per DXF layer ('cad:<name>' layers are created for
// them), so the plan's Layer Display Options control the linework. Select,
// move, rotate (R or the rotate handle), scale (corner handle or the Scale
// field), copy/paste, delete; per-DXF-layer visibility and display colours
// in the properties panel.

import type { App } from '../../core/app';
import type { DrawingBuilder, Prim, Stroke } from '../../core/drawing';
import { clone, newId, type PlanData } from '../../core/model';
import {
  layers as layerRegistry,
  registerDrawer,
  registerEntityType,
  registerHeavyKey,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerSnapPoints,
  type DragSession,
  type Field,
  type Handle,
  type PropSection,
  unregisterLayer,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import { fillColor, monoFill, paperSafe } from './color';
import { TEXT_CAP } from './dxf-writer';
import { CAD_LAYER, CAD_LAYER_PREFIX, corners, migrateCadColors, placement, planLayerOf, snapPointsOf, type CadData, type CadImport, type DashStyle } from './cad-model';
import { unitLabel } from './units';

export { CAD_LAYER } from './cad-model';
const PICK = 0.5;
const MONO = '#3d3d3d';

registerLayer({ id: CAD_LAYER, name: 'Imported CAD', group: 'CAD', order: 87 });
registerHeavyKey('cadData');

export function importsOf(d: PlanData): CadImport[] {
  return d.cadImports ?? [];
}

export function findImport(d: PlanData, id: string): CadImport | undefined {
  return d.cadImports?.find((i) => i.id === id);
}

export function dataOf(d: PlanData, imp: CadImport): CadData | undefined {
  return d.cadData?.[imp.src];
}

// ---------------------------------------------------------------------------
// Data hygiene

function cleanLayerMap(m: unknown): Record<string, string> | undefined {
  if (!m || typeof m !== 'object') return undefined;
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(m as Record<string, unknown>)) if (typeof v === 'string' && v) out[k] = v;
  return Object.keys(out).length ? out : undefined;
}

registerMigration((d) => {
  const data = d.cadData && typeof d.cadData === 'object' ? d.cadData : {};
  // Linework saved before white fills were kept white stored ACI 7 as white.
  for (const v of Object.values(data)) if (v && typeof v === 'object' && Array.isArray(v.shapes)) migrateCadColors(v);
  const levels = new Set(d.levels.map((l) => l.id));
  const firstLevel = d.levels.find((l) => l.kind === 'floor')?.id ?? d.levels[0]?.id ?? 'L1';
  d.cadImports = (Array.isArray(d.cadImports) ? d.cadImports : [])
    .filter((i) => i && typeof i === 'object' && data[i.src])
    .map((i) => ({
      ...i,
      id: String(i.id),
      levelId: levels.has(i.levelId) ? i.levelId : firstLevel,
      name: String(i.name ?? data[i.src].name ?? 'Drawing'),
      x: Number.isFinite(i.x) ? i.x : 0,
      y: Number.isFinite(i.y) ? i.y : 0,
      rotation: Number.isFinite(i.rotation) ? i.rotation : 0,
      scale: Number.isFinite(i.scale) && i.scale > 0 ? i.scale : 1,
      layerMap: cleanLayerMap(i.layerMap),
    }))
    .map((i) => {
      if (!i.layerMap) delete i.layerMap;
      return i;
    });
  // Linework no placed drawing uses any more (deleted before saving) is dropped on load,
  // when no undo step can bring the drawing back.
  const used = new Set(d.cadImports.map((i) => i.src));
  d.cadData = Object.fromEntries(Object.entries(data).filter(([k]) => used.has(k)));
  if (!d.cadImports.length) delete d.cadImports;
  if (!Object.keys(d.cadData).length) delete d.cadData;
});

// ---------------------------------------------------------------------------
// Plan layers created for mapped DXF layers

/** 'cad:<name>' layers this feature registered for the current plan. */
const createdLayers = new Set<string>();

/** Display name of a plan layer created for a DXF layer. */
export function createdLayerName(id: string): string {
  return id.slice(CAD_LAYER_PREFIX.length);
}

/**
 * Keep the layer registry in step with the plan: every 'cad:<name>' layer a
 * placed drawing maps to is listed in Layer Display Options (group Imported
 * CAD); ones no drawing uses any more (deleted, undone, another plan) go.
 */
export function syncCadLayers(d: PlanData): void {
  const wanted = new Set<string>();
  for (const imp of d.cadImports ?? []) for (const id of Object.values(imp.layerMap ?? {})) if (id.startsWith(CAD_LAYER_PREFIX)) wanted.add(id);
  for (const id of wanted) {
    if (createdLayers.has(id) && layerRegistry.get(id)) continue;
    if (layerRegistry.get(id) && !createdLayers.has(id)) continue;
    registerLayer({ id, name: createdLayerName(id), group: 'Imported CAD', order: 87.5 });
    createdLayers.add(id);
  }
  for (const id of [...createdLayers]) {
    if (wanted.has(id)) continue;
    unregisterLayer(id);
    createdLayers.delete(id);
  }
}

registerNormalizer((d) => {
  if (!d.cadImports) return;
  const levels = new Set(d.levels.map((l) => l.id));
  const before = d.cadImports.length;
  const kept = d.cadImports.filter((i) => levels.has(i.levelId) && !!d.cadData?.[i.src]);
  if (kept.length !== before) d.cadImports = kept;
});

// ---------------------------------------------------------------------------
// Drawing

const DASH: Record<DashStyle, number[]> = {
  dashed: [8, 4],
  hidden: [4, 3],
  center: [14, 3, 3, 3],
  dot: [1.5, 3],
};

/** Stroke width in px for a lineweight (1/100 mm); thin by default like CAD on screen. */
function widthPx(lw: number | undefined): number {
  if (lw === undefined || lw < 0) return 0.75;
  return Math.max(0.5, Math.min(2.5, lw / 25));
}

/**
 * Most primitives all CAD drawings on a level may add to the display list
 * (the plan's display list cannot grow past roughly 65,000 primitives).
 */
export const CAD_PRIM_BUDGET = 40000;

export interface DrawImportOptions {
  /** Screen px per inch: text too small to read on screen is skipped. Omit for print/export. */
  zoom?: number;
  /** Shared count of primitives still allowed; drawing stops at 0. */
  budget?: { left: number };
  /** Plan layers that are hidden (their DXF layers are skipped). */
  layerHidden?: (planLayer: string) => boolean;
}

/** Draw a placed drawing's visible linework (plan coordinates). Returns false if the budget ran out. */
export function drawImport(d: DrawingBuilder, imp: CadImport, data: CadData, opts: DrawImportOptions = {}): boolean {
  const budget = opts.budget ?? { left: Infinity };
  const minText = opts.zoom ? 2.5 / opts.zoom : 0;
  const T = placement(imp);
  const hidden = new Set(imp.hidden ?? []);
  const colorCache = new Map<string, string>();
  /** Lines and text: readable on paper (light lines from a dark-screen drawing are darkened). */
  const colorOf = (c: string): string => {
    if (imp.mono) return MONO;
    let v = colorCache.get(c);
    if (!v) colorCache.set(c, (v = paperSafe(c)));
    return v;
  };
  const fillCache = new Map<string, string>();
  /** Fills: exactly as defined (a white fill masks, a light grey one tones); grey in monochrome. */
  const fillOf = (c: string): string => {
    let v = fillCache.get(c);
    if (!v) fillCache.set(c, (v = imp.mono ? monoFill(c) : fillColor(c)));
    return v;
  };
  const rot = imp.rotation;
  const sc = imp.scale;
  // Each DXF layer's plan layer (Layer Mapping); prims keep their DXF layer name for DXF export.
  const planLayers = data.layers.map((l) => planLayerOf(imp, l.name));
  const tag = (name: string, planLayer: string, from: number): void => {
    for (let i = from; i < d.prims.length; i++) {
      const pr = d.prims[i] as Prim & { dxfLayer?: string };
      pr.dxfLayer = name;
      if (planLayer !== CAD_LAYER) pr.layer = planLayer;
    }
  };
  const layerVisible = data.layers.map((l, i) => !hidden.has(l.name) && !opts.layerHidden?.(planLayers[i]));
  for (const s of data.shapes) {
    if (!layerVisible[s.l]) continue;
    if (s.t === 'tx' && (s.h * sc) / TEXT_CAP < minText) continue;
    if (budget.left <= 0) return false;
    budget.left -= 1;
    const layer = data.layers[s.l];
    const raw = s.c ?? layer.color;
    const color = colorOf(raw);
    const dash = s.dash ?? layer.dash;
    const stroke: Stroke = { color, width: widthPx(s.lw ?? layer.lw) };
    if (dash) stroke.dash = DASH[dash];
    const start = d.prims.length;
    switch (s.t) {
      case 'pl': {
        const pts = [];
        for (let i = 0; i + 1 < s.p.length; i += 2) pts.push(T(s.p[i], s.p[i + 1]));
        if (s.fill) d.polygon(pts, { fill: fillOf(raw) });
        else if (s.h) {
          const angle = s.h[0] - (rot * 180) / Math.PI;
          d.polygon(pts, { hatch: { spacing: Math.max(s.h[1] * sc, 0.01), angle, color } });
        } else d.poly(pts, s.closed ? { stroke, closed: true } : { stroke });
        break;
      }
      case 'ci':
        d.circle(T(s.x, s.y), s.r * sc, s.fill ? { fill: fillOf(raw) } : { stroke });
        break;
      case 'ar':
        d.arc(T(s.x, s.y), s.r * sc, s.a0 + rot, s.a1 + rot, { stroke, ccw: true });
        break;
      case 'tx':
        d.text(T(s.x, s.y), s.s, {
          size: (s.h * sc) / TEXT_CAP,
          color,
          angle: (s.r ?? 0) + rot,
          align: s.ha === 'c' ? 'center' : s.ha === 'r' ? 'right' : 'left',
          baseline: s.va === 't' ? 'top' : s.va === 'm' ? 'middle' : 'bottom',
        });
        break;
      case 'pt': {
        const p = T(s.x, s.y);
        d.circle(p, 1.25 * Math.min(sc, 1) + 0.25, { fill: color });
        break;
      }
    }
    tag(layer.name, planLayers[s.l], start);
  }
  return true;
}

/** Drawings already reported as too large to show completely. */
const warnedLarge = new Set<string>();

registerDrawer({
  id: 'cad-import',
  order: 20,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const plan = app.store.data;
    const budget = { left: CAD_PRIM_BUDGET };
    for (const imp of importsOf(plan)) {
      if (imp.levelId !== level.id) continue;
      const data = dataOf(plan, imp);
      if (!data) continue;
      let complete = true;
      d.with({ layer: CAD_LAYER, ref: { type: 'cad-import', id: imp.id }, pick: PICK }, () => {
        // On screen, plan layers the active layer set hides are filtered from the display list
        // anyway: skipping them here saves the budget. (Print and export may use another layer set.)
        const layerHidden = imp.layerMap && !opts.print ? (l: string) => !app.isLayerVisible(l) : undefined;
        complete = drawImport(d, imp, data, { zoom: opts.print ? undefined : opts.zoom, budget, layerHidden });
      });
      if (!complete && !opts.print && !warnedLarge.has(imp.id)) {
        warnedLarge.add(imp.id);
        setTimeout(
          () =>
            app.ui.toast(
              `“${imp.name}” has more linework than the plan can show at once (${CAD_PRIM_BUDGET.toLocaleString()} entities per floor). Hide some of its layers to see the rest.`,
              'error',
            ),
          0,
        );
      }
    }
  },
});

registerSnapPoints({
  id: 'cad-import',
  points(app, levelId) {
    const out = [];
    for (const imp of importsOf(app.store.data)) {
      if (imp.levelId !== levelId) continue;
      const data = dataOf(app.store.data, imp);
      if (data) out.push(...snapPointsOf(imp, data, undefined, (name) => app.isLayerVisible(planLayerOf(imp, name))));
    }
    return out;
  },
});

// ---------------------------------------------------------------------------
// Entity

/** Rotate a placed drawing about a plan point (radians, clockwise on screen). */
function rotateAbout(imp: CadImport, angle: number, about: { x: number; y: number }): void {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = imp.x - about.x;
  const y = imp.y - about.y;
  imp.x = about.x + x * c - y * s;
  imp.y = about.y + x * s + y * c;
  imp.rotation = normAngle(imp.rotation + angle);
}

function normAngle(a: number): number {
  const t = Math.PI * 2;
  let r = ((a % t) + t) % t;
  if (r > Math.PI) r -= t;
  return Math.abs(r) < 1e-9 ? 0 : r;
}

/** Plan centre of a placed drawing. */
export function centreOf(imp: CadImport, data: CadData): { x: number; y: number } {
  return placement(imp)(data.w / 2, data.h / 2);
}

function rotateHandle(app: App, id: string): Handle | null {
  const imp = findImport(app.store.data, id);
  const data = imp && dataOf(app.store.data, imp);
  if (!imp || !data) return null;
  const px = 1 / Math.max(app.editor.zoom, 0.02);
  const T = placement(imp);
  // Above the middle of the top edge.
  const top = T(data.w / 2, 0);
  const dir = { x: Math.sin(imp.rotation), y: -Math.cos(imp.rotation) };
  const p = { x: top.x + dir.x * 26 * px, y: top.y + dir.y * 26 * px };
  return {
    p,
    kind: 'rotate',
    cursor: 'grab',
    drag(a: App, start): DragSession {
      const c = centreOf(imp, data);
      const startAngle = Math.atan2(start.y - c.y, start.x - c.x);
      const rot0 = imp.rotation;
      return {
        move(q, e) {
          const cur = findImport(a.store.data, id);
          if (!cur) return;
          let delta = Math.atan2(q.y - c.y, q.x - c.x) - startAngle;
          let target = rot0 + delta;
          if (!e.shift) target = Math.round(target / (Math.PI / 12)) * (Math.PI / 12);
          delta = target - cur.rotation;
          rotateAbout(cur, delta, c);
        },
      };
    },
  };
}

function scaleHandle(app: App, id: string): Handle | null {
  const imp = findImport(app.store.data, id);
  const data = imp && dataOf(app.store.data, imp);
  if (!imp || !data || data.w <= 0 || data.h <= 0) return null;
  const p = placement(imp)(data.w, data.h);
  return {
    p,
    kind: 'corner',
    cursor: 'nwse-resize',
    drag(a: App): DragSession {
      const o = { x: imp.x, y: imp.y };
      const s0 = imp.scale;
      const dx = p.x - o.x;
      const dy = p.y - o.y;
      const L2 = dx * dx + dy * dy;
      return {
        move(q) {
          const cur = findImport(a.store.data, id);
          if (!cur || L2 <= 0) return;
          const k = ((q.x - o.x) * dx + (q.y - o.y) * dy) / L2;
          cur.scale = Math.max(1e-4, s0 * k);
        },
      };
    },
  };
}

registerEntityType({
  id: 'cad-import',
  title: (app, id) => {
    const imp = findImport(app.store.data, id);
    return imp ? `CAD Drawing — ${imp.name}` : 'CAD Drawing';
  },
  exists: (app, id) => !!findImport(app.store.data, id),
  levelOf: (app, id) => findImport(app.store.data, id)?.levelId,
  remove(d, id) {
    if (d.cadImports) d.cadImports = d.cadImports.filter((i) => i.id !== id);
  },
  translate(d, id, delta) {
    const imp = findImport(d, id);
    if (!imp) return;
    imp.x += delta.x;
    imp.y += delta.y;
  },
  rotate(d, id, angle, about) {
    const imp = findImport(d, id);
    if (imp) rotateAbout(imp, angle, about);
  },
  copy(app, id) {
    const imp = findImport(app.store.data, id);
    return imp ? clone(imp) : null;
  },
  paste(d, raw, levelId, delta) {
    const src = raw as CadImport;
    if (!src?.src || !d.cadData?.[src.src]) return null;
    const id = newId('cad');
    d.cadImports = [...(d.cadImports ?? []), { ...clone(src), id, levelId, x: src.x + delta.x, y: src.y + delta.y }];
    return id;
  },
  handles(app, id) {
    return [rotateHandle(app, id), scaleHandle(app, id)].filter((h): h is Handle => !!h);
  },
  overlay(app, id, d) {
    const imp = findImport(app.store.data, id);
    const data = imp && dataOf(app.store.data, imp);
    if (!imp || !data) return;
    const c = corners(imp, data);
    const color = '#2f7de1';
    d.polygon(c, { stroke: { color, width: 1, dash: [5, 4] } });
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    // Overall size along the top and left edges.
    const label = { px: 11, bold: true, color, bg: 'rgba(255,255,255,0.92)' } as const;
    const n = { x: Math.sin(imp.rotation), y: -Math.cos(imp.rotation) };
    const mid = (p: { x: number; y: number }, q: { x: number; y: number }, off: number): { x: number; y: number } => ({
      x: (p.x + q.x) / 2 + n.x * off,
      y: (p.y + q.y) / 2 + n.y * off,
    });
    d.text(mid(c[0], c[1], 12 * px), formatLength(data.w * imp.scale), { ...label, angle: uprightAngle(imp.rotation) });
    const m = { x: -Math.cos(imp.rotation), y: -Math.sin(imp.rotation) };
    d.text({ x: (c[0].x + c[3].x) / 2 + m.x * 14 * px, y: (c[0].y + c[3].y) / 2 + m.y * 14 * px }, formatLength(data.h * imp.scale), {
      ...label,
      angle: uprightAngle(imp.rotation + Math.PI / 2),
    });
  },
  open(app) {
    app.ui.showPanel('properties');
  },
});

/** A text angle that keeps text readable (never upside down). */
function uprightAngle(a: number): number {
  let r = normAngle(a);
  if (r > Math.PI / 2) r -= Math.PI;
  if (r < -Math.PI / 2) r += Math.PI;
  return r;
}

// ---------------------------------------------------------------------------
// Properties

/** Actions provided by the dialogs module (avoids an import cycle). */
export const cadActions = {
  convertToWalls: (_app: App, _id?: string): void => {},
  mapLayers: (_app: App, _id: string): void => {},
};

/** Name of a plan layer for display. */
export function planLayerName(id: string): string {
  return layerRegistry.get(id)?.name ?? (id.startsWith(CAD_LAYER_PREFIX) ? createdLayerName(id) : id);
}

function editImport(app: App, id: string, fn: (imp: CadImport, d: PlanData) => void): void {
  app.store.commit((d) => {
    const imp = findImport(d, id);
    if (imp) fn(imp, d);
  });
}

function layerList(app: App, imp: CadImport, data: CadData): (el: HTMLElement) => void {
  return (el) => {
    const counts = new Map<number, number>();
    for (const s of data.shapes) counts.set(s.l, (counts.get(s.l) ?? 0) + 1);
    const hidden = new Set(imp.hidden ?? []);
    const list = document.createElement('div');
    list.className = 'cadx-layer-list';
    data.layers.forEach((l, i) => {
      const row = document.createElement('label');
      row.className = 'cadx-layer-row';
      const cb = document.createElement('input');
      cb.type = 'checkbox';
      cb.checked = !hidden.has(l.name);
      cb.addEventListener('keydown', (e) => e.stopPropagation());
      cb.addEventListener('change', () => {
        editImport(app, imp.id, (x) => {
          const h = new Set(x.hidden ?? []);
          if (cb.checked) h.delete(l.name);
          else h.add(l.name);
          if (h.size) x.hidden = [...h];
          else delete x.hidden;
        });
      });
      const sw = document.createElement('span');
      sw.className = 'cadx-swatch';
      sw.style.background = imp.mono ? MONO : fillColor(l.color); // the layer's own colour, as in AutoCAD's layer list
      const name = document.createElement('span');
      name.className = 'cadx-layer-name';
      name.textContent = l.name;
      name.title = l.name;
      if (imp.layerMap) {
        // The plan layer it is drawn on (Layer Mapping).
        const target = document.createElement('span');
        target.className = 'cadx-layer-target';
        target.textContent = planLayerName(planLayerOf(imp, l.name));
        name.append(target);
      }
      const count = document.createElement('span');
      count.className = 'cadx-layer-count';
      count.textContent = String(counts.get(i) ?? 0);
      row.append(cb, sw, name, count);
      list.append(row);
    });
    el.append(list);
  };
}

registerProps({
  id: 'cad-import',
  type: 'cad-import',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const imp = findImport(app.store.data, ref.id);
    const data = imp && dataOf(app.store.data, imp);
    if (!imp || !data) return null;
    const levels = app.store.data.levels;
    const fields: Field[] = [
      { kind: 'text', label: 'Name', value: imp.name, set: (v) => editImport(app, imp.id, (x) => (x.name = v.trim() || x.name)) },
      { kind: 'info', label: 'Source', value: `${data.name} (${unitLabel(data.units).toLowerCase()})` },
      { kind: 'info', label: 'Size', value: `${formatLength(data.w * imp.scale)} × ${formatLength(data.h * imp.scale)}` },
      { kind: 'info', label: 'Entities', value: (data.count ?? data.shapes.length).toLocaleString() },
      { kind: 'length', label: 'X (top-left)', value: imp.x, set: (v) => editImport(app, imp.id, (x) => (x.x = v)) },
      { kind: 'length', label: 'Y (top-left)', value: imp.y, set: (v) => editImport(app, imp.id, (x) => (x.y = v)) },
      {
        kind: 'angle',
        label: 'Rotation',
        value: (imp.rotation * 180) / Math.PI,
        set: (deg) =>
          editImport(app, imp.id, (x) => {
            const c = centreOf(x, data);
            rotateAbout(x, (deg * Math.PI) / 180 - x.rotation, c);
          }),
      },
      {
        kind: 'number',
        label: 'Scale',
        value: imp.scale,
        min: 0.0001,
        max: 10000,
        step: 0.01,
        unit: '×',
        set: (v) => editImport(app, imp.id, (x) => (x.scale = v)),
      },
      {
        kind: 'select',
        label: 'Colours',
        value: imp.mono ? 'mono' : 'drawing',
        options: [
          { value: 'drawing', label: 'Drawing colours' },
          { value: 'mono', label: 'Monochrome' },
        ],
        set: (v) => editImport(app, imp.id, (x) => (v === 'mono' ? (x.mono = true) : delete x.mono)),
      },
      {
        kind: 'select',
        label: 'Floor',
        value: imp.levelId,
        options: levels.map((l) => ({ value: l.id, label: l.name })),
        set: (v) => {
          editImport(app, imp.id, (x) => (x.levelId = v));
          app.select({ type: 'cad-import', id: imp.id });
        },
      },
      {
        kind: 'info',
        label: 'Plan layers',
        value: !imp.layerMap
          ? 'Imported CAD'
          : (() => {
              const used = new Set(data.layers.map((l) => planLayerOf(imp, l.name)));
              return used.size === 1 ? planLayerName([...used][0]) : `${used.size} layers (mapped per DXF layer)`;
            })(),
      },
      { kind: 'button', label: 'Layer Mapping…', run: () => cadActions.mapLayers(app, imp.id) },
      { kind: 'button', label: 'Convert CAD to Walls…', primary: true, run: () => cadActions.convertToWalls(app, imp.id) },
      { kind: 'button', label: 'Delete drawing', danger: true, run: () => app.editor.deleteSelection() },
    ];
    const hiddenCount = (imp.hidden ?? []).length;
    return [
      { title: 'CAD Drawing', order: 0, fields },
      {
        title: `DXF Layers (${data.layers.length - hiddenCount} of ${data.layers.length} shown)`,
        order: 1,
        fields: [
          { kind: 'custom', render: layerList(app, imp, data) },
          {
            kind: 'button',
            label: 'Show all layers',
            run: () => editImport(app, imp.id, (x) => delete x.hidden),
          },
          {
            kind: 'button',
            label: 'Hide all layers',
            run: () => editImport(app, imp.id, (x) => (x.hidden = data.layers.map((l) => l.name))),
          },
        ],
      },
    ];
  },
});
