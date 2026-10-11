import { describe, expect, it } from 'vitest';
import type { ViewKind } from '../registry';
import {
  afterClose,
  cycleTab,
  is3dKind,
  KIND_LABELS,
  layoutAction,
  legacyLayout,
  reorder,
  swapTarget,
  tabTitle,
  tileCells,
  tileGrid,
  touchMru,
  windowTitle,
  workspaceKind,
} from './views-model';

describe('view tab order', () => {
  it('keeps the most recently used view first and swaps with the one before it (F7)', () => {
    let mru = ['plan'];
    mru = touchMru(mru, 'cam');
    mru = touchMru(mru, 'layout');
    expect(mru).toEqual(['layout', 'cam', 'plan']);
    expect(swapTarget(mru)).toBe('cam');
    mru = touchMru(mru, 'cam');
    expect(swapTarget(mru)).toBe('layout');
    expect(swapTarget(['plan'])).toBeNull();
  });

  it('cycles through tabs in tab order (Ctrl+Tab / Ctrl+Shift+Tab), wrapping around', () => {
    const order = ['plan', 'a', 'b'];
    expect(cycleTab(order, 'plan', 1)).toBe('a');
    expect(cycleTab(order, 'b', 1)).toBe('plan');
    expect(cycleTab(order, 'plan', -1)).toBe('b');
    expect(cycleTab(order, 'gone', 1)).toBe('plan');
  });

  it('activates the most recent other view after closing one', () => {
    expect(afterClose(['b', 'a', 'plan'], 'b', 'plan')).toBe('a');
    expect(afterClose(['b'], 'b', 'plan')).toBe('plan');
  });

  it('reorders tabs by dragging', () => {
    expect(reorder(['plan', 'a', 'b', 'c'], 'c', 'a')).toEqual(['plan', 'c', 'a', 'b']);
    expect(reorder(['plan', 'a', 'b'], 'a', null)).toEqual(['plan', 'b', 'a']);
  });
});

describe('tiling', () => {
  it('tiles vertically side by side and horizontally one above the other', () => {
    expect(tileGrid(2, 'v')).toEqual({ cols: 2, rows: 1 });
    expect(tileGrid(2, 'h')).toEqual({ cols: 1, rows: 2 });
    expect(tileGrid(3, 'v')).toEqual({ cols: 3, rows: 1 });
    expect(tileGrid(4, 'v')).toEqual({ cols: 2, rows: 2 });
    expect(tileGrid(5, 'h')).toEqual({ cols: 2, rows: 3 });
  });

  it('puts the most recent view at the left (vertical) or top (horizontal) and fills every cell', () => {
    for (const dir of ['v', 'h'] as const) {
      for (let n = 1; n <= 9; n++) {
        const { cols, rows } = tileGrid(n, dir);
        const cells = tileCells(n, dir);
        expect(cells).toHaveLength(n);
        expect(cells[0]).toMatchObject({ col: 0, row: 0 });
        const covered = new Set<string>();
        for (const c of cells) {
          for (let r = c.row; r < c.row + c.rowSpan; r++)
            for (let k = c.col; k < c.col + c.colSpan; k++) {
              const key = `${r},${k}`;
              expect(covered.has(key)).toBe(false);
              covered.add(key);
            }
        }
        expect(covered.size).toBe(cols * rows);
      }
    }
    // Vertical tiling: the second view is to the right of the first.
    expect(tileCells(2, 'v')[1]).toMatchObject({ col: 1, row: 0 });
    expect(tileCells(2, 'h')[1]).toMatchObject({ col: 0, row: 1 });
  });
});

describe('legacy layout names', () => {
  const open = (...k: ViewKind[]): ViewKind[] => ['plan', ...k];

  it('derives app.layout from the active tab and tiling', () => {
    expect(legacyLayout({ activeKind: 'plan', tiling: 'tabs', openKinds: open('overview') })).toBe('plan');
    expect(legacyLayout({ activeKind: 'overview', tiling: 'tabs', openKinds: open('overview') })).toBe('3d');
    expect(legacyLayout({ activeKind: 'camera', tiling: 'v', openKinds: open('camera') })).toBe('split');
    expect(legacyLayout({ activeKind: 'plan', tiling: 'h', openKinds: open('elevation') })).toBe('split');
    expect(legacyLayout({ activeKind: 'plan', tiling: 'v', openKinds: open('layout') })).toBe('plan');
    expect(legacyLayout({ activeKind: 'walk', tiling: 'tabs', openKinds: open('walk') })).toBe('walk');
    expect(legacyLayout({ activeKind: 'layout', activeWorkspace: 'layout', tiling: 'v', openKinds: open('layout', 'overview') })).toBe('layout');
    expect(legacyLayout({ activeKind: 'materials-list', activeWorkspace: 'materials-list', tiling: 'tabs', openKinds: open('materials-list') })).toBe('materials-list');
  });

  it('maps every legacy layout name and workspace view onto tabs', () => {
    expect(layoutAction('plan', [])).toEqual({ kind: 'activate-plan' });
    expect(layoutAction('3d', [])).toEqual({ kind: 'show-3d' });
    expect(layoutAction('split', [])).toEqual({ kind: 'tile-split' });
    expect(layoutAction('walk', [])).toEqual({ kind: 'walk' });
    expect(layoutAction('layout', ['layout', 'materials-list'])).toEqual({ kind: 'workspace', id: 'layout' });
    expect(layoutAction('nope', ['layout'])).toEqual({ kind: 'unknown' });
    expect(workspaceKind('layout')).toBe('layout');
    expect(workspaceKind('materials-list')).toBe('materials-list');
    expect(workspaceKind('other')).toBe('workspace');
  });

  it('knows which kinds are 3D and labels every kind', () => {
    for (const k of ['camera', 'overview', 'elevation', 'walk', 'raytrace'] as ViewKind[]) expect(is3dKind(k)).toBe(true);
    for (const k of ['plan', 'layout', 'materials-list', 'workspace'] as ViewKind[]) expect(is3dKind(k)).toBe(false);
    for (const label of Object.values(KIND_LABELS)) expect(label.length).toBeGreaterThan(0);
  });
});

describe('titles', () => {
  it('states the file name, view type and view name like Chief', () => {
    expect(tabTitle('Sample House', 'Floor Plan', 'Working Plan View')).toBe('Sample House [Floor Plan: Working Plan View]');
    expect(tabTitle('Sample House', 'Perspective Full Overview', null)).toBe('Sample House [Perspective Full Overview]');
    expect(windowTitle('Sample House', true, 'Full Camera', 'Camera 1', 'Open 3D House Designer')).toBe('Sample House * - [Full Camera: Camera 1] - Open 3D House Designer');
  });
});
