// Exposes a small, explicit file API to the page. Nothing else from Node is reachable.

const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('desktop', {
  savePlan: (text, suggestedPath, saveAs) => ipcRenderer.invoke('plan:save', { text, suggestedPath, saveAs }),
  openPlan: () => ipcRenderer.invoke('plan:open'),
  // Reopen a recent plan (main only accepts paths its own dialogs returned).
  openPlanPath: (filePath) => ipcRenderer.invoke('plan:openPath', filePath),
  setTitle: (title) => ipcRenderer.invoke('window:set-title', title),
  // Generic, binary-safe file access (exports, imports, textures...).
  saveFile: (opts) => ipcRenderer.invoke('file:save', opts),
  openFile: (opts) => ipcRenderer.invoke('file:open', opts),
  // DWG <-> DXF via the ODA File Converter: { probe } or { data, from, to, version }.
  cadConvert: (opts) => ipcRenderer.invoke('cad:convert', opts),
  // Native menu bar (src/core/ui/native-menu.ts): the page sends the menu
  // template; clicks come back as item ids.
  menu: {
    set: (template) => ipcRenderer.send('menu:set', template),
    onInvoke: (fn) => {
      ipcRenderer.on('menu:invoke', (_event, id) => fn(String(id)));
    },
    onWillShow: (fn) => {
      ipcRenderer.on('menu:will-show', () => fn());
    },
  },
  // Interface colours: 'system' | 'light' | 'dark' (nativeTheme.themeSource).
  setTheme: (mode) => ipcRenderer.invoke('theme:set', mode),
});
