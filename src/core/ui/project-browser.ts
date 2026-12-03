// Chief Architect's Project Browser side window [M p.54–61; spec §9.2],
// docked right and tabbed with the Library Browser. Only the open document is
// listed (Traditional File Management):
//
//   ▾ Sample House (plan)
//       Cameras          saved Full Cameras and overviews     (cameras feature)
//       Cross Sections   sections, elevations, wall elevations (cameras feature)
//       Floor Levels     the plan's floors                     (levels)
//       Materials Lists  the Materials List view               (estimating)
//       Plan Views       saved plan views = our layer sets
//       Schedules        every registered schedule             (schedules)
//   ▾ Sample House (layout)
//       Pages            layout sheets                         (layout)
//
// Open views carry a small green dot. Double-click opens the view as a tab (or
// activates it); on a floor it switches the plan's floor; on a page it opens
// the Layout at that page. Right-click for Open View, Close View, Rename,
// Delete, Find in Plan... The Filters field narrows the tree; Details and
// Preview describe the selected item. It replaces the old Cameras panel.
//
// It reads feature modules (cameras, layout, schedules), so main.ts imports it
// after ./features: importing it earlier would change the features' load order.

import './css/browsers.css';
import type { App } from '../app';
import { commands, registerCommand, registerSidePanel, schedules, workspaceViews } from '../registry';
import type { SavedCamera } from '../shared';
import { camerasOf, isSectionView, viewOf } from '../../features/cameras/data';
import { runtime } from '../../features/cameras/runtime';
import { openCameraSpec } from '../../features/cameras/spec';
import { getLayout, setCurrentSheet, currentSheet } from '../../features/layout/state';
import { openSchedulesDialog } from '../../features/schedules/index';
import { popMenu, type PopItem } from './popmenu';
import { sideWindowHooks } from './sidewindows';
import { LIB_ICONS, VIEW_ICONS, twisty } from './view-icons';

interface PNode {
  key: string;
  label: string;
  icon: string;
  children?: PNode[];
  /** An open view (green dot). */
  dot?: boolean;
  /** The current floor / page. */
  current?: boolean;
  open?: () => void;
  menu?: () => PopItem[];
  details?: () => [string, string][];
  preview?: () => HTMLElement | null;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function docName(): string {
  return document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim() || 'Untitled';
}

const CAMERA_TYPES: Record<string, string> = {
  camera: 'Full Camera',
  overview: 'Perspective Full Overview',
  'floor-overview': 'Perspective Floor Overview',
  'ortho-overview': 'Orthographic Full Overview',
  isometric: 'Isometric Overview',
  section: 'Cross Section/Elevation',
  elevation: 'Elevation',
  'wall-elevation': 'Wall Elevation',
};

class ProjectBrowser {
  readonly root = el('div', 'pb');
  private filter = el('input', 'lb-search-input');
  private treeBox = el('div', 'pb-tree');
  private details = el('div', 'pb-details');
  private previewBox = el('div', 'pb-preview');
  private expanded = new Set<string>(['doc', 'doc/cameras', 'doc/sections', 'doc/floors', 'doc/planviews', 'layout', 'layout/pages']);
  private selected: string | null = null;
  private nodes = new Map<string, PNode>();
  private sig = '';
  private previewKey = '';

