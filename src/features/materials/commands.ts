// Menu commands (3D > Materials, Tools) and their dialogs: Plan Materials
// (what the plan uses, with replace), Replace Material, New / Edit / Import,
// painter scope, and removing unused imported textures.

import type { App } from '../../core/app';
import { materialDefs, registerCommand } from '../../core/registry';
import { blankDraft, draftFrom, editMaterialDialog, importTexture, unusedTextures } from './custom';
import { materialsInPlan, startPainting } from './panel';
import { materialName, surfaceIndex } from './painter';
import { applyPaint, SCOPES } from './painter-core';
import { painter, painterChanged, setActiveMaterial, setScope } from './state';
import { swatchURL } from './thumbs';

/** Replace a material everywhere in the plan (one undo step). Returns how many surfaces changed. */
export function replaceMaterial(app: App, from: string, to: string | null): number {
  const idx = surfaceIndex(app);
  const keys = [...idx].filter(([, info]) => info.material === from).map(([k]) => k);
  for (const [k, m] of Object.entries(app.store.data.materials)) if (m === from && !idx.has(k)) keys.push(k);
  return applyPaint(app.store, keys, to);
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

async function replaceDialog(app: App, from: string | null): Promise<void> {
  let find = from;
  let to: string | null = painter.material;
  const r = await app.ui.dialog({
    title: 'Replace Material',
    body: 'Every surface in the plan showing the first material is repainted with the second (one undo step).',
    sections: [
      {
        title: 'Materials',
        fields: [
          { kind: 'material', label: 'Find', value: find, set: (v) => (find = v) },
          { kind: 'material', label: 'Replace with', value: to, set: (v) => (to = v) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Replace', primary: true },
    ],
  });
  if (r !== 'ok' || !find) return;
  if (find === to) return;
  const n = replaceMaterial(app, find, to);
  app.ui.toast(n ? `Replaced ${materialName(find)} on ${n} surface${n === 1 ? '' : 's'}.` : `${materialName(find)} isn't used in this plan.`, n ? 'success' : 'info');
}

async function planMaterialsDialog(app: App): Promise<void> {
  const table = el('div', 'mat-plan-list');
  const fill = (): void => {
    table.replaceChildren();
    const rows = [...materialsInPlan(app)].sort((a, b) => b[1] - a[1] || materialName(a[0]).localeCompare(materialName(b[0])));
    if (!rows.length) table.append(el('p', 'muted', 'Nothing in this plan uses a material yet.'));
    for (const [id, count] of rows) {
      const def = materialDefs.get(id);
      const row = el('div', 'mat-plan-row' + (id === painter.material ? ' active' : ''));
      const img = el('img');
      img.width = 30;
      img.height = 30;
      img.alt = '';
      img.style.background = def?.color ?? '#ccc';
      if (def) {
        const url = swatchURL(def, 30, (u) => (img.src = u), true);
        if (url) img.src = url;
      }
      const name = el('div', 'mat-plan-name');
      name.append(el('div', '', materialName(id)), el('div', 'muted', def ? def.category.replace(/\//g, ' › ') : 'Unknown material'));
      const use = el('button', 'mat-btn', 'Paint with');
      use.type = 'button';
      use.title = 'Load this material into the painter';
      use.addEventListener('click', () => {
        setActiveMaterial(app, id);
        fill();
      });
      const rep = el('button', 'mat-btn', 'Replace…');
      rep.type = 'button';
      rep.addEventListener('click', async () => {
        await replaceDialog(app, id);
        fill();
      });
      row.append(img, name, el('span', 'mat-plan-count', `${count} surface${count === 1 ? '' : 's'}`), use, rep);
      table.append(row);
    }
  };
  fill();
  await app.ui.dialog({
    title: 'Plan Materials',
    width: '620px',
    body: (b) => {
      b.append(el('p', 'muted', 'Materials shown by the model, by number of surfaces.'), table);
    },
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

async function editActive(app: App): Promise<void> {
  const id = painter.material;
  const def = id ? materialDefs.get(id) : undefined;
  if (!def) {
    app.ui.toast('Pick a material in the Materials panel first.');
    return;
  }
  const cm = app.store.data.customMaterials?.find((m) => m.id === def.id);
  const out = await editMaterialDialog(app, cm ? JSON.parse(JSON.stringify(cm)) : draftFrom(def), !!cm);
  if (out && materialDefs.get(out)) setActiveMaterial(app, out);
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
  registerCommand({ id: 'materials.planMaterials', label: 'Plan Materials…', menu: '3D/Materials', order: 21, run: (app) => planMaterialsDialog(app) });
  registerCommand({
    id: 'materials.new',
    label: 'New Material…',
    menu: '3D/Materials',
    order: 22,
    run: async (app) => {
      const id = await editMaterialDialog(app, blankDraft(), false);
      if (id && materialDefs.get(id)) setActiveMaterial(app, id);
    },
  });
  registerCommand({
    id: 'materials.edit',
    label: 'Copy / Edit Active Material…',
    menu: '3D/Materials',
    order: 23,
    run: (app) => editActive(app),
  });
  registerCommand({
    id: 'materials.import',
    label: 'Import Texture…',
    menu: '3D/Materials',
    order: 24,
    run: async (app) => {
      const id = await importTexture(app);
      if (id) {
        setActiveMaterial(app, id);
        app.ui.showPanel('materials');
      }
    },
  });
  SCOPES.forEach((s, i) => {
    registerCommand({
      id: `materials.scope.${s.id}`,
      label: s.label,
      menu: '3D/Materials/Painter Scope',
      order: 30 + i,
      checked: () => painter.scope === s.id,
      run: (app) => {
        setScope(app, s.id);
        startPainting(app);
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
  registerCommand({ id: 'materials.replace', label: 'Replace Material in Plan…', menu: 'Tools', order: 70, separator: true, run: (app) => replaceDialog(app, painter.material) });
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
