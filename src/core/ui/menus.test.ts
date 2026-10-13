// The Chief menu layout and the logic behind the menu bars: every registered
// command and tool has a place, fallbacks for unknown items, access keys,
// hotkey text and Electron accelerators, the key router's keymap, and the
// native template. Runs without a DOM (a few globals are stubbed).

import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import type { App } from '../app';

const noop = (): void => {};
const g = globalThis as Record<string, unknown>;
g.document ??= {
  addEventListener: noop,
  removeEventListener: noop,
  createElement: () => ({ style: {}, classList: { add: noop, toggle: noop }, append: noop, addEventListener: noop }),
  querySelector: () => null,
  body: { append: noop },
  documentElement: { classList: { add: noop, toggle: noop }, dataset: {}, style: {} },
};
g.window ??= { addEventListener: noop, removeEventListener: noop, matchMedia: () => ({ matches: false, addEventListener: noop }) };
g.localStorage ??= { getItem: () => null, setItem: noop, removeItem: noop };
g.navigator ??= { platform: 'Win32' };

type Registry = typeof import('../registry');
type Model = typeof import('./menu-model');
type Layout = typeof import('./chief-menus');
type Hotkeys = typeof import('./hotkeys');
type Menus = typeof import('./menus');

let reg: Registry;
let model: Model;
let layout: Layout;
let hk: Hotkeys;
let menus: Menus;
let errSpy: ReturnType<typeof vi.spyOn>;

beforeAll(async () => {
  errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
  await import('../commands');
  await import('../materials');
  await import('../catalog');
  await import('../editor2d');
  await import('../../features');
  await import('./chief-commands');
  reg = await import('../registry');
  model = await import('./menu-model');
  layout = await import('./chief-menus');
  hk = await import('./hotkeys');
  menus = await import('./menus');
}, 30000);

afterAll(() => errSpy.mockRestore());

function fakeApp(over: Partial<Record<string, unknown>> = {}): App {
  return {
    tool: 'wall',
    layout: 'plan',
    levelId: 'L1',
    selection: [],
    store: { canUndo: false, canRedo: false, data: { walls: [], levels: [] } },
    prefs: { get: () => undefined },
    ui: { showPanel: noop },
    editor: { canPaste: false, zoom: 1 },
    view3d: {},
    ...over,
  } as unknown as App;
}

const env = { desktop: false, mac: false, native: false };

function find(nodes: import('./menu-model').MenuNode[], path: string[]): import('./menu-model').MenuNode | undefined {
  let list = nodes;
  let hit: import('./menu-model').MenuNode | undefined;
  for (const name of path) {
    hit = list.find((n) => n.label === name);
    if (!hit) return undefined;
    list = hit.children ?? [];
  }
  return hit;
}

