// The Chief Architect X18 toolbars (docs/UI-REFERENCE.md §3): two docked rows
// of icon-only 20 px buttons grouped into toolbars with a dotted grab bar,
// laid out per view type and Toolbar Configuration (toolbar-layout.ts).
// Parent buttons show the most recently used child of their family, carry
// a small blue triangle in the lower-right corner and open their child list
// from the arrow beside them or by click-and-hold. The active tool, and any
// toggle that is on, is shaded with a small check mark. Tooltips read
// "Name (hotkey)"; the status bar shows the longer description. Right-click
// on a toolbar opens the Toolbars / Toolbar Configurations menu.

import type { App } from '../app';
import { commands, defaultsSections, tools, workspaceViews } from '../registry';
import {
  activeViewType,
  CONFIGS,
  isControl,
  isMissing,
  isParent,
  isRegistered,
  rowsFor,
  warnUnknown,
  type ChildSpec,
  type ControlSpec,
  type ItemSpec,
  type ParentSpec,
  type ToolbarConfigId,
  type ToolbarSpec,
  type ViewType,
} from './toolbar-layout';
import { focusedView, onFocusedViewChange } from './shell-commands';
import { withHotkey, hotkeyText } from './key-router';
import { openDefaults as openDefaultSettings, openDefaultsSection } from './defaults-dialog';
import { installShellUi, setToolbar, statusHelp } from './toolbar-wiring';
import { openContextMenu, type MenuEntry } from './contextmenu';
import { iconFor } from './icons';
import { TOOL_DESCRIPTIONS, ToolSearch } from './toolsearch';
import { showPaletteFamily } from './toolpalette';
import './css/toolbars.css';

const HOLD_MS = 350;
const LAST_USED_KEY = 'house-designer:toolbar-last-used';
let lastUsedCache: Record<string, string> | null = null;

/** The most recently used child of each parent button (per user, like Chief). */
function lastUsedMap(): Record<string, string> {
  if (lastUsedCache) return lastUsedCache;
  try {
    const raw = localStorage.getItem(LAST_USED_KEY);
    lastUsedCache = raw ? (JSON.parse(raw) as Record<string, string>) : {};
  } catch {
    lastUsedCache = {};
  }
  return lastUsedCache;
}

/** The remembered child of a family (the palette and parent faces share it). */
export function lastUsedChild(family: string): string | undefined {
  return lastUsedMap()[family];
}

/** Remember the child last used from a family (shown on the parent button's face). */
export function rememberChild(family: string, id: string): void {
  const m = lastUsedMap();
  if (m[family] === id) return;
  m[family] = id;
  try {
    localStorage.setItem(LAST_USED_KEY, JSON.stringify(m));
  } catch {
    // Private mode: remembered for this session only.
  }
}

/** Label of a tool, command or placeholder. */
export function labelOf(id: string | ChildSpec): string {
  if (typeof id !== 'string') return id.label;
  if (id === 'panel.layers') return 'Active Layer Display Options';
  return TOOLBAR_LABELS[id] ?? tools.get(id)?.label ?? commands.get(id)?.label.replace(/…$/, '') ?? id;
}

