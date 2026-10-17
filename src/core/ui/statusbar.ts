// The Status Bar (docs/UI-REFERENCE.md §1.6), left to right: Active Status
// (hover help for buttons and menu items, else the active tool's hint, the
// selection), Floor Level, Object Layer, Object Drawing Group, Coordinates,
// View Window Size, Render Status. Which fields show is a preference
// (right-click the status bar), as in Chief's Preferences > Appearance.
//
// The shell keeps writing #status-hint and #status-coords; this module lays
// out those and the other fields. Outside the plan, Active Status describes
// the active view (3D navigation, layout, Materials List) and the plan's
// coordinates are hidden.

import type { App } from '../app';
import { layers as layerRegistry, workspaceViews } from '../registry';
import { layersOf } from '../edit-tools-builtin';
import { activeViewType } from './toolbar-layout';
import { focusedView } from './shell-commands';
import { openContextMenu, setContextStatusSink } from './contextmenu';
import { onDialogStackChange } from './dialog';
import { currentSheet, onLayoutState, sheetIndex } from '../../features/layout/state';

export interface StatusField {
  id: string;
  label: string;
  default: boolean;
}

/** Fields in Chief's order. */
export const STATUS_FIELDS: StatusField[] = [
  { id: 'floor', label: 'Floor Level / Layout Page', default: true },
  { id: 'layer', label: 'Object Layer', default: true },
  { id: 'group', label: 'Object Drawing Group', default: false },
  { id: 'coords', label: 'Coordinates', default: true },
  { id: 'size', label: 'View Window Size', default: false },
  { id: 'render', label: 'Render Status', default: true },
];

export class StatusBar {
  private host: HTMLElement;
  private help: HTMLElement;
  /** The element whose hover help is showing. */
  private helpSource: Element | null = null;
  private hint: HTMLElement;
  private fields = new Map<string, HTMLElement>();
  private scheduled = false;

