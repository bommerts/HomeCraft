// "<Object> Specification" dialogs (docs/UI-REFERENCE.md §8.1–8.2, [M p.20–24]).
//
// Open Object (Edit Toolbar button `edit.openObject`, Ctrl+E), a
// double-click on an object in plan or 3D, or Enter on a selection opens
// the selected objects' Specification dialog: the panel list on the left
// (our property sections grouped into Chief's panels by spec-panels.ts),
// the active panel's settings in the middle, a live 3D preview on the right,
// Number Style… and OK / Cancel / Help at the bottom.
//
// Edits apply at once (the preview and the plan behind the dialog update),
// inside a PlanStore transaction: OK records them as ONE undo step, Cancel
// rolls them all back. Several selected objects share one dialog: settings
// they have in common are shown, differing values read "No Change".
//
// Contract (§11.2): openSpecDialog(app, refs) for Open Object / double-click.

import { getApp, type App } from '../app';
import type { EntityRef } from '../drawing';
import { entityTypes, layers, registerCommand, registerFeature, type Field } from '../registry';
import { layersOf } from '../edit-tools-builtin';
import { isDialogOpen } from './dialog';
import { PaneledDialog, type PanelDef } from './paneled';
import { collectSections, mergeSections } from './spec-merge';
import { groupPanels, PLAN_PREVIEW_PANELS, specTitle } from './spec-panels';
import { SpecPreview, validTechnique, type PreviewTechnique } from './spec-preview';

export { collectSections, mergeSections } from './spec-merge';

function entityTitle(app: App, ref: EntityRef): string {
  try {
    return entityTypes.get(ref.type)?.title(app, ref.id) ?? ref.type;
  } catch {
    return ref.type;
  }
}

function exists(app: App, ref: EntityRef): boolean {
  try {
    return entityTypes.get(ref.type)?.exists(app, ref.id) ?? false;
  } catch {
    return false;
  }
}

const TYPE_LABELS: Record<string, string> = {
  wall: 'Wall',
  opening: 'Door/Window',
  room: 'Room',
  object: 'Object',
  stair: 'Staircase',
  roofPlane: 'Roof Plane',
  cad: 'CAD',
  dimension: 'Dimension',
};

let previewTechnique: PreviewTechnique = 'standard';
let current: SpecDialog | null = null;

function defaultTechnique(app: App): PreviewTechnique {
  const v = app.prefs.get('dialogPreview');
  if (v === 'vector') return 'vector';
  const t = validTechnique(previewTechnique);
  // The dialog preference names the starting technique; Plan View is only ever a panel's choice.
  return t === 'plan' ? 'standard' : t;
}

const refKey = (r: EntityRef): string => `${r.type}:${r.id}`;
const sameRefs = (a: EntityRef[], b: EntityRef[]): boolean => a.length === b.length && a.every((r, i) => refKey(r) === refKey(b[i]));

/**
 * Fields as a Specification dialog shows them: no Delete buttons (Chief puts
 * Delete on the Edit Toolbar and the contextual menu, never in a dialog
 * whose Cancel promises a rollback), and no stale "(F)"-style key hints.
 */
function specFields(fields: Field[]): Field[] {
  return fields
    .filter((f) => !(f.kind === 'button' && (/^delete\b/i.test(f.label) || (f.danger && /delete|remove/i.test(f.label)))))
    .map((f) => (f.kind === 'button' && /\s\((?:Shift\+)?[A-Z]\)$/.test(f.label) ? { ...f, label: f.label.replace(/\s\((?:Shift\+)?[A-Z]\)$/, '') } : f));
}

class SpecDialog {
  private readonly dlg: PaneledDialog;
  private readonly preview: SpecPreview;
  private readonly unsubscribe: () => void;
  private done = false;
  private refs: EntityRef[];
  /** The editor's selection when the dialog last looked (see onStoreChange). */
  private lastSelection: EntityRef[];

