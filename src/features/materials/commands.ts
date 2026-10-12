// Menu commands (3D > Material Painter, 3D > Materials, Tools) and the
// Material Painter's Edit Toolbar: scoping modes (shared with Adjust
// Material Definition, which keeps its own mode), Only Replace the Clicked
// Material, Copy Selected Material, Use Default Material and Blend Colors
// With Materials [M p.1103-1104].

import type { App } from '../../core/app';
import { registerEditTool } from '../../core/edit-tools';
import { commands, materialDefs, registerCommand } from '../../core/registry';
import { blankDraft, draftFrom, unusedTextures } from './custom';
import { materialsInPlan } from './painter';
import { SCOPES } from './painter-core';
import { activeScope, painter, painterChanged, setActiveMaterial, setScope } from './state';
import { startPainting } from './panel';
import { createPlanMaterialsLibrary } from './user-library';

// The dialogs (and their three.js preview) load when first used.
const defineModule = (): Promise<typeof import('./define')> => import('./define');
const planMaterialsModule = (): Promise<typeof import('./plan-materials')> => import('./plan-materials');

/** Define Material for a plan material and save it; resolves the id or null. */
export async function editAndSave(app: App, draft: ReturnType<typeof blankDraft>): Promise<string | null> {
  return (await defineModule()).editAndSave(app, draft);
}

const COPY_ICON =
  '<svg viewBox="0 0 20 20"><rect x="2" y="5" width="10" height="10" rx="1" fill="#c8693f" stroke="currentColor" stroke-width=".8"/><path d="M2 8.4h10M2 11.7h10M5.5 5v3.4M8.5 8.4v3.3" stroke="#f5ede6" stroke-width=".7"/><rect x="8" y="2" width="10" height="10" rx="1" fill="#fff" stroke="currentColor" stroke-width=".8" opacity=".92"/><path d="M13 4.5v5M10.5 7h5" stroke="#2a7de1" stroke-width="1.5"/></svg>';
const DEFAULT_ICON =
  '<svg viewBox="0 0 20 20"><path d="M3 3h10v4.5H3z" fill="#9a9a9a" stroke="currentColor" stroke-width=".8"/><path d="M13 5h3v5H9v3" fill="none" stroke="currentColor" stroke-width="1.1"/><rect x="7.8" y="13" width="2.4" height="5" rx=".6" fill="currentColor"/><path d="M12.5 13.5l4.5 4.5M17 13.5l-4.5 4.5" stroke="#c42b1c" stroke-width="1.4"/></svg>';
const BLEND_ICON =
  '<svg viewBox="0 0 20 20"><rect x="2" y="2" width="11" height="11" fill="#b98a5a" stroke="currentColor" stroke-width=".8"/><path d="M2 5.7h11M2 9.3h11M6 2v3.7M9.5 5.7v3.6M6 9.3V13" stroke="#e8d9c4" stroke-width=".7"/><rect x="7" y="7" width="11" height="11" fill="#2a7de1" fill-opacity=".55" stroke="currentColor" stroke-width=".8"/></svg>';

const materialTool = (app: App): boolean => app.tool === 'paint' || app.tool === 'paint-adjust';

/** Copy Selected Material: a copy of the painter's material in Define Material, loaded into the painter on OK. */
export async function copySelectedMaterial(app: App): Promise<void> {
  const id = painter.material;
  const def = id ? materialDefs.get(id) : undefined;
  if (!def) {
    app.ui.toast('Choose a material for the Material Painter first.');
    return;
  }
  const out = await editAndSave(app, draftFrom(def));
  if (out && materialDefs.get(out)) setActiveMaterial(app, out);
}

/** Use Default Material: the painter removes painted materials (again: back to the last material). */
export function toggleUseDefault(app: App): void {
  if (painter.material === null) setActiveMaterial(app, painter.recent[0] ?? 'paint-white');
  else setActiveMaterial(app, null);
  if (app.tool !== 'paint') startPainting(app);
}

