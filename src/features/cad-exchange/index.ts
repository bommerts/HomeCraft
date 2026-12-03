// CAD exchange: DXF/DWG import (placed 'cad-import' drawings with Layer
// Mapping onto plan layers, layers converted to terrain data) and Convert CAD
// to Walls; DXF/DWG export of the current floor or all floors; 3D model
// export (glTF/GLB, OBJ + MTL, COLLADA for SketchUp, 3DS, 3D DXF, STL,
// USDZ); plan and 3D image export. DWG goes through the free ODA File
// Converter in the desktop app (electron/main.cjs 'cad:convert').

import './cad-exchange.css';
import { registerCommand, registerFeature } from '../../core/registry';
import { cadActions, importsOf, syncCadLayers } from './cad-entity';
import { export3DDialog, export3DImageDialog, exportDxfDialog, exportPlanImageDialog } from './export-ui';
import { importCad, importCadFile, isCadFileName } from './import-dxf';
import { layerMappingDialog } from './layer-mapping';
import { convertCadToWalls } from './walls-dialog';

registerCommand({
  id: 'cad.import',
  label: 'DXF or DWG Drawing…',
  menu: 'File/Import',
  order: 60,
  run: (app) => importCad(app),
});

registerCommand({
  id: 'cad.exportDxf',
  label: 'DXF/DWG (AutoCAD)…',
  menu: 'File/Export',
  order: 70,
  description: 'Export the current floor as an AutoCAD DXF or DWG drawing.',
  run: (app) => exportDxfDialog(app, 'current'),
});

// File > Export > Export Drawing > All Floors… (Chief): the same dialog set
// to every floor, each on its own layers ("Floor 2 - Walls").
registerCommand({
  id: 'cad.exportDxfAll',
  label: 'Export Drawing – All Floors…',
  menu: 'File/Export',
  order: 71,
  description: 'Export every floor to one AutoCAD DXF or DWG drawing, with layers named per floor.',
  run: (app) => exportDxfDialog(app, 'all'),
});

registerCommand({
  id: 'cad.export3d',
  label: '3D Model (glTF, OBJ, DAE, 3DS, DXF, STL, USDZ)…',
  menu: 'File/Export',
  order: 72,
  run: (app) => export3DDialog(app),
});

registerCommand({
  id: 'cad.exportPlanImage',
  label: 'Plan Image…',
  menu: 'File/Export',
  order: 80,
  separator: true,
  run: (app) => exportPlanImageDialog(app),
});

registerCommand({
  id: 'cad.export3dImage',
  label: '3D Image…',
  menu: 'File/Export',
  order: 81,
  run: (app) => export3DImageDialog(app),
});

registerCommand({
  id: 'cad.toWalls',
  label: 'Convert CAD to Walls…',
  menu: 'Build/Walls',
  order: 90,
  separator: true,
  enabled: (app) => importsOf(app.store.data).some((i) => i.levelId === app.levelId),
  run: (app) => convertCadToWalls(app),
});

registerFeature({
  id: 'cad-exchange',
  init(app) {
    cadActions.convertToWalls = (a, id) => void convertCadToWalls(a, id);
    cadActions.mapLayers = (a, id) => void layerMappingDialog(a, id);
    // Plan layers created for mapped DXF layers follow the plan (load, undo, delete).
    syncCadLayers(app.store.data);
    app.store.onChange(() => syncCadLayers(app.store.data));
    // Chief: dragging a .dxf/.dwg file onto the window opens Import Drawing.
    // Any other dropped file is ignored rather than replacing the app page.
    if (typeof window !== 'undefined') {
      const hasFiles = (e: DragEvent): boolean => !!e.dataTransfer && [...e.dataTransfer.types].includes('Files');
      window.addEventListener('dragover', (e) => {
        if (!hasFiles(e)) return;
        const handled = e.defaultPrevented;
        e.preventDefault();
        if (e.dataTransfer && !handled) e.dataTransfer.dropEffect = 'copy';
      });
      window.addEventListener('drop', (e) => {
        if (!hasFiles(e)) return;
        const handled = e.defaultPrevented;
        e.preventDefault();
        if (handled) return;
        const files = [...(e.dataTransfer?.files ?? [])].filter((f) => isCadFileName(f.name));
        if (!files.length) return;
        void (async () => {
          for (const f of files) await importCadFile(app, f.name, new Uint8Array(await f.arrayBuffer()));
        })();
      });
    }
  },
});
