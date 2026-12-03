// Electron entry point: one program instance with one window showing the
// built app, plus native open/save dialogs exposed to the page through
// preload.cjs, and the native menu bar the page describes (see "Native menu
// bar" below).
//
// Files (Chief's File Management [M p.74-75, 134-135]):
//   - Saves are atomic (temporary file, flush, rename) and copy the previous
//     version into the plan's Archive folder (Auto Archive Files: Previous
//     Save, Daily or Hourly) under userData/Archives.
//   - Auto Save files live in userData/Archives/AutoSave, one per open
//     document, written by the page on its Auto Save interval.
//   - Closing with unsaved changes asks Save / Don't Save / Cancel.
//   - A second launch (double-clicking a .house file, Open With) hands its
//     file to the running window instead of starting another instance.

const { app, BrowserWindow, dialog, ipcMain, Menu, nativeImage, nativeTheme, screen, shell } = require('electron');
const fs = require('node:fs/promises');
const fsSync = require('node:fs');
const path = require('node:path');
const { archiveDirName, archiveFileName, planArgFromArgv, restoreBounds, safeKey, writeFileAtomic, ARCHIVE_MODES } = require('./file-utils.cjs');

const FILTERS = [{ name: 'Open Architect plan', extensions: ['house'] }];
const APP_NAME = 'Open Architect';

// Automated tests: a private profile folder, and windows that are never shown.
if (process.env.O3HD_USER_DATA) app.setPath('userData', path.resolve(process.env.O3HD_USER_DATA));
else {
  // The app was called Open 3D House Designer: an existing profile folder from
  // then (preferences, templates, Auto Save, archives) stays in use.
  const legacy = path.join(app.getPath('appData'), 'Open 3D House Designer');
  if (fsSync.existsSync(legacy)) app.setPath('userData', legacy);
}
const KEEP_HIDDEN = process.env.O3HD_HIDDEN === '1';

