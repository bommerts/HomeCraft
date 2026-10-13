// Materials and colours: the full material library (every canonical id in
// docs/MATERIAL-IDS.md with PBR settings and procedural textures), texture
// generators, the Material Painter / Eyedropper / Adjust Material Definition
// tools (plan and 3D, with Component / Object / Room / Floor / Plan modes),
// the Materials side panel, Chief's Plan Materials and Define Material
// dialogs, plan materials (custom, imported, blended, edited library
// materials) saved with the plan, the User Catalog of the user's own
// materials, a "Surface Materials" section (Chief's MATERIALS panel) in the
// specification of anything selected, and in 3D the paint on one room's part
// of a wall side shared with other rooms (wall-sections.ts).
//
// Library materials and generators are registered in init() so they replace
// the core starter set and other features' simple fallbacks.

import type * as THREE from 'three';
import './materials.css';
import { registerFeature, registerMaterial, registerSidePanel } from '../../core/registry';
import { adjustAt } from './adjust';
import { registerMaterialCommands, registerMaterialEditTools } from './commands';
import { setPlanSource, syncCustomMaterials } from './custom';
import { onTilesReady, registerGenerators, texgenStats, textureCanvasAsync } from './texgen';
import { LIBRARY } from './library';
import { materialsPanel } from './panel';
import { initPainter3D, paintTarget, surfaceIndex, targetSurfaces } from './painter';
import { loadPainterPrefs, onPainterChange, painter } from './state';
import { setAssetSource } from './thumbs';
import { libraryItemActions, registerUserLibrary, userEntries, userImage } from './user-library';
import { materialPattern } from './material-pattern';
import './wall-sections';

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
      // The status bar names the material and scoping mode.
      if (app.tool === 'paint' || app.tool === 'paint-adjust') app.editor.updateStatus();
    });
    initPainter3D(app);
    // A texture tile finished in the background: re-upload the textures drawn from it.
    onTilesReady((canvases) => {
      app.view3d.scene.traverse((o) => {
        const mesh = o as THREE.Mesh;
        if (!mesh.isMesh) return;
        for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
          const std = m as THREE.MeshStandardMaterial;
          if (std.map && canvases.has(std.map.image as HTMLCanvasElement)) std.map.needsUpdate = true;
          if (std.bumpMap && canvases.has(std.bumpMap.image as HTMLCanvasElement)) std.bumpMap.needsUpdate = true;
        }
      });
    });
    if (import.meta.env?.DEV)
      Object.assign(window, {
        __materials: { painter, adjustAt, paintTarget, surfaceIndex, targetSurfaces, syncCustomMaterials, texgenStats, textureCanvasAsync, userEntries, libraryItemActions, materialPattern },
      });
  },
});
