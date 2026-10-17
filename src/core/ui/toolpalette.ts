// The Child Tool Palette [M p.158-159] (docs/UI-REFERENCE.md §1.1 item 4, §3.4):
// a side window, docked left by default, that shows the child tools of the
// last parent button pressed. Clicking a parent button (in Child Tool
// Palette mode, Preferences > Appearance > Toolbars) shows its family here
// and opens the palette if it was closed. Its Settings button offers Fit
// Palette, Grid View, List View and Maintain Width. View > Tool Palette
// opens and closes it. In Drop Down mode the toolbar shows arrows instead
// and the palette stays closed.

import type { App } from '../app';
import { registerCommand, registerFeature, registerSidePanel, tools } from '../registry';
import { activeViewType, familyOf, FAMILIES, isMissing, isRegistered, LAYOUT_PALETTE, paletteFamilyFor, type ParentSpec, type ToolbarConfigId } from './toolbar-layout';
import { hotkeyText } from './key-router';
import { iconFor } from './icons';
import { popMenu } from './popmenu';
import { activate, commandState, labelOf, lastUsedChild, openFamilyDefaults, rememberChild, toolbarMode } from './toolbar';

export const PALETTE_ID = 'tool-palette';
const PREF_KEY = 'toolPalette';

interface PalettePrefs {
  view: 'grid' | 'list';
  /**
   * Maintain Width [M p.159]: the docked palette keeps its width when it
   * shows another family (default), so the drawing area never shifts under
   * the pointer. Off, it fits each family. (Stored as `keepWidth`; the old
   * `maintainWidth` flag, saved as false for everyone, is ignored.)
   */
  keepWidth: boolean;
  family: string;
}

function prefs(app: App): PalettePrefs {
  const p = app.prefs.get(PREF_KEY) as (Partial<PalettePrefs> & { maintainWidth?: unknown }) | undefined;
  return {
    view: p?.view === 'list' ? 'list' : 'grid',
    keepWidth: p?.keepWidth !== false,
    family: typeof p?.family === 'string' ? p.family : 'wall',
  };
}

function setPrefs(app: App, patch: Partial<PalettePrefs>): void {
  const { view, keepWidth, family } = { ...prefs(app), ...patch };
  app.prefs.set(PREF_KEY, { view, keepWidth, family });
}

function toolbarConfig(app: App): ToolbarConfigId {
  const c = app.prefs.get('toolbarConfig');
  return c === 'terrain' || c === 'extended' ? c : 'default';
}

/**
 * The active tool changed (a toolbar button, a menu, a hotkey, Esc back to
 * the previous tool): the palette shows that tool's family [M p.159]. Select
 * Objects and tools in no family leave the previous family showing.
 */
export function followTool(app: App): void {
  const cur = prefs(app);
  const next = paletteFamilyFor(app.tool, cur.family, toolbarConfig(app));
  if (!next || next === cur.family) return;
  setPrefs(app, { family: next });
  if (!cur.keepWidth) fitPalette(app);
}

/** The family key in FAMILIES for a ParentSpec. */
function keyOf(spec: ParentSpec): string {
  return Object.keys(FAMILIES).find((k) => FAMILIES[k].family === spec.family) ?? 'wall';
}

/** The family the palette shows: the last parent pressed, else the active tool's family. */
function currentFamily(app: App): ParentSpec {
  const own = familyOf(app.tool);
  const chosen = FAMILIES[prefs(app).family];
  return chosen ?? own ?? FAMILIES.wall;
}

/** A parent button was pressed: show its children (opening the palette if it is closed). */
export function showPaletteFamily(app: App, spec: ParentSpec): void {
  const before = prefs(app);
  setPrefs(app, { family: keyOf(spec) });
  const sw = app.ui.sideWindows;
  if (sw && !sw.isVisible?.(PALETTE_ID)) sw.show(PALETTE_ID);
  if (!before.keepWidth && before.family !== keyOf(spec)) fitPalette(app);
  app.ui.refreshPanels();
}

/** Fit Palette: the dock narrows to the palette's content. */
function fitPalette(app: App): void {
  const p = prefs(app);
  const n = currentFamily(app).children.length;
  const width = p.view === 'list' ? 230 : Math.max(170, Math.min(260, 12 + Math.ceil(Math.sqrt(n)) * 34));
  (app.ui.sideWindows as unknown as { setWidthFor?: (id: string, w: number) => void }).setWidthFor?.(PALETTE_ID, width);
}