  constructor(
    private readonly app: App,
    refs: EntityRef[],
  ) {
    this.refs = refs;
    this.lastSelection = [...app.selection];
    const store = app.store;
    if (store.previewing) app.editor.cancelPending();
    store.beginTransaction();
    const types = [...new Set(refs.map((r) => r.type))];
    const type = types.length === 1 ? types[0] : '*';
    const title =
      types.length === 1
        ? specTitle(
            type,
            refs.map((r) => entityTitle(app, r)),
            TYPE_LABELS[type],
          )
        : 'Multiple Object Specification';
    let preview: SpecPreview | null = null;
    let dlg: PaneledDialog | null = null;
    try {
      preview = new SpecPreview(app, refs, {
        technique: defaultTechnique(app),
        onTechnique: (t) => {
          if (t !== 'plan') previewTechnique = t;
        },
      });
      this.preview = preview;
      dlg = new PaneledDialog({
        title,
        key: `spec:${type}`,
        className: 'spec-dialog',
        preview: preview.el,
        panels: () => this.panels(type),
        onOk: () => this.finish(true),
        onCancel: () => this.finish(false),
        onHelp: () => showSpecHelp(app, title),
        onPanel: (name) => preview!.setPanelWantsPlan(PLAN_PREVIEW_PANELS.has(name)),
      });
      this.dlg = dlg;
      preview.setPanelWantsPlan(PLAN_PREVIEW_PANELS.has(dlg.activePanel));
      preview.start();
      this.unsubscribe = store.onChange(() => this.onStoreChange());
    } catch (err) {
      preview?.dispose();
      dlg?.close();
      store.rollbackTransaction();
      throw err;
    }
  }

  private panels(type: string): PanelDef[] {
    const lists = this.refs.map((r) => collectSections(this.app, r));
    const sections = mergeSections(lists);
    // Chief: every specification dialog has a LAYER panel.
    if (!sections.some((s) => /^layer$/i.test(s.title))) sections.push({ title: 'Layer', panel: 'Layer', order: 900, fields: this.layerFields() } as (typeof sections)[number]);
    const panels = groupPanels(type === '*' ? '' : type, sections);
    if (!panels.length) return [{ name: 'General', note: this.refs.length > 1 ? 'The selected objects have no settings in common.' : 'This object has no editable settings.' }];
    return panels
      .map((p) => ({
        name: p.name,
        groups: [...p.sections]
          .sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
          .map((s) => ({ title: s.title, fields: specFields(s.fields) }))
          .filter((g) => g.fields.length),
      }))
      .filter((p) => p.groups.length);
  }

  /** The Layer panel: the layers the selection is drawn on, and the way to the layer settings. */
  private layerFields(): Field[] {
    const names = new Set<string>();
    for (const r of this.refs) for (const id of layersOf(this.app, r)) names.add(layers.get(id)?.name ?? id);
    return [
      { kind: 'info', label: 'Layer', value: names.size ? [...names].join(', ') : 'None' },
      { kind: 'button', label: 'Active Layer Display Options…', run: () => this.app.ui.sideWindows.show('layers') },
    ];
  }

  private refreshTimer = 0;

  private onStoreChange(): void {
    if (this.done) return;
    window.clearTimeout(this.refreshTimer);
    this.refreshTimer = window.setTimeout(() => {
      if (this.done) return;
      // An edit inside the dialog can replace the edited objects and select the
      // new ones (a room's Type creates its room tag, so "auto:..." becomes the
      // tag): follow the selection, so the panels and the preview keep working.
      const sel = this.app.selection;
      if (!sameRefs(sel, this.lastSelection)) {
        this.lastSelection = [...sel];
        if (sel.length && !sameRefs(sel, this.refs) && sel.every((r) => exists(this.app, r))) {
          this.refs = [...sel];
          this.preview.setRefs(this.refs);
        }
      }
      // An untagged room also gets a new id when an edit gives it a tag without selecting it: follow it.
      const live = this.refs.map((r) => (r.type === 'room' ? { type: 'room', id: this.app.store.room(r.id)?.id ?? r.id } : r)).filter((r) => exists(this.app, r));
      if (!live.length) {
        // The objects were deleted from inside the dialog (e.g. an action button): keep that.
        this.finish(true);
        return;
      }
      if (live.length !== this.refs.length || live.some((r, i) => r.id !== this.refs[i].id)) {
        this.refs = live;
        this.preview.setRefs(live);
      }
      this.dlg.refresh();
      this.preview.scheduleRebuild();
    }, 0);
  }

  /** The Action History name of the dialog's step: "Edit Wall", "Edit 3 Objects". */
  private stepLabel(): string | undefined {
    if (this.refs.length > 1) return `Edit ${this.refs.length} Objects`;
    const r = this.refs[0];
    if (!r) return undefined;
    try {
      const title = entityTypes.get(r.type)?.title(this.app, r.id);
      return title ? `Edit ${title}` : undefined;
    } catch {
      return undefined;
    }
  }