// Small JSON files under userData: the interface theme (applied before the
// window is created, so it never starts in the wrong colours), the window
// placement, and the plan paths this process itself returned from its
// open/save dialogs (the only paths File > Open Recent Documents may reopen).
const stateFile = (name) => path.join(app.getPath('userData'), name);
function readState(name, fallback) {
  try {
    return JSON.parse(fsSync.readFileSync(stateFile(name), 'utf8'));
  } catch {
    return fallback;
  }
}
const stateWrites = new Map();
function writeState(name, value) {
  const json = JSON.stringify(value);
  const prev = stateWrites.get(name) ?? Promise.resolve();
  const next = prev
    .then(() => fs.mkdir(app.getPath('userData'), { recursive: true }))
    .then(() => writeFileAtomic(fs, stateFile(name), json))
    .catch(() => {});
  stateWrites.set(name, next);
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

// ---------------------------------------------------------------------------
// The window

// Window background before the page paints: the theme's chrome colour (theme.css --chrome).
const windowBackground = () => (nativeTheme.shouldUseDarkColors ? '#2b2b2b' : '#f0f0f0');

let mainWindow = null;
/** Per window: the page's document state ({ name, dirty, key }) and whether a close was asked for. */
const docStates = new Map(); // webContents id -> { name, dirty, key }
const closeRequested = new WeakSet();
/** Page load sessions whose Auto Save entries are live (the page that wrote them is still running). */
const liveSessions = new Map(); // webContents id -> session id
/** Plans named on the command line or by a second instance, waiting for the page. */
const pendingOpen = [];
const pageReady = new WeakSet();

const WINDOW_FILE = 'window.json';

function savedPlacement() {
  try {
    const displays = screen.getAllDisplays().map((d) => d.workArea);
    return restoreBounds(readState(WINDOW_FILE, null), displays);
  } catch {
    return null;
  }
}

/** The window's normal bounds and maximized state (null while minimized or full screen). */
function placementOf(win) {
  if (win.isDestroyed() || win.isMinimized() || win.isFullScreen()) return null;
  return { ...win.getNormalBounds(), maximized: win.isMaximized() };
}

function writePlacement(value, sync = false) {
  if (!value) return;
  if (!sync) {
    writeState(WINDOW_FILE, value);
    return;
  }
  // Closing: the program may quit right after, so write before returning.
  try {
    fsSync.mkdirSync(app.getPath('userData'), { recursive: true });
    fsSync.writeFileSync(stateFile(WINDOW_FILE), JSON.stringify(value), 'utf8');
  } catch {
    // not critical
  }
}

function createWindow() {
  const placed = savedPlacement();
  const win = new BrowserWindow({
    width: placed?.width ?? 1500,
    height: placed?.height ?? 920,
    ...(placed ? { x: placed.x, y: placed.y } : {}),
    minWidth: 900,
    minHeight: 600,
    title: APP_NAME,
    backgroundColor: windowBackground(),
    // Shown once the page has painted and sent its menu bar, so the frame never appears empty or re-lays out.
    show: false,
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });
  mainWindow = win;
  // No default Electron menu: the page sends the Chief menu bar ('menu:set').
  Menu.setApplicationMenu(null);
  const wcId = win.webContents.id;

  let shown = false;
  let readyTimer = null;
  let fallbackTimer = null;
  const clearShowTimers = () => {
    clearTimeout(readyTimer);
    clearTimeout(fallbackTimer);
    readyTimer = null;
    fallbackTimer = null;
  };
  const show = () => {
    clearShowTimers();
    if (shown || win.isDestroyed() || KEEP_HIDDEN) return;
    shown = true;
    if (placed?.maximized) win.maximize();
    win.show();
  };
  win.__showWhenReady = show;
  // Fallbacks: a page that never sends its menu (an error during start-up) still appears.
  win.once('ready-to-show', () => {
    if (!shown) readyTimer = setTimeout(show, 1500);
  });
  fallbackTimer = setTimeout(show, 8000);

  const devUrl = process.env.VITE_DEV_SERVER_URL;
  if (devUrl) win.loadURL(devUrl);
  else win.loadFile(path.join(__dirname, '..', 'dist', 'index.html'));

  // Keep the page from navigating away or opening new windows (a file dropped
  // outside the page's drop target would otherwise replace the app).
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  // A reload or crash ends the page's session: its Auto Save files become recoverable.
  win.webContents.on('did-start-navigation', (_e, _url, _inPlace, isMainFrame) => {
    if (isMainFrame) {
      liveSessions.delete(wcId);
      pageReady.delete(win.webContents);
    }
  });

  // Window placement is remembered (Chief restores the last window position).
  // The last known placement is written when the window closes (also when the
  // page closes it, which skips the 'close' event) and shortly after moves.
  let placeTimer = null;
  let lastPlacement = null;
  const capture = () => {
    lastPlacement = placementOf(win) ?? lastPlacement;
  };
  const schedulePlacement = () => {
    capture();
    clearTimeout(placeTimer);
    placeTimer = setTimeout(() => writePlacement(lastPlacement), 500);
  };
  win.once('ready-to-show', capture);
  win.on('show', capture);
  win.on('resize', schedulePlacement);
  win.on('move', schedulePlacement);
  win.on('maximize', schedulePlacement);
  win.on('unmaximize', schedulePlacement);
  win.on('close', () => {
    closeRequested.add(win);
    capture();
  });
  win.on('closed', () => {
    clearShowTimers();
    clearTimeout(placeTimer);
    writePlacement(lastPlacement, true);
    docStates.delete(wcId);
    liveSessions.delete(wcId);
    if (mainWindow === win) mainWindow = null;
  });

  // Closing (or reloading) with unsaved changes: the page cancels the unload
  // (beforeunload) and Chief's question is asked here, naming the plan.
  // preventDefault() on this event lets the unload go ahead.
  win.webContents.on('will-prevent-unload', (event) => {
    const st = docStates.get(wcId) ?? {};
    const name = st.name || 'Untitled';
    const choice = dialog.showMessageBoxSync(win, {
      type: 'warning',
      buttons: ['&Save', "Do&n't Save", 'Cancel'],
      defaultId: 0,
      cancelId: 2,
      noLink: true,
      normalizeAccessKeys: true,
      title: APP_NAME,
      message: `Do you want to save changes to ${name}?`,
      detail: "Your changes will be lost if you don't save them.",
    });
    if (choice === 1) {
      // Don't Save: remove the Auto Save file synchronously before unload exits the process.
      if (st.key) removeAutosaveSync(st.key);
      event.preventDefault();
    } else if (choice === 0) {
      // Save: the page saves (Save As for an untitled plan), then asks to finish closing.
      win.webContents.send('app:save-and-close');
    } else closeRequested.delete(win);
  });

  // A crashed or killed page leaves a blank window: offer to reload it (the
  // page then offers the Auto Save files of the work that was open).
  win.webContents.on('render-process-gone', (_e, details) => {
    liveSessions.delete(wcId);
    if (details.reason === 'clean-exit' || win.isDestroyed()) return;
    show();
    const choice = dialog.showMessageBoxSync(win, {
      type: 'error',
      buttons: ['&Reload', '&Close'],
      defaultId: 0,
      cancelId: 1,
      noLink: true,
      normalizeAccessKeys: true,
      title: APP_NAME,
      message: 'The drawing window stopped unexpectedly.',
      detail: `Reason: ${details.reason}${details.exitCode ? ` (code ${details.exitCode})` : ''}.\n\nReload to continue: unsaved work that was auto saved can be recovered when the window opens again.`,
    });
    if (win.isDestroyed()) return;
    if (choice === 0) win.webContents.reload();
    else win.destroy();
  });
  win.webContents.on('unresponsive', () => {
    if (win.isDestroyed()) return;
    const choice = dialog.showMessageBoxSync(win, {
      type: 'warning',
      buttons: ['&Wait', '&Reload'],
      defaultId: 0,
      cancelId: 0,
      noLink: true,
      normalizeAccessKeys: true,
      title: APP_NAME,
      message: 'The drawing window is not responding.',
      detail: 'Wait for it to finish, or reload it (unsaved work that was auto saved can be recovered).',
    });
    if (choice === 1 && !win.isDestroyed()) win.webContents.forcefullyCrashRenderer();
  });
  return win;
}

/** Bring the window forward (a second instance was started). */
function focusWindow(win) {
  if (!win || win.isDestroyed() || KEEP_HIDDEN) return;
  if (win.isMinimized()) win.restore();
  win.__showWhenReady?.();
  win.focus();
}

/** Ask the page to open a plan file (it asks about unsaved changes first). */
function requestOpen(filePath) {
  if (!filePath) return;
  let p;
  try {
    p = path.resolve(filePath);
    if (path.extname(p).toLowerCase() !== '.house' || !fsSync.statSync(p).isFile()) return;
  } catch {
    return;
  }
  rememberPlan(p);
  const win = mainWindow;
  if (win && !win.isDestroyed() && pageReady.has(win.webContents)) win.webContents.send('plan:open-request', p);
  else pendingOpen.push(p);
}

// The page's document state, for the close question and Auto Save clean-up.
ipcMain.on('doc:state', (event, st) => {
  if (!st || typeof st !== 'object') return;
  docStates.set(event.sender.id, {
    name: String(st.name ?? '').slice(0, 260),
    dirty: !!st.dirty,
    key: typeof st.key === 'string' ? st.key.slice(0, 120) : null,
  });
});

// The page saved after "Save" in the close question: finish the close (or reload).
ipcMain.on('app:finish-close', (event) => {
  const win = BrowserWindow.fromWebContents(event.sender);
  if (!win || win.isDestroyed()) return;
  if (closeRequested.has(win)) win.close();
  else win.webContents.reload();
});

// Start-up: the page asks for plans named on the command line (and is ready for later requests).
ipcMain.handle('plan:pending', (event) => {
  pageReady.add(event.sender);
  const list = pendingOpen.splice(0);
  return list;
});

// ---------------------------------------------------------------------------
// Plan files

const archivesRoot = () => path.join(app.getPath('userData'), 'Archives');
const archiveDirFor = (planPath) => path.join(archivesRoot(), archiveDirName(planPath));

/** Copy the file that is about to be replaced into the plan's Archive folder. */
async function archivePrevious(filePath, mode) {
  if (!ARCHIVE_MODES.includes(mode) || mode === 'off') return;
  try {
    await fs.access(filePath);
  } catch {
    return; // a new file: nothing to archive
  }
  const dir = archiveDirFor(filePath);
  await fs.mkdir(dir, { recursive: true });
  await fs.copyFile(filePath, path.join(dir, archiveFileName(filePath, mode)));
}

ipcMain.handle('plan:save', async (event, { text, suggestedPath, saveAs, archive }) => {
  if (typeof text !== 'string') throw new Error('Nothing to save.');
  const candidate = !saveAs && typeof suggestedPath === 'string' && suggestedPath ? path.resolve(suggestedPath) : null;
  let filePath = candidate && path.extname(candidate).toLowerCase() === '.house' && knownPlanSet().has(candidate) ? candidate : null;
  if (!filePath) {
    const win = BrowserWindow.fromWebContents(event.sender);
    const result = await dialog.showSaveDialog(win, {
      title: 'Save Plan',
      defaultPath: (typeof suggestedPath === 'string' && suggestedPath) || 'My House.house',
      filters: FILTERS,
    });
    if (result.canceled || !result.filePath) return null;
    filePath = result.filePath;
  }
  filePath = path.resolve(filePath);
  try {
    await archivePrevious(filePath, typeof archive === 'string' ? archive : 'previous');
  } catch (err) {
    // An archive that cannot be written must not stop the save itself.
    console.warn('Auto Archive failed', err);
  }
  try {
    await writeFileAtomic(fs, filePath, text);
  } catch (err) {
    throw new Error(saveErrorText(err, filePath));
  }
  rememberPlan(filePath);
  return filePath;
});

/** A save error in words (the page shows it; the original file is untouched). */
function saveErrorText(err, filePath) {
  const code = err && err.code;
  const name = path.basename(filePath);
  if (code === 'EPERM' || code === 'EACCES') return `${name} is read-only, or another program is using it`;
  if (code === 'EBUSY') return `${name} is in use by another program`;
  if (code === 'ENOSPC') return 'the disk is full';
  if (code === 'ENOENT') return `the folder of ${name} no longer exists`;
  if (code === 'EROFS') return 'the disk is read-only';
  return err && err.message ? err.message : String(err);
}

ipcMain.handle('plan:open', async (event) => {
  const win = BrowserWindow.fromWebContents(event.sender);
  const result = await dialog.showOpenDialog(win, {
    title: 'Open Plan',
    filters: FILTERS,
    properties: ['openFile'],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const filePath = result.filePaths[0];
  const text = await fs.readFile(filePath, 'utf8');
  rememberPlan(filePath);
  return { path: filePath, text };
});

// File > Open Recent Documents, files from the command line and dropped files:
// reopen a .house file, but only one that main itself returned from its
// dialogs or was handed by the system (never an arbitrary page-supplied path).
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

// A .house file dropped on the window (its path comes from preload's webUtils.getPathForFile).
ipcMain.handle('plan:dropped', async (_event, requested) => {
  if (typeof requested !== 'string' || requested.length > 4096) return null;
  const filePath = path.resolve(requested);
  if (path.extname(filePath).toLowerCase() !== '.house') return null;
  try {
    const text = await fs.readFile(filePath, 'utf8');
    rememberPlan(filePath);
    return { path: filePath, text };
  } catch {
    return null;
  }
});

// File > Manage Auto Archives: the plan's Archive folder (or the Archives root for an unsaved plan).
ipcMain.handle('archives:open', async (_event, planPath) => {
  const dir = typeof planPath === 'string' && planPath ? archiveDirFor(planPath) : archivesRoot();
  await fs.mkdir(dir, { recursive: true });
  const err = await shell.openPath(dir);
  return err ? { error: err } : { dir };
});

// How many archive files a plan has (Auto Archive Warning).
ipcMain.handle('archives:count', async (_event, planPath) => {
  if (typeof planPath !== 'string' || !planPath) return 0;
  try {
    return (await fs.readdir(archiveDirFor(planPath))).filter((f) => f.toLowerCase().endsWith('.house')).length;
  } catch {
    return 0;
  }
});

// ---------------------------------------------------------------------------
// Auto Save files: userData/Archives/AutoSave/<key>.house plus index.json.

const autosaveDir = () => path.join(archivesRoot(), 'AutoSave');
const autosaveIndexFile = () => path.join(autosaveDir(), 'index.json');
let autosaveIndex = null; // key -> entry
let indexWrite = Promise.resolve();

async function loadAutosaveIndex() {
  if (autosaveIndex) return autosaveIndex;
  autosaveIndex = new Map();
  try {
    const list = JSON.parse(await fs.readFile(autosaveIndexFile(), 'utf8'));
    if (Array.isArray(list)) for (const e of list) if (e && typeof e.key === 'string' && typeof e.file === 'string') autosaveIndex.set(e.key, e);
  } catch {
    // no index yet
  }
  // Temporary files of writes cut short when the program quit.
  try {
    for (const f of await fs.readdir(autosaveDir())) if (/^\..+\.tmp$/.test(f)) await fs.rm(path.join(autosaveDir(), f), { force: true });
  } catch {
    // no folder yet
  }
  return autosaveIndex;
}

function saveAutosaveIndex() {
  const list = [...autosaveIndex.values()];
  indexWrite = indexWrite
    .then(() => fs.mkdir(autosaveDir(), { recursive: true }))
    .then(() => writeFileAtomic(fs, autosaveIndexFile(), JSON.stringify(list)))
    .catch((err) => console.warn('Auto Save index could not be written', err));
  return indexWrite;
}

const MAX_AUTOSAVE_ENTRIES = 30;
let autosaveOp = Promise.resolve();
function queueAutosave(fn) {
  const run = autosaveOp.then(fn, fn);
  autosaveOp = run.catch(() => {});
  return run;
}

function removeAutosaveSync(key) {
  try {
    let entries;
    if (autosaveIndex) {
      const e = autosaveIndex.get(key);
      if (!e) return;
      autosaveIndex.delete(key);
      fsSync.rmSync(path.join(autosaveDir(), e.file), { force: true });
      entries = [...autosaveIndex.values()];
    } else {
      const raw = JSON.parse(fsSync.readFileSync(autosaveIndexFile(), 'utf8'));
      if (!Array.isArray(raw)) return;
      const e = raw.find((x) => x && x.key === key && typeof x.file === 'string');
      if (!e) return;
      fsSync.rmSync(path.join(autosaveDir(), e.file), { force: true });
      entries = raw.filter((x) => x && x.key !== key);
    }
    fsSync.writeFileSync(autosaveIndexFile(), JSON.stringify(entries), 'utf8');
  } catch {
    // ignore
  }
}

async function trimAutosaves(index) {
  if (index.size <= MAX_AUTOSAVE_ENTRIES) return;
  const live = new Set(liveSessions.values());
  const stale = [...index.values()].filter((e) => !live.has(e.session)).sort((a, b) => (a.time || 0) - (b.time || 0));
  const dropCount = Math.min(stale.length, index.size - MAX_AUTOSAVE_ENTRIES);
  for (let i = 0; i < dropCount; i++) {
    const e = stale[i];
    index.delete(e.key);
    await fs.rm(path.join(autosaveDir(), e.file), { force: true }).catch(() => {});
  }
}

async function removeAutosave(key) {
  const index = await loadAutosaveIndex();
  const e = index.get(key);
  if (!e) return;
  index.delete(key);
  await fs.rm(path.join(autosaveDir(), e.file), { force: true }).catch(() => {});
  await saveAutosaveIndex();
}

ipcMain.handle('autosave:write', (event, entry) =>
  queueAutosave(async () => {
    const { key, session, name, path: planPath, text } = entry || {};
    if (typeof key !== 'string' || typeof text !== 'string') throw new Error('Bad auto save.');
    const index = await loadAutosaveIndex();
    const file = `${safeKey(key)}_auto_save.house`;
    await fs.mkdir(autosaveDir(), { recursive: true });
    await writeFileAtomic(fs, path.join(autosaveDir(), file), text);
    if (typeof session === 'string') liveSessions.set(event.sender.id, session);
    index.set(key, {
      key,
      file,
      session: typeof session === 'string' ? session : '',
      name: typeof name === 'string' ? name.slice(0, 260) : 'Untitled',
      path: typeof planPath === 'string' ? planPath : null,
      time: Date.now(),
      size: Buffer.byteLength(text, 'utf8'),
    });
    await trimAutosaves(index);
    await saveAutosaveIndex();
    return true;
  }),
);

ipcMain.handle('autosave:list', () =>
  queueAutosave(async () => {
    const index = await loadAutosaveIndex();
    const live = new Set(liveSessions.values());
    return [...index.values()].map((e) => ({ ...e, live: live.has(e.session) }));
  }),
);

ipcMain.handle('autosave:read', (_event, key) =>
  queueAutosave(async () => {
    const index = await loadAutosaveIndex();
    const e = typeof key === 'string' ? index.get(key) : undefined;
    if (!e) return null;
    try {
      return await fs.readFile(path.join(autosaveDir(), e.file), 'utf8');
    } catch {
      return null;
    }
  }),
);

ipcMain.handle('autosave:remove', (_event, key) =>
  queueAutosave(async () => {
    if (typeof key === 'string') await removeAutosave(key);
    return true;
  }),
);

// Recovering an Auto Save file makes it the open document's (the entry moves to the page's session).
ipcMain.handle('autosave:claim', (event, { key, session }) =>
  queueAutosave(async () => {
    const index = await loadAutosaveIndex();
    const e = typeof key === 'string' ? index.get(key) : undefined;
    if (!e || typeof session !== 'string') return false;
    e.session = session;
    liveSessions.set(event.sender.id, session);
    await saveAutosaveIndex();
    return true;
  }),
);

function cleanFilters(filters) {
  if (!Array.isArray(filters) || filters.length === 0) return [{ name: 'All files', extensions: ['*'] }];
  return filters
    .filter((f) => f && Array.isArray(f.extensions))
    .map((f) => ({ name: String(f.name || 'Files'), extensions: f.extensions.map((e) => String(e).replace(/^\./, '')) }));
}

// Generic save: data is a string (written as UTF-8) or a Uint8Array (written as bytes). Atomic, like plan saves.
ipcMain.handle('file:save', async (event, opts) => {
  const { suggestedName, filters, data } = opts || {};
  const win = BrowserWindow.fromWebContents(event.sender);
  const result = await dialog.showSaveDialog(win, {
    title: 'Save',
    defaultPath: String(suggestedName || 'Untitled'),
    filters: cleanFilters(filters),
  });
  if (result.canceled || !result.filePath) return null;
  if (typeof data !== 'string' && !(data instanceof Uint8Array)) throw new Error('file:save expects a string or Uint8Array');
  try {
    await writeFileAtomic(fs, result.filePath, typeof data === 'string' ? data : Buffer.from(data.buffer, data.byteOffset, data.byteLength));
  } catch (err) {
    throw new Error(saveErrorText(err, result.filePath));
  }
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
  /^(?:(?:CmdOrCtrl|Ctrl|Alt|Shift|Cmd|Super)\+)*(?:[A-Z0-9]|F(?:[1-9]|1\d|2[0-4])|Plus|Space|Tab|Backspace|Delete|Insert|Enter|Escape|Up|Down|Left|Right|Home|End|PageUp|PageDown|numadd|numsub|[-=[\];',./`~\\])$/;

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

/** Compare two raw menu item trees ignoring enabled/checked, without stringifying icons. */
function sameMenuStructure(a, b, depth = 0) {
  if (a === b) return true;
  if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length || depth > 8) return false;
  for (let i = 0; i < a.length; i++) {
    const x = a[i];
    const y = b[i];
    if (!x || !y || typeof x !== 'object' || typeof y !== 'object') return false;
    if (x.type !== y.type || x.id !== y.id || x.label !== y.label || x.role !== y.role || x.accelerator !== y.accelerator || x.icon !== y.icon) {
      return false;
    }
    if (x.type === 'submenu' && !sameMenuStructure(x.submenu, y.submenu, depth + 1)) return false;
  }
  return true;
}

function patchRawMenuStates(menu, items, budget = { n: 0 }, depth = 0) {
  if (!Array.isArray(items) || depth > 8) return;
  for (const it of items) {
    if (!it || typeof it !== 'object' || ++budget.n > MENU_ITEM_LIMIT) break;
    if (it.type === 'separator' || it.role === 'quit') continue;
    if (it.type === 'submenu') patchRawMenuStates(menu, it.submenu, budget, depth + 1);
    const id = String(it.id ?? '').slice(0, 500);
    if (!id) continue;
    const mi = menu.getMenuItemById(id);
    if (!mi) continue;
    const enabled = it.enabled !== false;
    if (mi.enabled !== enabled) mi.enabled = enabled;
    if (it.type === 'checkbox') {
      const checked = !!it.checked;
      if (mi.checked !== checked) mi.checked = checked;
    }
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
  const current = windowMenus.get(win);
  if (current && sameMenuStructure(current.items, items)) {
    patchRawMenuStates(current.menu, items);
    return;
  }
  const send = (id) => {
    if (!win.isDestroyed()) win.webContents.send('menu:invoke', id);
  };
  const template = cleanMenuItems(items, send, { n: 0 });
  const menu = Menu.buildFromTemplate(IS_MAC ? [macAppMenu(send), ...template] : template);
  // Ask the page for fresh enabled/checked states whenever a menu opens.
  const willShow = () => {
    if (!win.isDestroyed()) win.webContents.send('menu:will-show');
  };
  menu.on('menu-will-show', willShow);
  for (const top of menu.items) top.submenu?.on('menu-will-show', willShow);
  if (IS_MAC) Menu.setApplicationMenu(menu);
  else win.setMenu(menu);
  windowMenus.set(win, { items, menu });
  // The page is built and its menu bar is in place: show the window now (see createWindow).
  win.__showWhenReady?.();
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

// ---------------------------------------------------------------------------
// One program instance (Chief opens every plan in the running program): a
// second launch hands its .house file to this window and quits. Without the
// lock a second instance shares userData, cannot use its caches and storage
// (no preferences or Auto Save reach the disk) and takes seconds to start.

const gotLock = app.requestSingleInstanceLock();
if (!gotLock) {
  app.quit();
} else {
  app.on('second-instance', (_event, argv, cwd) => {
    const win = mainWindow ?? createWindow();
    focusWindow(win);
    requestOpen(planArgFromArgv(argv, cwd));
  });
  // macOS: Finder's Open / Open With and dropping on the Dock icon (may arrive before ready).
  app.on('open-file', (event, filePath) => {
    event.preventDefault();
    if (app.isReady() && !mainWindow) createWindow();
    requestOpen(filePath);
  });

  app.whenReady().then(() => {
    // Electron does not persist themeSource: restore the saved choice before the window exists.
    const saved = readState('theme.json', null);
    if (saved && (saved.mode === 'system' || saved.mode === 'light' || saved.mode === 'dark')) nativeTheme.themeSource = saved.mode;
    createWindow();
    // A plan named on the command line (double-click in Explorer, Open With).
    requestOpen(planArgFromArgv(process.argv, process.cwd()));
    app.on('activate', () => {
      if (BrowserWindow.getAllWindows().length === 0) createWindow();
    });
  });

  app.on('window-all-closed', () => {
    if (process.platform !== 'darwin') app.quit();
  });
}
