// Pure state of the docked side windows [M p.17]: two docks (left, right),
// each a column of *groups* tiled top to bottom; a group holds one or more
// side windows as tabs (Chief: "several side windows docked at one location
// share a window, as tabs or tiled"). A window is open when it is in a group.
// Closed windows remember where they were, so reopening puts them back.
// Saved in the user's preferences; no DOM here (sidewindows-model.test.ts).

export type DockSide = 'left' | 'right';

export interface GroupState {
  ids: string[];
  active: string;
  /** Share of the dock's height (flex-grow). */
  size: number;
}

export interface DockState {
  width: number;
  /** Collapsed to a strip of vertical tabs along the edge (auto-hide). */
  collapsed: boolean;
  groups: GroupState[];
}

export interface SideLayout {
  v: 1;
  docks: Record<DockSide, DockState>;
  /** Windows the layout has seen; a newly registered window with defaultVisible opens once. */
  known: string[];
  /** Where each closed window was. */
  last: Record<string, { dock: DockSide; group: number }>;
}

export interface WinInfo {
  id: string;
  dock?: 'left' | 'right' | 'bottom';
  defaultVisible?: boolean;
  order?: number;
}

export const DEFAULT_WIDTH: Record<DockSide, number> = { left: 220, right: 300 };
export const MIN_WIDTH = 170;
export const MAX_WIDTH = 640;

/** Our docks are left and right; a window asking for the bottom docks right. */
export function dockOf(w: WinInfo): DockSide {
  return w.dock === 'left' ? 'left' : 'right';
}

function emptyDock(side: DockSide): DockState {
  return { width: DEFAULT_WIDTH[side], collapsed: false, groups: [] };
}

/**
 * The first-launch arrangement: every default-visible window in its dock,
 * all windows of one dock sharing one tabbed window (Library Browser |
 * Project Browser on the right [M p.54, p.990]).
 */
export function defaultLayout(wins: readonly WinInfo[]): SideLayout {
  const layout: SideLayout = { v: 1, docks: { left: emptyDock('left'), right: emptyDock('right') }, known: wins.map((w) => w.id), last: {} };
  const sorted = [...wins].sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  for (const side of ['left', 'right'] as const) {
    const ids = sorted.filter((w) => w.defaultVisible && dockOf(w) === side).map((w) => w.id);
    if (ids.length) layout.docks[side].groups.push({ ids, active: ids[0], size: 1 });
  }
  return layout;
}

function isRecord(x: unknown): x is Record<string, unknown> {
  return !!x && typeof x === 'object' && !Array.isArray(x);
}

function clampWidth(w: unknown, side: DockSide): number {
  const n = typeof w === 'number' && Number.isFinite(w) ? w : DEFAULT_WIDTH[side];
  return Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, Math.round(n)));
}

/** Read a saved layout, dropping anything malformed; null if unusable. */
export function parseLayout(raw: unknown): SideLayout | null {
  if (!isRecord(raw) || raw.v !== 1 || !isRecord(raw.docks)) return null;
  const docks = {} as Record<DockSide, DockState>;
  const seen = new Set<string>();
  for (const side of ['left', 'right'] as const) {
    const d = raw.docks[side];
    const dock = emptyDock(side);
    if (isRecord(d)) {
      dock.width = clampWidth(d.width, side);
      dock.collapsed = d.collapsed === true;
      if (Array.isArray(d.groups)) {
        for (const g of d.groups) {
          if (!isRecord(g) || !Array.isArray(g.ids)) continue;
          const ids: string[] = [];
          for (const x of g.ids) {
            if (typeof x !== 'string' || seen.has(x)) continue;
            seen.add(x);
            ids.push(x);
          }
          if (!ids.length) continue;
          const active = typeof g.active === 'string' && ids.includes(g.active) ? g.active : ids[0];
          const size = typeof g.size === 'number' && g.size > 0.05 && g.size < 20 ? g.size : 1;
          dock.groups.push({ ids, active, size });
        }
      }
    }
    docks[side] = dock;
  }
  const known = Array.isArray(raw.known) ? raw.known.filter((x): x is string => typeof x === 'string') : [];
  const last: SideLayout['last'] = {};
  if (isRecord(raw.last)) {
    for (const [id, v] of Object.entries(raw.last)) {
      if (isRecord(v) && (v.dock === 'left' || v.dock === 'right') && typeof v.group === 'number') last[id] = { dock: v.dock, group: Math.max(0, Math.floor(v.group)) };
    }
  }
  return { v: 1, docks, known, last };
}

export function clone(l: SideLayout): SideLayout {
  return JSON.parse(JSON.stringify(l)) as SideLayout;
}

/** Where an open window is. */
export function locate(l: SideLayout, id: string): { dock: DockSide; group: number; index: number } | null {
  for (const side of ['left', 'right'] as const) {
    const groups = l.docks[side].groups;
    for (let g = 0; g < groups.length; g++) {
      const i = groups[g].ids.indexOf(id);
      if (i >= 0) return { dock: side, group: g, index: i };
    }
  }
  return null;
}

export function isOpen(l: SideLayout, id: string): boolean {
  return !!locate(l, id);
}

/** Close a window (it remembers its place). */
export function hide(l: SideLayout, id: string): SideLayout {
  const at = locate(l, id);
  if (!at) return l;
  const next = clone(l);
  const groups = next.docks[at.dock].groups;
  const g = groups[at.group];
  g.ids.splice(at.index, 1);
  if (g.active === id) g.active = g.ids[Math.min(at.index, g.ids.length - 1)] ?? '';
  if (!g.ids.length) groups.splice(at.group, 1);
  next.last[id] = { dock: at.dock, group: at.group };
  return next;
}

