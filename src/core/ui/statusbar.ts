// The Status Bar (docs/CHIEF-UI.md §1.6), left to right: Active Status
// (hover help for buttons and menu items, else the active tool's hint, the
// selection), Floor Level, Object Layer, Object Drawing Group, Coordinates,
// View Window Size, Render Status. Which fields show is a preference
// (right-click the status bar), as in Chief's Preferences > Appearance.
//
// The shell keeps writing #status-hint, #status-sel and #status-coords;
// this module lays out those and the other fields.

import type { App } from '../app';
import { layers as layerRegistry } from '../registry';
import { layersOf } from '../edit-tools-builtin';
import { activeViewType } from './chief-toolbars';
import { focusedView } from './chief-commands';
import { openContextMenu, setContextStatusSink } from './contextmenu';

export interface StatusField {
  id: string;
  label: string;
  default: boolean;
}

/** Fields in Chief's order. */
export const STATUS_FIELDS: StatusField[] = [
  { id: 'sel', label: 'Selected Objects', default: true },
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
  private hint: HTMLElement;
  private fields = new Map<string, HTMLElement>();
  private scheduled = false;

  constructor(private app: App) {
    const host = document.querySelector<HTMLElement>('#statusbar');
    if (!host) throw new Error('Missing #statusbar');
    this.host = host;
    host.classList.add('chief-status');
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
    app.editor.onSelectionChange(() => this.schedule());
    app.store.onChange(() => this.schedule());
    app.prefs.onChange(() => this.schedule());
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

  /** Hover help replaces the Active Status text until cleared with null. */
  setHelp(text: string | null): void {
    this.help.hidden = !text;
    this.hint.hidden = !!text;
    this.help.textContent = text ?? '';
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
    this.setField('floor', view === 'layout' ? 'Layout' : `Floor ${n}`);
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
    this.setField('render', view === '3d' ? (app.layout === 'walk' ? 'Walkthrough' : 'Finished Rendering') : '');
    for (const [id, f] of this.fields) f.hidden = !shown.has(id) || (!f.textContent && id !== 'coords');
    void this.host;
  }
}

function el(tag: string, cls: string): HTMLElement {
  const e = document.createElement(tag);
  e.className = cls;
  return e;
}
