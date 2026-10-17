// Property widgets for every Field kind (core/registry.ts). Used by the
// properties panel, tool settings and dialogs. Text inputs commit on Enter or
// blur and revert on Esc; invalid input flashes and reverts.
//
// Chief-style behaviour (docs/UI-REFERENCE.md §8.1):
// - value fields accept one math operation (+ - * " /") [M p.20];
// - fields marked with markNoChange() show "No Change" (multi-selection):
//   text fields read "No Change" (typing N restores it), drop-downs get a
//   "No Change" entry and check boxes a solid (indeterminate) fill [M p.22];
// - lengths and angles follow the session's Dialog Number/Angle Style [M p.156].

import { materialDefs, type Field, type MaterialDef, type PropSection } from '../registry';
import { formatAngle, formatLength, fractionPrecision, parseAngle, parseLength, setUnitSystem, unitSystem } from '../units';
import { DEFAULT_NUMBER_STYLE, evalFieldText, formatDMS, isNoChangeText, NO_CHANGE, parseDMS, type NumberStyle } from './field-math';

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function flash(input: HTMLElement): void {
  input.classList.add('invalid');
  setTimeout(() => input.classList.remove('invalid'), 700);
}

// ---------------------------------------------------------------------------
// "No Change" fields (multi-selection)

const noChangeFields = new WeakSet<Field>();

/** Show this field as "No Change" (its values differ across the selection) until the user sets it. */
export function markNoChange<F extends Field>(f: F): F {
  noChangeFields.add(f);
  return f;
}

export function isNoChange(f: Field): boolean {
  return noChangeFields.has(f);
}

// ---------------------------------------------------------------------------
// Dialog Number/Angle Style (session only)

let numberStyle: NumberStyle = { ...DEFAULT_NUMBER_STYLE };
const styleListeners: (() => void)[] = [];

export function getNumberStyle(): NumberStyle {
  return { ...numberStyle };
}

export function setNumberStyle(style: NumberStyle): void {
  numberStyle = { ...style };
  for (const fn of [...styleListeners]) fn();
}

/** Subscribe to Number Style changes; returns an unsubscribe function. */
export function onNumberStyleChange(fn: () => void): () => void {
  styleListeners.push(fn);
  return () => {
    const i = styleListeners.indexOf(fn);
    if (i >= 0) styleListeners.splice(i, 1);
  };
}

/** Run fn with the dialog number style's units and fraction in effect. */
function inDialogUnits<T>(fn: () => T): T {
  const units = numberStyle.units;
  const fraction = numberStyle.fraction;
  if (!units && !fraction) return fn();
  const prevUnits = unitSystem();
  const prevFraction = fractionPrecision();
  setUnitSystem(units ?? prevUnits, fraction ?? prevFraction);
  try {
    return fn();
  } finally {
    setUnitSystem(prevUnits, prevFraction);
  }
}

export function formatDialogLength(v: number): string {
  return inDialogUnits(() => formatLength(v));
}

/** A typed length (with math) in the dialog number style; null if unreadable. */
export function parseDialogLength(text: string): number | null {
  return inDialogUnits(() => evalFieldText(text, (t) => parseLength(t)));
}

export function formatDialogAngle(v: number): string {
  return numberStyle.angle === 'dms' ? formatDMS(v) : formatAngle(v);
}

export function parseDialogAngle(text: string): number | null {
  return evalFieldText(text, (t) => parseDMS(t) ?? parseAngle(t));
}

// ---------------------------------------------------------------------------
// Text-like inputs

