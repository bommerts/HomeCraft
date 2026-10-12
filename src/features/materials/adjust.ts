// Adjust Material Definition [M p.1109]: a tool for the 3D views (and the
// plan) that edits the material of the surface you click in the Define
// Material dialog. The Edit Toolbar's scoping modes say how widely the
// change applies (Plan Mode by default). When the material is also used
// outside that scope, Chief asks first: Create a Copy of the Material (the
// copy replaces the original only within the scope) or Edit the Source
// Material (plan-wide). Editing a library material makes the plan's own
// definition of it: the library itself never changes.

import type { App } from '../../core/app';
import type { PlanData } from '../../core/model';
import { materialDefs, registerPick3D, registerTool } from '../../core/registry';
import { draftFrom, putCustom, uniqueName, type CustomMaterial } from './custom';
import { defineMaterialDialog } from './define';
import { ADJUST_CURSOR, ADJUST_ICON, hitInfo, materialName, planTarget, refreshHover3D, scopeLabel, surfaceIndex, targetSurfaces } from './painter';
import { applyPaint, currentMaterial, type PaintTarget, type Scope, type SurfaceIndex } from './painter-core';
import { painter } from './state';

/** Every surface showing a material, anywhere in the plan. */
export function surfacesWith(index: SurfaceIndex, plan: PlanData, material: string): string[] {
  const out: string[] = [];
  for (const [k, info] of index) if (info.material === material) out.push(k);
  for (const [k, m] of Object.entries(plan.materials)) if (m === material && !index.has(k)) out.push(k);
  return out;
}

/** Ask whether to copy the material or edit the source [M p.1109 step 5]. Resolves the copy's name, '' to edit the source, or null. */
async function askCopy(app: App, name: string, outside: number, scope: Scope): Promise<string | null> {
  let mode = 'copy' as 'copy' | 'source';
  let copyName = uniqueName(`${name} 2`);
  const r = await app.ui.dialog({
    title: 'Create Copy of Material',
    width: '460px',
    body: (el) => {
      const p = document.createElement('p');
      p.textContent = `"${name}" is also used on ${outside} surface${outside === 1 ? '' : 's'} outside this ${scopeLabel(scope).replace(' Mode', '').toLowerCase()}.`;
      const form = document.createElement('div');
      form.className = 'mat-copyask';
      const radio = (value: 'copy' | 'source', label: string): HTMLLabelElement => {
        const l = document.createElement('label');
        const i = document.createElement('input');
        i.type = 'radio';
        i.name = 'mat-copy-mode';
        i.checked = mode === value;
        i.addEventListener('change', () => {
          mode = value;
          input.disabled = value !== 'copy';
        });
        l.append(i, document.createTextNode(` ${label}`));
        return l;
      };
      const input = document.createElement('input');
      input.className = 'fld-input';
      input.value = copyName;
      input.setAttribute('aria-label', 'Copy Name');
      input.addEventListener('input', () => (copyName = input.value));
      input.addEventListener('keydown', (e) => e.stopPropagation());
      const row = document.createElement('div');
      row.className = 'mat-copyask-name';
      const lab = document.createElement('span');
      lab.textContent = 'Copy Name';
      row.append(lab, input);
      form.append(radio('copy', 'Create a Copy of the Material'), row, radio('source', 'Edit the Source Material (changes it everywhere in the plan)'));
      el.append(p, form);
    },
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return null;
  return mode === 'source' ? '' : copyName.trim() || uniqueName(`${name} 2`);
}

/**
 * Adjust the material on a clicked surface: choose copy or source, edit it
 * in Define Material, and apply it within the active scope (one undo step).
 */
export async function adjustAt(app: App, target: PaintTarget): Promise<void> {
  const index = surfaceIndex(app);
  const plan = app.store.data;
  const mat = currentMaterial(index, plan, target.surface);
  const def = mat ? materialDefs.get(mat) : undefined;
  if (!mat || !def) {
    app.ui.toast("That surface's material can't be edited.");
    return;
  }
  const scope = painter.adjustScope;
  const inScope = scope === 'plan' ? surfacesWith(index, plan, mat) : targetSurfaces(app, target, scope);
  const all = surfacesWith(index, plan, mat);
  const scoped = new Set(inScope);
  const outside = all.filter((k) => !scoped.has(k)).length;
  let copyName = '';
  if (outside > 0 && scope !== 'plan') {
    const answer = await askCopy(app, def.name, outside, scope);
    if (answer === null) return;
    copyName = answer;
  }
  let draft: CustomMaterial;
  if (copyName) {
    draft = draftFrom(def);
    draft.name = copyName;
  } else draft = draftFrom(def, true);
  const n = copyName ? inScope.length : all.length;
  const note = copyName
    ? `A copy of ${def.name}: it replaces the original on ${n} surface${n === 1 ? '' : 's'} (${scopeLabel(scope)}).`
    : `Changes apply to ${def.name} everywhere in this plan (${all.length} surface${all.length === 1 ? '' : 's'}).`;
  const out = await defineMaterialDialog(app, draft, { note });
  if (!out) return;
  const store = app.store;
  store.beginTransaction();
  try {
    store.commit((d) => putCustom(d, out));
    if (copyName) applyPaint(store, inScope, out.id);
  } finally {
    store.commitTransaction();
  }
  app.ui.toast(copyName ? `Applied ${out.name} to ${n} surface${n === 1 ? '' : 's'}.` : `Updated ${out.name} in this plan.`, 'success');
  refreshHover3D();
}

let hoverPlan: ReturnType<typeof planTarget> = null;

registerTool({
  id: 'paint-adjust',
  label: 'Adjust Material Definition',
  menu: '3D/Materials',
  order: 12,
  icon: ADJUST_ICON,
  cursor: ADJUST_CURSOR,
  views: ['plan', '3d'],
  description: 'Click a surface to edit its material in the Define Material dialog; the scoping mode sets how widely the change applies.',
  hint: () => `Adjust Material Definition (${scopeLabel(painter.adjustScope)}): click a surface to edit its material. Esc stops.`,
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const t = planTarget(app, e.p);
    if (!t) {
      app.ui.toast('Click a room, a wall face or an object to edit its material.');
      return;
    }
    void adjustAt(app, t);
  },
  pointerMove(app, e) {
    hoverPlan = planTarget(app, e.p);
    app.editor.requestDraw();
  },
  deactivate() {
    hoverPlan = null;
  },
  overlay(app, d) {
    if (!hoverPlan) return;
    const cur = currentMaterial(surfaceIndex(app, false), app.store.data, hoverPlan.surface);
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    d.text({ x: app.editor.mouse.x + 16 * px, y: app.editor.mouse.y + 18 * px }, `${hoverPlan.label}: ${materialName(cur)}  (edit)`, {
      px: 11,
      align: 'left',
      baseline: 'top',
      color: '#2a2925',
      bg: 'rgba(255,255,255,0.94)',
    });
  },
});

registerPick3D({
  id: 'materials.adjust',
  pick(app, hit) {
    if (app.tool !== 'paint-adjust') return false;
    const info = hitInfo(app, hit);
    if (!info.surface) {
      app.ui.toast("That surface's material can't be edited.");
      return true;
    }
    void adjustAt(app, { surface: info.surface, levelId: info.levelId, at: info.at });
    return true;
  },
});
