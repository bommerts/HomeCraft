// Where the Library Browser's items come from and what choosing one does:
// library objects (core/catalog), door and window styles (the openings and
// door-window-library features) and materials (the materials feature's
// painter and swatches). This is the one place the browser reaches into
// feature code, so the browser itself stays generic. main.ts imports the
// browser after ./features, so these imports never change the features' load order.

import type { App } from '../app';
import { itemThumbnail, startPlacing } from '../catalog';
import { closestOnSegment } from '../geometry';
import { catalog, commands, materialDefs, openingStyles, type OpeningStyle } from '../registry';
import { formatLength } from '../units';
import { startPlacingOpening } from '../../features/openings/index';
import { elevationSvg } from '../../features/door-window-library/elevation';
import { applyStyle } from '../../features/door-window-library/props';
import { specs, type StyleSpec } from '../../features/door-window-library/styles';
import { CUSTOM_CATEGORY } from '../../features/materials/custom';
import { setActiveMaterial } from '../../features/materials/state';
import { swatchURL } from '../../features/materials/thumbs';
import { libraryItemActions } from '../../features/materials/user-library';
import { materialPath, objectPath, openingPath, type LibItem } from './library-data';
import { objectThumbnail3d } from './library-thumbs3d';

/** Every library item, from the live registries. */
export function collectItems(): LibItem[] {
  const out: LibItem[] = [];
  for (const it of catalog.all()) {
    out.push({
      key: `obj:${it.id}`,
      id: it.id,
      name: it.name,
      kind: 'object',
      catalog: 'core',
      path: objectPath(it.category),
      size: `${formatLength(it.width)} × ${formatLength(it.depth)} × ${formatLength(it.height)}`,
      keywords: it.keywords ?? [],
    });
  }
  for (const s of openingStyles.all()) {
    const p = openingPath(s.category, s.kind);
    out.push({
      key: `open:${s.id}`,
      id: s.id,
      name: s.label,
      kind: p.kind,
      catalog: 'core',
      path: p.path,
      size: `${formatLength(s.defaults.width)} × ${formatLength(s.defaults.height)}`,
      keywords: specs.get(s.id)?.keywords ?? [],
    });
  }
  for (const m of materialDefs.all()) {
    const p = materialPath(m.category, CUSTOM_CATEGORY);
    out.push({
      key: `mat:${m.id}`,
      id: m.id,
      name: m.name,
      kind: 'material',
      catalog: p.catalog,
      path: p.path,
      size: m.tile && m.texture ? `tile ${formatLength(m.tile[0])} × ${formatLength(m.tile[1])}` : undefined,
      keywords: [],
    });
  }
  return out;
}

/** Bump when a registry the browser shows changes. */
export function onSourcesChange(fn: () => void): void {
  catalog.onChange(fn);
  openingStyles.onChange(fn);
  materialDefs.onChange(fn);
}

function specForStyle(s: OpeningStyle): StyleSpec {
  return (
    specs.get(s.id) ?? {
      id: s.id,
      kind: s.kind,
      label: s.label,
      category: s.category ?? 'Other',
      order: s.order ?? 0,
      defaults: s.defaults,
      family: s.kind === 'window' ? 'win-fixed' : s.kind === 'door' ? 'hinged' : 'cased',
      cost: 0,
    }
  );
}

const svgCache = new Map<string, string>();

/**
 * Fill `host` with the item's thumbnail at `size` px: the plan symbol of an
 * object, the elevation of a door or window, a material swatch.
 */
export function fillThumb(host: HTMLElement, it: LibItem, size: number): void {
  host.replaceChildren();
  try {
    if (it.kind === 'object') {
      const item = catalog.get(it.id);
      if (!item) return;
      const img = document.createElement('img');
      img.alt = '';
      img.width = img.height = size;
      // Small list rows keep the plan symbol; tiles and the preview show the rendered 3D model.
      if (size < 32) img.src = itemThumbnail(item, size);
      else {
        const url = objectThumbnail3d(item, size, (u) => {
          img.classList.remove('lb-thumb-pending');
          img.src = u ?? itemThumbnail(item, size);
        });
        if (url === undefined) img.classList.add('lb-thumb-pending');
        else img.src = url ?? itemThumbnail(item, size);
      }
      host.append(img);
    } else if (it.kind === 'material') {
      const def = materialDefs.get(it.id);
      if (!def) return;
      const img = document.createElement('img');
      img.alt = '';
      img.width = img.height = size;
      const url = swatchURL(def, size, (u) => {
        if (u) img.src = u;
      });
      if (url) img.src = url;
      else img.style.background = def.color ?? '#ddd';
      host.append(img);
    } else {
      const s = openingStyles.get(it.id);
      if (!s) return;
      const key = `${it.id}:${size}`;
      let svg = svgCache.get(key);
      if (!svg) {
        svg = elevationSvg(specForStyle(s), null, size, size);
        svgCache.set(key, svg);
      }
      host.innerHTML = svg;
    }
  } catch (err) {
    console.warn('Library thumbnail failed', it.key, err);
  }
}

openingStyles.onChange(() => svgCache.clear());