/** Wire a text input: Enter commits + blurs, Esc reverts + blurs, blur/change commits. */
function wireText(input: HTMLInputElement | HTMLTextAreaElement, display: () => string, commit: (text: string) => boolean, multiline = false): void {
  input.value = display();
  input.spellcheck = false;
  let reverting = false;
  const doCommit = (): void => {
    if (reverting) return;
    delete input.dataset.edited;
    if (input.value === display()) return;
    if (!commit(input.value)) {
      flash(input);
      input.value = display();
    }
  };
  // Marks a field the user is typing in (dialogs don't re-render it meanwhile).
  input.addEventListener('input', () => (input.dataset.edited = '1'));
  input.addEventListener('keydown', (e) => {
    const ke = e as KeyboardEvent;
    ke.stopPropagation();
    if (ke.key === 'Enter' && (!multiline || ke.ctrlKey)) {
      ke.preventDefault();
      doCommit();
      input.blur();
      // Enter in a field of a dialog also means OK.
      input.dispatchEvent(new CustomEvent('fld-enter', { bubbles: true }));
    } else if (ke.key === 'Escape') {
      ke.preventDefault();
      reverting = true;
      delete input.dataset.edited;
      input.value = display();
      input.blur();
      reverting = false;
    }
  });
  input.addEventListener('change', doCommit);
}

/** A value input (length / number / angle) with math and the No Change state. */
function valueInput(
  f: Field & { value: number; set(v: number): void },
  read: (text: string) => number | null,
  show: (v: number) => string,
  check: (v: number) => boolean,
  eps: number,
): HTMLInputElement {
  const input = el('input', 'fld-input');
  let current = f.value;
  let mixed = isNoChange(f);
  input.classList.toggle('no-change', mixed);
  wireText(
    input,
    () => (mixed ? NO_CHANGE : show(current)),
    (text) => {
      if (isNoChangeText(text)) {
        // N restores No Change on a multi-value field; elsewhere it is invalid.
        if (!mixed) return false;
        input.value = NO_CHANGE;
        return true;
      }
      const v = read(text);
      if (v === null || !Number.isFinite(v) || !check(v)) return false;
      if (mixed || Math.abs(v - current) > eps) {
        mixed = false;
        input.classList.remove('no-change');
        current = v;
        f.set(v);
      }
      input.value = show(current);
      return true;
    },
  );
  return input;
}

function inRange(f: { min?: number; max?: number }): (v: number) => boolean {
  return (v) => !(f.min !== undefined && v < f.min) && !(f.max !== undefined && v > f.max);
}

function lengthInput(f: Extract<Field, { kind: 'length' }>): HTMLInputElement {
  return valueInput(f, parseDialogLength, formatDialogLength, inRange(f), 1e-6);
}

function numberInput(f: Extract<Field, { kind: 'number' }>): HTMLElement {
  const wrap = el('span', 'fld-num');
  const fmt = (n: number): string => String(Math.round(n * 10000) / 10000);
  const read = (text: string): number | null =>
    evalFieldText(text, (t) => {
      const s = t.trim();
      const v = Number(s);
      return s === '' || !Number.isFinite(v) ? null : v;
    });
  wrap.append(valueInput(f, read, fmt, inRange(f), 1e-9));
  if (f.unit) wrap.append(el('span', 'fld-unit', f.unit));
  return wrap;
}

function angleInput(f: Extract<Field, { kind: 'angle' }>): HTMLInputElement {
  return valueInput(f, parseDialogAngle, formatDialogAngle, () => true, 1e-9);
}

function textInput(f: Extract<Field, { kind: 'text' }>): HTMLElement {
  const input = f.multiline ? el('textarea', 'fld-input') : el('input', 'fld-input');
  if (input instanceof HTMLTextAreaElement) input.rows = 3;
  let cur = f.value;
  let mixed = isNoChange(f);
  input.classList.toggle('no-change', mixed);
  wireText(
    input,
    () => (mixed ? NO_CHANGE : cur),
    (t) => {
      if (mixed && isNoChangeText(t)) {
        input.value = NO_CHANGE;
        return true;
      }
      mixed = false;
      input.classList.remove('no-change');
      cur = t;
      f.set(t);
      return true;
    },
    !!f.multiline,
  );
  return input;
}

// ---------------------------------------------------------------------------
// Material picker

let openPopover: HTMLElement | null = null;

