// User-defined layers and per-object layers (Chief: every Specification
// dialog has a LAYER panel where the object can be put on any layer, and
// layers can be created in Layer Display Options [M p.206]).
//
// - plan.userLayers: layers the user made, registered as layers (group
//   "User Defined", id "user:<id>") so layer sets, the 2D/3D visibility
//   columns and printing treat them like built-in ones.
// - plan.objectLayers: "<type>:<id>" -> layer id. Every 2D prim and 3D mesh
//   of that entity is drawn on that layer instead of its default one.
// - A Layer section for every entity type (its Specification dialog's LAYER
//   panel): pick the layer, or make a new one; plus the Layer Painter and
//   Layer Eyedropper tools.

import type { App } from './app';
import type { EntityRef, Prim } from './drawing';
import { newId, registerNormalizer, type PlanData } from './model';
import { entityTypes, layers, registerLayer, registerProps, registerTool, type Field, type Layer } from './registry';
import { hitTest } from './render2d';

export interface UserLayer {
  id: string;
  name: string;
  /** Shown in 2D by default (layer sets may override). Default true. */
  visible?: boolean;
  /** Shown in 3D by default. Default true. */
  visible3d?: boolean;
}

declare module './model' {
  interface PlanData {
    /** Layers made by the user (Chief: New Layer in Layer Display Options). */
    userLayers?: UserLayer[];
    /** "<entity type>:<entity id>" -> layer id the entity is drawn on instead of its default layer. */
    objectLayers?: Record<string, string>;
  }
}

export const USER_LAYER_GROUP = 'User Defined';
const PREFIX = 'user:';
const refKey = (r: EntityRef): string => `${r.type}:${r.id}`;

/** The layer an entity was put on, when it is not its default one. */
export function layerOverride(d: PlanData, ref: EntityRef | undefined | null): string | undefined {
  if (!ref) return undefined;
  return d.objectLayers?.[refKey(ref)];
}

/** Each entity's default layer as last drawn (the first prim's layer before overrides), by "<type>:<id>". */
const drawnLayers = new Map<string, string>();

/** Forget remembered default layers (e.g. when loading a different plan). */
export function clearDrawnLayers(): void {
  drawnLayers.clear();
}

/**
 * Put the prims of entities that have a layer of their own on that layer
 * (core/editor2d runs it on every display list). Remembers each entity's
 * default layer for the Layer panel.
 */
export function applyLayerOverrides(d: PlanData, prims: Prim[]): void {
  const over = d.objectLayers;
  const hasOver = !!over && Object.keys(over).length > 0;
  const seen = new Set<string>();
  for (const p of prims) {
    if (!p.ref) continue;
    const k = refKey(p.ref);
    if (!seen.has(k)) {
      seen.add(k);
      drawnLayers.set(k, p.layer);
    }
    if (hasOver) {
      const l = over![k];
      if (l) p.layer = l;
    }
  }
}

/** The layer an entity is drawn on by default (without an override). */
export function defaultLayerOf(app: App, ref: EntityRef): string | undefined {
  try {
    const own = entityTypes.get(ref.type)?.layerOf?.(app, ref.id);
    if (typeof own === 'string') return own;
    if (Array.isArray(own) && own.length) return own[0];
  } catch {
    // fall back to what was drawn
  }
  return drawnLayers.get(refKey(ref));
}

// ---------------------------------------------------------------- user layers in the registry

let registered = new Set<string>();
let signature = '';

/** Register the plan's user layers as layers (and drop ones that were deleted). Cheap when nothing changed. */
export function syncUserLayers(d: PlanData): void {
  const list = d.userLayers ?? [];
  const sig = JSON.stringify(list);
  if (sig === signature) return;
  signature = sig;
  const next = new Set<string>();
  list.forEach((u, i) => {
    const id = PREFIX + u.id;
    next.add(id);
    const cur = layers.get(id);
    const want: Layer = { id, name: u.name, group: USER_LAYER_GROUP, order: 1000 + i, visible: u.visible !== false, visible3d: u.visible3d !== false, has3d: true };
    if (!cur || cur.name !== want.name || cur.order !== want.order || cur.visible !== want.visible || cur.visible3d !== want.visible3d) registerLayer(want);
  });
  for (const id of registered) if (!next.has(id)) layers.remove(id);
  registered = next;
}

/** Add a user layer to the plan (inside a commit). Returns its layer id. */
export function addUserLayer(d: PlanData, name: string): string {
  const u: UserLayer = { id: newId('ul'), name: name.trim() || 'New Layer' };
  d.userLayers = [...(d.userLayers ?? []), u];
  return PREFIX + u.id;
}

