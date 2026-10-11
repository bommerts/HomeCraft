// Electron entry point: one window showing the built app, plus native
// open/save dialogs exposed to the page through preload.cjs.

const { app, BrowserWindow, dialog, ipcMain, Menu } = require('electron');
const fs = require('node:fs/promises');
const path = require('node:path');

const FILTERS = [{ name: 'Open 3D House Designer plan', extensions: ['house'] }];

function createWindow() {
  const win = new BrowserWindow({
    width: 1500,
    height: 920,
    minWidth: 900,
    minHeight: 600,
    title: 'Open 3D House Designer',
    backgroundColor: '#f7f6f2',
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });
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
  return { path: filePath, text };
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

app.whenReady().then(() => {
  createWindow();
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow();
  });
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
