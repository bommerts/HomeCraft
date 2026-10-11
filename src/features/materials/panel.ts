// The Materials side panel: the painter's active material and scope, the
// library as a category tree of swatches with search and an "In this plan"
// filter, recently used materials, and buttons to create, copy, edit and
// import materials.

import type { App } from '../../core/app';
import { materialDefs, type MaterialDef } from '../../core/registry';
import { formatLength } from '../../core/units';
import { blankDraft, CUSTOM_CATEGORY, draftFrom, editMaterialDialog, importTexture } from './custom';
import { libraryCategories } from './library';
import { DROPPER_ICON, materialName, PAINT_ICON, surfaceIndex } from './painter';
import { SCOPES } from './painter-core';
import { painter, painterChanged, setActiveMaterial, setScope } from './state';
import { swatchURL } from './thumbs';

const TILE = 54;

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** Materials in use: the model's surfaces, painted overrides and the ground. */
export function materialsInPlan(app: App): Map<string, number> {
  const counts = new Map<string, number>();
  const idx = surfaceIndex(app);
  for (const [, info] of idx) counts.set(info.material, (counts.get(info.material) ?? 0) + 1);
  for (const [k, m] of Object.entries(app.store.data.materials)) if (!idx.has(k)) counts.set(m, (counts.get(m) ?? 0) + 1);
  return counts;
}

/** Start painting: the painter tool without leaving a 3D-only layout. */
export function startPainting(app: App): void {
  if (app.layout === '3d') app.editor.setTool('paint');
  else app.setTool('paint');
}

function stopPainting(app: App): void {
  if (app.layout === '3d') app.editor.setTool('select');
  else app.setTool('select');
}