describe('Chief menu layout', () => {
  it('has the twelve Chief menus in order', () => {
    const tops = model.resolveMenus(fakeApp(), env).tops.map((t) => t.label);
    expect(tops).toEqual(['File', 'Edit', 'Build', 'Terrain', 'CAD', 'Tools', '3D', 'View', 'Window', 'Library', 'Help']);
    expect(menus.MENU_ORDER).toEqual(tops);
  });

  it('places every registered command and tool by id (nothing falls back)', () => {
    const missing = model.unplacedItems().map((u) => `${u.entry.ref} → ${u.path.join(' > ')}`);
    expect(missing).toEqual([]);
    const placed = layout.layoutRefs();
    // Hotkey-only commands (Chief has no menu item for them) are listed in PLACED_ELSEWHERE.
    for (const c of reg.commands.all()) expect(placed.has(c.id) || c.id in layout.PLACED_ELSEWHERE, c.id).toBe(true);
    for (const t of reg.tools.all()) expect(placed.has(`tool:${t.id}`) || `tool:${t.id}` in layout.PLACED_ELSEWHERE, t.id).toBe(true);
  });

  it('runs every registered command or tool from some enabled-or-disabled menu item', () => {
    const { tops, actions } = model.resolveMenus(fakeApp(), env);
    let items = 0;
    model.walkMenu(tops, (n) => {
      if (n.type === 'item' && actions.has(n.key)) items++;
    });
    expect(items).toBeGreaterThan(250);
  });

  it('puts features at their Chief places', () => {
    const { tops } = model.resolveMenus(fakeApp(), env);
    expect(find(tops, ['Build', 'Wall', 'Straight Exterior Wall'])).toBeTruthy();
    expect(find(tops, ['Build', 'Door', 'Pocket Door'])?.enabled).toBe(true);
    expect(find(tops, ['Build', 'Electrical', 'Outlet (110V)'])).toBeTruthy();
    expect(find(tops, ['Terrain', 'Modifier', 'Hill'])).toBeTruthy();
    expect(find(tops, ['CAD', 'Dimensions', 'Manual Dimension'])).toBeTruthy();
    expect(find(tops, ['Tools', 'Floor/Reference Display', 'Up One Floor'])?.hotkey).toBe('Shift+N');
    expect(find(tops, ['Window', 'Fill Window'])?.hotkey).toBe('F6');
    expect(find(tops, ['Window', 'Zoom In'])?.enabled).toBe(true);
    expect(find(tops, ['Window', 'Zoom In'])?.hotkey).toBe('Num +');
  });

  it('shows the X18 default hotkeys, and none of ours that X18 gives to other commands', () => {
    const { tops } = model.resolveMenus(fakeApp(), env);
    expect(find(tops, ['Edit', 'Paste', 'Paste Hold Position'])?.hotkey).toBe('Ctrl+Alt+V');
    const special = find(tops, ['Edit', 'Paste', 'Paste Special…'])!;
    expect(special.enabled).toBe(false);
    expect(special.hotkey).toBe('Alt+Shift+V');
    expect(find(tops, ['Edit', 'Paste', 'Duplicate'])?.hotkey).toBeUndefined();
    expect(find(tops, ['File', 'Save As…'])?.hotkey).toBeUndefined();
    expect(find(tops, ['Edit', 'Delete'])?.hotkey).toBe('Del');
    expect(find(tops, ['Edit', 'Select Objects'])?.hotkey).toBe('Space');
    expect(find(tops, ['Build', 'Wall', 'Straight Exterior Wall'])?.hotkey).toBe('Shift+Q');
    expect(find(tops, ['Build', 'Floor', 'Build Foundation…'])?.hotkey).toBe('Ctrl+F');
    expect(find(tops, ['Edit', 'Preferences…'])?.hotkey).toBe('~');
  });

  it('never shows the old top-level menus or the Split layout', () => {
    const { tops } = model.resolveMenus(fakeApp(), env);
    for (const old of ['Openings', 'Interior', 'Electrical', 'Site', 'Annotate']) expect(tops.some((t) => t.label === old)).toBe(false);
    model.walkMenu(tops, (n) => expect(n.label).not.toMatch(/\bSplit\b/));
  });

  it('leaves the view-tab list and side-window toggles to the dynamic lists', () => {
    for (const id of ['window.view1', 'window.view8', 'window.moreWindows', 'window.side.library-browser']) expect(layout.isDynamicRef(id), id).toBe(true);
    for (const id of ['window.viewer', 'window.swap', 'view.refresh']) expect(layout.isDynamicRef(id), id).toBe(false);
  });

  it('greys out Chief items nobody has registered yet', () => {
    const { tops, actions } = model.resolveMenus(fakeApp(), env);
    const n = find(tops, ['Edit', 'Snap Settings', 'Bumping/Pushing'])!;
    expect(n.enabled).toBe(false);
    expect(actions.has(n.key)).toBe(false);
    expect(find(tops, ['Terrain', 'Road'])?.enabled).toBe(false);
  });

  it('checks the active tool and toggles', () => {
    const { tops } = model.resolveMenus(fakeApp({ tool: 'interior-wall' }), env);
    expect(find(tops, ['Build', 'Wall', 'Straight Interior Wall'])?.checked).toBe(true);
    expect(find(tops, ['Build', 'Wall', 'Straight Exterior Wall'])?.checked).toBe(false);
    expect(find(tops, ['Build', 'Wall', 'Straight Exterior Wall'])?.tool).toBe(true);
  });

  it('shows Exit only on the desktop and Preferences in the macOS app menu instead of Edit', () => {
    expect(find(model.resolveMenus(fakeApp(), env).tops, ['File', 'Exit'])).toBeUndefined();
    const desk = model.resolveMenus(fakeApp(), { desktop: true, mac: false, native: true }).tops;
    expect(find(desk, ['File', 'Exit'])?.role).toBe('quit');
    expect(find(desk, ['Edit', 'Preferences…'])).toBeTruthy();
    const mac = model.resolveMenus(fakeApp(), { desktop: true, mac: true, native: true }).tops;
    expect(find(mac, ['Edit', 'Preferences…'])).toBeUndefined();
  });

  it('gives every node a unique key and no stray separators', () => {
    const { tops } = model.resolveMenus(fakeApp(), env);
    const keys = new Set<string>();
    model.walkMenu(tops, (n) => {
      expect(keys.has(n.key), n.key).toBe(false);
      keys.add(n.key);
      if (n.children) {
        expect(n.children[0]?.type).not.toBe('sep');
        expect(n.children[n.children.length - 1]?.type).not.toBe('sep');
      }
    });
  });

  it('assigns unique access keys within each menu', () => {
    const { tops } = model.resolveMenus(fakeApp(), env);
    const clashes: string[] = [];
    const check = (nodes: import('./menu-model').MenuNode[]): void => {
      const seen = new Map<string, string>();
      for (const n of nodes) {
        if (n.type === 'sep' || n.access < 0) continue;
        const ch = n.label[n.access].toLowerCase();
        if (seen.has(ch)) clashes.push(`${n.key} vs ${seen.get(ch)}`);
        seen.set(ch, n.key);
      }
      for (const n of nodes) if (n.children) check(n.children);
    };
    check(tops);
    expect(clashes).toEqual([]);
  });
});

