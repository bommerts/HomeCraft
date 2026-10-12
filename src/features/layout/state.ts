// Access to the plan's layout data and the layout editor's session state
// (current sheet, selected item). Every layout edit goes through the store
// (one undo step per commit, previews for drags); edits made here are marked
// "layout only" so plan viewports keep their cached display lists and the 3D
// model is not rebuilt.

import type { App } from '../../core/app';
import type { PlanData } from '../../core/model';
import { emptyLayout, type LayoutData, type Sheet, type SheetItem } from './model';

let layoutOnly = 0;
/** Bumps whenever something other than layout data changes (geometry, layers, prefs...). */
let geometryRevision = 0;
/** Bumps whenever the model itself changes (not layout data, not preferences): linked views go out of date. */
let modelRevision = 0;
let tracking = false;

export function geometryRev(): number {
  return geometryRevision;
}

export function modelRev(): number {
  return modelRevision;
}

/** Start tracking plan changes (called once from init). */
export function trackChanges(app: App): void {
  if (tracking) return;
  tracking = true;
  app.store.onChange(() => {
    if (!layoutOnly) {
      geometryRevision += 1;
      modelRevision += 1;
    }
  });
  app.prefs.onChange(() => (geometryRevision += 1));
}

/** Mark the changes made inside fn as layout-only (no geometry change). */
function asLayoutOnly(app: App, fn: () => void): void {
  const before = app.store.revision;
  layoutOnly += 1;
  try {
    fn();
  } finally {
    layoutOnly -= 1;
  }
  // The 3D model is unaffected: keep the current build.
  if (!app.store.previewing) app.view3d.acceptRevision(before);
}

export function getLayout(app: App): LayoutData {
  return app.store.data.layout ?? emptyLayout();
}

/** One undoable layout edit (`label` names it in the Action History). */
export function editLayout(app: App, fn: (layout: LayoutData, d: PlanData) => void, label?: string): void {
  asLayoutOnly(app, () =>
    app.store.commit((d) => {
      d.layout ??= emptyLayout();
      fn(d.layout, d);
    }, label),
  );
}

let previewStartRevision = -1;

export function beginLayoutPreview(app: App): void {
  previewStartRevision = app.store.revision;
  app.store.beginPreview();
}

export function previewLayout(app: App, fn: (layout: LayoutData) => void): void {
  layoutOnly += 1;
  try {
    app.store.preview((d) => {
      d.layout ??= emptyLayout();
      fn(d.layout);
    });
  } finally {
    layoutOnly -= 1;
  }
}

export function endLayoutPreview(app: App, label?: string): void {
  layoutOnly += 1;
  try {
    app.store.endPreview(label);
  } finally {
    layoutOnly -= 1;
  }
  app.view3d.acceptRevision(previewStartRevision);
}

export function cancelLayoutPreview(app: App): void {
  layoutOnly += 1;
  try {
    app.store.cancelPreview();
  } finally {
    layoutOnly -= 1;
  }
  app.view3d.acceptRevision(previewStartRevision);
}

/** Store a picture (outside undo history). */
export function setLayoutImage(app: App, id: string, dataUrl: string): void {
  asLayoutOnly(app, () =>
    app.store.mutateWithoutHistory((d) => {
      d.layoutImages = { ...(d.layoutImages ?? {}), [id]: dataUrl };
    }),
  );
}

export function layoutImage(app: App, id: string | undefined): string | undefined {
  return id ? app.store.data.layoutImages?.[id] : undefined;
}

// ---------------------------------------------------------------------------
// Session state: current sheet and selected item (not saved, not undoable)

const listeners: (() => void)[] = [];
let currentSheetId: string | null = null;
let selectedItemId: string | null = null;

export function onLayoutState(fn: () => void): void {
  listeners.push(fn);
}

function emit(): void {
  for (const fn of listeners) fn();
}

/** Id of page 0, the page template whose items appear on every page [M p.1418]. */
export const MASTER_ID = '__master';

/** Page 0 as a sheet: its items are the layout's page template items (the same array). */
export function masterSheet(layout: LayoutData): Sheet {
  layout.master ??= [];
  return { id: MASTER_ID, number: '0', name: 'Page Template', paper: layout.defaults.paper, orientation: layout.defaults.orientation, items: layout.master };
}

/** A page by id, including page 0. */
export function sheetById(layout: LayoutData, id: string | null | undefined): Sheet | null {
  if (!id) return null;
  if (id === MASTER_ID) return masterSheet(layout);
  return layout.sheets.find((s) => s.id === id) ?? null;
}

export function currentSheet(app: App): Sheet | null {
  const layout = getLayout(app);
  if (currentSheetId === MASTER_ID) return masterSheet(layout);
  const sheets = layout.sheets;
  return sheets.find((s) => s.id === currentSheetId) ?? sheets[0] ?? null;
}

/** Is page 0 (the page template) the page being edited? */
export function editingMaster(): boolean {
  return currentSheetId === MASTER_ID;
}

export function sheetIndex(app: App, id: string | undefined): number {
  return getLayout(app).sheets.findIndex((s) => s.id === id);
}

export function setCurrentSheet(id: string | null): void {
  if (id === currentSheetId) return;
  currentSheetId = id;
  selectedItemId = null;
  emit();
}

export function selectedItem(app: App): SheetItem | null {
  const s = currentSheet(app);
  return (selectedItemId && s?.items.find((i) => i.id === selectedItemId)) || null;
}

export function selectItem(id: string | null): void {
  if (id === selectedItemId) return;
  selectedItemId = id;
  emit();
}

/** Find an item (and its sheet, page 0 included) by id inside an edit. */
export function findItem(layout: LayoutData, id: string): { sheet: Sheet; item: SheetItem; index: number } | null {
  for (const sheet of layout.sheets) {
    const index = sheet.items.findIndex((i) => i.id === id);
    if (index >= 0) return { sheet, item: sheet.items[index], index };
  }
  if (layout.master?.length) {
    const index = layout.master.findIndex((i) => i.id === id);
    if (index >= 0) return { sheet: masterSheet(layout), item: layout.master[index], index };
  }
  return null;
}

// ---------------------------------------------------------------------------
// Placing a view sent to layout: the layout view attaches it to the pointer
// (click to place). Without an open layout view it goes straight onto the page.

type Placer = (item: SheetItem, sheetId: string) => boolean;
let placer: Placer | null = null;

export function setPlacer(fn: Placer | null): void {
  placer = fn;
}

export function requestPlacement(app: App, item: SheetItem, sheetId: string): void {
  // The layout view mounts when its tab opens; give it a moment.
  setTimeout(() => {
    if (placer?.(item, sheetId)) return;
    editLayout(app, (l) => sheetById(l, sheetId)?.items.push(item));
    setCurrentSheet(sheetId);
    selectItem(item.id);
  }, 30);
}