/** Detail rows for the preview pane. */
export function itemDetails(it: LibItem): [string, string][] {
  const rows: [string, string][] = [];
  if (it.kind === 'object') {
    const item = catalog.get(it.id);
    if (item?.mount) rows.push(['Placement', item.mount === 'wall' ? 'Wall mounted' : item.mount === 'ceiling' ? 'Ceiling mounted' : 'On the floor']);
    if (item?.elevation) rows.push(['Elevation', formatLength(item.elevation)]);
  } else if (it.kind !== 'material') {
    const s = openingStyles.get(it.id);
    if (s && s.defaults.sill) rows.push(['Floor to Bottom', formatLength(s.defaults.sill)]);
    const note = specs.get(it.id)?.note;
    if (note) rows.push(['Notes', note]);
  } else {
    const def = materialDefs.get(it.id);
    if (def?.color) rows.push(['Color', def.color]);
  }
  return rows;
}

/** Selected doors/windows (choosing a style replaces theirs, like Chief's Replace From Library). */
function selectedOpenings(app: App): string[] {
  return app.selection.filter((r) => r.type === 'opening' && app.store.opening(r.id)).map((r) => r.id);
}

/** Selected library objects (furniture, fixtures, appliances, cabinets...): choosing an object replaces them. */
export function selectedObjects(app: App): string[] {
  if (!app.selection.length) return [];
  const out: string[] = [];
  for (const r of app.selection) {
    if (r.type === 'object' && app.store.object(r.id)) out.push(r.id);
  }
  return out;
}

export function replacesSelection(app: App, it: LibItem): boolean {
  if (it.kind === 'object') return selectedObjects(app).length > 0;
  return (it.kind === 'door' || it.kind === 'window' || it.kind === 'doorway') && selectedOpenings(app).length > 0;
}

/** How many selected objects a library item of this kind would replace (Library Browser hint). */
export function replaceCount(app: App, kind: LibItem['kind'] | 'any'): number {
  if (kind === 'object') return selectedObjects(app).length;
  if (kind === 'material') return 0;
  if (kind === 'any') return selectedObjects(app).length + selectedOpenings(app).length;
  return selectedOpenings(app).length;
}

/**
 * Replace From Library for library objects [M p.996]: each selected object
 * becomes the chosen item, keeping its position, rotation, mirroring, floor
 * and layer; it takes the item's default size, height above the floor and
 * options. An object whose back is against a wall keeps its back there.
 */
export function replaceObjects(app: App, ids: string[], itemId: string): number {
  const item = catalog.get(itemId);
  if (!item) return 0;
  let n = 0;
  app.store.commit((d) => {
    for (const id of ids) {
      const o = d.objects.find((x) => x.id === id);
      if (!o) continue;
      const level = d.levels.find((l) => l.id === o.levelId);
      const front = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
      const back = { x: o.x - front.x * (o.depth / 2), y: o.y - front.y * (o.depth / 2) };
      const againstWall = d.walls.some((w) => {
        if (w.levelId !== o.levelId) return false;
        const c = closestOnSegment(back, w.a, w.b);
        return c.t > 0 && c.t < 1 && Math.abs(c.d - w.thickness / 2) <= 1.5;
      });
      if (againstWall) {
        o.x = Math.round((back.x + front.x * (item.depth / 2)) * 100) / 100;
        o.y = Math.round((back.y + front.y * (item.depth / 2)) * 100) / 100;
      }
      o.catalogId = item.id;
      o.width = item.width;
      o.depth = item.depth;
      o.height = item.height;
      const mount = item.mount ?? 'floor';
      o.elevation = mount === 'ceiling' && level ? Math.max(0, level.height - item.height) : item.elevation ?? 0;
      if (item.defaultProps) o.props = JSON.parse(JSON.stringify(item.defaultProps)) as Record<string, unknown>;
      else delete o.props;
      delete o.label;
      n++;
    }
  });
  return n;
}

/**
 * Choose an item: the pointer becomes the item and clicks in the plan place
 * it (objects; doors and windows into walls), or the Material Painter picks
 * up the material. Esc or Select Objects stops. With objects (or doors and
 * windows) selected, an item of that kind replaces them instead.
 */
export function activateItem(app: App, it: LibItem): void {
  if (it.kind === 'object') {
    const ids = selectedObjects(app);
    if (ids.length) {
      const n = replaceObjects(app, ids, it.id);
      if (n) app.ui.toast(`Replaced ${n === 1 ? 'the selected object' : `${n} objects`} with ${it.name}.`, 'success');
      return;
    }
    startPlacing(app, it.id);
    return;
  }
  if (it.kind === 'material') {
    setActiveMaterial(app, it.id);
    app.setTool('paint');
    return;
  }
  const ids = selectedOpenings(app);
  if (ids.length) {
    app.store.commit((d) => {
      for (const id of ids) {
        const x = d.openings.find((o) => o.id === id);
        if (x) applyStyle(x, it.id);
      }
    });
    app.ui.toast(`Changed ${ids.length === 1 ? 'the selected opening' : `${ids.length} openings`} to ${it.name}.`, 'success');
    return;
  }
  // The style presets run their own command (same as the Build menu), else place the style directly.
  if (commands.get(`dwl.place.${it.id}`)) app.runCommand(`dwl.place.${it.id}`);
  else startPlacingOpening(app, it.id);
}

/** Extra contextual menu rows for an item: User Catalog materials can be opened (Define Material) and deleted. */
export function itemActions(app: App, it: LibItem): { label: string; run: () => void; separator?: boolean }[] {
  return it.kind === 'material' ? libraryItemActions(app, it.id) : [];
}

/** The Plant Chooser (Library Browser toolbar). */
export function hasPlantChooser(): boolean {
  return !!commands.get('plants.chooser');
}
