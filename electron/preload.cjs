// Exposes a small, explicit file API to the page. Nothing else from Node is reachable.

const { contextBridge, ipcRenderer, webUtils } = require('electron');

contextBridge.exposeInMainWorld('desktop', {
  // archive: the Auto Archive Files mode ('previous' | 'daily' | 'hourly' | 'off'); the file is written atomically.
  savePlan: (text, suggestedPath, saveAs, archive, archiveMax) => ipcRenderer.invoke('plan:save', { text, suggestedPath, saveAs, archive, archiveMax }),
  openPlan: () => ipcRenderer.invoke('plan:open'),
  // Reopen a recent plan (main only accepts paths its own dialogs returned or the system handed it).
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

  // --- Documents (src/main.ts): the close question, files from the system, drops.
  /** { name, dirty, key }: the open plan's name and state (for "Do you want to save changes to <name>?"). */
  setDocState: (state) => ipcRenderer.send('doc:state', state),
  /** "Save" was chosen when closing: save, then call finishClose(). */
  onSaveAndClose: (fn) => {
    ipcRenderer.on('app:save-and-close', () => fn());
  },
  finishClose: () => ipcRenderer.send('app:finish-close'),
  /** Plans named on the command line at start-up (also marks the page ready for later requests). */
  pendingPlans: () => ipcRenderer.invoke('plan:pending'),
  /** A plan to open: a second launch, Finder's Open With... */
  onOpenRequest: (fn) => {
    ipcRenderer.on('plan:open-request', (_event, p) => fn(String(p)));
  },
  /** Read a dropped .house File (resolves the OS path inside preload so arbitrary paths cannot be read). */
  openDroppedPlan: (file) => {
    let filePath = null;
    try {
      filePath = webUtils.getPathForFile(file) || null;
    } catch {
      filePath = null;
    }
    return filePath ? ipcRenderer.invoke('plan:dropped', filePath) : Promise.resolve(null);
  },

  // --- Auto Save and Auto Archive (userData/Archives)
  autosave: {
    write: (entry) => ipcRenderer.invoke('autosave:write', entry),
    list: () => ipcRenderer.invoke('autosave:list'),
    read: (key) => ipcRenderer.invoke('autosave:read', key),
    remove: (key) => ipcRenderer.invoke('autosave:remove', key),
    claim: (key, session) => ipcRenderer.invoke('autosave:claim', { key, session }),
  },
  archives: {
    open: (planPath) => ipcRenderer.invoke('archives:open', planPath),
    count: (planPath) => ipcRenderer.invoke('archives:count', planPath),
  },
});
