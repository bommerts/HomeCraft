// Chief Architect's Library Browser side window [M p.990–996; spec §9.1],
// docked right and tabbed with the Project Browser. Top to bottom:
//
//   Filters        search field (Enter commits the text as a chip; click a
//                  chip to remove it; "Path: Folder/Sub" limits the folder),
//                  Back / Forward through the filter history, Favorites
//   Folders        Core Catalogs (Architectural, Interiors, Exteriors,
//                  Materials, Shapes) and User Catalog; ← → ↑ ↓ keys
//   Filter Results the matches, "Filter Results (128)", list or tile mode
//   Preview        the selected item's thumbnail, type, catalog, folder, size
//   toolbar        Settings, Tile Mode, Search Subfolders, Plant Chooser
//
// Clicking an item activates it: the pointer becomes the item and clicks in
// the plan place it (doors and windows go into walls; with doors or windows
// selected, a style replaces theirs); a material loads the Material Painter.
// Esc or Select Objects stops. It supersedes the Library, Doors & Windows and
// Materials panels (they stay available under View > Side Windows).

import './css/browsers.css';
import type { App } from '../app';
import { registerSidePanel } from '../registry';
import { LIB_ICONS, twisty } from './view-icons';
import { popMenu } from './popmenu';
import { sideWindowHooks } from './sidewindows';
import { ancestors, buildTree, countItems, filterItems, findFolder, ROOT_NAMES, type LibFolder, type LibItem } from './library-data';
import { registerEditTool } from '../edit-tools';
import { activateItem, collectItems, fillThumb, hasPlantChooser, itemActions, itemDetails, onSourcesChange, replaceCount, replacesSelection } from './library-sources';

const PREF_KEY = 'libraryBrowser';
const MAX_RESULTS = 800;

interface LbPrefs {
  favorites: string[];
  mode: 'list' | 'tiles';
  subfolders: boolean;
  sizes: [number, number, number];
  expanded: string[];
  folder: string | null;
  panels: { folders: boolean; results: boolean; preview: boolean };
}

interface FilterState {
  folder: string | null;
  terms: string[];
  favOnly: boolean;
}

const TYPE_NAMES: Record<LibItem['kind'], string> = { object: 'Library Object', door: 'Door', window: 'Window', doorway: 'Doorway', material: 'Material' };

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function iconButton(icon: string, title: string, run: () => void, cls = ''): HTMLButtonElement {
  const b = el('button', `lb-ibtn ${cls}`.trim());
  b.type = 'button';
  b.title = title;
  b.setAttribute('aria-label', title);
  b.innerHTML = icon;
  b.addEventListener('click', () => {
    run();
  });
  return b;
}

class LibraryBrowser {
  readonly root = el('div', 'lb');
  private prefs: LbPrefs;
  private items: LibItem[] = [];
  private tree: LibFolder[] = [];
  private dataDirty = true;
  private state: FilterState;
  private history: FilterState[] = [];
  private hIndex = -1;
  private text = '';
  private selected: string | null = null;
  private expanded: Set<string>;
  private searchTimer = 0;
  /** The folder was chosen by a tool (reveal), not by the user. */
  private forcedFolder = false;
  private io: IntersectionObserver | null = null;

  private input = el('input', 'lb-search-input');
  private chips = el('div', 'lb-chips');
  private backBtn: HTMLButtonElement;
  private fwdBtn: HTMLButtonElement;
  private favBtn: HTMLButtonElement;
  private treeBox = el('div', 'lb-tree');
  private resHead = el('span', 'lb-pane-title');
  private resBox = el('div', 'lb-res');
  private prevBox = el('div', 'lb-prev');
  private panes: { folders: HTMLElement; results: HTMLElement; preview: HTMLElement };
  private modeBtn: HTMLButtonElement;
  private subBtn: HTMLButtonElement;
  private hintBox = el('div', 'lb-hint');

