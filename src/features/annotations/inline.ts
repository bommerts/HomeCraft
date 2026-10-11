// In-place editors over the plan canvas: a text editor for text notes,
// callouts and labels (Enter commits, Shift+Enter starts a new line, Esc
// cancels, clicking elsewhere commits) and a small value box for typing a
// dimension (Enter applies, Esc cancels).

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import './annotations.css';

const FONT = 'system-ui, "Segoe UI", sans-serif';

let measureCtx: CanvasRenderingContext2D | null = null;
function measure(text: string, font: string): number {
  measureCtx ??= document.createElement('canvas').getContext('2d');
  if (!measureCtx) return text.length * 8;
  measureCtx.font = font;
  return measureCtx.measureText(text).width;
}

function host(app: App): HTMLElement | null {
  return app.editor.canvas.parentElement;
}

export interface TextEditOptions {
  at: Vec2;
  /** Character height in plan inches. */
  size: number;
  text: string;
  align?: 'left' | 'center' | 'right';
  /** Where `at` sits vertically on the text: its top (text notes) or middle (callouts, labels). */
  baseline?: 'top' | 'middle';
  angle?: number;
  bold?: boolean;
  italic?: boolean;
  color?: string;
  placeholder?: string;
  commit(text: string): void;
  cancel?(): void;
}

let active: { close(commit: boolean): void } | null = null;

/** Close any open inline editor (committing it). */
export function closeInlineEditors(commit = true): void {
  active?.close(commit);
}

/**
 * Focus an editor once the current pointer event is over: the canvas takes
 * focus as the default action of the press that opened it. The blur handler
 * (click elsewhere) is armed only after that.
 */
function focusSoon(el: HTMLInputElement | HTMLTextAreaElement, isDone: () => boolean, onBlur: () => void): void {
  setTimeout(() => {
    if (isDone()) return;
    el.focus({ preventScroll: true });
    el.select();
    el.addEventListener('blur', onBlur);
  }, 0);
}

/** Edit text in place over the plan. */
export function openTextEditor(app: App, opts: TextEditOptions): void {
  closeInlineEditors(true);
  const parent = host(app);
  if (!parent) return;
  const ta = document.createElement('textarea');
  ta.className = 'anno-inline-text';
  ta.value = opts.text;
  ta.spellcheck = false;
  ta.placeholder = opts.placeholder ?? 'Type text…';
  ta.setAttribute('aria-label', 'Text');
  const align = opts.align ?? 'left';
  ta.style.textAlign = align;
  if (opts.color) ta.style.color = opts.color;
  let raf = 0;
  const layout = (): void => {
    const z = app.editor.zoom;
    const px = Math.max(11, opts.size * z);
    const font = `${opts.italic ? 'italic ' : ''}${opts.bold ? '600 ' : ''}${px}px ${FONT}`;
    ta.style.font = font;
    ta.style.lineHeight = '1.2';
    const lines = (ta.value || ta.placeholder).split('\n');
    const w = Math.max(...lines.map((l) => measure(l || ' ', font))) + px * 0.8 + 6;
    const h = lines.length * px * 1.2 + 4;
    ta.style.width = `${Math.ceil(w)}px`;
    ta.style.height = `${Math.ceil(h)}px`;
    const s = app.editor.planToScreen(opts.at);
    const ox = align === 'left' ? 0 : align === 'right' ? w : w / 2;
    const oy = opts.baseline === 'middle' ? h / 2 : 0;
    ta.style.left = `${s.x - ox}px`;
    ta.style.top = `${s.y - oy}px`;
    ta.style.transformOrigin = `${ox}px ${oy}px`;
    ta.style.transform = opts.angle ? `rotate(${opts.angle}rad)` : '';
  };
  const tick = (): void => {
    layout();
    raf = requestAnimationFrame(tick);
  };
  let done = false;
  const close = (commit: boolean): void => {
    if (done) return;
    done = true;
    cancelAnimationFrame(raf);
    active = null;
    const text = ta.value.replace(/\s+$/, '');
    ta.remove();
    app.editor.canvas.focus({ preventScroll: true });
    if (commit) opts.commit(text);
    else opts.cancel?.();
    app.editor.requestDraw();
  };
  ta.addEventListener('input', layout);
  ta.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      close(true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close(false);
    }
  });
  ta.addEventListener('pointerdown', (e) => e.stopPropagation());
  parent.append(ta);
  active = { close };
  layout();
  raf = requestAnimationFrame(tick);
  focusSoon(ta, () => done, () => close(true));
}

export interface ValueEditOptions {
  /** Plan point the box is centred on. */
  at: Vec2;
  value: string;
  title?: string;
  /** Return false to reject the text (the box flashes and stays open). */
  commit(text: string): boolean;
}

/** A small inline box for typing a value (a dimension, an angle) at a point of the plan. */
export function openValueEditor(app: App, opts: ValueEditOptions): void {
  closeInlineEditors(true);
  const parent = host(app);
  if (!parent) return;
  const input = document.createElement('input');
  input.type = 'text';
  input.className = 'anno-inline-value';
  input.value = opts.value;
  input.spellcheck = false;
  input.title = opts.title ?? 'Type a value and press Enter (Esc cancels)';
  input.setAttribute('aria-label', opts.title ?? 'Value');
  const place = (): void => {
    const s = app.editor.planToScreen(opts.at);
    input.style.left = `${s.x}px`;
    input.style.top = `${s.y}px`;
  };
  let raf = 0;
  const tick = (): void => {
    place();
    raf = requestAnimationFrame(tick);
  };
  let done = false;
  const close = (commit: boolean): void => {
    if (done) return;
    if (commit && input.value.trim() !== opts.value.trim() && !opts.commit(input.value)) {
      input.classList.add('invalid');
      setTimeout(() => input.classList.remove('invalid'), 700);
      return;
    }
    done = true;
    cancelAnimationFrame(raf);
    active = null;
    input.remove();
    app.editor.canvas.focus({ preventScroll: true });
    app.editor.requestDraw();
  };
  input.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      close(true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close(false);
    }
  });
  input.addEventListener('pointerdown', (e) => e.stopPropagation());
  const onBlur = (): void => {
    // Clicking away applies a changed value, or just closes.
    if (done) return;
    const ok = input.value.trim() === opts.value.trim() || opts.commit(input.value);
    done = true;
    cancelAnimationFrame(raf);
    active = null;
    input.remove();
    if (!ok) app.ui.toast("That value couldn't be applied.", 'error');
    app.editor.requestDraw();
  };
  parent.append(input);
  active = { close };
  place();
  raf = requestAnimationFrame(tick);
  focusSoon(input, () => done, onBlur);
}
