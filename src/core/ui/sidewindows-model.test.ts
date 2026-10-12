import { describe, expect, it } from 'vitest';
import { defaultLayout, hide, isOpen, isVisible, locate, move, parseLayout, reconcile, setWidth, show, toggle, visibleTabs, type WinInfo } from './sidewindows-model';

const WINS: WinInfo[] = [
  { id: 'library-browser', dock: 'right', defaultVisible: true, order: 1 },
  { id: 'project-browser', dock: 'right', defaultVisible: true, order: 2 },
  { id: 'layers', dock: 'right', order: 10 },
  { id: 'properties', dock: 'right', order: 20 },
  { id: 'palette', dock: 'left', defaultVisible: true, order: 0 },
];

describe('side window layout', () => {
  it('starts with Library | Project Browser tabbed on the right and the palette on the left', () => {
    const l = defaultLayout(WINS);
    expect(l.docks.right.groups).toEqual([{ ids: ['library-browser', 'project-browser'], active: 'library-browser', size: 1 }]);
    expect(l.docks.left.groups[0].ids).toEqual(['palette']);
    expect(isOpen(l, 'layers')).toBe(false);
    expect(isOpen(l, 'properties')).toBe(false);
  });

  it('closes a window and reopens it where it was', () => {
    let l = defaultLayout(WINS);
    l = move(l, 'project-browser', { dock: 'left', as: 'end' });
    expect(locate(l, 'project-browser')).toMatchObject({ dock: 'left', group: 1 });
    l = hide(l, 'project-browser');
    expect(isOpen(l, 'project-browser')).toBe(false);
    l = show(l, WINS[1]);
    expect(locate(l, 'project-browser')?.dock).toBe('left');
    expect(l.docks.left.groups.find((g) => g.ids.includes('project-browser'))?.active).toBe('project-browser');
  });

  it('toggling a window hidden behind another tab brings it to the front instead of closing it', () => {
    let l = defaultLayout(WINS);
    l = show(l, WINS[3]); // Object Properties takes the front of the right group
    expect(isOpen(l, 'library-browser')).toBe(true);
    expect(isVisible(l, 'library-browser')).toBe(false);
    l = toggle(l, WINS[0]);
    expect(isVisible(l, 'library-browser')).toBe(true);
    l = toggle(l, WINS[0]);
    expect(isOpen(l, 'library-browser')).toBe(false);
  });

  it('opens a never-opened window as a tab of its dock and toggles it', () => {
    let l = defaultLayout(WINS);
    l = toggle(l, WINS[2]);
    expect(locate(l, 'layers')).toMatchObject({ dock: 'right', group: 0, index: 2 });
    expect(l.docks.right.groups[0].active).toBe('layers');
    l = toggle(l, WINS[2]);
    expect(isOpen(l, 'layers')).toBe(false);
    expect(l.docks.right.groups[0].active).toBe('project-browser');
  });

  it('tiles a window above or below another, or tabs it with another (drag docking)', () => {
    let l = defaultLayout(WINS);
    l = move(l, 'project-browser', { dock: 'right', group: 0, as: 'below' });
    expect(l.docks.right.groups.map((g) => g.ids)).toEqual([['library-browser'], ['project-browser']]);
    l = move(l, 'project-browser', { dock: 'right', group: 0, as: 'above' });
    expect(l.docks.right.groups.map((g) => g.ids)).toEqual([['project-browser'], ['library-browser']]);
    l = move(l, 'project-browser', { dock: 'right', group: 1, as: 'tab' });
    expect(l.docks.right.groups.map((g) => g.ids)).toEqual([['library-browser', 'project-browser']]);
    // Dropping a lone window beside itself changes nothing.
    const one = move(defaultLayout(WINS), 'palette', { dock: 'left', group: 0, as: 'below' });
    expect(one.docks.left.groups.map((g) => g.ids)).toEqual([['palette']]);
  });

  it('moves the lower of two tiled windows below a third', () => {
    let l = defaultLayout(WINS);
    l = show(l, WINS[2]);
    l = move(l, 'layers', { dock: 'right', as: 'end' });
    l = move(l, 'project-browser', { dock: 'right', as: 'end' });
    // right: [library] [layers] [project]
    l = move(l, 'layers', { dock: 'right', group: 2, as: 'below' });
    expect(l.docks.right.groups.map((g) => g.ids)).toEqual([['library-browser'], ['project-browser'], ['layers']]);
  });

  it('reads saved layouts defensively and opens newly registered default windows once', () => {
    expect(parseLayout(null)).toBeNull();
    expect(parseLayout({ v: 2 })).toBeNull();
    const saved = parseLayout(JSON.parse(JSON.stringify(setWidth(defaultLayout(WINS.slice(0, 4)), 'right', 9999))));
    expect(saved?.docks.right.width).toBe(640);
    const withPalette = reconcile(saved!, WINS);
    expect(isOpen(withPalette, 'palette')).toBe(true);
    // Closing it sticks: reconcile does not reopen a known window.
    const closed = reconcile(hide(withPalette, 'palette'), WINS);
    expect(isOpen(closed, 'palette')).toBe(false);
    // Duplicate ids and junk are dropped.
    const junk = parseLayout({ v: 1, docks: { right: { width: 'x', groups: [{ ids: ['a', 'a', 3], active: 'zz' }, { ids: [] }] } }, known: ['a'], last: { b: { dock: 'up', group: 1 } } });
    expect(junk?.docks.right.groups).toEqual([{ ids: ['a'], active: 'a', size: 1 }]);
    expect(junk?.last).toEqual({});
  });

  it('shows only registered windows as tabs', () => {
    const t = visibleTabs({ ids: ['x', 'library-browser'], active: 'x', size: 1 }, (id) => id !== 'x');
    expect(t).toEqual({ ids: ['library-browser'], active: 'library-browser' });
  });
});
