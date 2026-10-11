// Materials and colours: the full material library (every canonical id in
// docs/MATERIAL-IDS.md with PBR settings and procedural textures), texture
// generators, the Material Painter / Eyedropper tools (plan and 3D, with
// Component / Object / Room / Floor / Plan scopes), the Materials side panel,
// custom materials and imported textures saved with the plan, and a
// "Surface Materials" section in the properties of anything selected.
//
// Library materials and generators are registered in init() so they replace
// the core starter set and other features' simple fallbacks.

import './materials.css';
import { registerFeature, registerMaterial, registerSidePanel } from '../../core/registry';
import { registerMaterialCommands } from './commands';
import { syncCustomMaterials } from './custom';
import { registerGenerators } from './generators';
import { LIBRARY } from './library';
import { materialsPanel } from './panel';
import { initPainter3D } from './painter';
import { loadPainterPrefs, onPainterChange } from './state';
import { setAssetSource } from './thumbs';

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
    loadPainterPrefs(app);
    setAssetSource((id) => app.store.data.textures.find((t) => t.id === id)?.dataUrl ?? null);
    syncCustomMaterials(app.store.data);
    app.store.onChange(() => syncCustomMaterials(app.store.data));
    onPainterChange(() => {
      app.ui.refreshPanels();
      app.editor.requestDraw();
    });
    initPainter3D(app);
  },
});