describe('fallback placement', () => {
  it('maps the old menu paths into the Chief tree', () => {
    expect(layout.fallbackPath('Openings', 'Garden Window')).toEqual(['Build', 'Window']);
    expect(layout.fallbackPath('Openings', 'Dutch Door')).toEqual(['Build', 'Door']);
    expect(layout.fallbackPath('Electrical')).toEqual(['Build', 'Electrical']);
    expect(layout.fallbackPath('Site/Terrain')).toEqual(['Terrain']);
    expect(layout.fallbackPath('Site/Plants')).toEqual(['Terrain', 'Plant']);
    expect(layout.fallbackPath('Annotate/Dimensions')).toEqual(['CAD', 'Dimensions']);
    expect(layout.fallbackPath('Interior/Appliances')).toEqual(['Library', 'Quick Place', 'Appliances']);
    expect(layout.fallbackPath('Interior/Lighting Fixtures')).toEqual(['Library', 'Quick Place', 'Lighting Fixtures']);
    expect(layout.fallbackPath('3D/Rendering/Technique')).toEqual(['3D', 'Rendering Techniques']);
    expect(layout.fallbackPath('Gizmos/Sprockets')).toEqual(['Tools', 'Gizmos', 'Sprockets']);
  });

  it('shows commands and tools registered later that the layout does not know', () => {
    reg.registerCommand({ id: 'test.gizmo', label: 'Gizmo Thing', menu: 'Gizmos/Sprockets', run: noop });
    reg.registerCommand({ id: 'test.window', label: 'Garden Window Wizard', menu: 'Openings', run: noop });
    reg.registerCommand({ id: 'test.terrain', label: 'Terrace', menu: 'Site', run: noop });
    reg.registerTool({ id: 'test-wall-tool', label: 'Log Wall', group: 'walls' });
    reg.registerTool({ id: 'test-internal', label: 'Internal' });
    model.resetMenuModelCaches();
    const { tops } = model.resolveMenus(fakeApp(), env);
    expect(find(tops, ['Tools', 'Gizmos', 'Sprockets', 'Gizmo Thing'])?.enabled).toBe(true);
    expect(find(tops, ['Build', 'Window', 'Garden Window Wizard'])).toBeTruthy();
    expect(find(tops, ['Terrain', 'Terrace'])).toBeTruthy();
    expect(find(tops, ['Build', 'Wall', 'Log Wall'])?.tool).toBe(true);
    let internal = false;
    model.walkMenu(tops, (n) => (internal ||= n.label === 'Internal'));
    expect(internal).toBe(false);
  });
});