export function registerMaterialCommands(): void {
  registerCommand({
    id: 'materials.library',
    label: 'Materials Library',
    menu: '3D/Materials',
    order: 20,
    separator: true,
    run: (app) => app.ui.showPanel('materials'),
  });
  registerCommand({
    id: 'materials.planMaterials',
    label: 'Plan Materials…',
    menu: '3D/Materials',
    order: 21,
    run: async (app) => (await planMaterialsModule()).planMaterialsDialog(app),
  });
  registerCommand({
    id: 'materials.new',
    label: 'Define New Material…',
    menu: '3D/Materials',
    order: 22,
    run: async (app) => {
      const id = await editAndSave(app, blankDraft());
      if (id && materialDefs.get(id)) setActiveMaterial(app, id);
    },
  });
  registerCommand({
    id: 'materials.edit',
    label: 'Adjust Material Definition…',
    menu: '3D/Materials',
    order: 23,
    run: (app) => app.setTool('paint-adjust'),
  });
  registerCommand({
    id: 'materials.import',
    label: 'Import Texture as Material…',
    menu: '3D/Materials',
    order: 24,
    run: async (app) => {
      const id = await (await defineModule()).importTexture(app);
      if (id) setActiveMaterial(app, id);
    },
  });
  SCOPES.forEach((s, i) => {
    registerCommand({
      id: `materials.scope.${s.id}`,
      label: `${s.label} Mode`,
      menu: '3D/Materials/Painter Scope',
      order: 30 + i,
      checked: (app) => activeScope(app) === s.id,
      run: (app) => {
        setScope(app, s.id);
        if (!materialTool(app)) startPainting(app);
      },
    });
  });
  registerCommand({
    id: 'materials.match',
    label: 'Only Replace the Clicked Material',
    menu: '3D/Materials/Painter Scope',
    order: 40,
    separator: true,
    checked: () => painter.match,
    run: (app) => {
      painter.match = !painter.match;
      painterChanged(app);
    },
  });
  registerCommand({
    id: 'materials.blend',
    label: 'Blend Colors With Materials',
    menu: '3D/Material Painter',
    order: 41,
    checked: () => painter.blend,
    run: (app) => {
      painter.blend = !painter.blend;
      painterChanged(app);
      app.ui.toast(painter.blend ? 'Blend Colors With Materials is on: solid colours tint textured surfaces.' : 'Blend Colors With Materials is off.');
    },
  });
  registerCommand({
    id: 'materials.createPlanLibrary',
    label: 'Create Plan Materials Library',
    menu: '3D/Materials',
    order: 26,
    description: "Add every material used in this plan to a User Catalog folder named after the plan.",
    run: (app) => {
      const ids = [...materialsInPlan(app).keys()].filter((id) => !!materialDefs.get(id));
      if (!ids.length) {
        app.ui.toast('Nothing in this plan uses a material yet.');
        return;
      }
      createPlanMaterialsLibrary(app, ids, app.filePath?.split(/[\\/]/).pop() ?? 'Untitled');
    },
  });
  registerCommand({ id: 'materials.replace', label: 'Replace Material in Plan…', menu: 'Tools', order: 70, separator: true, run: async (app) => (await planMaterialsModule()).replaceDialog(app, painter.material) });
  registerCommand({
    id: 'materials.purgeTextures',
    label: 'Remove Unused Textures…',
    menu: 'Tools',
    order: 71,
    run: async (app) => {
      const ids = unusedTextures(app.store.data);
      if (!ids.length) {
        app.ui.toast('Every imported texture is in use.');
        return;
      }
      const ok = await app.ui.confirm(
        `Remove ${ids.length} imported image${ids.length === 1 ? '' : 's'} that no material uses? This can't be undone, and materials restored later by Undo would lose their image.`,
        'Remove',
      );
      if (!ok) return;
      const drop = new Set(ids);
      app.store.mutateWithoutHistory((d) => (d.textures = d.textures.filter((t) => !drop.has(t.id))));
      app.ui.toast(`Removed ${ids.length} unused texture${ids.length === 1 ? '' : 's'}.`, 'success');
    },
  });
}

/**
 * The Material Painter's Edit Toolbar. Registered in init(), after core's
 * own painter entries, so the scoping modes also show for Adjust Material
 * Definition (Chief [M p.1109]).
 */
export function registerMaterialEditTools(): void {
  SCOPES.forEach((s, i) => {
    const id = `materials.scope.${s.id}`;
    registerEditTool({
      id,
      label: `${s.label} Mode`,
      icon: id,
      order: 400 + i,
      noSelection: true,
      description: s.title,
      appliesTo: (app) => materialTool(app) && !!commands.get(id),
      checked: (app) => activeScope(app) === s.id,
      run: (app) => app.runCommand(id),
    });
  });
  const painting = (app: App): boolean => app.tool === 'paint';
  registerEditTool({
    id: 'materials.copySelected',
    label: 'Copy Selected Material',
    icon: COPY_ICON,
    order: 406,
    noSelection: true,
    separator: true,
    description: 'Copy the material being painted, adjust the copy in Define Material and paint with it.',
    appliesTo: painting,
    enabled: () => !!painter.material,
    run: (app) => copySelectedMaterial(app),
  });
  registerEditTool({
    id: 'materials.useDefault',
    label: 'Use Default Material',
    icon: DEFAULT_ICON,
    order: 407,
    noSelection: true,
    description: 'Paint surfaces back to their default material (removes painted materials).',
    appliesTo: painting,
    checked: () => painter.material === null,
    run: (app) => toggleUseDefault(app),
  });
  registerEditTool({
    id: 'materials.blend',
    label: 'Blend Colors With Materials',
    icon: BLEND_ICON,
    order: 408,
    noSelection: true,
    description: 'Painting a solid colour onto a textured surface blends the colour into the texture (a new plan material).',
    appliesTo: painting,
    checked: () => painter.blend,
    run: (app) => app.runCommand('materials.blend'),
  });
}