function render(app: App, host: HTMLElement): void {
  const p = prefs(app);
  // A layout window has its own tools; the Materials List has none [M p.1383].
  const view = activeViewType(app);
  const spec = view === 'layout' ? LAYOUT_PALETTE : currentFamily(app);
  const root = document.createElement('div');
  root.className = `ctp ctp-${p.view}`;
  const head = document.createElement('div');
  head.className = 'ctp-head';
  const title = document.createElement('span');
  title.className = 'ctp-title';
  title.textContent = spec.label;
  const settings = document.createElement('button');
  settings.type = 'button';
  settings.className = 'ctp-settings';
  settings.title = 'Settings';
  settings.setAttribute('aria-label', 'Child Tool Palette settings');
  settings.innerHTML = '<svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><circle cx="8" cy="8" r="2.3" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M8 1.5v2.2M8 12.3v2.2M1.5 8h2.2M12.3 8h2.2M3.4 3.4 5 5M11 11l1.6 1.6M3.4 12.6 5 11M11 5l1.6-1.6" stroke="currentColor" stroke-width="1.4"/></svg>';
  settings.addEventListener('click', () => {
    const r = settings.getBoundingClientRect();
    popMenu(r.left, r.bottom + 2, [
      { label: 'Fit Palette', run: () => fitPalette(app) },
      { label: 'Grid View', separator: true, checked: p.view === 'grid', run: () => setPrefs(app, { view: 'grid' }) },
      { label: 'List View', checked: p.view === 'list', run: () => setPrefs(app, { view: 'list' }) },
      { label: 'Maintain Width', separator: true, checked: p.keepWidth, run: () => setPrefs(app, { keepWidth: !p.keepWidth }) },
    ]);
  });
  head.append(title, settings);
  const list = document.createElement('div');
  list.className = 'ctp-items';
  list.setAttribute('role', 'toolbar');
  list.setAttribute('aria-label', `${spec.label} tools`);
  if (view === 'materials-list') {
    title.textContent = 'Materials List';
    const note = document.createElement('p');
    note.className = 'ctp-note';
    note.textContent = 'The Materials List has no child tools. Its commands are on the Materials List toolbar.';
    root.append(head, note);
    host.replaceChildren(root);
    return;
  }
  const face = lastUsedChild(spec.family);
  for (const ch of spec.children) {
    const id = typeof ch === 'string' ? ch : ch.id;
    if (typeof ch === 'string' && !isRegistered(ch)) continue;
    const missing = isMissing(ch);
    const st = missing ? { enabled: false, checked: false } : tools.get(id) ? { enabled: true, checked: app.tool === id } : commandState(app, id);
    const label = labelOf(ch);
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'ctp-item' + (st.checked ? ' active' : '') + (id === face ? ' face' : '');
    b.disabled = missing || !st.enabled;
    const hk = missing ? '' : hotkeyText(id) ?? '';
    b.title = missing ? `${label} (not available yet)` : hk ? `${label} (${hk})` : label;
    b.innerHTML = `<span class="ico">${iconFor(id, label)}</span><span class="ctp-label"></span>`;
    b.querySelector('.ctp-label')!.textContent = label;
    b.addEventListener('click', () => {
      rememberChild(spec.family, id);
      activate(app, id);
      app.ui.refreshPanels();
    });
    b.addEventListener('dblclick', () => openFamilyDefaults(app, spec, id));
    list.append(b);
  }
  root.append(head, list);
  host.replaceChildren(root);
}

registerSidePanel({
  id: PALETTE_ID,
  label: 'Tool Palette',
  title: 'Child Tool Palette',
  order: 0,
  dock: 'left',
  defaultVisible: true,
  render,
});

registerCommand({
  id: 'view.toolPalette',
  label: 'Tool Palette',
  menu: 'View',
  order: 32,
  description: 'Show or hide the Child Tool Palette (the child tools of the last parent button pressed).',
  checked: (app) => !!app.ui.sideWindows?.isVisible?.(PALETTE_ID),
  run: (app) => app.ui.sideWindows.toggle(PALETTE_ID),
});

// Drop Down mode closes the palette; switching back to Child Tool Palette opens it.
// The palette follows the active tool's family however the tool was started.
registerFeature({
  id: 'child-tool-palette',
  init(app) {
    app.editor.onToolChange(() => followTool(app));
    let mode = toolbarMode(app);
    // In Drop Down mode the palette starts closed (the side windows are built after the features start).
    setTimeout(() => {
      if (toolbarMode(app) === 'dropdown' && app.ui.sideWindows?.isOpen(PALETTE_ID)) app.ui.sideWindows.hide(PALETTE_ID);
    }, 0);
    app.prefs.onChange(() => {
      const next = toolbarMode(app);
      if (next === mode) return;
      mode = next;
      const sw = app.ui.sideWindows;
      if (!sw) return;
      if (next === 'dropdown') sw.hide(PALETTE_ID);
      else sw.show(PALETTE_ID);
    });
  },
});
