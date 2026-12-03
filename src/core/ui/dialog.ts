// Modal dialogs, confirm/prompt and toasts, in Chief Architect's style: a
// grey Windows dialog with a title bar (Help "?" and Close "X"), movable by
// its title bar, OK / Cancel / Help at the bottom right [M p.20–24].
//
// `openFrame` is the shared frame used by the generic dialogs here and by
// the Specification, Default Settings and Preferences dialogs. Frames stack:
// only the top one reacts to keys, so a dialog opened from a dialog (e.g. a
// button in a specification panel) behaves.

import type { DialogOptions } from '../app';
import { getApp } from '../app';
import { renderSections } from './fields';
import './css/dialogs.css';

// ---------------------------------------------------------------------------
// Stack

const stack: object[] = [];

/** True while a modal dialog is open (global shortcuts are suspended). */
export function isDialogOpen(): boolean {
  return stack.length > 0;
}

const stackListeners: (() => void)[] = [];

/** Called whenever a modal dialog opens or closes (the native menu greys out while one is up). */
export function onDialogStackChange(fn: () => void): void {
  stackListeners.push(fn);
}

function stackChanged(): void {
  for (const fn of stackListeners) {
    try {
      fn();
    } catch (err) {
      console.error(err);
    }
  }
}

// ---------------------------------------------------------------------------
// Remembered sizes and positions (Preferences > Dialogs/Side Windows)

export type DialogMemory = 'always' | 'session' | 'never';
const SIZES_KEY = 'house-designer:dialog-sizes';
const sessionSizes = new Map<string, DialogPlacement>();

export interface DialogPlacement {
  w?: number;
  h?: number;
  x?: number;
  y?: number;
  /** Extra remembered values (column widths, last panel...). */
  extra?: Record<string, unknown>;
}

function memoryMode(): DialogMemory {
  try {
    const v = getApp().prefs.get('dialogMemory');
    return v === 'session' || v === 'never' ? v : 'always';
  } catch {
    return 'always';
  }
}

function readStored(): Record<string, DialogPlacement> {
  try {
    const raw = localStorage.getItem(SIZES_KEY);
    return raw ? (JSON.parse(raw) as Record<string, DialogPlacement>) : {};
  } catch {
    return {};
  }
}

/** The remembered placement of a dialog (per the Save Dialog Size/Position preference). */
export function loadPlacement(key: string): DialogPlacement {
  const mode = memoryMode();
  if (mode === 'never') return sessionSizes.get(key)?.extra ? { extra: sessionSizes.get(key)!.extra } : {};
  if (mode === 'session') return sessionSizes.get(key) ?? {};
  return readStored()[key] ?? sessionSizes.get(key) ?? {};
}

export function savePlacement(key: string, p: DialogPlacement): void {
  const merged = { ...loadPlacement(key), ...p, extra: { ...loadPlacement(key).extra, ...p.extra } };
  sessionSizes.set(key, merged);
  if (memoryMode() !== 'always') return;
  try {
    const all = readStored();
    all[key] = merged;
    localStorage.setItem(SIZES_KEY, JSON.stringify(all));
  } catch {
    // storage unavailable: per session only
  }
}

/** Preferences > Reset Options > Reset Dialog Sizes. */
export function resetDialogPlacements(): void {
  sessionSizes.clear();
  try {
    localStorage.removeItem(SIZES_KEY);
  } catch {
    // ignore
  }
}

// ---------------------------------------------------------------------------
// Frame

export interface FrameOptions {
  title: string;
  /** Extra class on the dialog box. */
  className?: string;
  /** Remember size and position under this key. */
  key?: string;
  /** Initial size in px (CSS width/height strings also work). */
  width?: number | string;
  height?: number | string;
  /** User-resizable (bottom-right grip). */
  resizable?: boolean;
  /** Esc, the X button. */
  onCancel(): void;
  /** The "?" button and F1. Omit to hide "?". */
  onHelp?(): void;
  /** Close when clicking outside (generic message boxes only). */
  closeOnBackdrop?: boolean;
}

export interface DialogFrame {
  backdrop: HTMLElement;
  box: HTMLElement;
  body: HTMLElement;
  /** Bottom row: left part (e.g. Number Style…) and right part (OK, Cancel, Help). */
  footer: HTMLElement;
  footerLeft: HTMLElement;
  footerRight: HTMLElement;
  setTitle(text: string): void;
  isTop(): boolean;
  /** Remove the frame (does not call onCancel). */
  close(): void;
  /** Called for keys while this frame is on top (before Esc/F1 handling); return true if handled. */
  onKey: ((e: KeyboardEvent) => boolean) | null;
}

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** A Windows-style push button. */
export function dialogButton(label: string, onClick: () => void, opts: { primary?: boolean; danger?: boolean; title?: string } = {}): HTMLButtonElement {
  const b = h('button', ['cdlg-btn', opts.primary ? 'primary' : '', opts.danger ? 'danger' : ''].filter(Boolean).join(' '), label);
  b.type = 'button';
  if (opts.title) b.title = opts.title;
  b.addEventListener('click', onClick);
  return b;
}