  finish(ok: boolean): void {
    if (this.done) return;
    // Closing blurs the focused field, which commits what was typed (Cancel rolls it back below).
    this.dlg.close();
    this.done = true;
    window.clearTimeout(this.refreshTimer);
    this.unsubscribe();
    this.preview.dispose();
    const store = this.app.store;
    if (store.previewing) this.app.editor.cancelPending();
    if (ok) store.commitTransaction(this.stepLabel());
    else store.rollbackTransaction();
    if (current === this) current = null;
    this.app.editor.requestDraw();
    this.app.ui.refreshPanels();
  }
}

function showSpecHelp(app: App, title: string): void {
  void app.ui.dialog({
    title: `Help: ${title}`,
    width: '520px',
    body: [
      'Settings for the selected object are grouped into panels: click a panel in the list on the left, or press Ctrl+Tab / Ctrl+Shift+Tab to move between them.',
      'Changes show at once in the preview on the right and in the plan. Click OK to keep them (one undo step) or Cancel to discard them.',
      'Value fields accept one math operation: type +, -, * or " /" (with a space before the slash) followed by a number, e.g. 36" + 6.',
      'With several objects selected, settings that differ read "No Change"; type N to restore No Change. A check box with a solid fill differs between objects.',
      'Preview: drag to orbit around the object, use the wheel to zoom. The buttons above it choose the rendering technique, fill the window, turn mouse orbiting and color on or off, and show line weights in plan view.',
      'Number Style… sets how distances and angles display in dialogs for this session.',
    ].join('\n\n'),
    buttons: [{ id: 'ok', label: 'OK', primary: true }],
  });
}

/** Show the generated Specification dialog for these objects (no type-specific `open`). */
export function showSpecDialog(app: App, refs: EntityRef[]): void {
  const live = refs.filter((r) => exists(app, r));
  if (!live.length || current) return;
  current = new SpecDialog(app, live);
}

/** True while a Specification dialog is open. */
export function isSpecDialogOpen(): boolean {
  return current !== null;
}

let routing = false;

/**
 * Open Object: an entity type with its own `open` (a feature dialog, an
 * inline editor, opening a camera view) keeps it; types whose `open` only
 * shows the Properties panel, and types without one, get the generated
 * Specification dialog. Several objects always share the generated dialog.
 */
export function openSpecDialog(app: App = getApp(), refs: EntityRef[] = app.selection): void {
  const list = refs.filter((r) => exists(app, r));
  if (!list.length || current) return;
  const t = list.length === 1 ? entityTypes.get(list[0].type) : undefined;
  if (t?.open && !routing) {
    let wantsPanel = false;
    const ui = app.ui;
    const showPanel = ui.showPanel;
    ui.showPanel = (id: string) => {
      if (id === 'properties') wantsPanel = true;
      else showPanel.call(ui, id);
    };
    routing = true;
    try {
      t.open(app, list[0].id);
    } catch (err) {
      console.error(err);
      wantsPanel = true;
    } finally {
      ui.showPanel = showPanel;
      routing = false;
    }
    if (wantsPanel) showSpecDialog(app, list);
    return;
  }
  showSpecDialog(app, list);
}

// ---------------------------------------------------------------------------
// Open Object command, Enter, and double-click in 3D

const planShowing = (app: App): boolean => app.layout === 'plan' || app.layout === 'split' || app.layout === '3d';

registerCommand({
  id: 'edit.openObject',
  label: 'Open Object…',
  menu: 'Edit',
  order: 16,
  key: 'Ctrl+E',
  description: 'Open the specification dialog of the selected object.',
  enabled: (app) => planShowing(app) && app.selection.length > 0,
  run: (app) => openSpecDialog(app, app.selection),
});

registerFeature({
  id: 'spec-dialogs',
  init(app) {
    // 3D: the first click of a double-click selects; the double-click opens the selection.
    const canvas = app.view3d?.renderer?.domElement;
    canvas?.addEventListener('dblclick', (e) => {
      if (app.view3d.mode !== 'orbit' || e.button !== 0 || isDialogOpen()) return;
      if (app.selection.length) openSpecDialog(app, app.selection);
    });
    // Enter on a selection (Select Objects tool) opens it. Registered after the
    // shell's key router (which runs first and marks keys it used as handled).
    setTimeout(() => {
      window.addEventListener('keydown', (e) => {
        if (e.key !== 'Enter' || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey || e.repeat) return;
        if (isDialogOpen() || !planShowing(app) || app.tool !== 'select' || !app.selection.length) return;
        const t = e.target as HTMLElement | null;
        if (t && t !== document.body && (t.closest('input, textarea, select, button, a, [contenteditable], [role=menu], [role=menubar], [role=menuitem]') || t.isContentEditable)) return;
        e.preventDefault();
        openSpecDialog(app, app.selection);
      });
    }, 0);
  },
});
