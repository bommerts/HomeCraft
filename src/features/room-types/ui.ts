// Small UI helpers shared by the room-types and moldings features.

import type { App } from '../../core/app';
import { ensureRoomTag, type PlanData, type RoomTag } from '../../core/model';
import type { Field } from '../../core/registry';

/**
 * A field group that re-renders itself after each change (dialogs such as
 * Default Settings render their fields once; this keeps dependent fields,
 * e.g. a height that follows a profile, current).
 */
export function liveFields(app: App, fields: (refresh: () => void) => Field[]): Field {
  return {
    kind: 'custom',
    render(el) {
      el.classList.add('rt-fields');
      const draw = (): void => {
        if (!el.isConnected && el.childElementCount) return;
        el.replaceChildren();
        app.ui.renderFields(el, fields(refresh));
      };
      // After the change that triggered it has committed.
      const refresh = (): void => void setTimeout(draw, 0);
      draw();
    },
  };
}

/** Copy text to the clipboard (with a fallback for older webviews), then toast. */
export async function copyText(app: App, text: string, what = 'Table'): Promise<void> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      app.ui.toast(`${what} copied — paste it into a spreadsheet or document.`, 'success');
      return;
    }
  } catch {
    // fall through to the textarea copy
  }
  const ta = document.createElement('textarea');
  ta.value = text;
  ta.style.position = 'fixed';
  ta.style.opacity = '0';
  document.body.append(ta);
  ta.select();
  let ok = false;
  try {
    ok = document.execCommand('copy');
  } catch {
    ok = false;
  }
  ta.remove();
  app.ui.toast(ok ? `${what} copied.` : 'Copying is not available here.', ok ? 'success' : 'error');
}

/** A table element from header labels and rows (cells marked numeric align right). */
export function table(headers: { label: string; num?: boolean }[], rows: { cells: (string | number)[]; className?: string }[]): HTMLTableElement {
  const t = document.createElement('table');
  t.className = 'rt-table';
  const head = document.createElement('tr');
  for (const h of headers) {
    const th = document.createElement('th');
    th.textContent = h.label;
    if (h.num) th.className = 'num';
    head.append(th);
  }
  t.append(head);
  for (const r of rows) {
    const tr = document.createElement('tr');
    if (r.className) tr.className = r.className;
    r.cells.forEach((c, i) => {
      const td = document.createElement('td');
      td.textContent = String(c);
      if (headers[i]?.num) td.className = 'num';
      tr.append(td);
    });
    t.append(tr);
  }
  return t;
}

/** Tab-separated text of a table for the clipboard. */
export function tsv(headers: string[], rows: (string | number)[][]): string {
  return [headers, ...rows].map((r) => r.map((c) => String(c).replace(/\t|\n/g, ' ')).join('\t')).join('\n');
}

/**
 * Give an untagged room a tag before a dialog edits it, so the dialog (and
 * its 3D preview) keep one id for the room; returns the room's id. The tag
 * is empty (the room looks and behaves the same), so no undo step is added.
 */
export function tagRoomForEditing(app: App, roomId: string): string {
  if (!roomId.startsWith('auto:')) return roomId;
  const room = app.store.room(roomId);
  if (!room) return roomId;
  let id = roomId;
  app.store.mutateWithoutHistory((d) => {
    id = ensureRoomTag(d, room).id;
  });
  return id;
}

/**
 * Edit a room's tag (creating one for an untagged room) in one undoable
 * step, and keep the room selected under its tag id.
 */
export function editRoomTag(app: App, roomId: string, fn: (tag: RoomTag, d: PlanData) => void): void {
  const room = app.store.room(roomId);
  if (!room) return;
  let tagId: string | null = null;
  app.store.commit((d) => {
    const tag = ensureRoomTag(d, room);
    fn(tag, d);
    tagId = tag.id;
  });
  const wasSelected = app.selection.some((r) => r.type === 'room' && r.id === roomId);
  if (tagId && tagId !== roomId && wasSelected) app.select(app.selection.map((r) => (r.type === 'room' && r.id === roomId ? { type: 'room', id: tagId! } : r)));
}