const px = (v: number | string | undefined): string | undefined => (v === undefined ? undefined : typeof v === 'number' ? `${v}px` : v);

export function openFrame(opts: FrameOptions): DialogFrame {
  const token = {};
  const backdrop = h('div', 'modal-backdrop cdlg-backdrop');
  const box = h('div', `modal cdlg${opts.className ? ` ${opts.className}` : ''}`);
  box.setAttribute('role', 'dialog');
  box.setAttribute('aria-modal', 'true');
  box.tabIndex = -1;
  const titlebar = h('div', 'cdlg-titlebar');
  const title = h('h2', 'cdlg-title', opts.title);
  const titleId = `cdlg-t-${Math.random().toString(36).slice(2, 9)}`;
  title.id = titleId;
  box.setAttribute('aria-labelledby', titleId);
  const tbButtons = h('div', 'cdlg-tb-buttons');
  if (opts.onHelp) {
    const help = h('button', 'cdlg-tb-btn cdlg-tb-help', '?');
    help.type = 'button';
    help.title = 'Help (F1)';
    help.setAttribute('aria-label', 'Help');
    help.addEventListener('click', () => opts.onHelp?.());
    tbButtons.append(help);
  }
  const x = h('button', 'cdlg-tb-btn cdlg-tb-close');
  x.type = 'button';
  x.title = 'Close';
  x.setAttribute('aria-label', 'Close');
  x.innerHTML = '<svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true"><path d="M1 1L9 9M9 1L1 9" stroke="currentColor" stroke-width="1.2"/></svg>';
  x.addEventListener('click', () => opts.onCancel());
  tbButtons.append(x);
  titlebar.append(title, tbButtons);
  const body = h('div', 'modal-body cdlg-body');
  const footer = h('div', 'modal-buttons cdlg-footer');
  const footerLeft = h('div', 'cdlg-footer-left');
  const footerRight = h('div', 'cdlg-footer-right');
  footer.append(footerLeft, footerRight);
  box.append(titlebar, body, footer);
  backdrop.append(box);

  const remembered = opts.key ? loadPlacement(opts.key) : {};
  const w = remembered.w ?? opts.width;
  const hgt = remembered.h ?? opts.height;
  if (w !== undefined) box.style.width = px(w)!;
  if (hgt !== undefined) box.style.height = px(hgt)!;
  if (opts.resizable) {
    box.classList.add('cdlg-resizable');
    const grip = h('div', 'cdlg-grip');
    grip.setAttribute('aria-hidden', 'true');
    box.append(grip);
    grip.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      pin();
      const r = box.getBoundingClientRect();
      const sx = e.clientX;
      const sy = e.clientY;
      grip.setPointerCapture(e.pointerId);
      const move = (ev: PointerEvent): void => {
        box.style.width = `${Math.max(320, Math.min(window.innerWidth - r.left - 4, r.width + ev.clientX - sx))}px`;
        box.style.height = `${Math.max(220, Math.min(window.innerHeight - r.top - 4, r.height + ev.clientY - sy))}px`;
      };
      const up = (): void => {
        grip.removeEventListener('pointermove', move);
        grip.removeEventListener('pointerup', up);
        grip.removeEventListener('pointercancel', up);
        remember();
      };
      grip.addEventListener('pointermove', move);
      grip.addEventListener('pointerup', up);
      grip.addEventListener('pointercancel', up);
    });
  }

  /** Switch from centred to absolutely positioned (first move/resize). */
  const pin = (): void => {
    if (box.classList.contains('cdlg-pinned')) return;
    const r = box.getBoundingClientRect();
    box.classList.add('cdlg-pinned');
    box.style.left = `${r.left}px`;
    box.style.top = `${r.top}px`;
    box.style.width = `${r.width}px`;
    box.style.height = `${r.height}px`;
  };
  const remember = (): void => {
    if (!opts.key) return;
    const r = box.getBoundingClientRect();
    savePlacement(opts.key, { w: Math.round(r.width), h: Math.round(r.height), x: Math.round(r.left), y: Math.round(r.top) });
  };
  if (remembered.x !== undefined && remembered.y !== undefined) {
    // Keep a remembered position on screen.
    requestAnimationFrame(() => {
      const r = box.getBoundingClientRect();
      const left = Math.max(0, Math.min(window.innerWidth - Math.min(r.width, 200), remembered.x!));
      const top = Math.max(0, Math.min(window.innerHeight - 40, remembered.y!));
      box.classList.add('cdlg-pinned');
      box.style.left = `${left}px`;
      box.style.top = `${top}px`;
      box.style.width = `${r.width}px`;
      box.style.height = `${r.height}px`;
    });
  }

  // Move by the title bar.
  titlebar.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest('button')) return;
    e.preventDefault();
    pin();
    const r = box.getBoundingClientRect();
    const dx = e.clientX - r.left;
    const dy = e.clientY - r.top;
    titlebar.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent): void => {
      box.style.left = `${Math.max(-r.width + 80, Math.min(window.innerWidth - 80, ev.clientX - dx))}px`;
      box.style.top = `${Math.max(0, Math.min(window.innerHeight - 30, ev.clientY - dy))}px`;
    };
    const up = (): void => {
      titlebar.removeEventListener('pointermove', move);
      titlebar.removeEventListener('pointerup', up);
      titlebar.removeEventListener('pointercancel', up);
      remember();
    };
    titlebar.addEventListener('pointermove', move);
    titlebar.addEventListener('pointerup', up);
    titlebar.addEventListener('pointercancel', up);
  });

  if (opts.closeOnBackdrop) {
    backdrop.addEventListener('pointerdown', (e) => {
      if (e.target === backdrop) opts.onCancel();
    });
  }

  let closed = false;
  const frame: DialogFrame = {
    backdrop,
    box,
    body,
    footer,
    footerLeft,
    footerRight,
    onKey: null,
    setTitle: (t) => (title.textContent = t),
    isTop: () => stack[stack.length - 1] === token,
    close: () => {
      if (closed) return;
      closed = true;
      // Let a focused field commit before the dialog goes away.
      const active = document.activeElement as HTMLElement | null;
      if (active && box.contains(active)) active.blur();
      const i = stack.indexOf(token);
      if (i >= 0) stack.splice(i, 1);
      window.removeEventListener('keydown', onKey, true);
      backdrop.remove();
      stackChanged();
    },
  };
  const onKey = (e: KeyboardEvent): void => {
    if (!frame.isTop()) return;
    if (frame.onKey?.(e)) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (e.key === 'Escape') {
      // An open drop-down popover (material picker) closes first.
      if (document.querySelector('.mat-popover')) return;
      e.preventDefault();
      e.stopPropagation();
      opts.onCancel();
    } else if (e.key === 'F1' && opts.onHelp) {
      e.preventDefault();
      e.stopPropagation();
      opts.onHelp();
    }
  };
  window.addEventListener('keydown', onKey, true);
  document.body.append(backdrop);
  stack.push(token);
  stackChanged();
  return frame;
}

