// Every side panel, workspace view and library entry the app registers has a
// place in the Chief layout: a side window with a View-menu toggle (or a
// Chief window that absorbed it), a view tab, a Library Browser folder.

import './test-dom-stub';
import { describe, expect, it } from 'vitest';
import '../commands';
import '../catalog';
import '../materials';
import '../../features';
import './panels';
import './library-browser';
import './project-browser';
import { catalog, commands, materialDefs, openingStyles, sidePanels, workspaceViews } from '../registry';
import { collectItems } from './library-sources';
import { buildTree, findFolder } from './library-data';
import { PANEL_ALIASES, sideWindowCommand } from './sidewindows';
import { defaultLayout, isOpen } from './sidewindows-model';
import { VIEW_OVERRIDES, WINDOW_COMMAND_IDS } from './views';
import { layoutAction, workspaceKind } from './views-model';

describe('side windows', () => {
  it('give every side panel a View menu toggle with a unique id', () => {
    const ids = new Set<string>();
    for (const p of sidePanels.all()) {
      const c = sideWindowCommand(p);
      expect(c.id).toBe(`window.side.${p.id}`);
      expect(c.menu.startsWith('View')).toBe(true);
      expect(ids.has(c.id)).toBe(false);
      expect(commands.get(c.id)).toBeUndefined();
      ids.add(c.id);
    }
  });

  it('open Library Browser | Project Browser by default, and the merged panels lead to them', () => {
    const l = defaultLayout(sidePanels.all().map((p) => ({ id: p.id, dock: p.dock, defaultVisible: p.defaultVisible, order: p.order })));
    expect(l.docks.right.groups[0].ids.slice(0, 2)).toEqual(['library-browser', 'project-browser']);
    for (const id of ['layers', 'properties', 'library', 'openings-library', 'materials', 'cameras', 'estimate']) {
      if (sidePanels.get(id)) expect(isOpen(l, id)).toBe(false);
    }
    expect(sidePanels.get('layers')?.title).toBe('Active Layer Display Options');
    expect(sidePanels.get('properties')?.title).toBe('Object Properties');
    for (const [from, to] of Object.entries(PANEL_ALIASES)) {
      expect(sidePanels.get(from), from).toBeDefined();
      expect(sidePanels.get(to.window), to.window).toBeDefined();
    }
  });
});

describe('view tabs', () => {
  it('open every workspace view as a tab', () => {
    const ids = workspaceViews.all().map((w) => w.id);
    expect(ids).toEqual(expect.arrayContaining(['layout', 'materials-list']));
    for (const id of ids) {
      expect(layoutAction(id, ids)).toEqual({ kind: 'workspace', id });
      expect(['layout', 'materials-list', 'workspace']).toContain(workspaceKind(id, workspaceViews.get(id)?.kind));
    }
  });

  it('keep the old layout commands (re-pointed at tabs) and add Window commands that clash with nothing', () => {
    for (const id of VIEW_OVERRIDES) expect(commands.get(id), id).toBeDefined();
    for (const id of WINDOW_COMMAND_IDS) expect(commands.get(id), id).toBeUndefined();
    expect(new Set(WINDOW_COMMAND_IDS).size).toBe(WINDOW_COMMAND_IDS.length);
  });
});

describe('Library Browser', () => {
  const items = collectItems();
  const tree = buildTree(items);

  it('lists every library object, door/window style and material once', () => {
    expect(items.filter((i) => i.kind === 'object')).toHaveLength(catalog.all().length);
    expect(items.filter((i) => i.kind === 'door' || i.kind === 'window' || i.kind === 'doorway')).toHaveLength(openingStyles.all().length);
    expect(items.filter((i) => i.kind === 'material')).toHaveLength(materialDefs.all().length);
    expect(new Set(items.map((i) => i.key)).size).toBe(items.length);
  });

  it("files our library under Chief's catalogs (nothing left in Other)", () => {
    expect(items.filter((i) => i.path[0] === 'Other').map((i) => i.key)).toEqual([]);
    for (const key of ['core/Architectural/Cabinets', 'core/Architectural/Doors', 'core/Architectural/Windows', 'core/Architectural/Doorways', 'core/Interiors/Appliances', 'core/Interiors/Furniture', 'core/Exteriors/Plants', 'core/Materials']) {
      expect(findFolder(tree, key), key).not.toBeNull();
    }
    for (const alias of Object.values(PANEL_ALIASES)) if (alias.window === 'library-browser' && alias.folder) expect(findFolder(tree, alias.folder), alias.folder).not.toBeNull();
  });
});
