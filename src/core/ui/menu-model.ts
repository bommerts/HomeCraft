// Turns the Chief menu layout (chief-menus.ts) plus the live registries into
// a plain menu tree with labels, access keys, hotkeys, enabled/checked state
// and icons, and a table of actions by item key. Both the HTML menu bar
// (menus.ts) and the native Electron menu (native-menu.ts) render this tree,
// so they can never disagree.

import type { App } from '../app';
import { commands, sidePanels, tools, workspaceViews } from '../registry';
import {
  CHIEF_MENUS,
  fallbackPath,
  GROUP_FALLBACK,
  isDynamicRef,
  KNOWN_SIDE_PANELS,
  layoutRefs,
  PLACED_ELSEWHERE,
  WINDOW_LIST_FALLBACK,
  type ItemSpec,
  type MenuSpec,
  type TopSpec,
} from './chief-menus';
import { CHIEF_KEYMAP, formatKey, keysFor, normalizeKey, toElectronAccelerator } from './hotkeys';
import { designedIcon } from './icons';

/** Side-window toggles share their toolbar button's icon. */
const SIDE_WINDOW_ICONS: Record<string, string> = {
  'library-browser': 'interior.library',
  library: 'interior.library',
  'project-browser': 'cameras.panel',
  cameras: 'cameras.panel',
  layers: 'panel.layers',
  'window.side.library-browser': 'interior.library',
  'window.side.project-browser': 'cameras.panel',
  'window.side.layers': 'panel.layers',
  'view.libraryBrowser': 'interior.library',
  'view.projectBrowser': 'cameras.panel',
  'view.layerDisplay': 'panel.layers',
};

/** The icon a menu item shows: its toolbar button's (Chief: Preferences > Appearance > Menus > Show Icons). */
function menuIcon(id: string, own?: string): string | undefined {
  return designedIcon(SIDE_WINDOW_ICONS[id] ?? id) ?? (own && own.trim().startsWith('<svg') ? own : undefined);
}

export interface MenuEnv {
  /** Running in the Electron desktop app. */
  desktop: boolean;
  /** macOS (the app menu holds About / Preferences / Quit). */
  mac: boolean;
  /** Rendering into the native menu bar (vs. the HTML one). */
  native: boolean;
}

export interface MenuNode {
  /** Stable key: the label path, e.g. "Build>Wall>Straight Exterior Wall". */
  key: string;
  type: 'item' | 'sub' | 'sep';
  /** Label without access-key marks. */
  label: string;
  /** Index of the access-key character in `label`, or -1. */
  access: number;
  /** Hotkey text shown on the right ("Ctrl+S"). */
  hotkey?: string;
  /** The same key as an Electron accelerator. */
  accelerator?: string;
  enabled: boolean;
  /** Undefined: not a toggle. */
  checked?: boolean;
  /** Inline SVG markup or a short glyph. */
  icon?: string;
  /** Longer help text for the status bar. */
  description?: string;
  children?: MenuNode[];
  /** Native role handled by Electron itself. */
  role?: 'quit';
  /** Top-level menus macOS treats specially. */
  topRole?: 'window' | 'help';
  /** Activates a tool (checked = the active tool). */
  tool?: boolean;
}

export interface ResolvedMenus {
  tops: MenuNode[];
  actions: Map<string, () => void>;
}

// ---------------------------------------------------------------------------
// Access keys

/** Split "Save &As…" into its label and access-key index ("&&" is a literal "&"). */
export function parseAccessLabel(raw: string): { label: string; access: number } {
  let label = '';
  let access = -1;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if (ch === '&') {
      if (raw[i + 1] === '&') {
        label += '&';
        i++;
      } else if (i + 1 < raw.length && access < 0) access = label.length;
      continue;
    }
    label += ch;
  }
  return { label, access };
}

const isKeyChar = (c: string | undefined): boolean => !!c && /[a-z0-9]/i.test(c);

