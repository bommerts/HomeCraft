// What the plan holds, layer by layer and object by object, whether or not
// the layers are displayed: the registered drawers run for each floor (like
// printing does) and their primitives are grouped by layer and entity. Used
// by Active Layer Display Options (Used, Objects and the style columns, which
// must not depend on what is turned on) and by Edit > Delete Objects.
//
// Cached per plan revision; the screen display list (editor.prims) is left
// alone because it only holds what is visible.

import type { App } from '../app';
import { DrawingBuilder, type EntityRef, type Prim } from '../drawing';
import type { PlanStore } from '../model';
import { applyLayerOverrides } from '../plan-layers';
import { drawers } from '../registry';

export interface LayerStyle {
  /** Line colour of the layer's first stroked primitive. */
  color?: string;
  /** Fill colour of its first filled primitive. */
  fill?: string;
  /** Hatch fill (pattern) present. */
  hatch?: boolean;
  /** Line weight in px (the most common one). */
  weight?: number;
  /** Line style: Solid, Dashed... */
  lineStyle?: string;
  /** Text size in inches (the most common one). */
  textSize?: number;
}

export interface LayerUse {
  /** Distinct objects with something on the layer (all floors). */
  objects: number;
  /** Primitives drawn on the layer (all floors). */
  prims: number;
  /** Objects on the current floor. */
  objectsHere: number;
  style: LayerStyle;
}

export interface EntityUse {
  ref: EntityRef;
  /** Floors it is drawn on. */
  levels: Set<string>;
  /** Layers it draws on (the first is its primary layer). */
  layers: string[];
  /** Plan bounds of its primitives, per floor. */
  bounds: Map<string, { minX: number; minY: number; maxX: number; maxY: number }>;
}

export interface Inventory {
  layers: Map<string, LayerUse>;
  entities: Map<string, EntityUse>;
}

const keyOf = (r: EntityRef): string => `${r.type}:${r.id}`;

function dashName(dash: number[] | undefined): string {
  if (!dash || !dash.length) return 'Solid';
  if (dash.length >= 4) return 'Dash-Dot';
  return dash[0] <= 2 ? 'Dotted' : 'Dashed';
}

function primPoints(p: Prim): { x: number; y: number }[] {
  switch (p.k) {
    case 'poly':
      return p.pts;
    case 'arc':
      return [
        { x: p.c.x - p.r, y: p.c.y - p.r },
        { x: p.c.x + p.r, y: p.c.y + p.r },
      ];
    case 'text':
      return [p.at];
    case 'image':
      return [p.at, { x: p.at.x + p.w, y: p.at.y + p.h }];
    default:
      return [];
  }
}

/** Primitives of one floor from every drawer (no ghosts, no lock filtering). */
export function floorPrims(app: App, levelId: string): Prim[] {
  const level = app.store.level(levelId);
  if (!level) return [];
  const d = new DrawingBuilder();
  const zoom = app.editor?.zoom ?? 1;
  for (const dr of drawers.sorted()) {
    if (dr.id === 'layer-locks') continue;
    try {
      dr.draw(app, d, level, { ghost: false, print: false, zoom });
    } catch {
      // the editor reports failing drawers
    }
  }
  applyLayerOverrides(app.store.data, d.prims);
  return d.prims;
}

let cache: { store: PlanStore; key: string; inv: Inventory } | null = null;

/** The plan's inventory (all floors), cached until the plan changes. */
export function planInventory(app: App): Inventory {
  const key = `${app.store.revision}|${app.levelId}|${app.store.data.levels.length}`;
  if (cache?.store === app.store && cache.key === key) return cache.inv;
  const layers = new Map<string, LayerUse>();
  const entities = new Map<string, EntityUse>();
  const weights = new Map<string, Map<number, number>>();
  const texts = new Map<string, Map<number, number>>();
  const objectsOn = new Map<string, Set<string>>();
  const objectsHere = new Map<string, Set<string>>();
  const bump = (m: Map<string, Map<number, number>>, layer: string, v: number): void => {
    const c = m.get(layer) ?? new Map<number, number>();
    c.set(v, (c.get(v) ?? 0) + 1);
    m.set(layer, c);
  };
  for (const level of app.store.data.levels) {
    for (const p of floorPrims(app, level.id)) {
      let use = layers.get(p.layer);
      if (!use) {
        use = { objects: 0, prims: 0, objectsHere: 0, style: {} };
        layers.set(p.layer, use);
      }
      use.prims++;
      const st = use.style;
      const stroke = 'stroke' in p ? p.stroke : undefined;
      if (stroke) {
        if (!st.color && stroke.color && stroke.color !== 'none' && stroke.color !== 'transparent') st.color = stroke.color;
        bump(weights, p.layer, stroke.width ?? 1);
        if (!st.lineStyle) st.lineStyle = dashName(stroke.dash);
      }
      const fill = 'fill' in p ? p.fill : undefined;
      if (!st.fill && typeof fill === 'string' && fill !== 'none' && fill !== 'transparent') st.fill = fill;
      if (p.k === 'poly' && p.hatch) st.hatch = true;
      if (p.k === 'text') {
        if (!st.color && p.color) st.color = p.color;
        bump(texts, p.layer, p.size);
      }
      if (!p.ref) continue;
      const k = keyOf(p.ref);
      let e = entities.get(k);
      if (!e) {
        e = { ref: { type: p.ref.type, id: p.ref.id }, levels: new Set(), layers: [], bounds: new Map() };
        entities.set(k, e);
      }
      e.levels.add(level.id);
      if (!e.layers.includes(p.layer)) e.layers.push(p.layer);
      const b = e.bounds.get(level.id) ?? { minX: Infinity, minY: Infinity, maxX: -Infinity, maxY: -Infinity };
      for (const q of primPoints(p)) {
        b.minX = Math.min(b.minX, q.x);
        b.minY = Math.min(b.minY, q.y);
        b.maxX = Math.max(b.maxX, q.x);
        b.maxY = Math.max(b.maxY, q.y);
      }
      e.bounds.set(level.id, b);
      const on = objectsOn.get(p.layer) ?? new Set<string>();
      on.add(k);
      objectsOn.set(p.layer, on);
      if (level.id === app.levelId) {
        const here = objectsHere.get(p.layer) ?? new Set<string>();
        here.add(k);
        objectsHere.set(p.layer, here);
      }
    }
  }
  const most = (m: Map<number, number> | undefined): number | undefined => {
    if (!m) return undefined;
    let best: number | undefined;
    let n = -1;
    for (const [v, c] of m) if (c > n) [best, n] = [v, c];
    return best;
  };
  for (const [id, use] of layers) {
    use.objects = objectsOn.get(id)?.size ?? 0;
    use.objectsHere = objectsHere.get(id)?.size ?? 0;
    use.style.weight = most(weights.get(id));
    use.style.textSize = most(texts.get(id));
  }
  const inv = { layers, entities };
  cache = { store: app.store, key, inv };
  return inv;
}