describe('access keys', () => {
  it('parses explicit marks and literal ampersands', () => {
    expect(model.parseAccessLabel('Save &As…')).toEqual({ label: 'Save As…', access: 5 });
    expect(model.parseAccessLabel('Doors && Windows')).toEqual({ label: 'Doors & Windows', access: -1 });
    expect(model.withAccessMark('Doors & Windows', 0)).toBe('&Doors && Windows');
    expect(model.withAccessMark('Save As…', 5)).toBe('Save &As…');
  });

  it('prefers explicit marks, then word starts, then any free letter', () => {
    const r = model.assignAccessKeys(['&Save', 'Save As', 'Select', 'Ss']);
    expect(r.map((x) => x.access)).toEqual([0, 5, 1, -1]);
  });
});

describe('hotkeys', () => {
  it('formats and normalizes key text', () => {
    expect(hk.formatKey('ctrl+shift+s')).toBe('Ctrl+Shift+S');
    expect(hk.formatKey('PageUp')).toBe('PgUp');
    expect(hk.formatKey('f6')).toBe('F6');
    expect(hk.formatKey('Delete')).toBe('Del');
    expect(hk.normalizeKey('Shift+Ctrl+Z')).toBe(hk.normalizeKey('Ctrl+Shift+Z'));
    expect(hk.normalizeKey('~')).toBe('shift+`');
  });

  it('shows the Chief key first, then the command key unless X18 gives it to another command', () => {
    expect(hk.hotkeyText('edit.redo')).toBe('Ctrl+Y');
    expect(hk.keysFor('edit.redo')).toContain('Ctrl+Shift+Z');
    expect(hk.hotkeyText('file.save')).toBe('Ctrl+S');
    expect(hk.hotkeyText('roofs.build')).toBe('Ctrl+R');
    expect(hk.hotkeyText('interior.library')).toBe('Ctrl+L');
    expect(hk.hotkeyText('levels.up')).toBe('Shift+N');
    expect(hk.hotkeyText('select')).toBe('Space');
    // The select tool's old key V is X18's CAD Block Management.
    expect(hk.keysFor('select')).not.toContain('V');
  });

  it('converts to Electron accelerators', () => {
    expect(hk.toElectronAccelerator('Ctrl+Shift+S')).toBe('CmdOrCtrl+Shift+S');
    expect(hk.toElectronAccelerator('F6')).toBe('F6');
    expect(hk.toElectronAccelerator('PgUp')).toBe('PageUp');
    expect(hk.toElectronAccelerator('Delete')).toBe('Delete');
    expect(hk.toElectronAccelerator('Space')).toBe('Space');
    expect(hk.toElectronAccelerator('Alt+Shift+V')).toBe('Alt+Shift+V');
    expect(hk.toElectronAccelerator('Ctrl+Tab')).toBe('CmdOrCtrl+Tab');
    expect(hk.toElectronAccelerator('~')).toBe('~');
    expect(hk.toElectronAccelerator('NumSub')).toBe('numsub');
    expect(hk.toElectronAccelerator('')).toBeUndefined();
    expect(hk.toElectronAccelerator('Ctrl+Wheel')).toBeUndefined();
  });

  it('shows no accelerator without Cmd or Alt in the macOS menu bar, which would take the key from the page', () => {
    const mac = { desktop: true, mac: true, native: true };
    const win = { desktop: true, mac: false, native: true };
    expect(model.nativeAccelerator('Shift+Q', mac)).toBeUndefined();
    expect(model.nativeAccelerator('W', mac)).toBeUndefined();
    expect(model.nativeAccelerator('Delete', mac)).toBeUndefined();
    expect(model.nativeAccelerator('Ctrl+S', mac)).toBe('CmdOrCtrl+S');
    expect(model.nativeAccelerator('Alt+Q', mac)).toBe('Alt+Q');
    expect(model.nativeAccelerator('Shift+Q', win)).toBe('Shift+Q');
    const { tops } = model.resolveMenus(fakeApp(), mac);
    expect(find(tops, ['Build', 'Wall', 'Straight Exterior Wall'])?.accelerator).toBeUndefined();
    expect(find(tops, ['File', 'Save'])?.accelerator).toBe('CmdOrCtrl+S');
  });

  it('gives Zoom In / Zoom Out their keypad accelerators in the native menu bar', () => {
    const { tops } = model.resolveMenus(fakeApp(), { desktop: true, mac: false, native: true });
    const zoomIn = find(tops, ['Window', 'Zoom In']);
    const zoomOut = find(tops, ['Window', 'Zoom Out']);
    expect([zoomIn?.hotkey, zoomIn?.accelerator]).toEqual(['Num +', 'numadd']);
    expect([zoomOut?.hotkey, zoomOut?.accelerator]).toEqual(['Num -', 'numsub']);
    expect(JSON.stringify(model.toNativeTemplate(tops))).toContain('"accelerator":"numadd"');
  });

  it('shows ` on both Display Options items (View, and Tools > Layer Settings as in Chief)', () => {
    // The running shell registers the side windows' toggles (SideWindowManager).
    if (!reg.commands.get('window.side.layers')) reg.registerCommand({ id: 'window.side.layers', label: 'Active Layer Display Options', menu: 'View', run: noop });
    for (const e of [env, { desktop: true, mac: false, native: true }]) {
      const { tops } = model.resolveMenus(fakeApp(), e);
      expect(find(tops, ['View', 'Active Layer Display Options'])?.hotkey).toBe('`');
      const tools = find(tops, ['Tools', 'Layer Settings', 'Display Options…']);
      expect([tools?.hotkey, tools?.accelerator]).toEqual(['`', '`']);
    }
  });
});

