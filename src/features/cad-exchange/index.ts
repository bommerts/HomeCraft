// CAD exchange: DXF/DWG import (placed 'cad-import' drawings with layer
// control) and Convert CAD to Walls; DXF/DWG export of the plan; 3D model
// export (glTF/GLB, OBJ + MTL, STL, COLLADA for SketchUp, USDZ); plan and
// 3D image export. DWG goes through the free ODA File Converter in the
// desktop app (electron/main.cjs 'cad:convert').

import './cad-exchange.css';
import { registerCommand, registerFeature } from '../../core/registry';
import { cadActions, importsOf } from './cad-entity';
import { export3DDialog, export3DImageDialog, exportDxfDialog, exportPlanImageDialog } from './export-ui';
import { importCad } from './import-dxf';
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
  run: (app) => exportDxfDialog(app),
});

registerCommand({
  id: 'cad.export3d',
  label: '3D Model (glTF, OBJ, STL, DAE, USDZ)…',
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
  init() {
    cadActions.convertToWalls = (app, id) => void convertCadToWalls(app, id);
  },
});