/** Chief's names for buttons whose command label reads differently in our menus. */
export const TOOLBAR_LABELS: Record<string, string> = {
  'file.new': 'New Plan',
  'file.open': 'Open Plan',
  'layout.print': 'Print',
  'view.fit': 'Fill Window',
  'levels.down': 'Down One Floor',
  'levels.up': 'Up One Floor',
  'levels.addAbove': 'Build New Floor',
  'levels.addBelow': 'Insert New Floor',
  'levels.delete': 'Delete Current Floor',
  'foundation.build': 'Build Foundation',
  'foundation.delete': 'Delete Foundation',
  camera: 'Full Camera',
  'view.walk': 'Walkthrough (Full Camera, walk mode)',
  'walk-path': 'Create Walkthrough Path',
  'view.3d': 'Perspective Full Overview',
  'cameras.perspectiveOverview': 'Perspective Overview',
  'cameras.floorOverview': 'Perspective Floor Overview',
  'framing.overview': 'Perspective Framing Overview',
  'cameras.orthoOverview': 'Orthographic Full Overview',
  'framing.overview2': 'Orthographic Framing Overview',
  'cameras.isometric': 'Isometric Overview',
  section: 'Cross Section/Elevation',
  'cameras.elevationFront': 'Front Elevation',
  'cameras.elevationBack': 'Back Elevation',
  'cameras.elevationLeft': 'Left Elevation',
  'cameras.elevationRight': 'Right Elevation',
  'cameras.elevationAll': 'All Elevations',
  select: 'Select Objects',
  wall: 'Straight Exterior Wall',
  'interior-wall': 'Straight Interior Wall',
  'room-rect': 'Rectangular Room',
  'cad.toWalls': 'CAD to Walls',
  'wallTypes.edit': 'Define Wall Types',
  railing: 'Straight Railing',
  deck: 'Polygon Shaped Deck',
  patio: 'Patio Slab',
  'site-fence': 'Fencing',
  'cabinet-base': 'Base Cabinet',
  'cabinet-wall': 'Wall Cabinet',
  'cabinet-tall': 'Full Height Cabinet',
  'cabinet-island': 'Island Cabinet',
  'cabinet-vanity': 'Vanity Cabinet',
  door: 'Hinged Door',
  opening: 'Doorway',
  'dwl.place.door-pocket': 'Pocket Door',
  'dwl.place.door-bifold-2': 'Bifold Door',
  'dwl.place.door-fixed': 'Fixed Door',
  'dwl.place.door-barn': 'Barn Door',
  'dwl.place.door-shower': 'Shower Door',
  window: 'Window',
  'dwl.place.window-box': 'Box Window',
  'dwl.place.opening-pass-through': 'Pass-Through',
  'dwl.place.window-niche': 'Wall Niche',
  stair: 'Draw Stairs',
  'stair-l': 'L-Shaped Stairs',
  'stair-u': 'U-Shaped Stairs',
  'stair-curved': 'Curved Stairs',
  'stair-winder': 'Winder Stairs',
  'stair-spiral': 'Spiral Stairs',
  'roofs.build': 'Build Roof',
  dormer: 'Auto Dormer',
  'ceilings.tray': 'Tray Ceiling',
  'roofs.deleteAuto': 'Delete Roof Planes',
  'framing.settings': 'Build Framing',
  beam: 'Floor/Ceiling Beam',
  column: 'Post',
  'framing.plan': 'Framing Plan View',
  wire: 'Electrical Connection',
  'dim-manual': 'Manual Dimension',
  'dim-tape': 'Tape Measure',
  label: 'Marker',
  arrow: 'Text Line with Arrow',
  'north-arrow': 'North Pointer',
  'cad-line': 'Draw Line',
  'cad-arc': 'Draw Arc',
  'cad-rect': 'Rectangular Polyline',
  'interior.library': 'Library Browser',
  'cameras.panel': 'Project Browser',
  'site-terrain-perimeter': 'Create Terrain Perimeter',
  'site-build-terrain': 'Build Terrain',
  'site.deleteTerrain': 'Clear Terrain',
  'site-patio': 'Polyline Feature',
  'site-driveway': 'Straight Driveway',
  'site-sidewalk': 'Straight Sidewalk',
  'plants.growth': 'Grow All Plants',
  'rendering.technique.lines': 'Vector View',
  'rendering.technique.pbr': 'Physically Based',
  'cad.export3dImage': 'Export Picture',
  'cameras.recordStart': 'Record Walkthrough',
  'cameras.recordStop': 'Stop Recording',
  'cameras.playPath': 'Play Walkthrough',
  'layout.prevSheet': 'Page Up',
  'layout.nextSheet': 'Page Down',
  'layout.newSheet': 'Insert Page After',
  'layout.duplicateSheet': 'Duplicate Page',
  'layout.deleteSheet': 'Delete Page',
  'layout.titleBlock': 'Edit Page Information',
  'layout.refresh3d': 'Update All Views',
  'layout.exportSheetsPdf': 'Export PDF',
};

/** Description for the status bar and Tool Search: the item's own, else a generic sentence. */
export function descriptionOf(id: string): string {
  return commands.get(id)?.description ?? tools.get(id)?.description ?? TOOL_DESCRIPTIONS[id] ?? '';
}

function isActiveTool(app: App, id: string): boolean {
  return app.tool === id;
}

/**
 * Toolbar buttons that toggle one of the view-tabs branch's side windows
 * (Chief's View Tools): button id → side window id.
 */
export const SIDE_WINDOW_BUTTONS: Readonly<Record<string, string>> = {
  'interior.library': 'library-browser',
  'cameras.panel': 'project-browser',
  'panel.layers': 'layers',
};

function viewsOf(app: App): App['views'] | undefined {
  return (app as Partial<App>).views;
}