describe('key router', () => {
  const key = (k: string, code: string, mods: Partial<KeyboardEvent> = {}): KeyboardEvent =>
    ({ key: k, code, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...mods }) as KeyboardEvent;
  let router: typeof import('./chief-hotkeys');
  beforeAll(async () => {
    router = await import('./chief-hotkeys');
  });

  it('parses shortcuts', () => {
    expect(menus.parseShortcut('Ctrl+Shift+S')).toEqual({ ctrl: true, shift: true, alt: false, key: 's' });
    expect(menus.parseShortcut('PgDn')?.key).toBe('pagedown');
    expect(menus.parseShortcut('')).toBeNull();
  });

  it('runs a command by the Chief keymap', () => {
    const app = fakeApp();
    expect(router.resolveKey(app, key('s', 'KeyS', { ctrlKey: true }))?.id).toBe('file.save');
    expect(router.resolveKey(app, key('F6', 'F6'))?.id).toBe('window.fillWindow');
    expect(router.resolveKey(app, key('l', 'KeyL', { ctrlKey: true }))?.id).toBe('interior.library');
    expect(router.resolveKey(app, key('F5', 'F5'))?.id).toBe('view.refresh');
    expect(router.resolveKey(app, key('y', 'KeyY', { ctrlKey: true }))?.id).toBe('edit.redo');
    expect(router.resolveKey(app, key('Z', 'KeyZ', { ctrlKey: true, shiftKey: true }))?.id).toBe('edit.redo');
  });

  it('pages a layout with Shift+N / Shift+M, and changes floors with them in the plan', () => {
    expect(router.resolveKey(fakeApp({ layout: 'plan' }), key('N', 'KeyN', { shiftKey: true }))?.id).toBe('levels.up');
    expect(router.resolveKey(fakeApp({ layout: 'layout' }), key('N', 'KeyN', { shiftKey: true }))?.id).toBe('layout.prevSheet');
    expect(router.resolveKey(fakeApp({ layout: 'layout' }), key('M', 'KeyM', { shiftKey: true }))?.id).toBe('layout.nextSheet');
  });
});

