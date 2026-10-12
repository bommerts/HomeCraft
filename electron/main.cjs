// Electron entry point: one window showing the built app, plus native
// open/save dialogs exposed to the page through preload.cjs, and the native
// menu bar the page describes (see "Native menu bar" below).

const { app, BrowserWindow, dialog, ipcMain, Menu, nativeImage, nativeTheme } = require('electron');
const fs = require('node:fs/promises');
const fsSync = require('node:fs');
const path = require('node:path');

const FILTERS = [{ name: 'Open 3D House Designer plan', extensions: ['house'] }];

// Small JSON files under userData: the interface theme (applied before the
// window is created, so it never starts in the wrong colours) and the plan
// paths this process itself returned from its open/save dialogs (the only
// paths File > Open Recent Documents may reopen).
const stateFile = (name) => path.join(app.getPath('userData'), name);
function readState(name, fallback) {
  try {
    return JSON.parse(fsSync.readFileSync(stateFile(name), 'utf8'));
  } catch {
    return fallback;
  }
}
function writeState(name, value) {
  fs.mkdir(app.getPath('userData'), { recursive: true })
    .then(() => fs.writeFile(stateFile(name), JSON.stringify(value), 'utf8'))
    .catch(() => {});
}

let knownPlans = null; // Set of resolved paths
function knownPlanSet() {
  if (!knownPlans) {
    const list = readState('known-plans.json', []);
    knownPlans = new Set(Array.isArray(list) ? list.filter((p) => typeof p === 'string') : []);
  }
  return knownPlans;
}
function rememberPlan(filePath) {
  const set = knownPlanSet();
  const p = path.resolve(filePath);
  set.delete(p);
  set.add(p);
  // Keep the most recent 50.
  while (set.size > 50) set.delete(set.values().next().value);
  writeState('known-plans.json', [...set]);
}

// Window background before the page paints: the theme's chrome colour (theme.css --chrome).
const windowBackground = () => (nativeTheme.shouldUseDarkColors ? '#2b2b2b' : '#f0f0f0');

function createWindow() {
  const win = new BrowserWindow({
    width: 1500,
    height: 920,
    minWidth: 900,
    minHeight: 600,
    title: 'Open 3D House Designer',
    backgroundColor: windowBackground(),
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });
  // No default Electron menu: the page sends the Chief menu bar ('menu:set').
  Menu.setApplicationMenu(null);

  const devUrl = process.env.VITE_DEV_SERVER_URL;
  if (devUrl) win.loadURL(devUrl);
  else win.loadFile(path.join(__dirname, '..', 'dist', 'index.html'));

  // Keep the page from navigating away or opening new windows.
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));

  // The page cancels unload (beforeunload) when the plan has unsaved changes
  // and autosave is off. Electron does not prompt by itself, so ask here;
  // preventDefault() on this event lets the window close anyway.
  win.webContents.on('will-prevent-unload', (event) => {
    const choice = dialog.showMessageBoxSync(win, {
      type: 'question',
      buttons: ['Discard changes', 'Cancel'],
      defaultId: 1,
      cancelId: 1,
      title: 'Unsaved changes',
      message: 'This plan has unsaved changes.',
      detail: 'Close anyway and lose them?',
    });
    if (choice === 0) event.preventDefault();
  });
}

ipcMain.handle('plan:save', async (event, { text, suggestedPath, saveAs }) => {
  let filePath = saveAs ? null : suggestedPath;
  if (!filePath) {
    const win = BrowserWindow.fromWebContents(event.sender);
    const result = await dialog.showSaveDialog(win, {
      title: 'Save plan',
      defaultPath: suggestedPath || 'My House.house',
      filters: FILTERS,
    });
    if (result.canceled || !result.filePath) return null;
    filePath = result.filePath;
  }
  await fs.writeFile(filePath, text, 'utf8');
  rememberPlan(filePath);
  return filePath;
});

