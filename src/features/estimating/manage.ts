// Chief's Materials List Management dialog [M p.1384]: every Live Materials
// List and Report saved with the plan. Edit (or double-click) opens one,
// Copy saves a copy under a new name, Rename and Delete do what they say.
// Each change is one undo step.

import type { App } from '../../core/app';
import { dialogButton, openFrame } from '../../core/ui/dialog';
import { copySavedList, deleteSavedList, savedLists, uniqueListName, updateSavedList } from './estimate';
import type { SavedList } from './types';
import type { MaterialsListView } from './view';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function when(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) || d.getTime() === 0 ? '' : d.toLocaleString('en-US', { dateStyle: 'medium', timeStyle: 'short' });
}

/** Open the Materials List Management dialog. */
export function openManagement(app: App, view: MaterialsListView): void {
  let selectedId: string | undefined = view.listId ?? savedLists(app)[0]?.id;
  let closed = false;
  const frame = openFrame({
    title: 'Materials List Management',
    key: 'estimating-management',
    className: 'est-mgmt-dialog',
    width: 680,
    height: 400,
    resizable: true,
    onCancel: () => close(),
  });
  const body = frame.body;
  body.classList.add('est-mgmt');
  const listBox = h('div', 'est-mgmt-list');
  listBox.setAttribute('role', 'listbox');
  listBox.setAttribute('aria-label', 'Saved Materials Lists and Reports');
  listBox.tabIndex = 0;
  const side = h('div', 'est-mgmt-buttons');
  const edit = dialogButton('Edit', () => openSelected(), { title: 'Open the selected Materials List or Report' });
  const copy = dialogButton('Copy…', () => void copySelected(), { title: 'Save a copy under a new name' });
  const rename = dialogButton('Rename…', () => void renameSelected());
  const del = dialogButton('Delete', () => void deleteSelected(), { danger: true });
  side.append(edit, copy, rename, del);
  body.append(listBox, side);
  frame.footerRight.append(dialogButton('Close', () => close(), { primary: true }));

  function selected(): SavedList | undefined {
    return savedLists(app).find((l) => l.id === selectedId);
  }

  function render(): void {
    if (closed) return;
    const lists = savedLists(app);
    if (selectedId && !lists.some((l) => l.id === selectedId)) selectedId = lists[0]?.id;
    listBox.replaceChildren();
    if (!lists.length) {
      listBox.append(
        h('div', 'est-mgmt-empty', 'No saved Materials Lists or Reports in this plan. In a Materials List, use Save › Save Materials List or Generate a Report.'),
      );
    } else {
      const head = h('div', 'est-mgmt-row est-mgmt-head');
      head.append(h('span', 'm-name', 'Name'), h('span', 'm-type', 'Type'), h('span', 'm-scope', 'Calculated for'), h('span', 'm-date', 'Saved'));
      listBox.append(head);
      for (const l of lists) {
        const row = h('div', 'est-mgmt-row' + (l.id === selectedId ? ' active' : ''));
        row.setAttribute('role', 'option');
        row.setAttribute('aria-selected', String(l.id === selectedId));
        row.append(
          h('span', 'm-name', l.name),
          h('span', 'm-type', l.kind === 'report' ? 'Report' : 'Live Materials List'),
          h('span', 'm-scope', l.scopeLabel || '—'),
          h('span', 'm-date', when(l.created)),
        );
        row.title = l.name;
        row.addEventListener('click', () => {
          selectedId = l.id;
          render();
        });
        row.addEventListener('dblclick', () => {
          selectedId = l.id;
          openSelected();
        });
        listBox.append(row);
      }
    }
    const has = !!selected();
    for (const b of [edit, copy, rename, del]) b.disabled = !has;
  }

  function openSelected(): void {
    const l = selected();
    if (!l) return;
    close();
    view.openSaved(l.id);
  }

  async function copySelected(): Promise<void> {
    const l = selected();
    if (!l) return;
    const name = (await app.ui.prompt('Name of the copy', uniqueListName(app, `${l.name} copy`)))?.trim();
    if (!name) return;
    selectedId = copySavedList(app, l.id, name);
    render();
  }

  async function renameSelected(): Promise<void> {
    const l = selected();
    if (!l) return;
    const name = (await app.ui.prompt('Rename Materials List', l.name))?.trim();
    if (!name || name === l.name) return;
    updateSavedList(app, l.id, { name: uniqueListName(app, name, l.id) });
    render();
  }

  async function deleteSelected(): Promise<void> {
    const l = selected();
    if (!l) return;
    if (!(await app.ui.confirm(`Delete the ${l.kind === 'report' ? 'Report' : 'Materials List'} “${l.name}” from this plan? You can undo this.`, 'Delete'))) return;
    deleteSavedList(app, l.id);
    render();
    listBox.focus();
  }

  function close(): void {
    if (closed) return;
    closed = true;
    off();
    frame.close();
  }

  frame.onKey = (e) => {
    const lists = savedLists(app);
    const i = lists.findIndex((l) => l.id === selectedId);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const next = lists[Math.max(0, Math.min(lists.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
      if (next) {
        selectedId = next.id;
        render();
      }
      return true;
    }
    if (e.key === 'Enter' && (e.target === listBox || e.target === frame.box)) {
      openSelected();
      return true;
    }
    if (e.key === 'Delete' && (e.target === listBox || e.target === frame.box)) {
      void deleteSelected();
      return true;
    }
    return false;
  };
  const off = app.store.onChange(() => render());
  render();
  setTimeout(() => listBox.focus(), 0);
}
