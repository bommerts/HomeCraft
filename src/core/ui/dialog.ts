// Modal dialogs, confirm/prompt and toasts.

import type { DialogOptions } from '../app';
import { renderSections } from './fields';

let openCount = 0;

/** True while a modal dialog is open (global shortcuts are suspended). */
export function isDialogOpen(): boolean {
  return openCount > 0;
}

export function showDialog(opts: DialogOptions): Promise<string | null> {
  return new Promise((resolve) => {
    const backdrop = document.createElement('div');
    backdrop.className = 'modal-backdrop';
    const box = document.createElement('div');
    box.className = 'modal';
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-modal', 'true');
    if (opts.width) box.style.width = opts.width;
    const title = document.createElement('h2');
    title.textContent = opts.title;
    const body = document.createElement('div');
    body.className = 'modal-body';
    if (typeof opts.body === 'string') {
      for (const para of opts.body.split('\n\n')) {
        const p = document.createElement('p');
        p.textContent = para;
        body.append(p);
      }
    } else if (opts.body) {
      opts.body(body);
    }
    if (opts.sections?.length) renderSections(body, opts.sections);
    const buttons = document.createElement('div');
    buttons.className = 'modal-buttons';
    const list = opts.buttons ?? [{ id: 'ok', label: 'OK', primary: true }];
    let done = false;
    const close = (result: string | null): void => {
      if (done) return;
      done = true;
      openCount -= 1;
      // Let a focused field commit before the dialog goes away.
      (document.activeElement as HTMLElement | null)?.blur?.();
      backdrop.remove();
      window.removeEventListener('keydown', onKey, true);
      resolve(result);
    };
    for (const b of list) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.textContent = b.label;
      btn.className = [b.primary ? 'primary' : '', b.danger ? 'danger' : ''].join(' ').trim();
      btn.addEventListener('click', () => close(b.id));
      buttons.append(btn);
    }
    const onKey = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        close(null);
      } else if (e.key === 'Enter') {
        const t = e.target as HTMLElement | null;
        if (t && (t.tagName === 'TEXTAREA' || t.tagName === 'BUTTON' || t.tagName === 'SELECT')) return;
        if (t && t.tagName === 'INPUT' && box.contains(t)) {
          // The field commits on Enter; run the primary button afterwards.
          setTimeout(() => {
            const primary = list.find((b) => b.primary);
            if (primary) close(primary.id);
          }, 0);
          return;
        }
        const primary = list.find((b) => b.primary);
        if (primary) {
          e.preventDefault();
          close(primary.id);
        }
      }
    };
    window.addEventListener('keydown', onKey, true);
    backdrop.addEventListener('pointerdown', (e) => {
      if (e.target === backdrop) close(null);
    });
    box.append(title, body, buttons);
    backdrop.append(box);
    document.body.append(backdrop);
    openCount += 1;
    const first = box.querySelector<HTMLElement>('input, select, textarea') ?? box.querySelector<HTMLElement>('button.primary');
    first?.focus();
    if (first instanceof HTMLInputElement) first.select();
  });
}

export async function confirmDialog(message: string, okLabel = 'OK'): Promise<boolean> {
  const r = await showDialog({
    title: 'Please confirm',
    body: message,
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: okLabel, primary: true },
    ],
  });
  return r === 'ok';
}

export async function promptDialog(message: string, value = ''): Promise<string | null> {
  let text = value;
  const r = await showDialog({
    title: message,
    body: (el) => {
      const input = document.createElement('input');
      input.className = 'fld-input wide';
      input.value = value;
      input.addEventListener('input', () => (text = input.value));
      input.addEventListener('keydown', (e) => {
        e.stopPropagation();
        if (e.key === 'Enter') {
          text = input.value;
        }
      });
      el.append(input);
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  return r === 'ok' ? text : null;
}

let toastHost: HTMLElement | null = null;

export function toast(message: string, kind: 'info' | 'error' | 'success' = 'info'): void {
  if (!toastHost) {
    toastHost = document.createElement('div');
    toastHost.className = 'toasts';
    document.body.append(toastHost);
  }
  const t = document.createElement('div');
  t.className = `toast toast-${kind}`;
  t.textContent = message;
  toastHost.append(t);
  setTimeout(() => t.classList.add('leaving'), kind === 'error' ? 5000 : 2600);
  setTimeout(() => t.remove(), kind === 'error' ? 5400 : 3000);
}