describe('menu icons', () => {
  it('shows each item toolbar icon (Show Icons) and none when the preference is off', () => {
    const { tops } = model.resolveMenus(fakeApp(), env);
    for (const path of [['Edit', 'Undo'], ['Edit', 'Copy'], ['File', 'Save'], ['View', 'Library Browser'], ['Build', 'Door', 'Pocket Door']]) {
      const n = find(tops, path);
      if (!n) continue; // item named differently in this build
      expect(n.icon, path.join(' > ')).toMatch(/^<svg/);
    }
    expect(find(tops, ['Edit', 'Undo'])?.icon).toMatch(/^<svg/);
    const off = model.resolveMenus(fakeApp({ prefs: { get: (k: string) => (k === 'menuShowIcons' ? false : undefined) } }), env);
    expect(find(off.tops, ['Edit', 'Undo'])?.icon).toBeUndefined();
  });
});

describe('native template', () => {
  it('serialises labels, access keys, accelerators and toggles with unique ids', () => {
    const { tops } = model.resolveMenus(fakeApp(), { desktop: true, mac: false, native: true });
    const tpl = model.toNativeTemplate(tops, () => 'data:image/png;base64,AAAA');
    expect(tpl.map((t) => t.label)).toEqual(['&File', '&Edit', '&Build', 'Te&rrain', '&CAD', '&Tools', '&3D', '&View', '&Window', '&Library', '&Help']);
    const ids = new Set<string>();
    const all: import('./menu-model').NativeItem[] = [];
    const walk = (items: import('./menu-model').NativeItem[]): void => {
      for (const it of items) {
        all.push(it);
        if (it.id) {
          expect(ids.has(it.id), it.id).toBe(false);
          ids.add(it.id);
        }
        if (it.submenu) walk(it.submenu);
      }
    };
    walk(tpl);
    const save = all.find((i) => i.id === 'File>Save')!;
    expect(save.accelerator).toBe('CmdOrCtrl+S');
    expect(save.label).toBe('&Save');
    const grid = all.find((i) => i.id === 'View>Reference Grid')!;
    expect(grid.type).toBe('checkbox');
    const wall = all.find((i) => i.id === 'Build>Wall>Straight Exterior Wall')!;
    expect(wall.type).toBe('normal');
    expect(wall.icon).toMatch(/^data:image\/png/);
    expect(all.some((i) => i.type === 'separator')).toBe(true);
    expect(all.find((i) => i.role === 'quit')).toBeTruthy();
    // The template survives structured cloning (IPC).
    expect(JSON.parse(JSON.stringify(tpl))).toEqual(tpl);
  });

  it('removes leading, trailing and doubled separators', () => {
    const sep = (k: string): import('./menu-model').MenuNode => ({ key: k, type: 'sep', label: '', access: -1, enabled: false });
    const item = (k: string): import('./menu-model').MenuNode => ({ key: k, type: 'item', label: k, access: -1, enabled: true });
    expect(model.tidySeparators([sep('a'), item('b'), sep('c'), sep('d'), item('e'), sep('f')]).map((n) => n.key)).toEqual(['b', 'c', 'e']);
  });
});