/** Open a window (or bring its tab to the front) where it was last, else in its default dock. */
export function show(l: SideLayout, w: WinInfo): SideLayout {
  const next = clone(l);
  const at = locate(next, w.id);
  if (at) {
    const g = next.docks[at.dock].groups[at.group];
    g.active = w.id;
    next.docks[at.dock].collapsed = false;
    return next;
  }
  const last = next.last[w.id];
  const side = last?.dock ?? dockOf(w);
  const dock = next.docks[side];
  if (dock.groups.length) {
    const g = dock.groups[Math.min(last?.group ?? 0, dock.groups.length - 1)];
    g.ids.push(w.id);
    g.active = w.id;
  } else dock.groups.push({ ids: [w.id], active: w.id, size: 1 });
  dock.collapsed = false;
  delete next.last[w.id];
  if (!next.known.includes(w.id)) next.known.push(w.id);
  return next;
}

/** Open and on screen: the front tab of its group, in a dock that is not collapsed. */
export function isVisible(l: SideLayout, id: string): boolean {
  const at = locate(l, id);
  if (!at) return false;
  const dock = l.docks[at.dock];
  const g = dock.groups[at.group];
  return !dock.collapsed && (g.active === id || g.ids.length === 1 || !g.ids.includes(g.active));
}

/**
 * The View menu / toolbar toggle: a window hidden behind another tab of its
 * group (or in a collapsed dock) comes to the front; only a visible one closes.
 */
export function toggle(l: SideLayout, w: WinInfo): SideLayout {
  return isVisible(l, w.id) ? hide(l, w.id) : show(l, w);
}

export type DropTarget =
  /** As a tab of an existing group. */
  | { dock: DockSide; group: number; as: 'tab' }
  /** As a new group tiled above / below an existing group (or at the end of the dock). */
  | { dock: DockSide; group: number; as: 'above' | 'below' }
  | { dock: DockSide; as: 'end' };

/** Drag-docking: move an open (or closed) window to a target. */
export function move(l: SideLayout, id: string, target: DropTarget): SideLayout {
  const at = locate(l, id);
  // Moving the only tab of a group onto itself changes nothing.
  if (at && target.as === 'tab' && at.dock === target.dock && at.group === target.group) return l;
  // Adjust the target group index for the removal of a group that empties.
  const next = clone(l);
  let tgtGroup = 'group' in target ? target.group : -1;
  if (at) {
    const groups = next.docks[at.dock].groups;
    const g = groups[at.group];
    g.ids.splice(at.index, 1);
    if (g.active === id) g.active = g.ids[0] ?? '';
    if (!g.ids.length) {
      // Dropped beside its own one-window group: nothing moves.
      if (at.dock === target.dock && at.group === tgtGroup && target.as !== 'end') return l;
      groups.splice(at.group, 1);
      if (at.dock === target.dock && at.group < tgtGroup) tgtGroup -= 1;
    }
  }
  const dock = next.docks[target.dock];
  dock.collapsed = false;
  delete next.last[id];
  if (target.as === 'end' || tgtGroup < 0 || tgtGroup >= dock.groups.length) {
    dock.groups.push({ ids: [id], active: id, size: 1 });
  } else if (target.as === 'tab') {
    const g = dock.groups[tgtGroup];
    g.ids.push(id);
    g.active = id;
  } else {
    const at2 = target.as === 'above' ? tgtGroup : tgtGroup + 1;
    dock.groups.splice(at2, 0, { ids: [id], active: id, size: 1 });
  }
  return next;
}

/**
 * Bring a saved layout in line with the registered windows: windows first
 * seen now open if they are default-visible; ids of windows that are not
 * registered (yet) are kept, so a late registration finds its place.
 */
export function reconcile(l: SideLayout, wins: readonly WinInfo[]): SideLayout {
  let next = l;
  for (const w of [...wins].sort((a, b) => (a.order ?? 0) - (b.order ?? 0))) {
    if (next.known.includes(w.id)) continue;
    next = clone(next);
    next.known.push(w.id);
    if (w.defaultVisible && !isOpen(next, w.id)) {
      const dock = next.docks[dockOf(w)];
      // Join the dock's first window as a tab (one shared side window per edge).
      if (dock.groups.length) {
        dock.groups[0].ids.push(w.id);
      } else dock.groups.push({ ids: [w.id], active: w.id, size: 1 });
    }
  }
  return next;
}

/** The windows a group shows as tabs (registered ones only), and its active one. */
export function visibleTabs(g: GroupState, registered: (id: string) => boolean): { ids: string[]; active: string | null } {
  const ids = g.ids.filter(registered);
  return { ids, active: ids.includes(g.active) ? g.active : ids[0] ?? null };
}

export function setActive(l: SideLayout, id: string): SideLayout {
  const at = locate(l, id);
  if (!at) return l;
  const next = clone(l);
  next.docks[at.dock].groups[at.group].active = id;
  return next;
}

export function setWidth(l: SideLayout, side: DockSide, width: number): SideLayout {
  const next = clone(l);
  next.docks[side].width = clampWidth(width, side);
  return next;
}

export function setCollapsed(l: SideLayout, side: DockSide, collapsed: boolean): SideLayout {
  const next = clone(l);
  next.docks[side].collapsed = collapsed;
  return next;
}

export function setSizes(l: SideLayout, side: DockSide, sizes: number[]): SideLayout {
  const next = clone(l);
  next.docks[side].groups.forEach((g, i) => {
    const s = sizes[i];
    if (typeof s === 'number' && s > 0.05) g.size = s;
  });
  return next;
}