export function isUserLayer(id: string): boolean {
  return id.startsWith(PREFIX);
}

// Keep overrides consistent: drop the ones naming a layer that no longer exists
// (a user layer deleted) or an entity that is gone.
registerNormalizer((d) => {
  const over = d.objectLayers;
  if (d.userLayers && !d.userLayers.length) delete d.userLayers;
  if (!over) return;
  const users = new Set((d.userLayers ?? []).map((u) => PREFIX + u.id));
  const walls = new Set(d.walls.map((w) => w.id));
  const openings = new Set(d.openings.map((o) => o.id));
  const objects = new Set(d.objects.map((o) => o.id));
  const tags = new Set(d.roomTags.map((t) => t.id));
  for (const [k, layer] of Object.entries(over)) {
    const [type, ...rest] = k.split(':');
    const id = rest.join(':');
    const gone =
      (isUserLayer(layer) && !users.has(layer)) ||
      (type === 'wall' && !walls.has(id)) ||
      (type === 'opening' && !openings.has(id)) ||
      (type === 'object' && !objects.has(id)) ||
      (type === 'room' && !tags.has(id) && !id.startsWith('auto:'));
    if (gone) delete over[k];
  }
  if (!Object.keys(over).length) delete d.objectLayers;
});

// ---------------------------------------------------------------- the Layer panel

function layerOptions(): { value: string; label: string }[] {
  return layers
    .all()
    .filter((l) => l.id !== 'overlay')
    .sort((a, b) => (a.group ?? '').localeCompare(b.group ?? '') || (a.order ?? 0) - (b.order ?? 0) || a.name.localeCompare(b.name))
    .map((l) => ({ value: l.id, label: l.group ? `${l.group}: ${l.name}` : l.name }));
}

/** Put entities on a layer (null = back on their default layer), as one undo step. */
export function setEntityLayer(app: App, refs: EntityRef[], layer: string | null): void {
  app.store.commit((d) => {
    const over = { ...(d.objectLayers ?? {}) };
    for (const r of refs) {
      const def = defaultLayerOf(app, r);
      if (!layer || layer === def) delete over[refKey(r)];
      else over[refKey(r)] = layer;
    }
    d.objectLayers = over;
  }, 'Change Layer');
}

let layerDialogBusy = false;

async function newLayerFor(app: App, refs: EntityRef[]): Promise<string | null> {
  if (layerDialogBusy) return null;
  layerDialogBusy = true;
  try {
    const name = await app.ui.prompt('Name of the new layer:', 'New Layer');
    if (name === null) return null;
    let created: string | null = null;
    app.store.commit((d) => {
      const id = addUserLayer(d, name);
      created = id;
      if (refs.length) {
        const over = { ...(d.objectLayers ?? {}) };
        for (const r of refs) over[refKey(r)] = id;
        d.objectLayers = over;
      }
    }, 'New Layer');
    syncUserLayers(app.store.data);
    app.ui.refreshPanels();
    return created;
  } finally {
    layerDialogBusy = false;
  }
}

async function renameLayer(app: App, layerId: string): Promise<void> {
  if (layerDialogBusy) return;
  const u = app.store.data.userLayers?.find((x) => PREFIX + x.id === layerId);
  if (!u) return;
  layerDialogBusy = true;
  try {
    const name = await app.ui.prompt('New name for the layer:', u.name);
    if (!name?.trim()) return;
    app.store.commit((d) => {
      d.userLayers = (d.userLayers ?? []).map((x) => (x.id === u.id ? { ...x, name: name.trim() } : x));
    }, 'Rename Layer');
    syncUserLayers(app.store.data);
    app.ui.refreshPanels();
  } finally {
    layerDialogBusy = false;
  }
}

async function deleteLayer(app: App, layerId: string): Promise<void> {
  if (layerDialogBusy) return;
  const u = app.store.data.userLayers?.find((x) => PREFIX + x.id === layerId);
  if (!u) return;
  layerDialogBusy = true;
  try {
    const n = Object.values(app.store.data.objectLayers ?? {}).filter((l) => l === layerId).length;
    const ok = await app.ui.confirm(`Delete the layer "${u.name}"?${n ? ` ${n} object${n === 1 ? '' : 's'} on it go back to their default layers.` : ''}`, 'Delete');
    if (!ok) return;
    app.store.commit((d) => {
      d.userLayers = (d.userLayers ?? []).filter((x) => x.id !== u.id);
    }, 'Delete Layer');
    syncUserLayers(app.store.data);
    app.ui.refreshPanels();
  } finally {
    layerDialogBusy = false;
  }
}