  constructor(private app: App) {
    this.root.dataset.swPersistent = '';
    const raw = (app.prefs.get(PREF_KEY) ?? {}) as Partial<LbPrefs>;
    this.prefs = {
      favorites: Array.isArray(raw.favorites) ? raw.favorites.filter((x) => typeof x === 'string') : [],
      mode: raw.mode === 'list' ? 'list' : 'tiles',
      subfolders: raw.subfolders !== false,
      sizes: Array.isArray(raw.sizes) && raw.sizes.length === 3 && raw.sizes.every((n) => typeof n === 'number' && n > 0.05) ? (raw.sizes as [number, number, number]) : [1, 1.6, 0.9],
      expanded: Array.isArray(raw.expanded) ? raw.expanded.filter((x) => typeof x === 'string') : ['core', 'core/Architectural', 'core/Interiors'],
      folder: typeof raw.folder === 'string' ? raw.folder : 'core/Interiors',
      panels: { folders: true, results: true, preview: true, ...(raw.panels ?? {}) },
    };
    this.expanded = new Set(this.prefs.expanded);
    this.state = { folder: this.prefs.folder, terms: [], favOnly: false };
    this.pushHistory();
    onSourcesChange(() => {
      this.dataDirty = true;
      if (this.root.isConnected) this.refreshAll();
    });

    // Filters
    const filters = el('div', 'lb-filters');
    const row = el('div', 'lb-filter-row');
    this.backBtn = iconButton(LIB_ICONS.back, 'Back', () => this.go(-1));
    this.fwdBtn = iconButton(LIB_ICONS.forward, 'Forward', () => this.go(1));
    const search = el('label', 'lb-search');
    const sIcon = el('span', 'lb-search-icon');
    sIcon.innerHTML = LIB_ICONS.search;
    this.input.type = 'search';
    this.input.placeholder = 'Search Library';
    this.input.setAttribute('aria-label', 'Search the library');
    this.input.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') {
        e.preventDefault();
        this.commitText();
      } else if (e.key === 'Escape' && this.input.value) {
        e.preventDefault();
        this.input.value = '';
        this.text = '';
        this.renderResults();
      } else if (e.key === 'Backspace' && !this.input.value && this.state.terms.length) {
        this.setState({ ...this.state, terms: this.state.terms.slice(0, -1) });
      }
    });
    this.input.addEventListener('input', () => {
      window.clearTimeout(this.searchTimer);
      this.searchTimer = window.setTimeout(() => {
        if (this.input.value.trim()) this.widenForcedFolder();
        this.text = this.input.value;
        this.renderFilters();
        this.renderResults();
      }, 120);
    });
    search.append(sIcon, this.input);
    this.favBtn = iconButton(LIB_ICONS.starOff, 'Favorites: show only items tagged Favorites', () => this.setState({ ...this.state, favOnly: !this.state.favOnly }), 'lb-fav');
    row.append(this.backBtn, this.fwdBtn, search, this.favBtn);
    filters.append(row, this.chips);

    // Panels
    const folders = this.pane('Folders', this.treeBox);
    this.treeBox.tabIndex = 0;
    this.treeBox.setAttribute('role', 'tree');
    this.treeBox.addEventListener('keydown', (e) => this.treeKey(e));
    const modeList = iconButton(LIB_ICONS.list, 'List Mode', () => this.setMode('list'), 'lb-mode-list');
    const modeTiles = iconButton(LIB_ICONS.tiles, 'Tile Mode', () => this.setMode('tiles'), 'lb-mode-tiles');
    const results = this.pane('', this.resBox, [modeList, modeTiles], this.resHead);
    this.resBox.addEventListener('wheel', (e) => {
      // Ctrl + wheel switches between list and tiles (Chief resizes tiles).
      if (!e.ctrlKey) return;
      e.preventDefault();
      this.setMode(e.deltaY > 0 ? 'list' : 'tiles');
    });
    const preview = this.pane('Preview', this.prevBox);
    this.panes = { folders, results, preview };

    // Toolbar
    const bar = el('div', 'lb-toolbar');
    const settings = iconButton(LIB_ICONS.settings, 'Settings', () => {
      const r = settings.getBoundingClientRect();
      const p = this.prefs.panels;
      popMenu(r.left, r.top - 4 - 26 * 5, [
        { label: 'Folders', checked: p.folders, run: () => this.togglePanel('folders') },
        { label: 'Filter Results', checked: p.results, run: () => this.togglePanel('results') },
        { label: 'Preview', checked: p.preview, run: () => this.togglePanel('preview') },
        { label: 'Expand All', separator: true, run: () => this.expandAll(true) },
        { label: 'Collapse All', run: () => this.expandAll(false) },
      ]);
    });
    this.modeBtn = iconButton(LIB_ICONS.tiles, 'Tile Mode', () => this.setMode(this.prefs.mode === 'tiles' ? 'list' : 'tiles'));
    this.subBtn = iconButton(LIB_ICONS.folder, 'Search Subfolders', () => {
      this.prefs.subfolders = !this.prefs.subfolders;
      this.savePrefs();
      this.renderResults();
      this.renderToolbar();
    });
    bar.append(settings, this.modeBtn, this.subBtn);
    if (hasPlantChooser()) bar.append(iconButton('<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M8 15V7" stroke="#6b4a2b" stroke-width="1.6"/><circle cx="8" cy="5.5" r="4" fill="#5aa555" stroke="#2c5a28"/></svg>', 'Plant Chooser', () => this.app.runCommand('plants.chooser')));
    bar.append(this.hintBox);

    this.root.append(filters, folders, this.splitter(0), results, this.splitter(1), preview, bar);
    this.applySizes();
  }

  // ---------------------------------------------------------------- building blocks

  private pane(title: string, body: HTMLElement, tools: HTMLElement[] = [], titleEl?: HTMLElement): HTMLElement {
    const p = el('section', 'lb-pane');
    const head = el('div', 'lb-pane-head');
    const t = titleEl ?? el('span', 'lb-pane-title');
    if (!titleEl) t.textContent = title;
    head.append(t, ...tools);
    p.append(head, body);
    return p;
  }

  private splitter(i: number): HTMLElement {
    const s = el('div', 'lb-split');
    s.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const panes = [this.panes.folders, this.panes.results, this.panes.preview];
      let ia = i;
      while (ia > 0 && panes[ia].hidden) ia -= 1;
      let ib = i + 1;
      while (ib < panes.length - 1 && panes[ib].hidden) ib += 1;
      const a = panes[ia];
      const b = panes[ib];
      if (!a || !b || a === b || a.hidden || b.hidden) return;
      const ha = a.getBoundingClientRect().height;
      const hb = b.getBoundingClientRect().height;
      if (ha + hb <= 0) return;
      const y0 = e.clientY;
      s.setPointerCapture(e.pointerId);
      const total = this.prefs.sizes[ia] + this.prefs.sizes[ib];
      const onMove = (ev: PointerEvent): void => {
        const dy = ev.clientY - y0;
        const pad = Math.min(50, (ha + hb) / 2);
        const na = Math.max(pad, Math.min(ha + hb - pad, ha + dy));
        this.prefs.sizes[ia] = (total * na) / (ha + hb);
        this.prefs.sizes[ib] = total - this.prefs.sizes[ia];
        this.applySizes();
      };
      const onUp = (): void => {
        s.removeEventListener('pointermove', onMove);
        s.removeEventListener('pointerup', onUp);
        s.removeEventListener('pointercancel', onUp);
        this.savePrefs();
      };
      s.addEventListener('pointermove', onMove);
      s.addEventListener('pointerup', onUp);
      s.addEventListener('pointercancel', onUp);
    });
    return s;
  }

  private applySizes(): void {
    const [f, r, p] = this.prefs.sizes;
    const vis = this.prefs.panels;
    this.panes.folders.style.flexGrow = String(f);
    this.panes.results.style.flexGrow = String(r);
    this.panes.preview.style.flexGrow = String(p);
    this.panes.folders.hidden = !vis.folders;
    this.panes.results.hidden = !vis.results;
    this.panes.preview.hidden = !vis.preview;
    const splits = this.root.querySelectorAll<HTMLElement>(':scope > .lb-split');
    splits[0].hidden = !vis.folders || (!vis.results && !vis.preview);
    splits[1].hidden = !vis.preview || (!vis.results && !vis.folders);
  }

  private togglePanel(k: keyof LbPrefs['panels']): void {
    this.prefs.panels[k] = !this.prefs.panels[k];
    if (!Object.values(this.prefs.panels).some(Boolean)) this.prefs.panels.results = true;
    this.applySizes();
    this.savePrefs();
  }

  private savePrefs(): void {
    this.prefs.expanded = [...this.expanded];
    this.prefs.folder = this.state.folder;
    this.app.prefs.set(PREF_KEY, { ...this.prefs, sizes: [...this.prefs.sizes], panels: { ...this.prefs.panels } });
  }

  // ---------------------------------------------------------------- state

  private ensureData(): void {
    if (!this.dataDirty) return;
    this.dataDirty = false;
    this.items = collectItems();
    this.tree = buildTree(this.items);
    if (this.state.folder && !findFolder(this.tree, this.state.folder)) this.state.folder = 'core';
  }

  private pushHistory(): void {
    this.history = this.history.slice(0, this.hIndex + 1);
    this.history.push({ ...this.state, terms: [...this.state.terms] });
    if (this.history.length > 50) this.history.shift();
    this.hIndex = this.history.length - 1;
  }

  private setState(s: FilterState): void {
    this.state = s;
    this.pushHistory();
    this.savePrefs();
    this.refreshAll();
  }

  private go(dir: -1 | 1): void {
    const i = this.hIndex + dir;
    if (i < 0 || i >= this.history.length) return;
    this.hIndex = i;
    const h = this.history[i];
    this.state = { ...h, terms: [...h.terms] };
    this.refreshAll();
  }

  private commitText(): void {
    const t = this.input.value.trim();
    if (!t) return;
    this.widenForcedFolder();
    this.input.value = '';
    this.text = '';
    this.setState({ ...this.state, terms: [...this.state.terms, t] });
  }

  private setMode(m: 'list' | 'tiles'): void {
    if (this.prefs.mode === m) return;
    this.prefs.mode = m;
    this.savePrefs();
    this.renderResults();
    this.renderToolbar();
  }

  private selectFolder(key: string): void {
    this.forcedFolder = false;
    if (this.state.folder === key) return;
    this.setState({ ...this.state, folder: key });
  }

  /** A search starts while the folder was chosen by a tool: search all catalogs instead. */
  private widenForcedFolder(): void {
    if (!this.forcedFolder) return;
    this.forcedFolder = false;
    if (this.state.folder === null) return;
    this.state = { ...this.state, folder: null };
    this.renderTree();
  }

  /** Focus the search field (Replace From Library). */
  focusSearch(): void {
    requestAnimationFrame(() => {
      if (this.root.isConnected) this.input.focus({ preventScroll: true });
    });
  }

  /**
   * Show a folder (showPanel aliases, the Material Painter, Library > Quick
   * Place > More…). The folder replaces the whole search: an old query, chip
   * or preview would otherwise hide the folder's items; and since a tool,
   * not the user, chose the folder, the next search looks in all catalogs.
   */
  reveal(key: string): void {
    this.ensureData();
    if (!findFolder(this.tree, key)) return;
    for (const a of ancestors(key)) this.expanded.add(a);
    window.clearTimeout(this.searchTimer);
    this.input.value = '';
    this.text = '';
    this.selected = null;
    this.forcedFolder = true;
    this.state = { folder: key, terms: [], favOnly: false };
    this.pushHistory();
    this.savePrefs();
    this.refreshAll();
    requestAnimationFrame(() => this.treeBox.querySelector('.lb-node.selected')?.scrollIntoView({ block: 'nearest' }));
  }

  private expandAll(on: boolean): void {
    const walk = (f: LibFolder): void => {
      if (on) this.expanded.add(f.key);
      else if (f.key !== 'core' && f.key !== 'user') this.expanded.delete(f.key);
      f.children.forEach(walk);
    };
    this.tree.forEach(walk);
    this.savePrefs();
    this.renderTree();
  }

  // ---------------------------------------------------------------- rendering

  /** Side window render: re-attach and update the parts that follow the app (selection hint). */
  render(el2: HTMLElement): void {
    if (this.root.parentElement !== el2) el2.replaceChildren(this.root);
    if (this.dataDirty || !this.treeBox.childElementCount) this.refreshAll();
    else this.renderHint();
  }

  private refreshAll(): void {
    this.ensureData();
    this.renderFilters();
    this.renderTree();
    this.renderResults();
    this.renderPreview();
    this.renderToolbar();
  }

  private renderFilters(): void {
    this.backBtn.disabled = this.hIndex <= 0;
    this.fwdBtn.disabled = this.hIndex >= this.history.length - 1;
    this.favBtn.innerHTML = this.state.favOnly ? LIB_ICONS.star : LIB_ICONS.starOff;
    this.favBtn.classList.toggle('on', this.state.favOnly);
    this.chips.replaceChildren();
    const chip = (text: string, remove: () => void, cls = ''): void => {
      const c = el('button', `lb-chip ${cls}`.trim());
      c.type = 'button';
      c.title = 'Click to remove this search parameter';
      c.append(el('span', '', text), el('span', 'lb-chip-x', '×'));
      c.addEventListener('click', remove);
      this.chips.append(c);
    };
    // A search limited to a folder says so (Chief: a "Path:" search parameter), so a search that finds nothing is explained.
    const searching = this.state.favOnly || this.state.terms.length > 0 || !!this.text.trim();
    const scoped = this.state.folder && this.state.folder.includes('/');
    if (searching && scoped) chip(`Path: ${this.folderPath(this.state.folder!)}`, () => this.setState({ ...this.state, folder: null }), 'path');
    if (this.state.favOnly) chip('Tag: Favorites', () => this.setState({ ...this.state, favOnly: false }), 'tag');
    this.state.terms.forEach((t, i) => chip(t, () => this.setState({ ...this.state, terms: this.state.terms.filter((_, j) => j !== i) })));
    this.chips.hidden = !this.chips.childElementCount;
  }

  private renderTree(): void {
    const box = this.treeBox;
    const scroll = box.scrollTop;
    box.replaceChildren();
    const node = (f: LibFolder, depth: number): void => {
      const open = this.expanded.has(f.key);
      const row = el('div', 'lb-node' + (this.state.folder === f.key ? ' selected' : ''));
      row.setAttribute('role', 'treeitem');
      row.dataset.key = f.key;
      row.style.paddingLeft = `${4 + depth * 14}px`;
      if (f.children.length) row.setAttribute('aria-expanded', String(open));
      row.title = `${f.name} (${countItems(f)} items)`;
      const arrow = el('span', 'lb-arrow');
      if (f.children.length) arrow.innerHTML = twisty(open);
      arrow.addEventListener('click', (e) => {
        e.stopPropagation();
        this.toggleNode(f.key);
      });
      const icon = el('span', 'lb-node-icon');
      icon.innerHTML = depth === 0 ? (f.key === 'core' ? LIB_ICONS.catalog : LIB_ICONS.user) : open ? LIB_ICONS.folderOpen : LIB_ICONS.folder;
      row.append(arrow, icon, el('span', 'lb-node-name', f.name));
      row.addEventListener('click', () => this.selectFolder(f.key));
      row.addEventListener('dblclick', () => this.toggleNode(f.key));
      row.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        popMenu(e.clientX, e.clientY, [
          { label: 'Search in Folder', run: () => this.selectFolder(f.key) },
          { label: 'Expand All', separator: true, run: () => this.expandAll(true) },
          { label: 'Collapse All', run: () => this.expandAll(false) },
        ]);
      });
      box.append(row);
      if (open) for (const c of f.children) node(c, depth + 1);
    };
    for (const r of this.tree) node(r, 0);
    box.scrollTop = scroll;
  }

  private toggleNode(key: string): void {
    if (this.expanded.has(key)) this.expanded.delete(key);
    else this.expanded.add(key);
    this.savePrefs();
    this.renderTree();
  }

  private treeKey(e: KeyboardEvent): void {
    const rows = [...this.treeBox.querySelectorAll<HTMLElement>('.lb-node')];
    const i = rows.findIndex((r) => r.dataset.key === this.state.folder);
    const key = this.state.folder;
    let handled = true;
    if (e.key === 'ArrowDown' && i < rows.length - 1) this.selectFolder(rows[i + 1].dataset.key!);
    else if (e.key === 'ArrowUp' && i > 0) this.selectFolder(rows[i - 1].dataset.key!);
    else if (e.key === 'ArrowRight' && key && !this.expanded.has(key)) this.toggleNode(key);
    else if (e.key === 'ArrowLeft' && key) {
      if (this.expanded.has(key)) this.toggleNode(key);
      else if (key.includes('/')) this.selectFolder(key.slice(0, key.lastIndexOf('/')));
    } else handled = ['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight'].includes(e.key);
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
      requestAnimationFrame(() => this.treeBox.querySelector('.lb-node.selected')?.scrollIntoView({ block: 'nearest' }));
    }
  }

  private currentResults(): LibItem[] {
    const terms = [...this.state.terms];
    if (this.text.trim()) terms.push(this.text);
    return filterItems(this.tree, {
      folder: this.state.folder,
      subfolders: this.prefs.subfolders,
      terms,
      favorites: this.state.favOnly ? new Set(this.prefs.favorites) : null,
    });
  }

  private renderResults(): void {
    const list = this.currentResults();
    const folder = this.state.folder ? findFolder(this.tree, this.state.folder) : null;
    this.resHead.textContent = `Filter Results (${list.length})`;
    this.resHead.title = folder ? `In ${this.folderPath(folder.key)}` : 'In all catalogs';
    const itemByKey = new Map(list.slice(0, MAX_RESULTS).map((it) => [it.key, it]));
    const favSet = new Set(this.prefs.favorites);
    this.io?.disconnect();
    this.io = new IntersectionObserver(
      (entries) => {
        for (const en of entries) {
          if (!en.isIntersecting) continue;
          const t = en.target as HTMLElement;
          this.io?.unobserve(t);
          const it = t.dataset.key ? itemByKey.get(t.dataset.key) : undefined;
          if (it) fillThumb(t, it, Number(t.dataset.size));
        }
      },
      { root: this.resBox, rootMargin: '120px' },
    );
    const box = this.resBox;
    box.replaceChildren();
    box.className = `lb-res lb-res-${this.prefs.mode}`;
    if (!list.length) {
      box.append(el('p', 'lb-empty', this.state.favOnly ? 'No favorites here. Select an item and click its star in the Preview to tag it.' : 'No items match. Remove a search parameter or pick another folder.'));
      return;
    }
    const tiles = this.prefs.mode === 'tiles';
    const size = tiles ? 56 : 18;
    for (const it of list.slice(0, MAX_RESULTS)) {
      const b = el('button', tiles ? 'lb-tile' : 'lb-row');
      b.type = 'button';
      b.dataset.key = it.key;
      b.classList.toggle('selected', it.key === this.selected);
      b.title = `${it.name}\n${TYPE_NAMES[it.kind]}${it.size ? ` — ${it.size}` : ''}\n${this.folderPath([it.catalog, ...it.path].join('/'))}`;
      const thumb = el('span', 'lb-thumb');
      thumb.dataset.key = it.key;
      thumb.dataset.size = String(size);
      this.io.observe(thumb);
      b.append(thumb, el('span', 'lb-name', it.name));
      if (!tiles && it.size) b.append(el('span', 'lb-size', it.size));
      if (favSet.has(it.key)) {
        const star = el('span', 'lb-star');
        star.innerHTML = LIB_ICONS.star;
        b.append(star);
      }
      b.addEventListener('click', () => this.choose(it));
      b.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        this.select(it);
        const fav = this.prefs.favorites.includes(it.key);
        popMenu(e.clientX, e.clientY, [
          { label: replacesSelection(this.app, it) ? 'Replace Selected With This' : it.kind === 'material' ? 'Paint With This Material' : 'Place in Plan', run: () => this.choose(it) },
          { label: fav ? 'Remove from Favorites' : 'Add to Favorites', separator: true, run: () => this.toggleFavorite(it) },
          { label: 'Show in Folder', run: () => this.reveal([it.catalog, ...it.path].join('/')) },
          { label: 'Copy Item Name', run: () => void navigator.clipboard?.writeText(it.name).catch(() => undefined) },
          ...itemActions(this.app, it),
        ]);
      });
      box.append(b);
    }
    if (list.length > MAX_RESULTS) box.append(el('p', 'lb-empty', `${list.length - MAX_RESULTS} more — narrow the search to see them.`));
  }

  private folderPath(key: string): string {
    const [root, ...rest] = key.split('/');
    return [ROOT_NAMES[root as 'core' | 'user'] ?? root, ...rest].join(' ▸ ');
  }

  private select(it: LibItem): void {
    this.selected = it.key;
    for (const b of this.resBox.querySelectorAll<HTMLElement>('.selected')) b.classList.remove('selected');
    this.resBox.querySelector(`[data-key="${CSS.escape(it.key)}"]`)?.classList.add('selected');
    this.renderPreview();
  }

  private choose(it: LibItem): void {
    this.select(it);
    try {
      activateItem(this.app, it);
    } catch (err) {
      console.error(err);
      this.app.ui.toast(`Could not use ${it.name}.`, 'error');
    }
    const what = it.kind === 'material' ? 'Click surfaces in the 3D view or plan to paint them' : it.kind === 'object' ? 'Click in the plan to place it' : 'Click a wall in the plan to place it';
    this.app.ui.setHint(`${it.name} (${TYPE_NAMES[it.kind]}${it.size ? `, ${it.size}` : ''}). ${what}; Esc ends.`);
  }

  private toggleFavorite(it: LibItem): void {
    const f = new Set(this.prefs.favorites);
    if (f.has(it.key)) f.delete(it.key);
    else f.add(it.key);
    this.prefs.favorites = [...f];
    this.savePrefs();
    this.renderResults();
    this.renderPreview();
  }

  private renderPreview(): void {
    const box = this.prevBox;
    box.replaceChildren();
    const it = this.selected ? this.items.find((x) => x.key === this.selected) : undefined;
    if (!it) {
      box.append(el('p', 'lb-empty', 'Select an item to preview it.'));
      return;
    }
    const pic = el('div', 'lb-prev-pic');
    fillThumb(pic, it, 112);
    const info = el('div', 'lb-prev-info');
    const head = el('div', 'lb-prev-name');
    const fav = this.prefs.favorites.includes(it.key);
    const star = iconButton(fav ? LIB_ICONS.star : LIB_ICONS.starOff, fav ? 'Remove from Favorites' : 'Add to Favorites', () => this.toggleFavorite(it), 'lb-prev-star');
    head.append(el('strong', '', it.name), star);
    const table = el('table', 'lb-details');
    const rows: [string, string][] = [
      ['Type', TYPE_NAMES[it.kind]],
      ['Catalog', ROOT_NAMES[it.catalog]],
      ['Folder', it.path.join(' ▸ ')],
    ];
    if (it.size) rows.push([it.kind === 'material' ? 'Texture' : 'Size', it.size]);
    rows.push(...itemDetails(it));
    for (const [k, v] of rows) {
      const tr = el('tr');
      tr.append(el('th', '', k), el('td', '', v));
      table.append(tr);
    }
    info.append(head, table);
    box.append(pic, info);
  }

  private renderToolbar(): void {
    this.modeBtn.innerHTML = this.prefs.mode === 'tiles' ? LIB_ICONS.list : LIB_ICONS.tiles;
    this.modeBtn.title = this.prefs.mode === 'tiles' ? 'List Mode' : 'Tile Mode';
    this.subBtn.classList.toggle('on', this.prefs.subfolders);
    this.subBtn.title = `Search Subfolders: ${this.prefs.subfolders ? 'on' : 'off'}`;
    for (const b of this.root.querySelectorAll<HTMLElement>('.lb-mode-list, .lb-mode-tiles')) {
      b.classList.toggle('on', b.classList.contains(`lb-mode-${this.prefs.mode}`));
    }
    this.renderHint();
  }

  private renderHint(): void {
    const sel = replaceCount(this.app, 'any');
    const placing = this.app.tool === 'place-object' || this.app.tool === 'paint';
    this.hintBox.textContent = sel ? `Replace From Library: ${sel} selected` : placing ? 'Esc ends placing' : '';
  }
}

