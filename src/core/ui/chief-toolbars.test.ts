// The Chief Architect toolbar layout, icons, hotkeys, Tool Search and Edit
// Toolbar registry, checked against the live registries (every feature loaded).

import { beforeAll, describe, expect, it } from 'vitest';
import type { App } from '../app';
import { loadAllRegistries } from './chief-test-env';

let reg: typeof import('../registry');
let layout: typeof import('./chief-toolbars');
let icons: typeof import('./icons');
let keys: typeof import('./chief-hotkeys');
let search: typeof import('./toolsearch');
let edit: typeof import('../edit-tools');
let menus: typeof import('./menus');
let hotkeys: typeof import('./hotkeys');

beforeAll(async () => {
  await loadAllRegistries();
  reg = await import('../registry');
  layout = await import('./chief-toolbars');
  icons = await import('./icons');
  keys = await import('./chief-hotkeys');
  hotkeys = await import('./hotkeys');
  search = await import('./toolsearch');
  edit = await import('../edit-tools');
  menus = await import('./menus');
  keys.applyChiefKeymap(null);
}, 60_000);

/** Every id (strings and placeholders) and family in every configuration and view type. */
function allLayoutItems(): { ids: string[]; missing: string[]; families: import('./chief-toolbars').ParentSpec[] } {
  const ids: string[] = [];
  const missing: string[] = [];
  const families: import('./chief-toolbars').ParentSpec[] = [];
  for (const config of ['default', 'terrain', 'extended'] as const)
    for (const view of ['plan', '3d', 'layout', 'materials-list'] as const)
      for (const row of layout.rowsFor(config, view))
        for (const tb of row)
          for (const it of tb.items) {
            if (typeof it === 'string') ids.push(it);
            else if (layout.isMissing(it)) missing.push(it.id);
            else if (layout.isParent(it)) {
              families.push(it);
              for (const ch of it.children) (typeof ch === 'string' ? ids : missing).push(typeof ch === 'string' ? ch : ch.id);
            }
          }
  return { ids, missing, families };
}

describe('toolbar layout', () => {
  it('places every registered toolbar tool (only internal modes are left out)', () => {
    const placed = layout.placedIds();
    const internal = (id: string): boolean => id === 'place-object' || id === 'place-opening' || id === 'paste-mode' || id.startsWith('edit-');
    const unplaced = reg.tools
      .all()
      .map((t) => t.id)
      .filter((id) => !internal(id) && !placed.has(id));
    expect(unplaced).toEqual([]);
  });

  it('references only registered tools and commands', () => {
    const unknown = allLayoutItems().ids.filter((id) => !layout.isRegistered(id));
    expect(unknown).toEqual([]);
  });

  it('places the §3.2 row 1 and row 2 buttons in Chief order', () => {
    const [row1, row2] = layout.rowsFor('default', 'plan');
    expect(row1.map((t) => t.id)).toEqual(['standard', 'edit', 'view', 'floor', '3d', 'layout', 'snaps', 'planView', 'viewTab', 'search']);
    expect(row1[0].items).toEqual(['file.new', 'file.open', 'file.save', 'layout.print']);
    expect(row1[row1.length - 1].right).toBe(true);
    const arch = row2[0].items.map((it) => (typeof it === 'string' ? it : layout.isParent(it) ? it.label : ''));
    expect(arch).toEqual(['select', 'Wall', 'Railing and Deck', 'Cabinet', 'Door', 'Window', 'Stairs', 'Roof', 'Floor', 'Framing', 'Electrical']);
    expect(row2.map((t) => t.id)).toEqual(['architectural', 'annotation', 'materials', 'sideWindows']);
  });

  it('has no tool group left over for the Extended fallback', () => {
    expect(layout.fallbackFamilies()).toEqual([]);
  });

  it('maps view kinds and layouts to toolbar view types', () => {
    const app = (lay: string, kind?: string): App => ({ layout: lay, views: kind ? { active: { kind } } : undefined }) as unknown as App;
    expect(layout.activeViewType(app('plan'))).toBe('plan');
    expect(layout.activeViewType(app('3d'))).toBe('3d');
    expect(layout.activeViewType(app('walk'))).toBe('3d');
    expect(layout.activeViewType(app('split'), '3d')).toBe('3d');
    expect(layout.activeViewType(app('split'), 'plan')).toBe('plan');
    expect(layout.activeViewType(app('layout'))).toBe('layout');
    expect(layout.activeViewType(app('plan', 'overview'))).toBe('3d');
    // Every 3D view kind shows the 3D toolbar row (Chief: toolbars belong to view types).
    for (const k of ['camera', 'overview', 'elevation', 'walk', 'raytrace']) expect(layout.activeViewType(app('plan', k)), k).toBe('3d');
    expect(layout.activeViewType(app('plan', 'plan'))).toBe('plan');
    expect(layout.activeViewType(app('plan', 'materials-list'))).toBe('materials-list');
  });
});