function closePopover(): void {
  openPopover?.remove();
  openPopover = null;
}

// (Guarded so the pure helpers here can be unit-tested without a DOM.)
if (typeof document !== 'undefined') {
  document.addEventListener('pointerdown', (e) => {
    if (openPopover && !openPopover.contains(e.target as Node)) closePopover();
  });
}

/** A swatch for a material id (color, or a texture hint). */
export function materialSwatch(id: string | null): HTMLElement {
  const sw = el('span', 'mat-swatch');
  const def = id ? materialDefs.get(id) : undefined;
  sw.style.background = def?.color ?? 'repeating-linear-gradient(45deg,#ddd 0 4px,#f6f6f6 4px 8px)';
  if (def?.texture) sw.classList.add('textured');
  return sw;
}

function materialPicker(f: Extract<Field, { kind: 'material' }>): HTMLElement {
  const btn = el('button', 'fld-material');
  btn.type = 'button';
  let mixed = isNoChange(f);
  const paint = (id: string | null): void => {
    if (mixed) btn.replaceChildren(materialSwatch(null), el('span', 'mat-name no-change', NO_CHANGE));
    else btn.replaceChildren(materialSwatch(id), el('span', 'mat-name', id ? materialDefs.get(id)?.name ?? id : 'Default'));
  };
  let current = f.value;
  paint(current);
  btn.addEventListener('click', (e) => {
    e.stopPropagation();
    if (openPopover) {
      closePopover();
      return;
    }
    const pop = el('div', 'popover mat-popover');
    const search = el('input', 'fld-input');
    search.placeholder = 'Search materials…';
    const list = el('div', 'mat-list');
    const fill = (): void => {
      const q = search.value.trim().toLowerCase();
      list.replaceChildren();
      const pickRow = (id: string | null, name: string): HTMLElement => {
        const row = el('button', 'mat-row' + (!mixed && id === current ? ' active' : ''));
        row.type = 'button';
        row.append(materialSwatch(id), el('span', '', name));
        row.addEventListener('click', () => {
          current = id;
          mixed = false;
          paint(id);
          closePopover();
          f.set(id);
        });
        return row;
      };
      if (!q) list.append(pickRow(null, 'Default'));
      const groups = new Map<string, MaterialDef[]>();
      const defs = materialDefs
        .all()
        .filter((m) => !q || m.name.toLowerCase().includes(q) || m.category.toLowerCase().includes(q) || m.id.includes(q))
        .sort((a, b) => a.category.localeCompare(b.category) || a.name.localeCompare(b.name));
      for (const m of defs) {
        const g = groups.get(m.category) ?? [];
        g.push(m);
        groups.set(m.category, g);
      }
      for (const [cat, items] of groups) {
        list.append(el('div', 'mat-cat', cat));
        for (const m of items) list.append(pickRow(m.id, m.name));
      }
      if (!defs.length && q) list.append(el('div', 'muted', 'No materials match.'));
    };
    search.addEventListener('input', fill);
    search.addEventListener('keydown', (ev) => {
      ev.stopPropagation();
      if (ev.key === 'Escape') closePopover();
    });
    fill();
    pop.append(search, list);
    document.body.append(pop);
    const r = btn.getBoundingClientRect();
    const top = Math.min(r.bottom + 4, window.innerHeight - 380);
    pop.style.top = `${Math.max(8, top)}px`;
    pop.style.left = `${Math.max(8, Math.min(r.left, window.innerWidth - 300))}px`;
    openPopover = pop;
    search.focus();
  });
  return btn;
}

// ---------------------------------------------------------------------------

const NO_CHANGE_OPTION = '\u0000no-change';

