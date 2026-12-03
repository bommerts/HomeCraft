// Chief's "click, then the specification dialog opens" placement (Text,
// Callout, Marker, Note): the new object is added inside a transaction,
// its Specification dialog opens, and when the dialog closes the object is
// kept as ONE undo step, or removed again (Cancel, or nothing typed).

import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import type { PlanData } from '../../core/model';
import { isSpecDialogOpen, showSpecDialog } from '../../core/ui/spec-dialog';

let busy = false;

/** True while a placed object's specification dialog is open. */
export function placingWithSpec(): boolean {
  return busy;
}

/**
 * Add an object and open its specification dialog. `keep` decides, when the
 * dialog has closed, whether the object stays (e.g. it has text).
 */
export function placeWithSpec(app: App, ref: EntityRef, add: (d: PlanData) => void, keep: (d: PlanData) => boolean, onDone?: (kept: boolean) => void): void {
  if (busy || isSpecDialogOpen()) return;
  const store = app.store;
  if (store.previewing) app.editor.cancelPending();
  store.beginTransaction();
  try {
    store.commit(add);
  } catch (err) {
    store.rollbackTransaction();
    throw err;
  }
  busy = true;
  const finish = (): void => {
    busy = false;
    let kept = false;
    try {
      kept = keep(store.data);
    } catch {
      kept = false;
    }
    if (kept) store.commitTransaction();
    else store.rollbackTransaction();
    app.editor.requestDraw();
    onDone?.(kept);
  };
  try {
    showSpecDialog(app, [ref]);
  } catch (err) {
    busy = false;
    store.rollbackTransaction();
    app.editor.requestDraw();
    onDone?.(false);
    throw err;
  }
  if (!isSpecDialogOpen()) {
    finish();
    return;
  }
  // Put the cursor in the first text box (Chief: type the text, then OK).
  setTimeout(() => {
    const ta = document.querySelector<HTMLTextAreaElement>('.spec-dialog textarea');
    if (ta) {
      ta.focus();
      ta.select();
    }
  }, 30);
  const timer = window.setInterval(() => {
    if (isSpecDialogOpen()) return;
    window.clearInterval(timer);
    finish();
  }, 50);
}