describe('icons', () => {
  it('draws every toolbar button, placeholder, tool, command and edit tool from the Chief set', () => {
    const { ids, missing } = allLayoutItems();
    const want = new Set([...ids, ...missing, ...reg.tools.all().map((t) => t.id), ...reg.commands.all().map((c) => c.id), ...edit.editTools.all().map((t) => t.id)]);
    for (const t of edit.editTools.all()) for (const k of t.children ?? []) want.add(k.id);
    want.delete('panel.layers');
    const without = [...want].filter((id) => !icons.hasChiefIcon(id));
    expect(without).toEqual([]);
  });

  it('produces well-formed 20 x 20 SVG', () => {
    for (const [id, body] of Object.entries(icons.ICONS)) {
      const svg = icons.iconFor(id);
      expect(svg.startsWith('<svg viewBox="0 0 20 20"'), id).toBe(true);
      expect(/undefined|NaN|\[object/.test(body), id).toBe(false);
      const open = (body.match(/<(path|rect|circle|line|text|ellipse|g)\b/g) ?? []).length;
      const close = (body.match(/\/>|<\/(text|g)>/g) ?? []).length;
      expect(close, id).toBe(open);
    }
  });

  it('falls back to a lettered tile for unknown ids', () => {
    expect(icons.iconFor('no.such.thing', 'Gizmo')).toContain('>G<');
  });
});

describe('Chief hotkeys', () => {
  it('binds the X18 defaults (UserHotkeys.xml)', () => {
    const k = keys.commandForKey;
    expect(k('F6')).toBe('window.fillWindow');
    expect(k('Shift+F6')).toBe('view.split');
    expect(k('Ctrl+E')).toBe('edit.openObject');
    expect(k('Ctrl+L')).toBe('interior.library');
    expect(k('Ctrl+R')).toBe('roofs.build');
    expect(k('Ctrl+U')).toBe('layout.sendToLayout');
    expect(k('Shift+N')).toBe('levels.up');
    expect(k('Shift+M')).toBe('levels.down');
    expect(k('Shift+N', 'layout')).toBe('layout.prevSheet');
    expect(k('Shift+M', 'layout')).toBe('layout.nextSheet');
    expect(k('Ctrl+F9')).toBe('tools.gridSnaps');
    expect(k('Ctrl+F')).toBe('foundation.build');
    expect(k('Ctrl+Shift+S')).toBe('framing.settings');
    expect(k('Ctrl+Alt+V')).toBe('edit.pasteHold');
    expect(k('Ctrl+D')).toBe('edit.parallel');
    expect(k('Ctrl+B')).toBe('edit-break-wall');
    expect(k('Shift+Q')).toBe('wall');
    expect(k('Tab')).toBe('edit.selectNext');
    expect(k('Space')).toBe('select');
    expect(k('Ctrl+Z')).toBe('edit.undo');
    expect(k('Ctrl+Y')).toBe('edit.redo');
    expect(k('PageUp')).toBe('levels.up');
    expect(keys.hotkeyText('select')).toBe('Space');
    expect(keys.hotkeyText('levels.up')).toBe('Shift+N');
    expect(keys.hotkeyText('window.zoomIn')).toBe('Num +');
  });

  it('binds no key X18 does not have (F10 Angle Snaps, Ctrl+F Tool Search, Alt+Shift+V Paste Hold Position)', () => {
    for (const d of ['F10', 'F11', 'Shift+F11', 'Alt+Shift+V', 'N', '4', '5', '-', '/']) expect(keys.commandForKey(d), d).toBeUndefined();
    expect(keys.hotkeyText('tools.toolSearch')).toBeUndefined();
    expect(keys.hotkeyText('tools.angleSnaps')).toBeUndefined();
    expect(keys.hotkeyText('file.saveAs')).toBeUndefined();
    expect(keys.hotkeyText('edit.duplicate')).toBeUndefined();
  });

  it('removes the single-letter tool keys and the layout digits (Chief wins)', () => {
    expect(reg.tools.all().filter((t) => t.key).map((t) => t.id)).toEqual([]);
    for (const d of ['1', '4', '5', 'Home', 'F', 'Shift+F']) expect(keys.commandForKey(d), d).toBeUndefined();
    // X18's 2 and 3 are Join Roof Planes and Add Break (Edit Toolbar actions), not views.
    expect(keys.commandForKey('2')).toBe('roofs.join');
    expect(keys.commandForKey('3')).toBe('edit.addBreak');
    expect(reg.workspaceViews.all().filter((v) => v.key)).toEqual([]);
  });

  it('never binds one key to two actions in a view (only declared alternatives share a key)', () => {
    // Several ids for one action (whichever is registered), or one action per object type.
    const ALTERNATIVES = [
      ['window.closeView', 'view.close', 'cameras.exitView'],
      ['layout.fitSheet', 'window.fillWindow', 'view.fit'],
      ['window.tileV', 'view.split'],
      ['window.side.library-browser', 'view.libraryBrowser', 'interior.library'],
      ['view3d.mouseTilt', 'view3d.tilt'],
      ['view.layerDisplay', 'window.side.layers'],
      ['edit.addBreak', 'cad.addBreak'],
    ];
    const texts = new Set<string>();
    for (const map of [hotkeys.CHIEF_KEYMAP, hotkeys.SILENT_KEYS]) for (const ks of Object.values(map)) for (const k of ks) texts.add(k);
    for (const c of reg.commands.all()) for (const k of (c.key ?? '').split('/')) if (k.trim()) texts.add(k.trim());
    const clashes: string[] = [];
    for (const view of ['plan', '3d', 'layout', 'materials-list'] as const)
      for (const k of texts) {
        const ids = keys.bindingsForKey(k, view);
        if (ids.length > 1 && !ALTERNATIVES.some((g) => ids.every((id) => g.includes(id)))) clashes.push(`${view} ${k}: ${ids.join(' / ')}`);
      }
    expect(clashes).toEqual([]);
  });

  it('parses Chief key names', () => {
    expect(menus.parseShortcut('Ctrl+F9')).toEqual({ ctrl: true, shift: false, alt: false, key: 'f9' });
    expect(menus.parseShortcut('Alt+Shift+V')).toEqual({ ctrl: false, shift: true, alt: true, key: 'v' });
    expect(menus.parseShortcut('Space')).toEqual({ ctrl: false, shift: false, alt: false, key: 'space' });
    expect(menus.parseShortcut('NumSub')).toEqual({ ctrl: false, shift: false, alt: false, key: 'numsub' });
  });
});

describe('Tool Search', () => {
  it('finds tools by name first, then by description', () => {
    const idx = search.searchIndex();
    const r = (q: string): string[] => search.rankMatches(q, idx).map((x) => x.id);
    expect(r('')).toEqual([]);
    expect(r('zoom in')[0]).toBe('window.zoomIn');
    expect(r('hinged')[0]).toBe('door');
    expect(r('straight ext')[0]).toBe('wall');
    expect(r('partitions')).toContain('interior-wall');
    expect(r('build roof')[0]).toBe('roofs.build');
  });

  it('shows one row per name with its Chief menu path', () => {
    const res = search.rankMatches('garage door', search.searchIndex());
    expect(res.filter((x) => x.label === 'Garage Door').length).toBe(1);
    expect(res[0].path).toBe('Build › Door');
  });

  it('never shows the retired menu names or labels (§11.8)', () => {
    const index = search.searchIndex();
    const bad = index.filter((x) => /^(Openings|Interior|Annotate|Site|Electrical)\b/.test(x.path) || /^Split\b/.test(x.label));
    expect(bad.map((x) => `${x.label} — ${x.path}`)).toEqual([]);
    expect(search.rankMatches('hinge', index).map((x) => x.label)).toContain('Change Opening/Hinge Side');
  });
});

describe('Edit Toolbar registry', () => {
  const app = { store: { data: { openings: [{ id: 'o1', kind: 'door' }, { id: 'o2', kind: 'window' }], walls: [] } }, tool: 'select', selection: [] } as unknown as App;

  it('lists Chief common tools in order and object-specific tools by type', () => {
    const wall = edit.editToolsFor(app, [{ type: 'wall', id: 'w1' }]).map((t) => t.id);
    expect(wall.slice(0, 5)).toEqual(['edit.selectNext', 'edit.openObject', 'edit.copyPaste', 'edit.delete', 'edit.transform']);
    expect(wall).toContain('edit.addBreak');
    expect(wall.indexOf('edit.addBreak')).toBeGreaterThan(wall.indexOf('edit.reflect'));
    expect(wall.indexOf('edit.addBreak')).toBeLessThan(wall.indexOf('edit.layerProps'));
    const door = edit.editToolsFor(app, [{ type: 'opening', id: 'o1' }]).map((t) => t.id);
    expect(door).toContain('openings.flipHinge');
    expect(door).not.toContain('edit.addBreak');
    const win = edit.editToolsFor(app, [{ type: 'opening', id: 'o2' }]).map((t) => t.id);
    expect(win).not.toContain('openings.flipSwing');
  });

  it('drops single-object tools for a multiple selection and adds Align/Distribute', () => {
    const ids = edit.editToolsFor(app, [
      { type: 'wall', id: 'w1' },
      { type: 'wall', id: 'w2' },
    ]).map((t) => t.id);
    expect(ids).not.toContain('edit.addBreak');
    expect(ids).not.toContain('edit.selectNext');
    expect(ids).toContain('edit.align');
  });

  it('shows the painter scoping modes with nothing selected while painting', () => {
    const painting = { ...app, tool: 'paint' } as unknown as App;
    expect(edit.editToolsFor(painting, []).map((t) => t.id)).toEqual(expect.arrayContaining(['materials.scope.object', 'materials.scope.room']));
    expect(edit.editToolsFor(app, [])).toEqual([]);
  });

  it('accepts feature actions through registerEditAction', () => {
    let ran: string[] = [];
    reg.registerEditAction({ id: 'test.action', label: 'Test Action', appliesTo: (_a, refs) => refs.every((r) => r.type === 'stair'), run: (_a, refs) => {
        ran = refs.map((r) => r.id);
      },
    });
    const stair = edit.editToolsFor(app, [{ type: 'stair', id: 's1' }]);
    const t = stair.find((x) => x.id === 'test.action')!;
    expect(t).toBeTruthy();
    expect(edit.editToolsFor(app, [{ type: 'wall', id: 'w1' }]).some((x) => x.id === 'test.action')).toBe(false);
    edit.runEditTool({ ...app, store: { previewing: false } } as unknown as App, t, [{ type: 'stair', id: 's1' }]);
    expect(ran).toEqual(['s1']);
  });
});