registerProps({
  id: 'core.layer',
  type: '*',
  order: 900,
  sections(app, ref) {
    const d = app.store.data;
    const def = defaultLayerOf(app, ref);
    const cur = layerOverride(d, ref);
    const defName = def ? layers.get(def)?.name ?? def : 'its usual layer';
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Layer',
        value: cur ?? '',
        options: [{ value: '', label: `Default (${defName})` }, ...layerOptions().filter((o) => o.value !== def)],
        set: (v) => {
          // Specification dialogs merge sections per selected object; the ref is this one.
          setEntityLayer(app, [ref], v || null);
        },
      },
      {
        kind: 'button',
        label: 'New Layer…',
        run: () => {
          const targets = app.selection.length > 1 && app.selection.some((r) => r.type === ref.type && r.id === ref.id) ? [...app.selection] : [ref];
          void newLayerFor(app, targets);
        },
      },
    ];
    if (cur && isUserLayer(cur)) {
      fields.push({ kind: 'button', label: 'Rename Layer…', run: () => void renameLayer(app, cur) });
      fields.push({ kind: 'button', label: 'Delete Layer…', run: () => void deleteLayer(app, cur) });
    }
    fields.push({ kind: 'button', label: 'Active Layer Display Options…', run: () => app.ui.sideWindows.show('layers') });
    return { title: 'Layer', panel: 'Layer', order: 900, fields };
  },
});

// ---------------------------------------------------------------- Layer Painter and Eyedropper

let paintLayer: string | null = null;

function paintLayerName(): string {
  return paintLayer ? layers.get(paintLayer)?.name ?? paintLayer : 'no layer chosen';
}

function hitRef(app: App, p: { x: number; y: number }): EntityRef | null {
  const zoom = Math.max(app.editor.zoom, 0.01);
  const prims = app.editor.prims.filter((q) => (q.pick ?? 0) > 0);
  return hitTest(prims, p, 4 / zoom, zoom)?.ref ?? null;
}

registerTool({
  id: 'layer-painter',
  label: 'Layer Painter',
  menu: 'Tools/Layer Settings',
  order: 20,
  cursor: 'cell',
  description: 'Click objects to put them on the chosen layer (choose it in the tool settings, or with the Layer Eyedropper).',
  hint: () => `Click objects to put them on the layer "${paintLayerName()}". Esc ends.`,
  activate(app) {
    if (!paintLayer) paintLayer = layerOptions().find((o) => isUserLayer(o.value))?.value ?? 'cad';
    app.ui.refreshPanels();
  },
  pointerDown(app, e) {
    if (e.button !== 0 || !paintLayer) return;
    const ref = hitRef(app, e.p);
    if (!ref) return;
    setEntityLayer(app, [ref], paintLayer);
    app.ui.toast(`Moved to the layer "${paintLayerName()}"`);
  },
  keyDown(app, e) {
    if (e.key !== 'Escape') return false;
    app.setTool('select');
    return true;
  },
  idleProps(app) {
    return [
      {
        title: 'Layer Painter',
        fields: [
          { kind: 'select', label: 'Layer', value: paintLayer ?? '', options: layerOptions(), set: (v) => (paintLayer = v) },
          {
            kind: 'button',
            label: 'New Layer…',
            run: () =>
              void newLayerFor(app, []).then((id) => {
                if (!id) return;
                paintLayer = id;
                app.ui.refreshPanels();
              }),
          },
        ],
      },
    ];
  },
});

registerTool({
  id: 'layer-eyedropper',
  label: 'Layer Eyedropper',
  menu: 'Tools/Layer Settings',
  order: 21,
  cursor: 'copy',
  description: "Click an object to pick up its layer for the Layer Painter.",
  hint: () => 'Click an object to use its layer with the Layer Painter. Esc ends.',
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const ref = hitRef(app, e.p);
    if (!ref) return;
    paintLayer = layerOverride(app.store.data, ref) ?? defaultLayerOf(app, ref) ?? null;
    app.ui.toast(`Layer Painter: "${paintLayerName()}"`);
    app.setTool('layer-painter');
  },
  keyDown(app, e) {
    if (e.key !== 'Escape') return false;
    app.setTool('select');
    return true;
  },
});