// ---------------------------------------------------------------------------
// Generic dialogs (app.ui.dialog / confirm / prompt)

export function showDialog(opts: DialogOptions): Promise<string | null> {
  return new Promise((resolve) => {
    const list = opts.buttons ?? [{ id: 'ok', label: 'OK', primary: true }];
    let done = false;
    const close = (result: string | null): void => {
      if (done) return;
      done = true;
      frame.close();
      resolve(result);
    };
    const frame = openFrame({ title: opts.title, width: opts.width, onCancel: () => close(null), closeOnBackdrop: true });
    const { body, box } = frame;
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
    // Windows order: the default (affirmative) button first, then the others (Cancel last).
    const ordered = [...list.filter((b) => b.primary), ...list.filter((b) => !b.primary)];
    for (const b of ordered) {
      const btn = dialogButton(b.label, () => close(b.id), { primary: b.primary, danger: b.danger });
      frame.footerRight.append(btn);
    }
    frame.onKey = (e) => {
      if (e.key !== 'Enter') return false;
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === 'TEXTAREA' || t.tagName === 'BUTTON' || t.tagName === 'SELECT')) return false;
      const primary = list.find((b) => b.primary);
      if (t && t.tagName === 'INPUT' && box.contains(t)) {
        // The field commits on Enter; run the primary button afterwards.
        setTimeout(() => primary && close(primary.id), 0);
        return false;
      }
      if (!primary) return false;
      close(primary.id);
      return true;
    };
    const first = box.querySelector<HTMLElement>('.cdlg-body input, .cdlg-body select, .cdlg-body textarea') ?? box.querySelector<HTMLElement>('button.primary');
    first?.focus();
    if (first instanceof HTMLInputElement) first.select();
  });
}

export async function confirmDialog(message: string, okLabel = 'OK'): Promise<boolean> {
  const r = await showDialog({
    title: 'Please confirm',
    body: message,
    buttons: [
      { id: 'ok', label: okLabel, primary: true },
      { id: 'cancel', label: 'Cancel' },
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
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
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