function describe(def: MaterialDef): string {
  const parts = [def.name, def.category.replace(/\//g, ' › ')];
  if (def.tile && def.texture) parts.push(`tile ${formatLength(def.tile[0])} × ${formatLength(def.tile[1])}`);
  return parts.join(' — ');
}

class MaterialsPanel {
  readonly root = h('div', 'mat-panel');
  private header = h('div', 'mat-head');
  private list = h('div', 'mat-list-tree');
  private search = h('input', 'fld-input');
  private inPlan = false;
  private query = '';
  private open = new Set<string>();
  private listSig = '';
  private defsVersion = 0;
  private tiles = new Map<string, HTMLButtonElement[]>();

  constructor(private app: App) {
    materialDefs.onChange(() => (this.defsVersion += 1));
    this.search.placeholder = 'Search materials…';
    this.search.type = 'search';
    this.search.addEventListener('keydown', (e) => e.stopPropagation());
    this.search.addEventListener('input', () => {
      this.query = this.search.value;
      this.renderList(true);
    });
    const plan = h('label', 'mat-inplan');
    const cb = h('input');
    cb.type = 'checkbox';
    cb.addEventListener('change', () => {
      this.inPlan = cb.checked;
      cb.blur();
      this.renderList(true);
    });
    plan.append(cb, h('span', '', 'In this plan'));
    const bar = h('div', 'mat-searchbar');
    bar.append(this.search, plan);
    const foot = h('div', 'mat-foot');
    const btn = (label: string, title: string, fn: () => void): HTMLButtonElement => {
      const b = h('button', 'mat-btn', label);
      b.type = 'button';
      b.title = title;
      b.addEventListener('click', () => {
        b.blur();
        fn();
      });
      return b;
    };
    foot.append(
      btn('New…', 'Define a new material', () => void this.create(blankDraft())),
      btn('Import texture…', 'Make a material from an image file', () => void this.importImage()),
      btn('Plan materials…', 'Materials used in this plan', () => app.runCommand('materials.planMaterials')),
    );
    this.root.append(this.header, bar, this.list, foot);
  }

  element(): HTMLElement {
    this.renderHeader();
    this.renderList(false);
    return this.root;
  }

  // ---------------------------------------------------------------- header

  private renderHeader(): void {
    const app = this.app;
    const head = this.header;
    head.replaceChildren();
    const id = painter.material;
    const def = id ? materialDefs.get(id) : undefined;
    const active = h('div', 'mat-active');
    const sw = h('img', 'mat-active-swatch');
    sw.alt = '';
    sw.width = 52;
    sw.height = 52;
    sw.style.background = def?.color ?? 'repeating-linear-gradient(45deg,#ddd 0 4px,#f6f6f6 4px 8px)';
    if (def) {
      const url = swatchURL(def, 52, (u) => (sw.src = u), true);
      if (url) sw.src = url;
    }
    const info = h('div', 'mat-active-info');
    info.append(h('div', 'mat-active-name', id === null ? 'Default material' : materialName(id)), h('div', 'muted mat-active-cat', id === null ? 'Removes painted materials' : def ? def.category.replace(/\//g, ' › ') : 'Unknown material'));
    if (def?.tile && def.texture) info.append(h('div', 'muted mat-active-cat', `Tile ${formatLength(def.tile[0])} × ${formatLength(def.tile[1])}`));
    active.append(sw, info);

    const actions = h('div', 'mat-actions');
    const painting = app.tool === 'paint';
    const paintBtn = h('button', 'mat-btn mat-paint' + (painting ? ' on' : ''));
    paintBtn.type = 'button';
    paintBtn.innerHTML = PAINT_ICON;
    paintBtn.append(h('span', '', painting ? 'Painting' : 'Paint'));
    paintBtn.title = painting ? 'Stop painting (Esc)' : 'Paint surfaces with this material (P)';
    paintBtn.addEventListener('click', () => {
      paintBtn.blur();
      if (app.tool === 'paint') stopPainting(app);
      else startPainting(app);
    });
    const dropBtn = h('button', 'mat-btn mat-icon' + (app.tool === 'paint-eyedropper' ? ' on' : ''));
    dropBtn.type = 'button';
    dropBtn.innerHTML = DROPPER_ICON;
    dropBtn.title = 'Material Eyedropper: pick up a material from the plan or 3D view (or Alt+click while painting)';
    dropBtn.addEventListener('click', () => {
      dropBtn.blur();
      if (app.layout === '3d') app.editor.setTool('paint-eyedropper');
      else app.setTool('paint-eyedropper');
    });
    const custom = !!id && !!app.store.data.customMaterials?.some((m) => m.id === id);
    const editBtn = h('button', 'mat-btn', custom ? 'Edit…' : 'Copy…');
    editBtn.type = 'button';
    editBtn.disabled = !def;
    editBtn.title = custom ? 'Edit this material' : 'Make an editable copy of this material';
    editBtn.addEventListener('click', () => {
      editBtn.blur();
      if (!def) return;
      const cm = app.store.data.customMaterials?.find((m) => m.id === def.id);
      void this.create(cm ? JSON.parse(JSON.stringify(cm)) : draftFrom(def), !!cm);
    });
    actions.append(paintBtn, dropBtn, editBtn);

    const scopes = h('div', 'mat-scopes');
    scopes.setAttribute('role', 'radiogroup');
    scopes.setAttribute('aria-label', 'Painter scope');
    for (const s of SCOPES) {
      const b = h('button', 'mat-scope' + (painter.scope === s.id ? ' on' : ''), s.label);
      b.type = 'button';
      b.title = s.title;
      b.setAttribute('role', 'radio');
      b.setAttribute('aria-checked', String(painter.scope === s.id));
      b.addEventListener('click', () => {
        b.blur();
        setScope(app, s.id);
      });
      scopes.append(b);
    }
    const match = h('label', 'mat-match');
    const mc = h('input');
    mc.type = 'checkbox';
    mc.checked = painter.match;
    mc.disabled = painter.scope !== 'object' && painter.scope !== 'room';
    mc.addEventListener('change', () => {
      painter.match = mc.checked;
      mc.blur();
      painterChanged(app);
    });
    match.append(mc, h('span', '', 'Only replace the clicked material'));
    match.title = 'Object and Room scopes: repaint only the surfaces that show the same material as the one you click';

    head.append(active, actions, scopes, match);
    const recent = painter.recent.filter((r) => r !== id && materialDefs.get(r)).slice(0, 9);
    if (recent.length) {
      const row = h('div', 'mat-recent');
      row.append(h('span', 'muted', 'Recent'));
      for (const r of recent) row.append(this.miniSwatch(materialDefs.get(r)!));
      head.append(row);
    }
  }

  private miniSwatch(def: MaterialDef): HTMLElement {
    const b = h('button', 'mat-mini');
    b.type = 'button';
    b.title = describe(def);
    const img = h('img');
    img.alt = '';
    img.width = 22;
    img.height = 22;
    img.style.background = def.color;
    const url = swatchURL(def, 22, (u) => (img.src = u), true);
    if (url) img.src = url;
    b.append(img);
    b.addEventListener('click', () => {
      b.blur();
      setActiveMaterial(this.app, def.id);
    });
    b.addEventListener('dblclick', () => startPainting(this.app));
    return b;
  }

  // ---------------------------------------------------------------- list

  private visibleDefs(): MaterialDef[] {
    const app = this.app;
    const customIds = new Set((app.store.data.customMaterials ?? []).map((m) => m.id));
    let defs = materialDefs.all().filter((d) => !d.category.startsWith(CUSTOM_CATEGORY) || customIds.has(d.id));
    if (this.inPlan) {
      const used = materialsInPlan(app);
      defs = defs.filter((d) => used.has(d.id));
    }
    const words = this.query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (words.length) {
      defs = defs.filter((d) => {
        const hay = `${d.name} ${d.category} ${d.id}`.toLowerCase();
        return words.every((w) => hay.includes(w));
      });
    }
    return defs;
  }

  private renderList(force: boolean): void {
    const app = this.app;
    const sig = `${this.defsVersion}|${this.query}|${this.inPlan ? app.store.revision : ''}|${(app.store.data.customMaterials ?? []).length}`;
    if (!force && sig === this.listSig) {
      this.markActive();
      return;
    }
    this.listSig = sig;
    this.tiles.clear();
    const box = this.list;
    const scroll = box.scrollTop;
    box.replaceChildren();
    const defs = this.visibleDefs();
    if (!defs.length) {
      box.append(h('p', 'muted mat-empty', this.inPlan ? 'No materials match in this plan.' : 'No materials match.'));
      return;
    }
    const searching = !!this.query.trim() || this.inPlan;
    // Category tree: top level in library order, then anything else (other features, My Materials first).
    const order = [CUSTOM_CATEGORY, ...libraryCategories()];
    const groups = new Map<string, Map<string, MaterialDef[]>>();
    for (const d of defs) {
      const [top, ...rest] = d.category.split('/');
      const sub = rest.join(' › ');
      let g = groups.get(top);
      if (!g) groups.set(top, (g = new Map()));
      const list = g.get(sub) ?? [];
      list.push(d);
      g.set(sub, list);
    }
    const tops = [...groups.keys()].sort((a, b) => {
      const ia = order.indexOf(a);
      const ib = order.indexOf(b);
      return (ia < 0 ? 999 : ia) - (ib < 0 ? 999 : ib) || a.localeCompare(b);
    });
    const activeTop = painter.material ? materialDefs.get(painter.material)?.category.split('/')[0] : undefined;
    for (const top of tops) {
      const subs = groups.get(top)!;
      const count = [...subs.values()].reduce((s, l) => s + l.length, 0);
      const det = h('details', 'mat-group');
      det.open = searching || this.open.has(top) || (this.open.size === 0 && top === activeTop);
      if (det.open) this.open.add(top);
      const sum = h('summary');
      sum.append(h('span', 'mat-group-name', top), h('span', 'mat-count', String(count)));
      det.append(sum);
      const body = h('div', 'mat-group-body');
      det.append(body);
      const fill = (): void => {
        if (body.childElementCount) return;
        for (const [sub, list] of subs) {
          if (sub) body.append(h('div', 'mat-sub', sub));
          const grid = h('div', 'mat-grid');
          for (const d of list) grid.append(this.tile(d));
          body.append(grid);
        }
      };
      if (det.open) fill();
      det.addEventListener('toggle', () => {
        if (det.open) {
          this.open.add(top);
          fill();
        } else if (!searching) this.open.delete(top);
      });
      box.append(det);
    }
    box.scrollTop = scroll;
  }

  private tile(def: MaterialDef): HTMLButtonElement {
    const b = h('button', 'mat-tile' + (def.id === painter.material ? ' active' : ''));
    b.type = 'button';
    b.title = `${describe(def)}\nClick to select · double-click to paint`;
    const img = h('img');
    img.alt = '';
    img.width = TILE;
    img.height = TILE;
    img.style.background = def.color;
    img.loading = 'lazy';
    const url = swatchURL(def, TILE, (u) => (img.src = u));
    if (url) img.src = url;
    b.append(img, h('span', 'mat-tile-name', def.name));
    b.addEventListener('click', () => {
      b.blur();
      setActiveMaterial(this.app, def.id);
    });
    b.addEventListener('dblclick', () => {
      setActiveMaterial(this.app, def.id);
      startPainting(this.app);
    });
    const list = this.tiles.get(def.id) ?? [];
    list.push(b);
    this.tiles.set(def.id, list);
    return b;
  }

  private markActive(): void {
    for (const [id, list] of this.tiles) for (const b of list) b.classList.toggle('active', id === painter.material);
  }

  // ---------------------------------------------------------------- actions

  private async create(draft: ReturnType<typeof blankDraft>, existing = false): Promise<void> {
    const id = await editMaterialDialog(this.app, draft, existing);
    if (id && materialDefs.get(id)) setActiveMaterial(this.app, id);
    this.renderList(true);
  }

  private async importImage(): Promise<void> {
    const id = await importTexture(this.app);
    if (id) {
      setActiveMaterial(this.app, id);
      this.open.add(CUSTOM_CATEGORY);
      this.renderList(true);
    }
  }
}

let panel: MaterialsPanel | null = null;

export function materialsPanel(app: App): MaterialsPanel {
  panel ??= new MaterialsPanel(app);
  return panel;
}