ipcMain.handle('plan:open', async (event) => {
  const win = BrowserWindow.fromWebContents(event.sender);
  const result = await dialog.showOpenDialog(win, {
    title: 'Open plan',
    filters: FILTERS,
    properties: ['openFile'],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const filePath = result.filePaths[0];
  const text = await fs.readFile(filePath, 'utf8');
  rememberPlan(filePath);
  return { path: filePath, text };
});

// File > Open Recent Documents: reopen a .house file, but only one that main
// itself returned from its open/save dialogs (never an arbitrary page-supplied path).
ipcMain.handle('plan:openPath', async (_event, requested) => {
  if (typeof requested !== 'string' || requested.length > 4096) return null;
  const filePath = path.resolve(requested);
  if (path.extname(filePath).toLowerCase() !== '.house' || !knownPlanSet().has(filePath)) return null;
  try {
    return { path: filePath, text: await fs.readFile(filePath, 'utf8') };
  } catch {
    return null;
  }
});

function cleanFilters(filters) {
  if (!Array.isArray(filters) || filters.length === 0) return [{ name: 'All files', extensions: ['*'] }];
  return filters
    .filter((f) => f && Array.isArray(f.extensions))
    .map((f) => ({ name: String(f.name || 'Files'), extensions: f.extensions.map((e) => String(e).replace(/^\./, '')) }));
}

// Generic save: data is a string (written as UTF-8) or a Uint8Array (written as bytes).
ipcMain.handle('file:save', async (event, opts) => {
  const { suggestedName, filters, data } = opts || {};
  const win = BrowserWindow.fromWebContents(event.sender);
  const result = await dialog.showSaveDialog(win, {
    title: 'Save',
    defaultPath: String(suggestedName || 'Untitled'),
    filters: cleanFilters(filters),
  });
  if (result.canceled || !result.filePath) return null;
  if (typeof data === 'string') await fs.writeFile(result.filePath, data, 'utf8');
  else if (data instanceof Uint8Array) await fs.writeFile(result.filePath, Buffer.from(data.buffer, data.byteOffset, data.byteLength));
  else throw new Error('file:save expects a string or Uint8Array');
  return result.filePath;
});

// Generic open: returns { path, name, text } or, with binary: true, { path, name, data: Uint8Array }.
ipcMain.handle('file:open', async (event, opts) => {
  const { filters, binary } = opts || {};
  const win = BrowserWindow.fromWebContents(event.sender);
  const result = await dialog.showOpenDialog(win, {
    title: 'Open',
    filters: cleanFilters(filters),
    properties: ['openFile'],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const filePath = result.filePaths[0];
  const name = path.basename(filePath);
  if (binary) {
    const buf = await fs.readFile(filePath);
    return { path: filePath, name, data: new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength) };
  }
  return { path: filePath, name, text: await fs.readFile(filePath, 'utf8') };
});

ipcMain.handle('window:set-title', (event, title) => {
  BrowserWindow.fromWebContents(event.sender)?.setTitle(String(title));
});

// DWG <-> DXF through the free ODA File Converter, when it is installed.
// The page sends bytes, never paths; conversion runs in a private temp folder.
let odaPath = null; // found converter (searched again while missing, so installing it needs no restart)
async function findOdaConverter() {
  if (odaPath) return odaPath;
  const candidates = [];
  const roots =
    process.platform === 'win32'
      ? [process.env['ProgramFiles'], process.env['ProgramFiles(x86)'], 'C:\\Program Files', 'C:\\Program Files (x86)'].filter(Boolean)
      : [];
  for (const root of new Set(roots)) {
    const oda = path.join(root, 'ODA');
    try {
      const dirs = (await fs.readdir(oda)).filter((d) => /^ODAFileConverter/i.test(d)).sort().reverse();
      for (const d of dirs) candidates.push(path.join(oda, d, 'ODAFileConverter.exe'));
    } catch {
      // not installed under this root
    }
  }
  if (process.platform === 'darwin') candidates.push('/Applications/ODAFileConverter.app/Contents/MacOS/ODAFileConverter');
  if (process.platform === 'linux') candidates.push('/usr/bin/ODAFileConverter', '/usr/local/bin/ODAFileConverter', '/opt/ODAFileConverter/ODAFileConverter');
  for (const c of candidates) {
    try {
      await fs.access(c);
      odaPath = c;
      return c;
    } catch {
      // keep looking
    }
  }
  return null;
}

const CAD_TYPES = new Set(['dwg', 'dxf']);
const DWG_VERSIONS = new Set(['ACAD2000', 'ACAD2004', 'ACAD2007', 'ACAD2010', 'ACAD2013', 'ACAD2018']);

ipcMain.handle('cad:convert', async (_event, opts) => {
  const { probe, data, from, to, version } = opts || {};
  const exe = await findOdaConverter();
  if (probe) return { available: !!exe };
  if (!exe) return { error: 'oda-missing' };
  if (!CAD_TYPES.has(from) || !CAD_TYPES.has(to) || !(data instanceof Uint8Array)) return { error: 'bad-request', message: 'Unsupported conversion.' };
  const outVersion = DWG_VERSIONS.has(version) ? version : 'ACAD2018';
  const os = require('node:os');
  const { execFile } = require('node:child_process');
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'o3hd-cad-'));
  try {
    const inDir = path.join(dir, 'in');
    const outDir = path.join(dir, 'out');
    await fs.mkdir(inDir);
    await fs.mkdir(outDir);
    await fs.writeFile(path.join(inDir, `drawing.${from}`), Buffer.from(data.buffer, data.byteOffset, data.byteLength));
    // ODAFileConverter <in dir> <out dir> <version> <DWG|DXF> <recurse 0|1> <audit 0|1> [filter]
    const runError = await new Promise((resolve) => {
      execFile(exe, [inDir, outDir, outVersion, to.toUpperCase(), '0', '1', `*.${from.toUpperCase()}`], { timeout: 180000, windowsHide: true }, (err) =>
        resolve(err || null),
      );
    });
    // The converter's exit code is not reliable; the output file is.
    const files = await fs.readdir(outDir);
    const out = files.find((f) => f.toLowerCase().endsWith(`.${to}`));
    if (!out) {
      const why = runError && runError.message ? ` (${runError.message})` : '';
      return { error: 'failed', message: `The ODA File Converter could not convert this drawing${why}.` };
    }
    const buf = await fs.readFile(path.join(outDir, out));
    return { data: new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength) };
  } catch (err) {
    return { error: 'failed', message: `The ODA File Converter failed: ${err && err.message ? err.message : String(err)}` };
  } finally {
    fs.rm(dir, { recursive: true, force: true }).catch(() => {});
  }
});

