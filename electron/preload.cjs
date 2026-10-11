// Exposes a small, explicit file API to the page. Nothing else from Node is reachable.

const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('desktop', {
  savePlan: (text, suggestedPath, saveAs) => ipcRenderer.invoke('plan:save', { text, suggestedPath, saveAs }),
  openPlan: () => ipcRenderer.invoke('plan:open'),
  setTitle: (title) => ipcRenderer.invoke('window:set-title', title),
  // Generic, binary-safe file access (exports, imports, textures...).
  saveFile: (opts) => ipcRenderer.invoke('file:save', opts),
  openFile: (opts) => ipcRenderer.invoke('file:open', opts),
  // DWG <-> DXF via the ODA File Converter: { probe } or { data, from, to, version }.
  cadConvert: (opts) => ipcRenderer.invoke('cad:convert', opts),
});