  constructor(private app: App) {
    this.root.dataset.swPersistent = '';
    const filters = el('div', 'lb-filters');
    const search = el('label', 'lb-search');
    const icon = el('span', 'lb-search-icon');
    icon.innerHTML = LIB_ICONS.search;
    this.filter.type = 'search';
    this.filter.placeholder = 'Filter';
    this.filter.setAttribute('aria-label', 'Filter the Project Browser');
    this.filter.addEventListener('keydown', (e) => e.stopPropagation());
    this.filter.addEventListener('input', () => this.update(true));
    search.append(icon, this.filter);
    filters.append(search);

    const projects = el('section', 'lb-pane pb-projects');
    const head = el('div', 'lb-pane-head');
    head.append(el('span', 'lb-pane-title', 'Projects'));
    projects.append(head, this.treeBox);
    this.treeBox.tabIndex = 0;
    this.treeBox.setAttribute('role', 'tree');
    this.treeBox.addEventListener('keydown', (e) => this.treeKey(e));

    const det = el('section', 'lb-pane pb-details-pane');
    const dh = el('div', 'lb-pane-head');
    dh.append(el('span', 'lb-pane-title', 'Details'));
    det.append(dh, this.details);
    const prev = el('section', 'lb-pane pb-preview-pane');
    const ph = el('div', 'lb-pane-head');
    ph.append(el('span', 'lb-pane-title', 'Preview'));
    prev.append(ph, this.previewBox);
    this.previewBox.title = 'Double-click to open';
    this.previewBox.addEventListener('dblclick', () => this.openSelected());

    const bar = el('div', 'lb-toolbar');
    const refresh = el('button', 'lb-ibtn');
    refresh.type = 'button';
    refresh.title = 'Refresh Browser';
    refresh.innerHTML = LIB_ICONS.refresh;
    refresh.addEventListener('click', () => {
      this.previewKey = '';
      this.update(true);
    });
    const upd = el('button', 'lb-ibtn');
    upd.type = 'button';
    upd.title = 'Update Preview';
    upd.innerHTML = VIEW_ICONS.camera;
    upd.addEventListener('click', () => {
      this.previewKey = '';
      this.renderSide();
    });
    bar.append(refresh, upd);
    this.root.append(filters, projects, det, prev, bar);
  }

  render(host: HTMLElement): void {
    if (this.root.parentElement !== host) host.replaceChildren(this.root);
    this.update(false);
  }

  /** Expand to and select a category or view (Show in Project Browser, showPanel('cameras')). */
  reveal(what: string): void {
    const key = what === 'cameras' ? 'doc/cameras' : what;
    const parts = key.split('/');
    parts.forEach((_, i) => this.expanded.add(parts.slice(0, i + 1).join('/')));
    this.selected = key;
    this.update(true);
    requestAnimationFrame(() => this.treeBox.querySelector('.pb-node.selected')?.scrollIntoView({ block: 'nearest' }));
  }

  /** Select the active view's entry (File > Show in Project Browser). */
  revealActive(): void {
    const v = this.app.views.active;
    if (v.kind === 'plan') {
      const d = this.app.store.data;
      this.reveal(`doc/planviews/${d.activeLayerSet}`);
    } else if (v.camId) {
      const c = camerasOf(this.app.store.data).find((x) => x.id === v.camId);
      this.reveal(`doc/${c && isSectionView(c) ? 'sections' : 'cameras'}/${v.camId}`);
    } else if (v.workspace === 'layout') {
      const s = currentSheet(this.app);
      this.reveal(s ? `layout/pages/${s.id}` : 'layout/pages');
    } else if (v.workspace === 'materials-list') this.reveal('doc/mlists/list');
  }

  // ---------------------------------------------------------------- model