function sideWindowsOf(app: App): App['ui']['sideWindows'] | undefined {
  return (app.ui as Partial<App['ui']>).sideWindows;
}

export function commandState(app: App, id: string): { enabled: boolean; checked: boolean } {
  const side = SIDE_WINDOW_BUTTONS[id];
  const sw = side ? sideWindowsOf(app) : undefined;
  if (side && sw) return { enabled: true, checked: sw.isVisible ? sw.isVisible(side) : sw.isOpen(side) };
  const c = commands.get(id);
  if (!c) return { enabled: true, checked: false };
  try {
    return { enabled: c.enabled ? c.enabled(app) : true, checked: c.checked ? c.checked(app) : false };
  } catch {
    return { enabled: false, checked: false };
  }
}

/** Activate a tool or run a command by id. */
export function activate(app: App, id: string): void {
  const side = SIDE_WINDOW_BUTTONS[id];
  const sw = side ? sideWindowsOf(app) : undefined;
  if (side && sw) return sw.toggle(side);
  if (id === 'panel.layers') return app.ui.showPanel('layers');
  if (tools.get(id)) return app.setTool(id);
  const c = commands.get(id);
  if (!c) return;
  if (!commandState(app, id).enabled) return;
  app.runCommand(id);
}

/**
 * Double-click on a parent or child button (toolbar or Child Tool Palette):
 * the child's own defaults when it names them (Chief: Pocket Door opens the
 * Pocket Door Defaults; Hinged Door, with Interior and Exterior Door
 * Defaults, opens Default Settings at them), else the family's defaults.
 */
export function openFamilyDefaults(app: App, spec: ParentSpec, childId?: string): void {
  const own = childId ? tools.get(childId)?.defaults ?? commands.get(childId)?.defaults : undefined;
  const sections = Array.isArray(own) ? own.filter((id) => defaultsSections.get(id)) : [];
  if (sections.length > 1) return openDefaultSettings(sections[0], app);
  if (sections.length === 1) return openDefaultsSection(sections[0], app);
  if (typeof own === 'string' && commands.get(own)) return void app.runCommand(own);
  if (typeof own === 'string' && defaultsSections.get(own)) return openDefaultsSection(own, app);
  const d = spec.defaults;
  if (d && commands.get(d)) app.runCommand(d);
  else if (d && defaultsSections.get(d)) openDefaultsSection(d, app);
  else openDefaultSettings(d ?? spec.label, app);
}

/** Preferences > Appearance > Toolbars: Child Tool Palette (default) or Drop Down. */
export function toolbarMode(app: App): 'palette' | 'dropdown' {
  return app.prefs.get('toolbarMode') === 'dropdown' ? 'dropdown' : 'palette';
}

// ---------------------------------------------------------------- toolbar

interface BtnRef {
  el: HTMLButtonElement;
  id: string;
}
interface ParentRef {
  el: HTMLButtonElement;
  spec: ParentSpec;
  face: string;
}

export class Toolbar {
  private buttons: BtnRef[] = [];
  private parents: ParentRef[] = [];
  private controls: { kind: ControlSpec['control']; el: HTMLElement }[] = [];
  private builtKey = '';
  private flyout: HTMLElement | null = null;
  private search: ToolSearch | null = null;

  constructor(
    private app: App,
    private host: HTMLElement,
  ) {
    installShellUi(app);
    setToolbar(this);
    host.classList.add('app-toolbars');
    host.addEventListener('contextmenu', (e) => {
      if ((e.target as HTMLElement).closest('input, select')) return;
      e.preventDefault();
      openContextMenu(app, null, { x: e.clientX, y: e.clientY }, 'toolbar');
    });
    document.addEventListener('pointerdown', (e) => {
      if (this.flyout && !this.flyout.contains(e.target as Node) && !(e.target as HTMLElement).closest?.('.tb-drop, .tb-parent')) this.closeFlyout();
    });
    window.addEventListener('blur', () => this.closeFlyout());
    window.addEventListener('resize', () => this.closeFlyout());
    onFocusedViewChange(() => this.refresh());
    // Tabs opening, closing or switching: the view type (row 2) and the Select Current Tab list follow.
    viewsOf(app)?.onChange(() => this.refresh());
  }

  /** Toolbar Configuration (Default, Terrain, Extended). */
  get config(): ToolbarConfigId {
    const c = this.app.prefs.get('toolbarConfig');
    return c === 'terrain' || c === 'extended' ? c : 'default';
  }

