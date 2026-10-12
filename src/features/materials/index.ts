// Materials and colours: the full material library (every canonical id in
// docs/MATERIAL-IDS.md with PBR settings and procedural textures), texture
// generators, the Material Painter / Eyedropper / Adjust Material Definition
// tools (plan and 3D, with Component / Object / Room / Floor / Plan modes),
// the Materials side panel, Chief's Plan Materials and Define Material
// dialogs, plan materials (custom, imported, blended, edited library
// materials) saved with the plan, the User Catalog of the user's own
// materials, and a "Surface Materials" section (Chief's MATERIALS panel) in
// the specification of anything selected.
//
// Library materials and generators are registered in init() so they replace
// the core starter set and other features' simple fallbacks.

import './materials.css';
import { registerFeature, registerMaterial, registerSidePanel } from '../../core/registry';
import { adjustAt } from './adjust';
import { registerMaterialCommands, registerMaterialEditTools } from './commands';
import { setPlanSource, syncCustomMaterials } from './custom';
import { registerGenerators } from './generators';
import { LIBRARY } from './library';
import { materialsPanel } from './panel';
import { initPainter3D, paintTarget, surfaceIndex, targetSurfaces } from './painter';
import { loadPainterPrefs, onPainterChange, painter } from './state';
import { setAssetSource } from './thumbs';
import { registerUserLibrary, userImage } from './user-library';

registerSidePanel({
  id: 'materials',
  label: 'Materials',
  order: 15,
  render(app, el) {
    el.append(materialsPanel(app).element());
  },
});

registerMaterialCommands();

registerFeature({
  id: 'materials',
  init(app) {
    registerGenerators();
    for (const m of LIBRARY) registerMaterial(m);
    registerUserLibrary();
    loadPainterPrefs(app);
    setPlanSource(() => app.store.data);
    setAssetSource((id) => app.store.data.textures.find((t) => t.id === id)?.dataUrl ?? userImage(id));
    // The library just replaced any plan definitions of the same ids: register the plan's again.
    syncCustomMaterials(app.store.data);
    app.store.onChange(() => syncCustomMaterials(app.store.data));
    registerMaterialEditTools();
    onPainterChange(() => {
      app.ui.refreshPanels();
      app.editor.requestDraw();
    });
    initPainter3D(app);
    if (import.meta.env?.DEV) Object.assign(window, { __materials: { painter, adjustAt, paintTarget, surfaceIndex, targetSurfaces, syncCustomMaterials } });
  },
});