  private build(): PNode[] {
    const app = this.app;
    const d = app.store.data;
    const open = app.views.list();
    const openCams = new Set(open.map((v) => v.camId).filter(Boolean) as string[]);
    const openWs = new Set(open.map((v) => v.workspace).filter(Boolean) as string[]);
    const cams = camerasOf(d);
    const camNode = (c: SavedCamera, cat: string): PNode => {
      const v = viewOf(c);
      const kind = isSectionView(c) ? 'elevation' : v === 'camera' ? 'camera' : 'overview';
      const level = c.levelId ? app.store.level(c.levelId)?.name : undefined;
      return {
        key: `doc/${cat}/${c.id}`,
        label: c.name,
        icon: VIEW_ICONS[kind],
        dot: openCams.has(c.id),
        open: () => app.views.open(kind, { camId: c.id }),
        details: () => [
          ['Type', CAMERA_TYPES[v] ?? 'Camera'],
          ['Name', c.name],
          ...(level ? ([['Floor', level]] as [string, string][]) : []),
          ['Projection', c.kind === 'orthographic' ? 'Orthographic' : `Perspective, ${Math.round(c.fov)}° field of view`],
        ],
        preview: () => this.cameraPreview(c),
        menu: () => this.cameraMenu(c, kind, openCams.has(c.id)),
      };
    };
    const camList = cams.filter((c) => !isSectionView(c)).sort((a, b) => a.name.localeCompare(b.name));
    const secList = cams.filter((c) => isSectionView(c)).sort((a, b) => a.name.localeCompare(b.name));
    const firstFloor = Math.max(0, d.levels.findIndex((lv) => lv.kind === 'floor'));
    const floors: PNode[] = d.levels.map((l, i) => ({
      key: `doc/floors/${l.id}`,
      label: l.name,
      icon: LIB_ICONS.floor,
      current: l.id === app.levelId,
      open: () => {
        app.setLevel(l.id);
        app.views.activate('plan');
      },
      details: () => [
        ['Type', 'Floor Level'],
        ['Name', l.name],
        ['Floor', String(i - firstFloor + 1)],
        ['Rooms', String(app.store.rooms(l.id).length)],
      ],
      menu: () => [
        { label: 'Open View', run: () => (app.setLevel(l.id), app.views.activate('plan')) },
        { label: 'Floor Defaults…', separator: true, disabled: !commands.get('levels.settings'), run: () => (app.setLevel(l.id), app.runCommand('levels.settings')) },
        { label: 'Delete Floor', disabled: d.levels.length < 2 || !commands.get('levels.delete'), run: () => (app.setLevel(l.id), app.runCommand('levels.delete')) },
      ],
    }));
    const planViews: PNode[] = d.layerSets.map((s) => ({
      key: `doc/planviews/${s.id}`,
      label: `${s.name} View`,
      icon: LIB_ICONS.planView,
      dot: s.id === d.activeLayerSet,
      open: () => this.usePlanView(s.id),
      details: () => [
        ['Type', 'Saved Plan View'],
        ['Name', `${s.name} View`],
        ['Layer Set', s.name],
      ],
      menu: () => [
        { label: 'Open View', run: () => this.usePlanView(s.id) },
        { label: 'Rename…', separator: true, run: () => void this.renameLayerSet(s.id) },
        { label: 'Delete', disabled: d.layerSets.length < 2, run: () => void this.deleteLayerSet(s.id) },
      ],
    }));
    const sched: PNode[] = schedules.sorted().map((s) => ({
      key: `doc/schedules/${s.id}`,
      label: s.title,
      icon: LIB_ICONS.schedule,
      open: () => void openSchedulesDialog(app, s.id),
      details: () => [
        ['Type', 'Schedule'],
        ['Name', s.title],
        ['Columns', s.columns.map((c) => c.label).join(', ')],
      ],
      menu: () => [{ label: 'Open View', run: () => void openSchedulesDialog(app, s.id) }],
    }));
    const mlists: PNode[] = workspaceViews.get('materials-list')
      ? [
          {
            key: 'doc/mlists/list',
            label: 'Materials List',
            icon: VIEW_ICONS['materials-list'],
            dot: openWs.has('materials-list'),
            open: () => app.views.open('materials-list', { workspace: 'materials-list' }),
            details: () => [['Type', 'Materials List']],
            menu: () => this.wsMenu('materials-list'),
          },
        ]
      : [];
    const doc = docName();
    const tree: PNode[] = [
      {
        key: 'doc',
        label: `${doc} (plan)`,
        icon: VIEW_ICONS.plan,
        dot: true,
        details: () => [
          ['Type', 'Plan'],
          ['Location', app.filePath ?? 'Not saved to a file yet'],
          ['Floors', String(d.levels.length)],
        ],
        children: [
          { key: 'doc/cameras', label: 'Cameras', icon: LIB_ICONS.folder, children: camList.map((c) => camNode(c, 'cameras')) },
          { key: 'doc/sections', label: 'Cross Sections', icon: LIB_ICONS.folder, children: secList.map((c) => camNode(c, 'sections')) },
          { key: 'doc/floors', label: 'Floor Levels', icon: LIB_ICONS.folder, children: floors },
          { key: 'doc/mlists', label: 'Materials Lists', icon: LIB_ICONS.folder, children: mlists },
          { key: 'doc/planviews', label: 'Plan Views', icon: LIB_ICONS.folder, children: planViews },
          { key: 'doc/schedules', label: 'Schedules', icon: LIB_ICONS.folder, children: sched },
        ],
      },
    ];
    if (workspaceViews.get('layout')) {
      const layout = getLayout(app);
      const cur = currentSheet(app);
      const layoutOpen = openWs.has('layout');
      tree.push({
        key: 'layout',
        label: `${doc} (layout)`,
        icon: VIEW_ICONS.layout,
        dot: layoutOpen,
        details: () => [
          ['Type', 'Layout'],
          ['Pages', String(layout.sheets.length)],
        ],
        children: [
          {
            key: 'layout/pages',
            label: 'Pages',
            icon: LIB_ICONS.folder,
            children: layout.sheets.map((s) => ({
              key: `layout/pages/${s.id}`,
              label: `${s.number}  ${s.name}`,
              icon: LIB_ICONS.page,
              dot: layoutOpen && cur?.id === s.id,
              current: cur?.id === s.id,
              open: () => this.showPage(s.id),
              details: () => [
                ['Type', s.items.length ? 'Used Page' : 'Blank Page'],
                ['Page', s.number],
                ['Name', s.name],
                ['Paper', `${s.paper} ${s.orientation}`],
                ['Views', String(s.items.length)],
              ],
              menu: () => [
                { label: 'Show Page', run: () => this.showPage(s.id) },
                {
                  label: 'Delete',
                  separator: true,
                  disabled: !commands.get('layout.deleteSheet'),
                  run: () => {
                    setCurrentSheet(s.id);
                    app.runCommand('layout.deleteSheet');
                  },
                },
              ],
            })),
          },
        ],
      });
    }
    return tree;
  }

