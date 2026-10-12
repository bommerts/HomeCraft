// Small helpers for the feature's dialogs: a dialog whose body re-renders
// when options change (keeping scroll positions), and DOM shortcuts.

import type { App, DialogButton } from '../../core/app';
import type { PropSection } from '../../core/registry';
import { renderSections } from '../../core/ui/fields';

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

export interface FormDialogOptions {
  title: string;
  width?: string;
  /** Fill `host`; call `refresh()` after a change that alters the form. */
  build(host: HTMLElement, refresh: () => void): void;
  buttons: DialogButton[];
}

/** A modal dialog whose content is rebuilt by `refresh()`. */
export function formDialog(app: App, opts: FormDialogOptions): Promise<string | null> {
  return app.ui.dialog({
    title: opts.title,
    width: opts.width,
    body: (body) => {
      const host = el('div', 'cadx-form');
      body.append(host);
      let pending = false;
      const refresh = (): void => {
        if (pending) return;
        pending = true;
        // After the field that triggered it has committed.
        setTimeout(() => {
          pending = false;
          if (!host.isConnected) return;
          const scrolls = [...host.querySelectorAll<HTMLElement>('.cadx-scroll')].map((e) => e.scrollTop);
          const bodyScroll = body.scrollTop;
          const open = [...host.querySelectorAll<HTMLDetailsElement>('details')].map((d) => d.open);
          host.replaceChildren();
          opts.build(host, refresh);
          host.querySelectorAll<HTMLElement>('.cadx-scroll').forEach((e, i) => (e.scrollTop = scrolls[i] ?? 0));
          host.querySelectorAll<HTMLDetailsElement>('details').forEach((d, i) => {
            if (open[i] !== undefined) d.open = open[i];
          });
          body.scrollTop = bodyScroll;
        }, 0);
      };
      opts.build(host, refresh);
    },
    buttons: opts.buttons,
  });
}

export function sections(host: HTMLElement, list: PropSection[]): void {
  renderSections(host, list);
}

/** A short status line in a dialog. */
export function note(text: string, kind: 'muted' | 'warn' | 'ok' = 'muted'): HTMLElement {
  return el('p', `cadx-note cadx-${kind}`, text);
}

/**
 * The plan's base file name (without extension) for exports: the plan file's
 * name, or "My House" for an untitled plan (as File > Save As and the other
 * exports name it).
 */
export function planBaseName(app: App): string {
  const path = app.filePath;
  const fromPath = path ? path.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, '') : '';
  const title = typeof document !== 'undefined' ? document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim() : '';
  const name = fromPath || (title && title !== 'Untitled' && title !== 'Open 3D House Designer' ? title : '') || 'My House';
  return name.replace(/[\\/:*?"<>|]+/g, ' ').replace(/\s+/g, ' ').trim() || 'My House';
}

/** Show a toast while an async job runs (lets the toast paint first). */
export async function busy<T>(app: App, message: string, job: () => Promise<T> | T): Promise<T> {
  app.ui.toast(message);
  await new Promise((r) => setTimeout(r, 30));
  return job();
}