  setConfig(id: ToolbarConfigId): void {
    this.app.prefs.set('toolbarConfig', id);
    this.build();
  }

  /** Toolbars hidden with the toolbar contextual menu. */
  get hidden(): string[] {
    const h = this.app.prefs.get('toolbarsHidden');
    return Array.isArray(h) ? (h as string[]) : [];
  }

  toggleToolbar(id: string): void {
    const h = new Set(this.hidden);
    if (h.has(id)) h.delete(id);
    else h.add(id);
    this.app.prefs.set('toolbarsHidden', [...h]);
    this.build();
  }

  get viewType(): ViewType {
    return activeViewType(this.app, focusedView());
  }

  /** Toolbars shown for the current view type (for the Toolbars ▸ menu). */
  toolbarsForView(): ToolbarSpec[] {
    return rowsFor(this.config, this.viewType).flat();
  }

  /** Entries for the toolbar contextual menu (Toolbars ▸, configurations, Customize). */
  contextEntries(): MenuEntry[] {
    const hidden = new Set(this.hidden);
    const seen = new Set<string>();
    const list = this.toolbarsForView().filter((t) => !seen.has(t.id) && seen.add(t.id));
    return [
      {
        label: 'Toolbars',
        children: list.map((t) => ({ label: t.label, checked: !hidden.has(t.id), run: () => this.toggleToolbar(t.id) })),
      },
      { separator: true },
      ...CONFIGS.map((c) => ({ label: c.label, icon: 'view.toolbarConfig', radio: true, checked: this.config === c.id, run: () => this.setConfig(c.id) })),
      { separator: true },
      { label: 'Reset Toolbar Positions', disabled: !this.arrangement(), run: () => this.saveArrangement(null) },
      { label: 'Customize Toolbars…', disabled: true },
    ];
  }

  // ---------------------------------------------------------------- moving toolbars by their grab bar

  private arrangementKey(view = this.viewType): string {
    return `${this.config}|${view}`;
  }

  /** The user's arrangement of the current view's toolbars (rows of toolbar ids), if any. */
  private arrangement(view = this.viewType): string[][] | null {
    const all = this.app.prefs.get('toolbarArrangement') as Record<string, string[][]> | undefined;
    const a = all?.[this.arrangementKey(view)];
    return Array.isArray(a) && a.every((r) => Array.isArray(r)) ? a : null;
  }

  private saveArrangement(rows: string[][] | null): void {
    const all = { ...((this.app.prefs.get('toolbarArrangement') as Record<string, string[][]> | undefined) ?? {}) };
    if (rows) all[this.arrangementKey()] = rows;
    else delete all[this.arrangementKey()];
    this.app.prefs.set('toolbarArrangement', all);
    this.build();
  }

  /** The default rows with the user's arrangement applied (toolbars it does not name stay in their row). */
  private arrangedRows(view: ViewType): ToolbarSpec[][] {
    const base = rowsFor(this.config, view);
    const saved = this.arrangement(view);
    if (!saved) return base;
    const byId = new Map<string, ToolbarSpec>();
    base.forEach((row) => row.forEach((tb) => byId.set(tb.id, tb)));
    const used = new Set<string>();
    const rows: ToolbarSpec[][] = saved.map((ids) => ids.map((id) => byId.get(id)).filter((tb): tb is ToolbarSpec => !!tb && !used.has(tb.id) && !!used.add(tb.id)));
    base.forEach((row, i) => {
      for (const tb of row) if (!used.has(tb.id)) (rows[i] ??= []).push(tb);
    });
    // Right-aligned toolbars (Tool Search) stay at the end of their row.
    return rows.filter((r) => r.length).map((r) => [...r.filter((t) => !t.right), ...r.filter((t) => t.right)]);
  }