  private wsMenu(id: string): PopItem[] {
    const tab = this.app.views.list().find((v) => v.workspace === id);
    return [
      { label: 'Open View', run: () => this.app.views.open(id === 'layout' ? 'layout' : 'materials-list', { workspace: id }) },
      { label: 'Close View', disabled: !tab, run: () => tab && this.app.views.close(tab.id) },
    ];
  }

  private cameraMenu(c: SavedCamera, kind: 'camera' | 'overview' | 'elevation', isOpen: boolean): PopItem[] {
    const app = this.app;
    const tab = app.views.list().find((v) => v.camId === c.id);
    return [
      { label: 'Open View', run: () => app.views.open(kind, { camId: c.id }) },
      { label: 'Edit View…', run: () => openCameraSpec(app, c.id) },
      { label: 'Close View', disabled: !isOpen || !tab, run: () => tab && app.views.close(tab.id) },
      { label: 'Rename…', separator: true, run: () => void this.renameCamera(c.id) },
      {
        label: 'Delete',
        run: async () => {
          if (!(await app.ui.confirm(`Delete the saved view "${c.name}"?`, 'Delete'))) return;
          if (tab) app.views.close(tab.id);
          app.store.commit((d) => {
            d.cameras = (d.cameras ?? []).filter((x) => x.id !== c.id);
          });
        },
      },
      {
        label: 'Find in Plan',
        separator: true,
        run: () => {
          if (c.levelId && c.levelId !== app.levelId) app.setLevel(c.levelId);
          app.views.activate('plan');
          app.select({ type: 'camera', id: c.id });
        },
      },
    ];
  }

  private async renameCamera(id: string): Promise<void> {
    const c = camerasOf(this.app.store.data).find((x) => x.id === id);
    if (!c) return;
    const name = (await this.app.ui.prompt('Rename view', c.name))?.trim();
    if (!name || name === c.name) return;
    this.app.store.commit((d) => {
      const x = (d.cameras ?? []).find((y) => y.id === id);
      if (x) x.name = name;
    });
  }

  private usePlanView(setId: string): void {
    const app = this.app;
    const before = app.store.revision;
    app.store.mutateWithoutHistory((d) => (d.activeLayerSet = setId));
    app.view3d.acceptRevision(before);
    app.views.activate('plan');
    app.ui.refreshPanels();
  }

  private async renameLayerSet(id: string): Promise<void> {
    const s = this.app.store.data.layerSets.find((x) => x.id === id);
    if (!s) return;
    const name = (await this.app.ui.prompt('Rename plan view (layer set)', s.name))?.trim();
    if (!name) return;
    this.app.store.mutateWithoutHistory((d) => {
      const x = d.layerSets.find((y) => y.id === id);
      if (x) x.name = name;
    });
    this.app.ui.refreshPanels();
  }

