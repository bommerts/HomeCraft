// In-place editors over the plan canvas: a text editor for Rich Text (with
// Chief's Edit Bar: bold, italic, underline, text style, alignment, colour)
// and quick edits of text, callouts and labels (Enter commits, Shift+Enter
// starts a new line, Esc cancels, clicking elsewhere commits), and a small
// value box for typing a dimension (Enter applies, Esc cancels).
//
// The editors sit on the plan, so they use the plan's View Colors (the
// Plan/Detail Background and ink adapted to it), never the interface
// theme: text stays legible in the dark theme and on a dark plan.

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { planInk, viewColors, withAlpha } from '../../core/view-colors';
import './annotations.css';

const FONT = '"Segoe UI", system-ui, -apple-system, sans-serif';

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

/** Colours for an editor on the plan: the plan background and legible ink on it. */
export function planEditorColors(app: App, ink = '#22211e'): { bg: string; fg: string; border: string } {
  let bg = '#ffffff';
  let sel = '#0a64ff';
  try {
    const vc = viewColors(app.prefs);
    bg = vc.planBackground;
    sel = vc.selectionLine;
  } catch {
    /* defaults */
  }
  return { bg: withAlpha(bg, 0.96), fg: planInk(ink, bg), border: sel };
}

export interface TextFormat {
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  align?: 'left' | 'center' | 'right';
  /** Character height (plan inches). */
  size: number;
  color?: string;
  /** Text style id (the Edit Bar's style list). */
  style?: string;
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
  underline?: boolean;
  color?: string;
  placeholder?: string;
  /** Rich Text: wrap inside this width (plan inches) and show the Edit Bar. */
  width?: number;
  bar?: { styles: { id: string; name: string; size: number }[]; style?: string };
  commit(text: string, format: TextFormat): void;
  cancel?(): void;
}

let active: { close(commit: boolean): void } | null = null;

/** Close any open inline editor (committing it). */
export function closeInlineEditors(commit = true): void {
  active?.close(commit);
}

/** True while an inline editor is open. */
export function inlineEditorOpen(): boolean {
  return active !== null;
}

/**
 * Focus an editor once the current pointer event is over: the canvas takes
 * focus as the default action of the press that opened it. The blur handler
 * (click elsewhere) is armed only after that.
 */
function focusSoon(el: HTMLInputElement | HTMLTextAreaElement, isDone: () => boolean, onBlur: (e: FocusEvent) => void): void {
  const listener = (e: Event): void => onBlur(e as FocusEvent);
  setTimeout(() => {
    if (isDone()) return;
    el.focus({ preventScroll: true });
    el.select();
    el.addEventListener('blur', listener);
  }, 0);
}

function barButton(label: string, title: string, cls = ''): HTMLButtonElement {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = `anno-bar-btn ${cls}`.trim();
  b.textContent = label;
  b.title = title;
  b.setAttribute('aria-label', title);
  b.tabIndex = -1;
  return b;
}