  /** Drag a toolbar by its dotted grab bar to another place in either row (Chief [M p.161]). */
  private gripDrag(grip: HTMLElement, id: string): void {
    grip.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const start = { x: e.clientX, y: e.clientY };
      let moved = false;
      const mark = (el: Element | null): void => {
        this.host.querySelectorAll('.tb-drop-before, .tb-drop-after, .tb-drop-row').forEach((x) => x.classList.remove('tb-drop-before', 'tb-drop-after', 'tb-drop-row'));
        if (el) el.classList.add(el.classList.contains('tb-row') ? 'tb-drop-row' : (el as HTMLElement).dataset.side === 'after' ? 'tb-drop-after' : 'tb-drop-before');
      };
      const target = (x: number, y: number): { bar: HTMLElement | null; row: HTMLElement | null; after: boolean } => {
        const hit = document.elementFromPoint(x, y) as HTMLElement | null;
        const bar = hit?.closest<HTMLElement>('.tb-bar') ?? null;
        const row = hit?.closest<HTMLElement>('.tb-row') ?? null;
        if (bar && bar.dataset.toolbar !== id) {
          const r = bar.getBoundingClientRect();
          return { bar, row, after: x > r.left + r.width / 2 };
        }
        return { bar: null, row, after: true };
      };
      const onMove = (ev: PointerEvent): void => {
        if (!moved && Math.hypot(ev.clientX - start.x, ev.clientY - start.y) < 5) return;
        moved = true;
        document.body.style.cursor = 'move';
        const t = target(ev.clientX, ev.clientY);
        if (t.bar) t.bar.dataset.side = t.after ? 'after' : 'before';
        mark(t.bar ?? t.row);
      };
      const onCancel = (): void => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
        window.removeEventListener('pointercancel', onCancel);
        window.removeEventListener('blur', onCancel);
        document.body.style.cursor = '';
        mark(null);
      };
      const onUp = (ev: PointerEvent): void => {
        onCancel();
        if (!moved) return;
        const t = target(ev.clientX, ev.clientY);
        const rows = [...this.host.querySelectorAll<HTMLElement>(':scope > .tb-row')].map((r) => [...r.querySelectorAll<HTMLElement>(':scope > .tb-bar')].map((b) => b.dataset.toolbar!));
        const current = this.arrangedRows(this.viewType).map((r) => r.map((tb) => tb.id));
        // Include hidden toolbars so they keep their place.
        const layout = current.map((r, i) => [...(rows[i] ?? []), ...r.filter((x) => !(rows[i] ?? []).includes(x))]);
        for (const r of layout) {
          const i = r.indexOf(id);
          if (i >= 0) r.splice(i, 1);
        }
        const rowIndex = t.row ? [...this.host.querySelectorAll(':scope > .tb-row')].indexOf(t.row) : -1;
        if (rowIndex < 0) return;
        const dest = layout[rowIndex] ?? (layout[rowIndex] = []);
        if (t.bar?.dataset.toolbar) {
          const j = dest.indexOf(t.bar.dataset.toolbar);
          dest.splice(j < 0 ? dest.length : t.after ? j + 1 : j, 0, id);
        } else dest.push(id);
        this.saveArrangement(layout);
      };
      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
      window.addEventListener('pointercancel', onCancel);
      window.addEventListener('blur', onCancel);
    });
  }

  private key(): string {
    const app = this.app;
    return `${this.config}|${this.viewType}|${this.hidden.join(',')}|${workspaceViews.all().length}|${toolbarMode(app)}|${app.prefs.get('toolbarButtonSize') ?? 20}|${JSON.stringify(this.arrangement() ?? '')}`;
  }

  build(): void {
    const app = this.app;
    this.closeFlyout();
    this.host.replaceChildren();
    this.buttons = [];
    this.parents = [];
    this.controls = [];
    const hidden = new Set(this.hidden);
    const view = this.viewType;
    this.builtKey = this.key();
    const size = Number(app.prefs.get('toolbarButtonSize'));
    this.host.classList.toggle('tb-size-24', size === 24);
    this.host.classList.toggle('tb-size-32', size === 32);
    this.host.classList.toggle('tb-palette-mode', toolbarMode(app) === 'palette');
    for (const row of this.arrangedRows(view)) {
      const rowEl = div('tb-row');
      let spacer = false;
      for (const tb of row) {
        if (hidden.has(tb.id)) continue;
        if (tb.right && !spacer) {
          rowEl.append(div('tb-spacer'));
          spacer = true;
        }
        const bar = div('tb-bar');
        bar.dataset.toolbar = tb.id;
        bar.title = '';
        const grip = div('tb-grip');
        grip.title = `${tb.label} toolbar: drag to move it`;
        this.gripDrag(grip, tb.id);
        bar.append(grip);
        for (const it of tb.items) {
          const el = this.item(it);
          if (el) bar.append(el);
        }
        if (bar.childElementCount > 1) rowEl.append(bar);
      }
      this.host.append(rowEl);
    }
    this.refresh();
    void app;
  }

  private item(it: ItemSpec): HTMLElement | null {
    if (isControl(it)) return this.control(it);
    if (isParent(it)) return this.parent(it);
    if (isMissing(it)) {
      const b = this.iconButton(it.id, `${it.label} (not available yet)`);
      b.disabled = true;
      b.classList.add('missing');
      return b;
    }
    if (!isRegistered(it)) {
      warnUnknown(it);
      return null;
    }
    const b = this.iconButton(it, withHotkey(labelOf(it), it));
    b.addEventListener('click', () => {
      activate(this.app, it);
      b.blur();
    });
    this.hoverHelp(b, it);
    this.buttons.push({ el: b, id: it });
    return b;
  }

  private iconButton(id: string, title: string): HTMLButtonElement {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'tb-btn';
    b.title = title;
    b.setAttribute('aria-label', title);
    b.dataset.id = id;
    b.innerHTML = `<span class="ico">${iconFor(id, labelOf(id))}</span><span class="tb-check" aria-hidden="true"></span>`;
    return b;
  }

  private hoverHelp(el: HTMLElement, id: string | (() => string)): void {
    el.addEventListener('pointerenter', () => {
      const key = typeof id === 'string' ? id : id();
      const label = labelOf(key);
      const desc = descriptionOf(key);
      const hk = hotkeyText(key);
      statusHelp(`${label}${desc ? `: ${desc}` : ''}${hk ? `  (${hk})` : ''}`, el);
    });
    el.addEventListener('pointerleave', () => statusHelp(null));
  }

  // ---------------------------------------------------------------- parent buttons

  private lastUsed(family: string): string | undefined {
    return lastUsedMap()[family];
  }

  private setLastUsed(family: string, id: string): void {
    rememberChild(family, id);
  }

  private registeredChildren(spec: ParentSpec): string[] {
    return spec.children.filter((c): c is string => typeof c === 'string' && isRegistered(c));
  }

  /** The child shown on the parent's face: the active tool if it is in the family, else the last used. */
  private faceOf(spec: ParentSpec): string | undefined {
    const kids = this.registeredChildren(spec);
    if (kids.includes(this.app.tool)) return this.app.tool;
    const last = this.lastUsed(spec.family);
    return last && kids.includes(last) ? last : kids[0];
  }

  private parent(spec: ParentSpec): HTMLElement | null {
    const kids = this.registeredChildren(spec);
    for (const c of spec.children) if (typeof c === 'string' && !isRegistered(c)) warnUnknown(c);
    if (!kids.length) return null;
    const wrap = div('tb-parent');
    wrap.dataset.family = spec.family;
    const face = this.faceOf(spec)!;
    const b = this.iconButton(face, '');
    b.classList.add('parent');
    b.insertAdjacentHTML('beforeend', '<span class="tb-tri" aria-hidden="true"></span>');
    const drop = document.createElement('button');
    drop.type = 'button';
    drop.className = 'tb-drop';
    drop.title = `${spec.label} tools`;
    drop.setAttribute('aria-label', `${spec.label} tools`);
    drop.setAttribute('aria-haspopup', 'menu');
    drop.innerHTML = '<svg viewBox="0 0 7 20" width="7" height="20" aria-hidden="true"><path d="M1 9l2.5 3L6 9z" fill="currentColor"/></svg>';
    const ref: ParentRef = { el: b, spec, face };
    let holdTimer = 0;
    let held = false;
    b.addEventListener('pointerdown', (e) => {
      // Child Tool Palette mode has no drop-down: a click shows the family in the palette.
      if (e.button !== 0 || toolbarMode(this.app) === 'palette') return;
      held = false;
      window.clearTimeout(holdTimer);
      holdTimer = window.setTimeout(() => {
        held = true;
        this.openFlyout(wrap, spec);
      }, HOLD_MS);
    });
    const cancelHold = (): void => window.clearTimeout(holdTimer);
    b.addEventListener('pointerup', cancelHold);
    b.addEventListener('pointerleave', cancelHold);
    b.addEventListener('click', () => {
      cancelHold();
      if (held) return;
      const id = ref.face;
      this.setLastUsed(spec.family, id);
      if (toolbarMode(this.app) === 'palette') showPaletteFamily(this.app, spec);
      activate(this.app, id);
      b.blur();
    });
    b.addEventListener('dblclick', () => this.openDefaults(spec, ref.face));
    drop.addEventListener('click', (e) => {
      e.stopPropagation();
      if (this.flyout?.dataset.family === spec.family) this.closeFlyout();
      else this.openFlyout(wrap, spec);
    });
    this.hoverHelp(b, () => ref.face);
    wrap.append(b);
    if (toolbarMode(this.app) === 'dropdown') wrap.append(drop);
    this.parents.push(ref);
    return wrap;
  }

  /**
   * Double-click a parent button or one of its tools: the family's defaults
   * dialog directly (a command such as Cabinet Defaults or Floor Defaults,
   * else the Default Settings section, e.g. Door Defaults), else Default
   * Settings with the family selected.
   */
  private openDefaults(spec: ParentSpec, childId?: string): void {
    this.closeFlyout();
    openFamilyDefaults(this.app, spec, childId);
  }

  private openFlyout(anchor: HTMLElement, spec: ParentSpec): void {
    this.closeFlyout();
    const pop = div('tb-flyout');
    pop.dataset.family = spec.family;
    pop.setAttribute('role', 'menu');
    const title = div('tb-flyout-title');
    title.textContent = spec.label;
    pop.append(title);
    const face = this.faceOf(spec);
    for (const ch of spec.children) {
      const id = typeof ch === 'string' ? ch : ch.id;
      if (typeof ch === 'string' && !isRegistered(ch)) continue;
      const row = document.createElement('button');
      row.type = 'button';
      row.className = 'tb-flyout-item';
      row.setAttribute('role', 'menuitem');
      const missing = isMissing(ch);
      const state = missing ? { enabled: false, checked: false } : commandState(this.app, id);
      const active = !missing && (isActiveTool(this.app, id) || state.checked);
      if (active) row.classList.add('active');
      if (id === face) row.classList.add('face');
      row.disabled = missing || !state.enabled;
      const label = labelOf(ch);
      row.innerHTML = `<span class="ico">${iconFor(id, label)}</span><span class="lbl"></span><span class="key"></span>`;
      row.querySelector('.lbl')!.textContent = missing ? `${label}` : label;
      row.querySelector('.key')!.textContent = missing ? '' : hotkeyText(id) ?? '';
      if (missing) row.title = 'Not available yet';
      row.addEventListener('click', () => {
        this.closeFlyout();
        this.setLastUsed(spec.family, id);
        activate(this.app, id);
        this.refresh();
      });
      row.addEventListener('dblclick', () => this.openDefaults(spec, id));
      if (!missing) this.hoverHelp(row, id);
      pop.append(row);
    }
    pop.addEventListener('keydown', (e) => {
      const items = [...pop.querySelectorAll<HTMLButtonElement>('.tb-flyout-item:not(:disabled)')];
      const i = items.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        this.closeFlyout();
      } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        e.stopPropagation();
        const n = items[(i + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length];
        n?.focus();
      }
    });
    document.body.append(pop);
    const r = anchor.getBoundingClientRect();
    const pr = pop.getBoundingClientRect();
    pop.style.left = `${Math.max(2, Math.min(window.innerWidth - pr.width - 2, r.left))}px`;
    pop.style.top = `${Math.min(window.innerHeight - pr.height - 2, r.bottom + 1)}px`;
    anchor.classList.add('open');
    this.flyout = pop;
    (pop.querySelector('.tb-flyout-item.face:not(:disabled)') as HTMLElement | null)?.focus({ preventScroll: true });
  }

  closeFlyout(): void {
    if (!this.flyout) return;
    const fam = this.flyout.dataset.family;
    this.host.querySelector(`.tb-parent[data-family="${fam}"]`)?.classList.remove('open');
    this.flyout.remove();
    this.flyout = null;
    statusHelp(null);
  }

  // ---------------------------------------------------------------- controls

  private control(c: ControlSpec): HTMLElement | null {
    const app = this.app;
    if (c.control === 'search') {
      // One field for the life of the toolbar (rebuilds move it, keeping what was typed).
      this.search ??= new ToolSearch(app);
      return this.search.el;
    }
    if (c.control === 'floor') {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'tb-btn tb-floor';
      b.title = 'Change Floor/Reference';
      b.innerHTML = `<span class="ico">${iconFor('levels.change')}</span><span class="tb-floor-num"></span>`;
      b.addEventListener('click', () => {
        const r = b.getBoundingClientRect();
        const levels = [...app.store.data.levels].reverse();
        openContextMenu(app, null, { x: r.left, y: r.bottom + 1 }, 'custom', [
          { label: 'Change Floor/Reference', header: true },
          ...levels.map((l) => ({ label: l.name, radio: true, checked: l.id === app.levelId, run: () => app.setLevel(l.id) })),
          { separator: true },
          { label: 'Build New Floor…', icon: 'levels.addAbove', command: 'levels.addAbove' },
          { label: 'Floor Defaults…', icon: 'levels.settings', command: 'levels.settings' },
        ]);
      });
      this.hoverHelp(b, 'levels.change');
      this.controls.push({ kind: 'floor', el: b });
      return b;
    }
    const sel = document.createElement('select');
    sel.className = `tb-select tb-${c.control}`;
    sel.addEventListener('keydown', (e) => e.stopPropagation());
    if (c.control === 'planView') {
      sel.title = 'Saved Plan View (layer set)';
      sel.addEventListener('change', () => {
        sel.blur();
        const before = app.store.revision;
        app.store.mutateWithoutHistory((d) => (d.activeLayerSet = sel.value));
        app.view3d.acceptRevision(before);
        app.editor.invalidate();
        app.ui.refreshPanels();
      });
    } else {
      // X18's Select Current Tab: every open view window; choosing one activates it.
      sel.title = 'Select Current Tab';
      sel.addEventListener('change', () => {
        sel.blur();
        const views = viewsOf(app);
        if (views) views.activate(sel.value);
        else app.setLayout(sel.value);
      });
    }
    this.controls.push({ kind: c.control, el: sel });
    return sel;
  }

  private refreshControls(): void {
    const app = this.app;
    for (const c of this.controls) {
      if (c.kind === 'floor') {
        const lv = app.level();
        const floors = app.store.data.levels;
        const num = c.el.querySelector('.tb-floor-num')!;
        const idx = floors.findIndex((l) => l.id === lv.id);
        const firstFloor = floors.findIndex((l) => l.kind === 'floor');
        const n = idx - (firstFloor < 0 ? 0 : firstFloor) + 1;
        num.textContent = String(n);
        c.el.title = `Change Floor/Reference: ${lv.name}`;
      } else if (c.kind === 'planView') {
        const sel = c.el as HTMLSelectElement;
        const d = app.store.data;
        const sig = d.layerSets.map((s) => `${s.id}:${s.name}`).join('|');
        if (sel.dataset.sig !== sig) {
          sel.dataset.sig = sig;
          // The same "… Plan View" names as the tab title and the Project Browser.
          sel.replaceChildren(...d.layerSets.map((s) => option(s.id, /view$/i.test(s.name) ? s.name : `${s.name} View`)));
        }
        sel.value = d.activeLayerSet;
      } else if (c.kind === 'viewTab') {
        const sel = c.el as HTMLSelectElement;
        const views = viewsOf(app);
        const list = views ? views.list() : [];
        const sig = list.map((v) => `${v.id}:${v.title}`).join('|');
        if (sel.dataset.sig !== sig) {
          sel.dataset.sig = sig;
          sel.replaceChildren(...list.map((v) => option(v.id, v.title)));
        }
        if (views) sel.value = views.active.id;
      }
    }
  }

  /** Update active/checked/enabled states and parent faces (and rebuild when the view type changes). */
  refresh(): void {
    const app = this.app;
    if (this.key() !== this.builtKey) {
      this.build();
      return;
    }
    for (const b of this.buttons) {
      const tool = tools.get(b.id);
      const st = tool ? { enabled: true, checked: isActiveTool(app, b.id) } : commandState(app, b.id);
      b.el.disabled = !st.enabled;
      b.el.classList.toggle('active', st.checked);
    }
    for (const p of this.parents) {
      const face = this.faceOf(p.spec);
      if (!face) continue;
      if (this.registeredChildren(p.spec).includes(app.tool)) this.setLastUsed(p.spec.family, app.tool);
      if (face !== p.face) {
        p.face = face;
        p.el.dataset.id = face;
        p.el.querySelector('.ico')!.innerHTML = iconFor(face, labelOf(face));
      }
      const st = tools.get(face) ? { enabled: true, checked: isActiveTool(app, face) } : commandState(app, face);
      p.el.classList.toggle('active', st.checked);
      const title = withHotkey(labelOf(face), face);
      p.el.title = title;
      p.el.setAttribute('aria-label', `${title} (${p.spec.label} family)`);
    }
    this.refreshControls();
  }
}

function div(cls: string): HTMLDivElement {
  const d = document.createElement('div');
  d.className = cls;
  return d;
}

function option(value: string, label: string): HTMLOptionElement {
  const o = document.createElement('option');
  o.value = value;
  o.textContent = label;
  return o;
}