  private async deleteLayerSet(id: string): Promise<void> {
    const d = this.app.store.data;
    const s = d.layerSets.find((x) => x.id === id);
    if (!s || d.layerSets.length < 2) return;
    if (!(await this.app.ui.confirm(`Delete the plan view "${s.name}"?`, 'Delete'))) return;
    this.app.store.mutateWithoutHistory((dd) => {
      dd.layerSets = dd.layerSets.filter((x) => x.id !== id);
      if (dd.activeLayerSet === id) dd.activeLayerSet = dd.layerSets[0].id;
    });
    this.app.ui.refreshPanels();
  }

  private showPage(id: string): void {
    setCurrentSheet(id);
    this.app.views.open('layout', { workspace: 'layout' });
  }

  private cameraPreview(c: SavedCamera): HTMLElement | null {
    const views = runtime()?.views;
    if (!views) return null;
    try {
      const canvas = views.renderImage(c, 256, 160);
      if (!canvas) return null;
      canvas.className = 'pb-preview-img';
      return canvas;
    } catch (err) {
      console.warn('Preview failed', err);
      return null;
    }
  }

  // ---------------------------------------------------------------- rendering

  private matchesFilter(n: PNode, q: string): boolean {
    if (!q) return true;
    if (n.label.toLowerCase().includes(q)) return true;
    return !!n.children?.some((c) => this.matchesFilter(c, q));
  }

  private update(force: boolean): void {
    const tree = this.build();
    this.nodes.clear();
    const walk = (n: PNode): void => {
      this.nodes.set(n.key, n);
      n.children?.forEach(walk);
    };
    tree.forEach(walk);
    if (this.selected && !this.nodes.has(this.selected)) this.selected = null;
    const q = this.filter.value.trim().toLowerCase();
    const sigOf = (n: PNode): unknown => [n.key, n.label, n.dot, n.current, n.children?.map(sigOf)];
    const sig = JSON.stringify([tree.map(sigOf), [...this.expanded], this.selected, q]);
    if (force || sig !== this.sig) {
      this.sig = sig;
      this.renderTree(tree, q);
    }
    this.renderSide();
  }

