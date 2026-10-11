// Pure logic behind the view tabs (core/ui/views.ts): most-recently-used
// order, Swap Views / Next / Previous, the tile grid of Window > Tile
// Vertically / Horizontally, the legacy layout names ('plan', 'split', '3d',
// 'walk', workspace ids) and Chief-style tab and window titles. No DOM here,
// so it is unit tested (views-model.test.ts).

import type { ViewKind } from '../registry';

export type Tiling = 'tabs' | 'v' | 'h';

/** Kinds that show the (single, shared) 3D view. */
export const THREE_D_KINDS: readonly ViewKind[] = ['camera', 'overview', 'elevation', 'walk', 'raytrace'];

export function is3dKind(kind: ViewKind): boolean {
  return THREE_D_KINDS.includes(kind);
}

/** Kinds hosted by a registered workspace view (Layout, Materials List...). */
export function isWorkspaceKind(kind: ViewKind): boolean {
  return kind === 'layout' || kind === 'materials-list' || kind === 'workspace';
}

/** Move `id` to the front of a most-recently-used list. */
export function touchMru(mru: readonly string[], id: string): string[] {
  return [id, ...mru.filter((x) => x !== id)];
}

/** Window > Swap Views (F7): the view that was active before the active one. */
export function swapTarget(mru: readonly string[]): string | null {
  return mru.length > 1 ? mru[1] : null;
}

/** Window > Select Next / Previous Tab (Ctrl+Tab, Ctrl+Shift+Tab): cycle through the tabs in tab order. */
export function cycleTab(order: readonly string[], active: string, dir: 1 | -1): string {
  if (!order.length) return active;
  const i = order.indexOf(active);
  if (i < 0) return order[0];
  return order[(i + dir + order.length) % order.length];
}

/** The tab to show after closing `closing`: the most recently used other view. */
export function afterClose(mru: readonly string[], closing: string, fallback: string): string {
  return mru.find((x) => x !== closing) ?? fallback;
}

export interface TileCell {
  col: number;
  row: number;
  colSpan: number;
  rowSpan: number;
}

/**
 * Grid for tiling `n` views. Tile Vertically puts views side by side (up to 3
 * columns, then a grid); Tile Horizontally stacks them (up to 3 rows, then a
 * grid with the rows and columns swapped).
 */
export function tileGrid(n: number, dir: 'v' | 'h'): { cols: number; rows: number } {
  if (n <= 0) return { cols: 1, rows: 1 };
  const major = n <= 3 ? n : Math.ceil(n / 2);
  const minor = Math.ceil(n / major);
  return dir === 'v' ? { cols: major, rows: minor } : { cols: minor, rows: major };
}

/**
 * Cells for views in most-recently-used order: the most recent view is at the
 * left (Tile Vertically) or the top (Tile Horizontally) [Chief manual p.182].
 * The last view stretches over any cells left empty at the end.
 */
export function tileCells(n: number, dir: 'v' | 'h'): TileCell[] {
  const { cols, rows } = tileGrid(n, dir);
  const cells: TileCell[] = [];
  for (let i = 0; i < n; i++) {
    if (dir === 'v') {
      // Fill column by column, so the first views are on the left.
      const col = Math.floor(i / rows);
      const row = i % rows;
      cells.push({ col, row, colSpan: 1, rowSpan: 1 });
    } else {
      // Fill row by row, so the first views are at the top.
      const row = Math.floor(i / cols);
      const col = i % cols;
      cells.push({ col, row, colSpan: 1, rowSpan: 1 });
    }
  }
  const last = cells[cells.length - 1];
  if (last) {
    if (dir === 'v') last.rowSpan = rows - last.row;
    else last.colSpan = cols - last.col;
  }
  return cells;
}

export interface LayoutInputs {
  activeKind: ViewKind;
  /** Workspace view id of the active tab (for workspace kinds). */
  activeWorkspace?: string | null;
  tiling: Tiling;
  /** Kinds of every open view (tiling shows them all). */
  openKinds: readonly ViewKind[];
}

/**
 * The legacy `app.layout` name for feature code written before view tabs:
 * 'plan' when only the Floor Plan shows, '3d' when only a 3D view shows,
 * 'split' when the plan and a 3D view are both on screen (tiled), 'walk' for
 * the walk-through tab, or the active workspace view's id.
 */
export function legacyLayout(i: LayoutInputs): string {
  if (isWorkspaceKind(i.activeKind)) return i.activeWorkspace ?? 'plan';
  if (i.activeKind === 'walk') return 'walk';
  const tiled = i.tiling !== 'tabs';
  const planVisible = i.activeKind === 'plan' || (tiled && i.openKinds.includes('plan'));
  const threeVisible = is3dKind(i.activeKind) || (tiled && i.openKinds.some(is3dKind));
  if (planVisible && threeVisible) return 'split';
  return i.activeKind === 'plan' ? 'plan' : '3d';
}

/** Chief's view type names for the title bar, tabs and Project Browser. */
export const KIND_LABELS: Record<ViewKind, string> = {
  plan: 'Floor Plan',
  camera: 'Full Camera',
  overview: 'Perspective Full Overview',
  elevation: 'Cross Section/Elevation',
  walk: 'Full Camera',
  raytrace: 'Ray Trace',
  layout: 'Layout',
  'materials-list': 'Materials List',
  workspace: 'View',
};

/** Tab text: "<document> [<type>: <name>]" (the tab states file name, view type and view name [M p.181]). */
export function tabTitle(doc: string, typeLabel: string, name: string | null): string {
  return `${doc} [${typeLabel}${name ? `: ${name}` : ''}]`;
}

/** Program window title: "<document> - [<type>: <name>] - <app>" (spec §1.1). */
export function windowTitle(doc: string, dirty: boolean, typeLabel: string, name: string | null, appName: string): string {
  return `${doc}${dirty ? ' *' : ''} - [${typeLabel}${name ? `: ${name}` : ''}] - ${appName}`;
}

/** How a legacy layout name maps onto tabs (used by app.setLayout). */
export type LayoutAction =
  | { kind: 'activate-plan' }
  | { kind: 'show-3d' }
  | { kind: 'tile-split' }
  | { kind: 'walk' }
  | { kind: 'workspace'; id: string }
  | { kind: 'unknown' };

export function layoutAction(name: string, workspaceIds: readonly string[]): LayoutAction {
  switch (name) {
    case 'plan':
      return { kind: 'activate-plan' };
    case '3d':
      return { kind: 'show-3d' };
    case 'split':
      return { kind: 'tile-split' };
    case 'walk':
      return { kind: 'walk' };
  }
  return workspaceIds.includes(name) ? { kind: 'workspace', id: name } : { kind: 'unknown' };
}

/** Workspace view id → view kind for its tab. */
export function workspaceKind(id: string, declared?: ViewKind): ViewKind {
  if (declared) return declared;
  if (id === 'layout') return 'layout';
  if (id === 'materials-list') return 'materials-list';
  return 'workspace';
}

/** Move `id` to sit before `before` (or to the end) in the tab order. */
export function reorder(order: readonly string[], id: string, before: string | null): string[] {
  const rest = order.filter((x) => x !== id);
  const i = before ? rest.indexOf(before) : -1;
  if (i < 0) return [...rest, id];
  return [...rest.slice(0, i), id, ...rest.slice(i)];
}
