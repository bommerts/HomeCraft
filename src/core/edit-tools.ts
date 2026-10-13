// Edit Toolbar and contextual menu actions (Chief Architect X18: the Edit
// Toolbar above the status bar shows buttons for the current selection; a
// right-click opens a contextual menu with the same entries).
//
// Core registers Chief's common tools (Open Object, Copy/Paste, Delete,
// Transform/Replicate...) and the object-specific ones that wrap existing
// commands (core/edit-tools-builtin.ts). Features add their own with
//
//   registerEditTool({ id, label, icon, order, types: ['wall'], run(app, refs) {...} })
//   registerEditAction({ id, label, icon, appliesTo(app, refs), run(app, refs) })
//
// Order (Chief's, from the line-based object list): 10 Select Next Object,
// 20 Open Object, 30 Copy/Paste, 40 Delete, 50 Transform/Replicate, 60
// Multiple Copy, 70 Make Parallel/Perpendicular, 80 Point to Point Move,
// 90 Center Object, 100 Reflect About Object, 200-499 object-specific
// tools, 500+ Object Layer Properties, Align/Distribute, Calculate Materials.

import type { App } from './app';
import type { EntityRef } from './drawing';
import { tools } from './registry';

export type EditView = 'plan' | '3d';

export interface EditTool {
  id: string;
  label: string;
  /** Icon id in the central set (core/ui/icons) or SVG markup. Defaults to the tool id. */
  icon?: string;
  order?: number;
  /** Entity types this applies to; every selected ref must match. Default '*'. */
  types?: string[] | '*';
  /** Available when several objects are selected. Default true. */
  multi?: boolean;
  /** Views it appears in. Default both. */
  views?: EditView[];
  /** Also shown with nothing selected while this returns true (e.g. painter scopes). */
  noSelection?: boolean;
  /** Extra applicability test (after types/multi/views). */
  appliesTo?(app: App, refs: EntityRef[]): boolean;
  /** Greyed out when false. */
  enabled?(app: App, refs: EntityRef[]): boolean;
  /** Shaded with a check mark when true (toggles and modes). */
  checked?(app: App, refs: EntityRef[]): boolean;
  /** Hotkey text for tooltips and menus (binding is done by commands). */
  hotkey?: string;
  /** Longer text for the status bar. */
  description?: string;
  /** A family: a flyout on the Edit Toolbar, a submenu in contextual menus. */
  children?: EditTool[];
  /** Separator before this entry in contextual menus. */
  separator?: boolean;
  run?(app: App, refs: EntityRef[]): void | Promise<void>;
}

/** The simpler form named in the roadmap: an action with its own applicability test. */
export interface EditAction {
  id: string;
  label: string;
  icon?: string;
  order?: number;
  description?: string;
  appliesTo(app: App, refs: EntityRef[]): boolean;
  enabled?(app: App, refs: EntityRef[]): boolean;
  run(app: App, refs: EntityRef[]): void | Promise<void>;
}

const map = new Map<string, EditTool>();
const listeners: (() => void)[] = [];

export const editTools = {
  get(id: string): EditTool | undefined {
    return map.get(id);
  },
  all(): EditTool[] {
    return [...map.values()];
  },
  onChange(fn: () => void): void {
    listeners.push(fn);
  },
};

/** Register (or replace, by id) an Edit Toolbar / contextual menu tool. */
export function registerEditTool(t: EditTool): void {
  map.set(t.id, t);
  for (const fn of listeners) fn();
}

/** Register an action shown for any selection its `appliesTo` accepts (object-specific order 300). */
export function registerEditAction(a: EditAction): void {
  registerEditTool({ order: 300, ...a, types: '*', multi: true });
}

/** Does tool `t` apply to `refs` in `view`? Errors count as "no". */
export function editToolApplies(app: App, t: EditTool, refs: EntityRef[], view: EditView): boolean {
  if (t.views && !t.views.includes(view)) return false;
  try {
    if (!refs.length) return !!t.noSelection && (t.appliesTo ? t.appliesTo(app, refs) : false);
    if (refs.length > 1 && t.multi === false) return false;
    const types = t.types ?? '*';
    if (types !== '*' && !refs.every((r) => types.includes(r.type))) return false;
    return t.appliesTo ? t.appliesTo(app, refs) : true;
  } catch (err) {
    console.error(`Edit tool "${t.id}" failed`, err);
    return false;
  }
}

export function editToolEnabled(app: App, t: EditTool, refs: EntityRef[]): boolean {
  try {
    return t.enabled ? t.enabled(app, refs) : true;
  } catch {
    return false;
  }
}

export function editToolChecked(app: App, t: EditTool, refs: EntityRef[]): boolean {
  try {
    return t.checked ? t.checked(app, refs) : false;
  } catch {
    return false;
  }
}

/** The tools for a selection in a view, in Chief's order. Families keep only applicable children. */
export function editToolsFor(app: App, refs: EntityRef[], view: EditView = 'plan'): EditTool[] {
  const out: EditTool[] = [];
  for (const t of map.values()) {
    if (!editToolApplies(app, t, refs, view)) continue;
    if (t.children) {
      const kids = t.children.filter((k) => editToolApplies(app, { ...k, types: k.types ?? t.types, noSelection: k.noSelection ?? t.noSelection }, refs, view));
      if (!kids.length) continue;
      out.push({ ...t, children: kids });
    } else out.push(t);
  }
  return out.sort((a, b) => (a.order ?? 300) - (b.order ?? 300) || a.label.localeCompare(b.label));
}

/**
 * Run a tool, reporting failures as a toast. An internal plan tool (no
 * toolbar group or menu) it switches to as it runs (the CAD edit clicks,
 * Join Roof Planes...) is a click mode of the selection, Tool.subMode,
 * unless that tool says otherwise.
 */
export function runEditTool(app: App, t: EditTool, refs: EntityRef[]): void {
  if (!t.run || !editToolEnabled(app, t, refs)) return;
  if (app.store.previewing) app.editor.cancelPending();
  const before = app.tool;
  try {
    // The steps the tool records name it in the Action History (not the selection it ran on).
    const run = (): void | Promise<void> => t.run!(app, refs);
    const r = typeof app.store.withLabel === 'function' ? app.store.withLabel(t.label.replace(/[.…]+$/, ''), run) : run();
    if (r && typeof (r as Promise<void>).catch === 'function')
      (r as Promise<void>).catch((err) => {
        console.error(err);
        app.ui.toast(`${t.label}: ${err instanceof Error ? err.message : String(err)}`, 'error');
      });
  } catch (err) {
    console.error(err);
    app.ui.toast(`${t.label}: ${err instanceof Error ? err.message : String(err)}`, 'error');
  }
  const mode = app.tool !== before ? tools.get(app.tool) : undefined;
  if (mode && mode.subMode === undefined && !mode.group && !mode.menu) mode.subMode = true;
}