  private renderTree(tree: PNode[], q: string): void {
    const box = this.treeBox;
    const scroll = box.scrollTop;
    box.replaceChildren();
    const row = (n: PNode, depth: number): void => {
      if (!this.matchesFilter(n, q)) return;
      const hasKids = !!n.children;
      const open = hasKids && (this.expanded.has(n.key) || !!q);
      const r = el('div', 'pb-node' + (this.selected === n.key ? ' selected' : '') + (n.current ? ' current' : ''));
      r.setAttribute('role', 'treeitem');
      r.dataset.key = n.key;
      r.style.paddingLeft = `${4 + depth * 14}px`;
      if (hasKids) r.setAttribute('aria-expanded', String(open));
      const arrow = el('span', 'lb-arrow');
      if (hasKids && n.children!.length) arrow.innerHTML = twisty(open);
      arrow.addEventListener('click', (e) => {
        e.stopPropagation();
        this.toggle(n.key);
      });
      const icon = el('span', 'lb-node-icon');
      icon.innerHTML = hasKids && depth > 0 ? (open ? LIB_ICONS.folderOpen : LIB_ICONS.folder) : n.icon;
      if (n.dot) icon.append(el('span', 'pb-dot'));
      r.append(arrow, icon, el('span', 'lb-node-name', n.label));
      if (hasKids && depth > 0) r.append(el('span', 'pb-count', `${n.children!.length}`));
      r.addEventListener('click', () => this.select(n.key));
      r.addEventListener('dblclick', () => {
        if (n.open) n.open();
        else if (hasKids) this.toggle(n.key);
      });
      r.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        this.select(n.key);
        const items = n.menu?.() ?? (hasKids ? this.categoryMenu(n) : []);
        if (items.length) popMenu(e.clientX, e.clientY, items);
      });
      box.append(r);
      if (open) for (const c of n.children!) row(c, depth + 1);
    };
    for (const n of tree) row(n, 0);
    box.scrollTop = scroll;
  }

  private categoryMenu(n: PNode): PopItem[] {
    const all = (on: boolean): void => {
      const walk = (x: PNode): void => {
        if (x.children) {
          if (on) this.expanded.add(x.key);
          else if (x.key !== n.key) this.expanded.delete(x.key);
          x.children.forEach(walk);
        }
      };
      walk(n);
      if (!on) this.expanded.delete(n.key);
      this.update(true);
    };
    return [
      { label: 'Expand All', run: () => all(true) },
      { label: 'Collapse All', run: () => all(false) },
    ];
  }

  private toggle(key: string): void {
    if (this.expanded.has(key)) this.expanded.delete(key);
    else this.expanded.add(key);
    this.update(true);
  }

  private select(key: string): void {
    if (this.selected === key) return;
    this.selected = key;
    for (const r of this.treeBox.querySelectorAll('.pb-node.selected')) r.classList.remove('selected');
    this.treeBox.querySelector(`[data-key="${CSS.escape(key)}"]`)?.classList.add('selected');
    this.renderSide();
  }

  private openSelected(): void {
    const n = this.selected ? this.nodes.get(this.selected) : undefined;
    n?.open?.();
  }

  private treeKey(e: KeyboardEvent): void {
    const rows = [...this.treeBox.querySelectorAll<HTMLElement>('.pb-node')];
    const i = rows.findIndex((r) => r.dataset.key === this.selected);
    const n = this.selected ? this.nodes.get(this.selected) : undefined;
    let handled = true;
    if (e.key === 'ArrowDown') this.select(rows[Math.min(rows.length - 1, i + 1)]?.dataset.key ?? '');
    else if (e.key === 'ArrowUp') this.select(rows[Math.max(0, i - 1)]?.dataset.key ?? '');
    else if (e.key === 'ArrowRight' && n?.children && !this.expanded.has(n.key)) this.toggle(n.key);
    else if (e.key === 'ArrowLeft' && n?.children && this.expanded.has(n.key)) this.toggle(n.key);
    else if (e.key === 'Enter') this.openSelected();
    else handled = false;
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  private renderSide(): void {
    const n = this.selected ? this.nodes.get(this.selected) : undefined;
    this.details.replaceChildren();
    const rows = n?.details?.() ?? (n ? ([['Name', n.label]] as [string, string][]) : []);
    if (!rows.length) this.details.append(el('p', 'lb-empty', 'Select an item to see its details.'));
    else {
      const t = el('table', 'lb-details');
      for (const [k, v] of rows) {
        const tr = el('tr');
        tr.append(el('th', '', k), el('td', '', v));
        t.append(tr);
      }
      this.details.append(t);
    }
    const key = `${this.selected}|${this.app.store.revision}`;
    if (key === this.previewKey) return;
    this.previewKey = key;
    this.previewBox.replaceChildren();
    const pic = n?.preview?.() ?? null;
    if (pic) this.previewBox.append(pic);
    else if (n) {
      const big = el('div', 'pb-preview-icon');
      big.innerHTML = n.icon;
      this.previewBox.append(big);
    } else this.previewBox.append(el('p', 'lb-empty', 'Select an item to preview it.'));
  }
}

let browser: ProjectBrowser | null = null;

registerSidePanel({
  id: 'project-browser',
  label: 'Project',
  title: 'Project Browser',
  order: 2,
  dock: 'right',
  defaultVisible: true,
  render(app, host) {
    browser ??= new ProjectBrowser(app);
    browser.render(host);
  },
});

sideWindowHooks['project-browser'] = {
  reveal: (what) => browser?.reveal(what),
};

/** File > Show in Project Browser. */
export function showInProjectBrowser(app: App): void {
  app.ui.sideWindows.show('project-browser');
  browser?.revealActive();
}

// Placed by id in the File menu (Chief: File > Show in Project Browser).
registerCommand({ id: 'window.showInProjectBrowser', label: 'Show in Project Browser', menu: 'File', order: 48, run: (app) => showInProjectBrowser(app) });