// ---------------------------------------------------------------------------
// Native menu bar (Agent A: menus). The page resolves the Chief Architect menu
// tree (src/core/ui/native-menu.ts) and sends it as a plain template; clicks
// go back to the page by item id. Accelerators are display-only
// (registerAccelerator: false): the page's key router runs every shortcut, so
// nothing fires twice. When only enabled/checked states change, the existing
// menu is updated in place instead of being rebuilt.

const IS_MAC = process.platform === 'darwin';
const MENU_ITEM_LIMIT = 5000;
const menuIconCache = new Map();
const windowMenus = new WeakMap(); // BrowserWindow -> { structure, menu }

function menuIcon(url) {
  if (typeof url !== 'string' || url.length > 200000 || !url.startsWith('data:image/png;base64,')) return undefined;
  let img = menuIconCache.get(url);
  if (!img) {
    img = nativeImage.createFromBuffer(Buffer.from(url.slice('data:image/png;base64,'.length), 'base64'), { scaleFactor: 2 });
    if (img.isEmpty()) return undefined;
    if (menuIconCache.size > 1000) menuIconCache.clear();
    menuIconCache.set(url, img);
  }
  return img;
}

const ACCELERATOR_RE =
  /^(?:(?:CmdOrCtrl|Ctrl|Alt|Shift|Cmd|Super)\+)*(?:[A-Z0-9]|F(?:[1-9]|1\d|2[0-4])|Plus|Space|Tab|Backspace|Delete|Insert|Enter|Escape|Up|Down|Left|Right|Home|End|PageUp|PageDown|[-=[\];',./`\\])$/;

/** A validated Electron template from the page's description (ids, labels, states, icons). */
function cleanMenuItems(items, send, budget, depth = 0) {
  if (!Array.isArray(items) || depth > 8) return [];
  const out = [];
  for (const it of items) {
    if (!it || typeof it !== 'object' || ++budget.n > MENU_ITEM_LIMIT) break;
    if (it.type === 'separator') {
      out.push({ type: 'separator' });
      continue;
    }
    const label = String(it.label ?? '').slice(0, 200);
    if (it.role === 'quit') {
      if (!IS_MAC) out.push({ role: 'quit', label, accelerator: 'Alt+F4', registerAccelerator: false });
      continue;
    }
    const id = String(it.id ?? '').slice(0, 500);
    const item = { id, label, enabled: it.enabled !== false };
    if (it.type === 'submenu') {
      item.submenu = cleanMenuItems(it.submenu, send, budget, depth + 1);
      if (IS_MAC && depth === 0 && (it.role === 'window' || it.role === 'help')) item.role = it.role;
    } else {
      item.type = it.type === 'checkbox' ? 'checkbox' : 'normal';
      if (item.type === 'checkbox') item.checked = !!it.checked;
      if (typeof it.accelerator === 'string' && ACCELERATOR_RE.test(it.accelerator)) {
        item.accelerator = it.accelerator;
        item.registerAccelerator = false;
      }
      const icon = menuIcon(it.icon);
      if (icon) item.icon = icon;
      // Electron flips a check box before calling click; undo that so only the
      // page's reported state (sent back right after) sets the mark.
      item.click = (mi) => {
        if (mi && mi.type === 'checkbox') mi.checked = !mi.checked;
        send(id);
      };
    }
    out.push(item);
  }
  return out;
}

/** The page's template without enabled/checked: when this is unchanged, states are patched in place. */
function menuStructure(items) {
  return JSON.stringify(items, (key, value) => (key === 'enabled' || key === 'checked' ? undefined : value));
}

function patchMenuStates(menu, items) {
  for (const it of items) {
    if (it.submenu) patchMenuStates(menu, it.submenu);
    if (!it.id) continue;
    const mi = menu.getMenuItemById(it.id);
    if (!mi) continue;
    if (mi.enabled !== it.enabled) mi.enabled = it.enabled;
    if (it.type === 'checkbox' && mi.checked !== it.checked) mi.checked = it.checked;
  }
}

function macAppMenu(send) {
  return {
    label: app.name,
    submenu: [
      { label: `About ${app.name}`, click: () => send('app:about') },
      { type: 'separator' },
      { label: 'Settings…', accelerator: 'Cmd+,', click: () => send('app:prefs') },
      { type: 'separator' },
      { role: 'services' },
      { type: 'separator' },
      { role: 'hide' },
      { role: 'hideOthers' },
      { role: 'unhide' },
      { type: 'separator' },
      { role: 'quit' },
    ],
  };
}

ipcMain.on('menu:set', (event, items) => {
  const win = BrowserWindow.fromWebContents(event.sender);
  if (!win || win.isDestroyed() || !Array.isArray(items)) return;
  const send = (id) => {
    if (!win.isDestroyed()) win.webContents.send('menu:invoke', id);
  };
  const template = cleanMenuItems(items, send, { n: 0 });
  const structure = menuStructure(items);
  const current = windowMenus.get(win);
  if (current && current.structure === structure) {
    patchMenuStates(current.menu, template);
    return;
  }
  const menu = Menu.buildFromTemplate(IS_MAC ? [macAppMenu(send), ...template] : template);
  // Ask the page for fresh enabled/checked states whenever a menu opens.
  const willShow = () => {
    if (!win.isDestroyed()) win.webContents.send('menu:will-show');
  };
  menu.on('menu-will-show', willShow);
  for (const top of menu.items) top.submenu?.on('menu-will-show', willShow);
  if (IS_MAC) Menu.setApplicationMenu(menu);
  else win.setMenu(menu);
  windowMenus.set(win, { structure, menu });
});

// Interface colours (Preferences > Colors > Interface Colors): native dialogs
// and the menu bar follow the page's System / Light / Dark choice.
ipcMain.handle('theme:set', (_event, mode) => {
  if (mode === 'system' || mode === 'light' || mode === 'dark') {
    if (nativeTheme.themeSource !== mode) writeState('theme.json', { mode });
    nativeTheme.themeSource = mode;
  }
  for (const w of BrowserWindow.getAllWindows()) w.setBackgroundColor(windowBackground());
});

app.whenReady().then(() => {
  // Electron does not persist themeSource: restore the saved choice before the window exists.
  const saved = readState('theme.json', null);
  if (saved && (saved.mode === 'system' || saved.mode === 'light' || saved.mode === 'dark')) nativeTheme.themeSource = saved.mode;
  createWindow();
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow();
  });
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
