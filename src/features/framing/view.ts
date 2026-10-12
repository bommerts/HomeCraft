// Showing framing: the "Framing Plan" layer set (Build > Framing > Framing
// Plan View) and non-undoable layer changes that refresh the 2D and 3D views.

import type { App } from '../../core/app';
import type { PlanData } from '../../core/model';

export const FRAMING_LAYER_SET = 'framing-plan';

const OVERRIDES: Record<string, boolean> = { framing: true, 'framing-labels': true, 'framing-lines': true, rooms: false, 'room-labels': false, objects: false };

/** Add the Framing Plan layer set if the plan has none (and the framing lines layer to an older one). */
export function ensureFramingLayerSet(d: PlanData): void {
  const set = d.layerSets.find((s) => s.id === FRAMING_LAYER_SET);
  if (!set) d.layerSets.push({ id: FRAMING_LAYER_SET, name: 'Framing Plan', overrides: { ...OVERRIDES } });
  else if (!('framing-lines' in set.overrides)) set.overrides['framing-lines'] = true;
}

/** Was framing generated in the last 3D build? (It is skipped while the layer is hidden.) */
export const framing3d = { built: false };

/** Change layer visibility (not undoable) and refresh the 3D view and panels. */
export function mutateView(app: App, fn: (d: PlanData) => void): void {
  const before = app.store.revision;
  app.store.mutateWithoutHistory(fn);
  if (app.isLayerVisible3d('framing') && !framing3d.built) app.view3d.requestRebuild();
  app.view3d.acceptRevision(before);
  app.ui.refreshPanels();
}

let layerSetBefore: string | null = null;

/** Switch the plan to (or back from) the Framing Plan View layer set. */
export function setFramingPlan(app: App, on: boolean): void {
  const d0 = app.store.data;
  const active = d0.activeLayerSet === FRAMING_LAYER_SET;
  if (on === active) return;
  const back = layerSetBefore && d0.layerSets.some((s) => s.id === layerSetBefore) ? layerSetBefore : d0.layerSets.find((s) => s.id !== FRAMING_LAYER_SET)?.id;
  if (on) layerSetBefore = d0.activeLayerSet;
  mutateView(app, (d) => {
    if (!on) d.activeLayerSet = back ?? d.layerSets[0].id;
    else {
      ensureFramingLayerSet(d);
      d.activeLayerSet = FRAMING_LAYER_SET;
    }
  });
}

/** Make sure framing shows in the plan (drawing a framing member in a view that hides it switches to the Framing Plan View). */
export function revealFramingIn2D(app: App, layer = 'framing'): void {
  if (app.isLayerVisible(layer)) return;
  setFramingPlan(app, true);
  app.ui.toast('Showing the Framing Plan View so framing is visible.');
}