/** Render one field as a labelled row. */
export function renderField(f: Field): HTMLElement {
  const row = el('div', `fld fld-${f.kind}`);
  const label = 'label' in f && f.label ? el('label', 'fld-label', f.label) : null;
  let widget: HTMLElement;
  switch (f.kind) {
    case 'length':
      widget = lengthInput(f);
      break;
    case 'number':
      widget = numberInput(f);
      break;
    case 'angle':
      widget = angleInput(f);
      break;
    case 'text':
      widget = textInput(f);
      break;
    case 'select': {
      const sel = el('select', 'fld-input');
      if (isNoChange(f)) {
        const opt = el('option', '', NO_CHANGE);
        opt.value = NO_CHANGE_OPTION;
        sel.append(opt);
      }
      for (const o of f.options) {
        const opt = el('option', '', o.label);
        opt.value = o.value;
        sel.append(opt);
      }
      sel.value = isNoChange(f) ? NO_CHANGE_OPTION : f.value;
      sel.addEventListener('keydown', (e) => e.stopPropagation());
      sel.addEventListener('change', () => {
        if (sel.value !== NO_CHANGE_OPTION) f.set(sel.value);
        // Hand the keyboard back to the plan: otherwise type-ahead on the still
        // focused select would change the value when the user types a shortcut.
        sel.blur();
      });
      widget = sel;
      break;
    }
    case 'checkbox': {
      const cb = el('input');
      cb.type = 'checkbox';
      if (isNoChange(f)) {
        // Solid fill; the first click clears the box for every object, the second checks it [M p.22].
        cb.checked = true;
        cb.indeterminate = true;
      } else cb.checked = f.value;
      cb.addEventListener('change', () => {
        f.set(cb.checked);
        cb.blur();
      });
      cb.addEventListener('keydown', (e) => e.stopPropagation());
      if (label) {
        // Checkbox rows read better as "[x] Label".
        const wrap = el('label', 'fld-check');
        wrap.append(cb, el('span', '', f.label));
        row.append(wrap);
        return row;
      }
      widget = cb;
      break;
    }
    case 'color': {
      const c = el('input', 'fld-color');
      c.type = 'color';
      c.value = /^#[0-9a-f]{6}$/i.test(f.value) ? f.value : '#ffffff';
      c.addEventListener('change', () => f.set(c.value));
      if (isNoChange(f)) {
        const wrap = el('span', 'fld-num');
        const note = el('span', 'fld-unit no-change', NO_CHANGE);
        c.addEventListener('change', () => note.remove(), { once: true });
        wrap.append(c, note);
        widget = wrap;
      } else widget = c;
      break;
    }
    case 'material':
      widget = materialPicker(f);
      break;
    case 'button': {
      const b = el('button', 'fld-button' + (f.danger ? ' danger' : '') + (f.primary ? ' primary' : ''), f.label);
      b.type = 'button';
      b.addEventListener('click', () => f.run());
      row.append(b);
      return row;
    }
    case 'info':
      widget = el('span', 'fld-info', f.value);
      break;
    case 'custom': {
      const box = el('div', 'fld-custom');
      if (label) row.append(label);
      f.render(box);
      row.append(box);
      return row;
    }
  }
  if (label) {
    row.append(label);
    // Clicking a label focuses its control (the Windows way).
    const target = widget.matches('input, select, textarea') ? widget : widget.querySelector<HTMLElement>('input, select, textarea');
    if (target) {
      const id = `fld-${Math.random().toString(36).slice(2, 10)}`;
      target.id = id;
      label.htmlFor = id;
    }
  }
  row.append(widget);
  return row;
}

export function renderFields(container: HTMLElement, fields: Field[]): void {
  for (const f of fields) {
    try {
      container.append(renderField(f));
    } catch (err) {
      console.error('Field failed to render', err);
    }
  }
}

/** Render property sections (collapsible). */
export function renderSections(container: HTMLElement, sections: PropSection[]): void {
  const sorted = [...sections].sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  for (const s of sorted) {
    const det = el('details', 'prop-section');
    det.open = !s.collapsed;
    det.append(el('summary', '', s.title));
    const body = el('div', 'prop-body');
    renderFields(body, s.fields);
    det.append(body);
    container.append(det);
  }
}