/**
 * Access keys for one menu, Windows style: explicit "&" marks win; other
 * items take the first unused letter at a word start, then any unused letter.
 * Returns the index of the access character in each clean label (-1 = none).
 */
export function assignAccessKeys(raws: string[]): { label: string; access: number }[] {
  const parsed = raws.map(parseAccessLabel);
  const used = new Set<string>();
  for (const p of parsed) if (p.access >= 0) used.add(p.label[p.access].toLowerCase());
  for (const p of parsed) {
    if (p.access >= 0) continue;
    const l = p.label;
    let idx = -1;
    for (let i = 0; i < l.length && idx < 0; i++) {
      if ((i === 0 || /[\s/(-]/.test(l[i - 1])) && isKeyChar(l[i]) && !used.has(l[i].toLowerCase())) idx = i;
    }
    for (let i = 0; i < l.length && idx < 0; i++) if (isKeyChar(l[i]) && !used.has(l[i].toLowerCase())) idx = i;
    if (idx >= 0) {
      used.add(l[idx].toLowerCase());
      p.access = idx;
    }
  }
  return parsed;
}

/** The label with "&" before the access key and literal "&" doubled (Win32/Electron labels). */
export function withAccessMark(label: string, access: number): string {
  let out = '';
  for (let i = 0; i < label.length; i++) {
    if (i === access) out += '&';
    out += label[i] === '&' ? '&&' : label[i];
  }
  return out;
}

const clean = (raw: string): string => parseAccessLabel(raw).label;

// ---------------------------------------------------------------------------
// Refs

interface SideWindowsLike {
  toggle?(id: string): void;
  show?(id: string): void;
  isOpen?(id: string): boolean;
  isVisible?(id: string): boolean;
}

interface ViewEntry {
  id: string;
  title?: string;
  label?: string;
  name?: string;
}

interface ViewsLike {
  list?(): ViewEntry[];
  active?: unknown;
  activate?(id: string): void;
}

const sideWindows = (app: App): SideWindowsLike | undefined => (app.ui as unknown as { sideWindows?: SideWindowsLike }).sideWindows;
const viewsApi = (app: App): ViewsLike | undefined => (app as unknown as { views?: ViewsLike }).views;

/** The id a ref is keyed by (commands and tools share the hotkey map). */
export function refId(ref: string): string {
  const i = ref.indexOf(':');
  return i >= 0 && /^(tool|panel|view)$/.test(ref.slice(0, i)) ? ref.slice(i + 1) : ref;
}

export function isRegistered(ref: string): boolean {
  if (ref.startsWith('tool:')) return !!tools.get(ref.slice(5));
  if (ref.startsWith('panel:')) return !!sidePanels.get(ref.slice(6));
  if (ref.startsWith('view:')) return !!workspaceViews.get(ref.slice(5));
  return !!commands.get(ref);
}

let reported = new Set<string>();

function safe<T>(id: string, fn: () => T, fallback: T): T {
  try {
    return fn();
  } catch (err) {
    if (!reported.has(id)) {
      reported.add(id);
      console.error(`Menu state for "${id}" failed`, err);
    }
    return fallback;
  }
}

interface RefState {
  label: string;
  enabled: boolean;
  checked?: boolean;
  icon?: string;
  description?: string;
  run: () => void;
}

function refState(app: App, ref: string): RefState | null {
  if (ref.startsWith('tool:')) {
    const t = tools.get(ref.slice(5));
    if (!t) return null;
    return {
      label: t.label,
      enabled: true,
      checked: app.tool === t.id,
      icon: menuIcon(t.id, t.icon),
      description: (t as { description?: string }).description,
      run: () => app.setTool(t.id),
    };
  }
  if (ref.startsWith('panel:')) {
    const id = ref.slice(6);
    const p = sidePanels.get(id);
    if (!p) return null;
    const sw = sideWindows(app);
    return {
      label: (p as { title?: string }).title ?? p.label,
      enabled: true,
      checked: sw?.isVisible ? safe(ref, () => !!sw.isVisible!(id), false) : sw?.isOpen ? safe(ref, () => !!sw.isOpen!(id), false) : undefined,
      icon: menuIcon(id),
      run: () => (sw?.toggle ? sw.toggle(id) : app.ui.showPanel(id)),
    };
  }
  if (ref.startsWith('view:')) {
    const id = ref.slice(5);
    const w = workspaceViews.get(id);
    if (!w) return null;
    return { label: w.label, enabled: true, checked: app.layout === id, run: () => app.setLayout(id) };
  }
  const c = commands.get(ref);
  if (!c) return null;
  const extra = c as { icon?: string; description?: string };
  return {
    label: c.label,
    enabled: c.enabled ? safe(ref, () => c.enabled!(app), false) : true,
    checked: c.checked ? safe(ref + ':checked', () => c.checked!(app), false) : undefined,
    icon: menuIcon(c.id, extra.icon),
    description: extra.description,
    run: () => app.runCommand(c.id),
  };
}

/** The ref an item runs now: its `pick` when registered, else the first registered ref. */
export function chooseRef(app: App | null, spec: ItemSpec): string | undefined {
  if (spec.pick && app) {
    const p = safe(spec.label, () => spec.pick!(app), undefined);
    if (p && isRegistered(p)) return p;
  }
  return spec.refs.find(isRegistered);
}

// ---------------------------------------------------------------------------
// Fallback placement of items the layout does not name

interface FallbackEntry {
  label: string;
  ref: string;
  order: number;
}

/** Refs the static layout places (plus deliberate exceptions). */
let placedCache: Set<string> | null = null;
function placedRefs(): Set<string> {
  if (!placedCache) {
    placedCache = layoutRefs();
    for (const k of Object.keys(PLACED_ELSEWHERE)) placedCache.add(k);
  }
  return placedCache;
}

/** Registered commands and tools the layout does not name, with their Chief menu path. */
export function unplacedItems(): { path: string[]; entry: FallbackEntry }[] {
  const placed = placedRefs();
  const out: { path: string[]; entry: FallbackEntry }[] = [];
  for (const c of commands.all()) {
    if (placed.has(c.id) || isDynamicRef(c.id)) continue;
    out.push({ path: fallbackPath(c.menu, c.label), entry: { label: c.label, ref: c.id, order: c.order ?? 100 } });
  }
  for (const t of tools.all()) {
    const ref = `tool:${t.id}`;
    if (placed.has(ref)) continue;
    const path = t.menu ? fallbackPath(t.menu, t.label) : t.group ? [...(GROUP_FALLBACK[t.group] ?? ['Tools'])] : null;
    if (!path) continue; // internal tools without menu or toolbar group
    out.push({ path, entry: { label: t.label, ref, order: t.order ?? 100 } });
  }
  return out;
}

/** A mutable copy of the layout with the fallback items inserted. */
export function layoutWithFallbacks(): TopSpec[] {
  const tops: TopSpec[] = CHIEF_MENUS.map((t) => ({ ...t, items: cloneItems(t.items) }));
  const extra = unplacedItems();
  if (!extra.length) return tops;
  const byMenu = new Map<MenuSpec[], FallbackEntry[]>();
  for (const { path, entry } of extra) {
    const items = menuAt(tops, path);
    let list = byMenu.get(items);
    if (!list) byMenu.set(items, (list = []));
    list.push(entry);
  }
  for (const [items, entries] of byMenu) {
    entries.sort((a, b) => a.order - b.order || a.label.localeCompare(b.label));
    if (items.length && items[items.length - 1].kind !== 'sep') items.push({ kind: 'sep' });
    for (const e of entries) items.push({ kind: 'item', label: e.label.replace(/&/g, '&&'), refs: [e.ref] });
  }
  return tops;
}

function cloneItems(items: readonly MenuSpec[]): MenuSpec[] {
  return items.map((s) => (s.kind === 'sub' ? { ...s, items: cloneItems(s.items) } : s));
}

/** The item list at a label path, creating submenus that do not exist yet. */
function menuAt(tops: TopSpec[], path: string[]): MenuSpec[] {
  const [first, ...rest] = path;
  let top = tops.find((t) => clean(t.label).toLowerCase() === (first ?? '').toLowerCase());
  if (!top) top = tops.find((t) => clean(t.label) === 'Tools')!;
  let items = top.items;
  for (const name of rest) {
    let sub = items.find((s): s is Extract<MenuSpec, { kind: 'sub' }> => s.kind === 'sub' && clean(s.label).toLowerCase() === name.toLowerCase());
    if (!sub) {
      sub = { kind: 'sub', label: name.replace(/&/g, '&&'), items: [] };
      items.push(sub);
    }
    items = sub.items;
  }
  return items;
}

// ---------------------------------------------------------------------------
// Resolution

function showOn(only: ItemSpec['only'], env: MenuEnv): boolean {
  switch (only) {
    case 'desktop':
      return env.desktop;
    case 'browser':
      return !env.desktop;
    case 'mac':
      return env.mac && env.native;
    case 'not-mac':
      return !(env.mac && env.native);
    default:
      return true;
  }
}

/**
 * The accelerator a menu item shows. Windows and Linux only display it (the
 * page's key router runs every key), but macOS registers menu accelerators
 * itself and takes their keys from the page: there a key without Cmd or Alt
 * (W, Shift+Q, Space, Del, F6...) would fire while typing in a field, so it
 * gets no accelerator.
 */
export function nativeAccelerator(hotkey: string, env: MenuEnv): string | undefined {
  const acc = toElectronAccelerator(hotkey);
  if (!acc || !(env.mac && env.native)) return acc;
  return /^(CmdOrCtrl|Alt)\+/.test(acc) ? acc : undefined;
}

/** Keys that some registered command or tool answers to (normalized). */
function boundKeys(): Set<string> {
  const out = new Set<string>();
  for (const c of commands.all()) for (const k of keysFor(c.id)) out.add(normalizeKey(k));
  for (const t of tools.all()) for (const k of keysFor(t.id)) out.add(normalizeKey(k));
  return out;
}

/** Resolve the whole menu bar for the current app state. */
export function resolveMenus(app: App, env: MenuEnv): ResolvedMenus {
  const actions = new Map<string, () => void>();
  let bound: Set<string> | null = null;
  // Preferences > Appearance > Menus > Show Icons (on by default).
  const showIcons = safe('prefs', () => app.prefs?.get('menuShowIcons') !== false, true);
  const tops = layoutWithFallbacks();

  const resolveList = (items: MenuSpec[], parentKey: string): MenuNode[] => {
    // `keyText`: the key the hotkey shows ("NumAdd" for "Num +"), the accelerator's source.
    const nodes: (MenuNode & { raw: string; keyText?: string })[] = [];
    const seen = new Map<string, number>();
    const keyFor = (label: string): string => {
      const n = (seen.get(label) ?? 0) + 1;
      seen.set(label, n);
      return `${parentKey}>${label}${n > 1 ? `#${n}` : ''}`;
    };
    for (const s of items) {
      if (s.kind === 'sep') {
        nodes.push({ key: `${parentKey}>---${nodes.length}`, type: 'sep', label: '', access: -1, enabled: false, raw: '' });
        continue;
      }
      if (s.kind === 'dynamic') {
        for (const d of dynamicItems(app, s.source)) {
          const key = keyFor(clean(d.label));
          const st = refState(app, d.ref) ?? (d.run ? { label: d.label, enabled: true, run: d.run } : null);
          if (!st) continue;
          const run = d.run ?? st.run;
          actions.set(key, run);
          nodes.push({ key, type: 'item', label: '', access: -1, enabled: st.enabled, checked: d.checked ?? st.checked, description: d.description, raw: d.label });
        }
        continue;
      }
      if (!showOn(s.only, env)) continue;
      if (s.kind === 'sub') {
        const label = clean(s.label);
        const key = keyFor(label);
        const children = resolveList(s.items, key);
        nodes.push({ key, type: 'sub', label: '', access: -1, enabled: children.some((c) => c.type !== 'sep'), children, raw: s.label });
        continue;
      }
      const label = clean(s.label);
      const key = keyFor(label);
      if (s.role) {
        nodes.push({ key, type: 'item', label: '', access: -1, enabled: true, role: s.role, hotkey: s.role === 'quit' ? 'Alt+F4' : undefined, raw: s.label });
        continue;
      }
      const ref = chooseRef(app, s);
      const st = ref ? refState(app, ref) : null;
      const keyId = refId(ref ?? s.refs[0] ?? '');
      let keyText = keyId ? keysFor(keyId)[0] : undefined;
      if (!st && keyText) {
        // A greyed placeholder does not advertise a key that another command answers to.
        bound ??= boundKeys();
        if (bound.has(normalizeKey(CHIEF_KEYMAP[keyId]?.[0] ?? ''))) keyText = undefined;
      }
      const node: MenuNode & { raw: string; keyText?: string } = {
        key,
        type: 'item',
        label: '',
        access: -1,
        enabled: !!st && st.enabled,
        checked: st?.checked,
        icon: showIcons ? st?.icon : undefined,
        description: st?.description,
        hotkey: keyText ? formatKey(keyText) : undefined,
        keyText,
        raw: s.label,
      };
      if (ref?.startsWith('tool:')) node.tool = true;
      if (st) actions.set(key, st.run);
      nodes.push(node);
    }
    // Access keys per menu.
    const labelled = nodes.filter((n) => n.type !== 'sep');
    const acc = assignAccessKeys(labelled.map((n) => n.raw));
    labelled.forEach((n, i) => {
      n.label = acc[i].label;
      n.access = acc[i].access;
      if (n.hotkey) n.accelerator = nativeAccelerator(n.keyText ?? n.hotkey, env);
    });
    return tidySeparators(nodes.map(({ raw: _raw, keyText: _keyText, ...n }) => n));
  };

  const acc = assignAccessKeys(tops.map((t) => t.label));
  const out: MenuNode[] = tops.map((t, i) => ({
    key: acc[i].label,
    type: 'sub' as const,
    label: acc[i].label,
    access: acc[i].access,
    enabled: true,
    topRole: t.role,
    children: resolveList(t.items, acc[i].label),
  }));
  return { tops: out, actions };
}

/** No leading, trailing or doubled separators. */
export function tidySeparators(nodes: MenuNode[]): MenuNode[] {
  const out: MenuNode[] = [];
  for (const n of nodes) {
    if (n.type === 'sep' && (!out.length || out[out.length - 1].type === 'sep')) continue;
    out.push(n);
  }
  while (out.length && out[out.length - 1].type === 'sep') out.pop();
  return out;
}

interface DynamicItem {
  label: string;
  ref: string;
  checked?: boolean;
  description?: string;
  run?: () => void;
}

/** The open-view list (Window menu), extra side windows (View menu) and recent plans (File menu, desktop). */
function dynamicItems(app: App, source: 'windows' | 'side-windows' | 'recent'): DynamicItem[] {
  if (source === 'recent') {
    const opener = app as unknown as { openPlanPath?: (p: string) => Promise<void>; files?: { desktop?: { openPlanPath?: unknown } } };
    if (!opener.openPlanPath || !opener.files?.desktop?.openPlanPath) return [];
    const list = safe('recentFiles', () => (app.prefs.get('recentFiles') ?? []) as string[], []);
    return list.slice(0, 10).map((p, i) => ({
      label: `&${(i + 1) % 10} ${(p.split(/[\\/]/).pop() ?? p).replace(/&/g, '&&')}`,
      ref: `recent:${i}`,
      description: p,
      run: () => void opener.openPlanPath!(p),
    }));
  }
  if (source === 'side-windows') {
    return sidePanels
      .sorted()
      .filter((p) => !KNOWN_SIDE_PANELS.includes(p.id))
      .map((p) => ({ label: ((p as { title?: string }).title ?? p.label).replace(/&/g, '&&'), ref: commands.get(`window.side.${p.id}`) ? `window.side.${p.id}` : `panel:${p.id}` }));
  }
  const views = viewsApi(app);
  if (views?.list) {
    const list = safe('views.list', () => views.list!(), [] as ViewEntry[]);
    const active = views.active as { id?: string } | string | null | undefined;
    const activeId = typeof active === 'string' ? active : active?.id;
    const items: DynamicItem[] = list.slice(0, 8).map((v, i) => ({
      label: `&${i + 1} ${(v.title ?? v.label ?? v.name ?? v.id).replace(/&/g, '&&')}`,
      ref: `window:${v.id}`,
      checked: v.id === activeId,
      run: () => views.activate?.(v.id),
    }));
    if (list.length > 8) items.push({ label: '&More Windows…', ref: commands.get('window.moreWindows') ? 'window.moreWindows' : 'window.more' });
    return items;
  }
  return WINDOW_LIST_FALLBACK.filter((w) => isRegistered(w.ref)).map((w, i) => ({
    label: `&${i + 1} ${w.label}`,
    ref: w.ref,
    checked: w.ref === 'view.plan' ? app.layout === 'plan' : undefined,
  }));
}

// ---------------------------------------------------------------------------
// Native template (Electron)

export interface NativeItem {
  id?: string;
  label?: string;
  type: 'normal' | 'checkbox' | 'separator' | 'submenu';
  accelerator?: string;
  enabled?: boolean;
  checked?: boolean;
  /** PNG data URL (rendered at 2x). */
  icon?: string;
  role?: 'quit' | 'window' | 'help';
  submenu?: NativeItem[];
}

/** The serialisable template the Electron main process builds the menu bar from. */
export function toNativeTemplate(tops: MenuNode[], iconFor: (icon: string, pressed: boolean) => string | undefined = () => undefined): NativeItem[] {
  const conv = (n: MenuNode): NativeItem => {
    if (n.type === 'sep') return { type: 'separator' };
    const item: NativeItem = {
      id: n.key,
      label: withAccessMark(n.label, n.access),
      // Tools show their icon natively; a check box would take the icon's place.
      type: n.type === 'sub' ? 'submenu' : n.checked !== undefined && !n.tool ? 'checkbox' : 'normal',
      enabled: n.enabled,
    };
    if (n.type === 'sub') item.submenu = (n.children ?? []).map(conv);
    if (item.type === 'checkbox') item.checked = !!n.checked;
    if (n.accelerator) item.accelerator = n.accelerator;
    if (n.role) item.role = n.role;
    if (n.topRole) item.role = n.topRole;
    if (n.icon && item.type === 'normal') {
      // The active tool's icon is drawn pressed (a checked menu item with an image).
      const png = iconFor(n.icon, !!(n.tool && n.checked));
      if (png) item.icon = png;
    }
    return item;
  };
  return tops.map(conv);
}

/** Visit every node (depth first). */
export function walkMenu(nodes: MenuNode[], fn: (n: MenuNode, path: MenuNode[]) => void, path: MenuNode[] = []): void {
  for (const n of nodes) {
    fn(n, path);
    if (n.children) walkMenu(n.children, fn, [...path, n]);
  }
}

/** For tests: forget logged state errors. */
export function resetMenuModelCaches(): void {
  reported = new Set();
  placedCache = null;
}

export { formatKey };