let browser: LibraryBrowser | null = null;

registerSidePanel({
  id: 'library-browser',
  label: 'Library',
  title: 'Library Browser',
  order: 1,
  dock: 'right',
  defaultVisible: true,
  render(app, host) {
    browser ??= new LibraryBrowser(app);
    browser.render(host);
  },
});

sideWindowHooks['library-browser'] = {
  reveal: (folder) => browser?.reveal(folder),
};

// Replace From Library (Edit Toolbar and contextual menu, [M p.996]): the
// Library Browser opens; the next object (or door/window style) chosen
// replaces the selected objects, keeping their position, rotation and layer.
registerEditTool({
  id: 'edit.replaceFromLibrary',
  label: 'Replace From Library',
  icon: 'interior.library',
  order: 450,
  types: ['object', 'opening'],
  description: 'Choose an item in the Library Browser to replace the selected objects with it.',
  appliesTo: (_app, refs) => refs.length > 0 && refs.every((r) => r.type === refs[0].type),
  run: (app, refs) => {
    app.ui.sideWindows.show('library-browser');
    const what = refs[0].type === 'opening' ? 'door or window' : 'library object';
    app.ui.setHint(`Replace From Library: click a ${what} in the Library Browser to replace the ${refs.length === 1 ? 'selected object' : `${refs.length} selected objects`}.`);
    browser?.focusSearch();
  },
});

/** Library > Quick Place > More in the Library… and similar: open the browser on a folder. */
export function revealLibraryFolder(app: App, folder: string): void {
  app.ui.sideWindows.show('library-browser');
  browser?.reveal(folder);
}