/** Edit text in place over the plan. */
export function openTextEditor(app: App, opts: TextEditOptions): void {
  closeInlineEditors(true);
  const parent = host(app);
  if (!parent) return;
  const fmt: TextFormat = {
    bold: opts.bold,
    italic: opts.italic,
    underline: opts.underline,
    align: opts.align ?? 'left',
    size: opts.size,
    color: opts.color,
    style: opts.bar?.style,
  };
  const ta = document.createElement('textarea');
  ta.className = 'anno-inline-text';
  ta.value = opts.text;
  ta.spellcheck = true;
  ta.placeholder = opts.placeholder ?? 'Type text…';
  ta.setAttribute('aria-label', 'Text');
  if (opts.width) ta.classList.add('wrap');
  const colors = (): void => {
    const c = planEditorColors(app, fmt.color ?? '#22211e');
    // Inline styles win over the theme's field colours.
    ta.style.backgroundColor = c.bg;
    ta.style.color = c.fg;
    ta.style.borderColor = c.border;
    ta.style.caretColor = c.fg;
  };
  colors();
  let bar: HTMLDivElement | null = null;
  const refreshBar: (() => void)[] = [];
  if (opts.bar) {
    bar = document.createElement('div');
    bar.className = 'anno-inline-bar';
    bar.setAttribute('role', 'toolbar');
    bar.setAttribute('aria-label', 'Text formatting');
    const toggle = (label: string, title: string, key: 'bold' | 'italic' | 'underline', cls: string): void => {
      const b = barButton(label, title, cls);
      b.addEventListener('pointerdown', (e) => e.preventDefault());
      b.addEventListener('click', () => {
        fmt[key] = !fmt[key];
        sync();
      });
      refreshBar.push(() => b.classList.toggle('on', !!fmt[key]));
      bar!.append(b);
    };
    const style = document.createElement('select');
    style.className = 'anno-bar-select';
    style.title = 'Text style';
    style.tabIndex = -1;
    for (const s of opts.bar.styles) {
      const o = document.createElement('option');
      o.value = s.id;
      o.textContent = s.name;
      style.append(o);
    }
    style.value = fmt.style ?? opts.bar.styles[0]?.id ?? '';
    style.addEventListener('change', () => {
      const s = opts.bar!.styles.find((x) => x.id === style.value);
      if (s) {
        fmt.style = s.id;
        fmt.size = s.size;
      }
      sync();
      ta.focus();
    });
    bar.append(style);
    toggle('B', 'Bold', 'bold', 'b');
    toggle('I', 'Italic', 'italic', 'i');
    toggle('U', 'Underline', 'underline', 'u');
    for (const [a, glyph, title] of [
      ['left', '⯇', 'Align Left'],
      ['center', '≡', 'Align Center'],
      ['right', '⯈', 'Align Right'],
    ] as const) {
      const b = barButton(glyph, title, 'al');
      b.addEventListener('pointerdown', (e) => e.preventDefault());
      b.addEventListener('click', () => {
        fmt.align = a;
        sync();
      });
      refreshBar.push(() => b.classList.toggle('on', fmt.align === a));
      bar.append(b);
    }
    const color = document.createElement('input');
    color.type = 'color';
    color.className = 'anno-bar-color';
    color.title = 'Text color';
    color.tabIndex = -1;
    color.value = /^#[0-9a-f]{6}$/i.test(fmt.color ?? '') ? fmt.color! : '#22211e';
    color.addEventListener('input', () => {
      fmt.color = color.value;
      sync();
    });
    bar.append(color);
    bar.addEventListener('pointerdown', (e) => e.stopPropagation());
  }
  let raf = 0;
  const layout = (): void => {
    const z = app.editor.zoom;
    const px = Math.max(11, fmt.size * z);
    const font = `${fmt.italic ? 'italic ' : ''}${fmt.bold ? '600 ' : ''}${px}px ${FONT}`;
    ta.style.font = font;
    ta.style.lineHeight = '1.2';
    ta.style.textAlign = fmt.align ?? 'left';
    ta.style.textDecoration = fmt.underline ? 'underline' : 'none';
    let w: number;
    let h: number;
    if (opts.width) {
      w = Math.max(40, opts.width * z + 8);
      ta.style.width = `${Math.ceil(w)}px`;
      ta.style.height = 'auto';
      h = Math.max(px * 1.2 + 6, ta.scrollHeight + 2);
    } else {
      const lines = (ta.value || ta.placeholder).split('\n');
      w = Math.max(...lines.map((l) => measure(l || ' ', font))) + px * 0.8 + 6;
      h = lines.length * px * 1.2 + 4;
      ta.style.width = `${Math.ceil(w)}px`;
    }
    ta.style.height = `${Math.ceil(h)}px`;
    const s = app.editor.planToScreen(opts.at);
    const align = opts.width ? 'left' : fmt.align ?? 'left';
    const ox = align === 'left' ? 0 : align === 'right' ? w : w / 2;
    const oy = opts.baseline === 'middle' ? h / 2 : 0;
    ta.style.left = `${s.x - ox}px`;
    ta.style.top = `${s.y - oy}px`;
    ta.style.transformOrigin = `${ox}px ${oy}px`;
    ta.style.transform = opts.angle ? `rotate(${opts.angle}rad)` : '';
    if (bar) {
      bar.style.left = `${s.x - ox}px`;
      bar.style.top = `${s.y - oy - 34}px`;
    }
  };
  const sync = (): void => {
    for (const f of refreshBar) f();
    colors();
    layout();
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
    bar?.remove();
    app.editor.canvas.focus({ preventScroll: true });
    if (commit) opts.commit(text, { ...fmt });
    else opts.cancel?.();
    app.editor.requestDraw();
  };
  ta.addEventListener('input', layout);
  ta.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter' && !e.shiftKey && !opts.width) {
      e.preventDefault();
      close(true);
    } else if (e.key === 'Enter' && e.ctrlKey) {
      e.preventDefault();
      close(true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close(false);
    } else if (e.ctrlKey && !e.altKey && (e.key === 'b' || e.key === 'i' || e.key === 'u') && opts.bar) {
      e.preventDefault();
      const key = e.key === 'b' ? 'bold' : e.key === 'i' ? 'italic' : 'underline';
      fmt[key] = !fmt[key];
      sync();
    }
  });
  ta.addEventListener('pointerdown', (e) => e.stopPropagation());
  parent.append(ta);
  if (bar) parent.append(bar);
  active = { close };
  sync();
  raf = requestAnimationFrame(tick);
  focusSoon(
    ta,
    () => done,
    (e) => {
      // Moving into the Edit Bar keeps the editor open.
      if (bar && e.relatedTarget instanceof Node && bar.contains(e.relatedTarget)) return;
      setTimeout(() => {
        if (done || (bar && document.activeElement && bar.contains(document.activeElement))) return;
        close(true);
      }, 0);
    },
  );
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
  const c = planEditorColors(app, '#1d5fb8');
  input.style.backgroundColor = c.bg;
  input.style.color = c.fg;
  input.style.borderColor = c.border;
  input.style.caretColor = c.fg;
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
