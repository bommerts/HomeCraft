// The furniture library's item definitions: a thin wrapper around
// registerCatalogItem that gives every item a parametric 3D builder (Model,
// merged + cached per slot) and a plan-symbol drawer (Sym), and keeps a list
// of everything registered for the tests.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { registerCatalogItem, type CatalogItem, type Field, type LightSpec } from '../../core/registry';
import type {} from '../fixtures/hosting';
import { Model } from './mesh';
import { Pen } from './pen';

export const FURNITURE_LAYER = 'furniture';

/** A Pen that also knows the object's size and options. */
export class Sym extends Pen {
  readonly W: number;
  readonly D: number;
  readonly H: number;
  constructor(
    d: DrawingBuilder,
    local: (p: Vec2) => Vec2,
    readonly o: PlacedObject,
  ) {
    super(d, local);
    this.W = Math.max(o.width, 0.5);
    this.D = Math.max(o.depth, 0.5);
    this.H = Math.max(o.height, 0.5);
  }
  prop<T extends string | number | boolean>(key: string, def: T): T {
    const v = this.o.props?.[key];
    return typeof v === typeof def ? (v as T) : def;
  }
}

export interface ItemDef {
  id: string;
  name: string;
  category: string;
  width: number;
  depth: number;
  height: number;
  elevation?: number;
  mount?: CatalogItem['mount'];
  layer?: string;
  slots: Record<string, string>;
  defaultProps?: Record<string, unknown>;
  keywords?: string[];
  /** 3D model in local inches (see Model). */
  build(m: Model): void;
  /** Plan symbol in local inches (see Sym). */
  draw(s: Sym): void;
  props?(app: App, o: PlacedObject): Field[];
  lights?(o: PlacedObject): LightSpec[];
  /** Scale the finished model to exactly the object's box (organic shapes: cars, plants). */
  fit?: boolean;
  /**
   * Test hints: 'back' = the tall part (seat back, headboard) is at the back (-Z);
   * 'wall' = the back face is flat against the wall plane at -depth/2.
   */
  front?: 'back' | 'wall';
  /** Floor coverings (rugs): kept first in the plan's object list so other furniture draws over them. */
  underlay?: boolean;
  /** Chief's Special Placement: 'sits' = Sits on Cabinet or Table (lamps, vases, books; see fixtures/hosting.ts). */
  special?: CatalogItem['special'];
  /** Height of the top things sit on when it is not the full height (a dressing table under its mirror); false: nothing sits on it. */
  surface?: CatalogItem['surface'];
}

/** Everything this feature registered, in registration order (tests iterate it). */
export const furnitureItems: (CatalogItem & { def: ItemDef })[] = [];

/** Catalog ids of floor coverings (see ItemDef.underlay). */
export const underlayIds = new Set<string>();

export function defineItem(def: ItemDef): void {
  const item: CatalogItem & { def: ItemDef } = {
    id: def.id,
    name: def.name,
    category: def.category,
    width: def.width,
    depth: def.depth,
    height: def.height,
    elevation: def.elevation,
    mount: def.mount,
    layer: def.layer ?? FURNITURE_LAYER,
    slots: def.slots,
    defaultProps: def.defaultProps,
    keywords: def.keywords,
    symbol: (d, o, local) => def.draw(new Sym(d, local, o)),
    model: (o, kit) => Model.cached(o, kit, (m) => def.build(m), { fit: def.fit }),
    props: def.props,
    lights: def.lights,
    special: def.special,
    surface: def.surface,
    def,
  };
  furnitureItems.push(item);
  if (def.underlay) underlayIds.add(def.id);
  registerCatalogItem(item);
}

// ---------------------------------------------------------------------------
// Item options

/** Edit one placed object as an undoable step. */
export function editObject(app: App, id: string, fn: (o: PlacedObject) => void): void {
  app.store.commit((d) => {
    const o = d.objects.find((x) => x.id === id);
    if (o) fn(o);
  });
}

/** Set one item option (o.props[key]) as an undoable step. */
export function setProp(app: App, id: string, key: string, value: unknown): void {
  editObject(app, id, (o) => (o.props = { ...(o.props ?? {}), [key]: value }));
}

export function propOf<T extends string | number | boolean>(o: PlacedObject, key: string, def: T): T {
  const v = o.props?.[key];
  return typeof v === typeof def ? (v as T) : def;
}