  constructor(private app: App) {
    const host = document.querySelector<HTMLElement>('#statusbar');
    if (!host) throw new Error('Missing #statusbar');
    this.host = host;
    host.classList.add('app-status');
    host.replaceChildren();
    const active = el('div', 'sb-active');
    this.help = el('span', 'sb-help');
    this.help.id = 'status-help';
    this.help.hidden = true;
    this.hint = el('span', 'sb-hint');
    this.hint.id = 'status-hint';
    active.append(this.help, this.hint);
    host.append(active);
    for (const f of STATUS_FIELDS) {
      const s = el('span', `sb-field sb-${f.id}`);
      s.id = `status-${f.id}`;
      s.dataset.field = f.id;
      s.title = f.label;
      this.fields.set(f.id, s);
      host.append(s);
    }
    host.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      const shown = this.shown();
      openContextMenu(app, null, { x: e.clientX, y: e.clientY }, 'statusbar', [
        { label: 'Status Bar', header: true },
        ...STATUS_FIELDS.map((f) => ({
          label: f.label,
          checked: shown.has(f.id),
          run: () => {
            const prefs = { ...this.prefFields() };
            prefs[f.id] = !shown.has(f.id);
            app.prefs.set('statusFields', prefs);
            this.update();
          },
        })),
      ]);
    });
    setContextStatusSink((t) => this.setHelp(t));
    // A toolbar button that switched the view is rebuilt with the toolbar and
    // never sees the pointer leave: its help goes when the pointer moves off
    // it or the view changes.
    document.addEventListener(
      'pointermove',
      (e) => {
        const s = this.helpSource;
        if (s && (!s.isConnected || !(e.target instanceof Node && s.contains(e.target)))) this.setHelp(null);
      },
      { capture: true, passive: true },
    );
    app.views?.onChange(() => {
      if (this.helpSource) this.setHelp(null);
    });
    // A button that opened a dialog never sees the pointer leave: drop its hover help.
    onDialogStackChange(() => this.setHelp(null));
    app.editor.onSelectionChange(() => this.schedule());
    app.store.onChange(() => this.schedule());
    app.prefs.onChange(() => this.schedule());
    app.editor.onToolChange(() => this.schedule());
    app.views?.onChange(() => this.schedule());
    // Floor Level follows Up/Down One Floor, the Floor control and walking between floors [M p.25].
    (app as App & { onLevelChange?(fn: () => void): void }).onLevelChange?.(() => this.schedule());
    onLayoutState(() => this.schedule());
    const ro = new ResizeObserver(() => this.schedule());
    ro.observe(app.editor.canvas);
    ro.observe(app.view3d.renderer.domElement);
    this.update();
  }

  private prefFields(): Record<string, boolean> {
    const p = this.app.prefs.get('statusFields');
    return p && typeof p === 'object' ? (p as Record<string, boolean>) : {};
  }

  private shown(): Set<string> {
    const p = this.prefFields();
    return new Set(STATUS_FIELDS.filter((f) => p[f.id] ?? f.default).map((f) => f.id));
  }

  /** Hover help replaces the Active Status text until cleared with null (or the pointer leaves `source`). */
  setHelp(text: string | null, source?: Element): void {
    this.help.hidden = !text;
    this.hint.hidden = !!text;
    this.help.textContent = text ?? '';
    this.helpSource = text ? source ?? null : null;
  }

  setField(name: string, text: string): void {
    const f = this.fields.get(name);
    if (f) f.textContent = text;
  }

  private schedule(): void {
    if (this.scheduled) return;
    this.scheduled = true;
    requestAnimationFrame(() => {
      this.scheduled = false;
      this.update();
    });
  }

  /** Recompute the derived fields (floor, layer, size, render) and visibility. */
  update(): void {
    const app = this.app;
    const shown = this.shown();
    for (const [id, f] of this.fields) f.hidden = !shown.has(id) || (!f.textContent && id !== 'coords');
    const view = activeViewType(app, focusedView());
    // Floor Level / Layout Page
    const lv = app.level();
    const levels = app.store.data.levels;
    const first = Math.max(0, levels.findIndex((l) => l.kind === 'floor'));
    const n = levels.findIndex((l) => l.id === lv.id) - first + 1;
    let floorText = `Floor ${n}`;
    if (view === 'layout') {
      const sheet = currentSheet(app);
      floorText = sheet ? `Page ${sheetIndex(app, sheet.id) + 1}` : 'Page';
    }
    this.setField('floor', floorText);
    // Active Status for views without the plan editor's hint.
    const viewHint = this.viewHint(view);
    if (viewHint !== null) app.ui.setHint(viewHint);
    else if (this.lastView !== view) app.editor.updateStatus();
    this.lastView = view;
    const coords = this.fields.get('coords')!;
    if (view !== 'plan') coords.textContent = '';
    this.fields.get('floor')!.title = `Floor Level: ${lv.name}`;
    // Object Layer
    const sel = app.selection;
    let layerText = '';
    if (sel.length) {
      const names = new Set<string>();
      for (const r of sel) {
        const ls = layersOf(app, r);
        if (ls.length) names.add(layerRegistry.get(ls[0])?.name ?? ls[0]);
      }
      layerText = names.size > 1 ? 'Layer: Multiple Values' : names.size ? `Layer: ${[...names][0]}` : '';
    }
    this.setField('layer', layerText);
    // Drawing group: not modelled; shows the default group.
    this.setField('group', sel.length ? 'Group: 0' : '');
    // View window size
    const pane = view === '3d' ? app.view3d.renderer.domElement : app.editor.canvas;
    this.setField('size', pane.clientWidth ? `${pane.clientWidth} × ${pane.clientHeight}` : '');
    // Render status
    // A renderer can report its own status (the ray tracer's samples) in scene.userData.renderStatus.
    const renderStatus = (app.view3d.scene.userData as { renderStatus?: string }).renderStatus;
    this.setField('render', view === '3d' ? (renderStatus ?? (app.layout === 'walk' ? 'Walkthrough' : 'Finished Rendering')) : '');
    for (const [id, f] of this.fields) f.hidden = !shown.has(id) || (!f.textContent && (id !== 'coords' || view !== 'plan'));
    void this.host;
  }

  private lastView = '';

  /** Active Status text for a non-plan view, or null in the plan (the editor's tool hint). */
  private viewHint(view: string): string | null {
    const app = this.app;
    if (view === 'plan') return null;
    if (view === '3d') {
      if (app.tool !== 'select') return null; // the Material Painter and other 3D tools keep their own hint
      if (app.selection.length) return null; // "<Object> selected" (the Select tool's hint)
      if (app.views?.active.kind === 'walk') return 'Full Camera: W A S D or the arrow keys move, the mouse looks around, Shift runs, Esc releases the mouse.';
      return '3D view: drag to move the camera (Mouse-Orbit, Mouse-Pan, Mouse-Dolly on the 3D toolbar), wheel to zoom; click an object to select it, double-click to open it.';
    }
    if (view === 'layout') return workspaceViews.get(app.views?.active.workspace ?? 'layout')?.hint?.(app) || 'Layout: send views to the page from the plan or 3D (Send to Layout); Page Up / Page Down change pages.';
    if (view === 'materials-list') return 'Materials List: edit unit costs, markup and notes in the table; Export saves it as a spreadsheet.';
    return null;
  }
}

function el(tag: string, cls: string): HTMLElement {
  const e = document.createElement(tag);
  e.className = cls;
  return e;
}
