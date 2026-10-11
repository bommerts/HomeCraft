// Property widgets for every Field kind (core/registry.ts). Used by the
// properties panel, tool settings and dialogs. Text inputs commit on Enter or
// blur and revert on Esc; invalid input flashes and reverts.

import { materialDefs, type Field, type MaterialDef, type PropSection } from '../registry';
import { formatAngle, formatLength, parseAngle, parseLength } from '../units';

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

/** Wire a text input: Enter commits + blurs, Esc reverts + blurs, blur/change commits. */
function wireText(input: HTMLInputElement | HTMLTextAreaElement, display: () => string, commit: (text: string) => boolean, multiline = false): void {
  input.value = display();
  input.spellcheck = false;
  let reverting = false;
  const doCommit = (): void => {
    if (reverting) return;
    if (input.value === display()) return;
    if (!commit(input.value)) {
      flash(input);
      input.value = display();
    }
  };
  input.addEventListener('keydown', (e) => {
    const ke = e as KeyboardEvent;
    ke.stopPropagation();
    if (ke.key === 'Enter' && (!multiline || ke.ctrlKey)) {
      ke.preventDefault();
      doCommit();
      input.blur();
    } else if (ke.key === 'Escape') {
      ke.preventDefault();
      reverting = true;
      input.value = display();
      input.blur();
      reverting = false;
    }
  });
  input.addEventListener('change', doCommit);
}

function lengthInput(f: Extract<Field, { kind: 'length' }>): HTMLInputElement {
  const input = el('input', 'fld-input');
  let current = f.value;
  wireText(
    input,
    () => formatLength(current),
    (text) => {
      const v = parseLength(text);
      if (v === null || !Number.isFinite(v)) return false;
      if (f.min !== undefined && v < f.min) return false;
      if (f.max !== undefined && v > f.max) return false;
      if (Math.abs(v - current) > 1e-6) {
        current = v;
        f.set(v);
      }
      input.value = formatLength(current);
      return true;
    },
  );
  return input;
}

function numberInput(f: Extract<Field, { kind: 'number' }>): HTMLElement {
  const wrap = el('span', 'fld-num');
  const input = el('input', 'fld-input');
  let current = f.value;
  const fmt = (n: number): string => String(Math.round(n * 10000) / 10000);
  wireText(
    input,
    () => fmt(current),
    (text) => {
      const v = Number(text.trim());
      if (text.trim() === '' || !Number.isFinite(v)) return false;
      if (f.min !== undefined && v < f.min) return false;
      if (f.max !== undefined && v > f.max) return false;
      if (Math.abs(v - current) > 1e-9) {
        current = v;
        f.set(v);
      }
      return true;
    },
  );
  wrap.append(input);
  if (f.unit) wrap.append(el('span', 'fld-unit', f.unit));
  return wrap;
}

function angleInput(f: Extract<Field, { kind: 'angle' }>): HTMLInputElement {
  const input = el('input', 'fld-input');
  let current = f.value;
  wireText(
    input,
    () => formatAngle(current),
    (text) => {
      const v = parseAngle(text);
      if (v === null) return false;
      if (Math.abs(v - current) > 1e-9) {
        current = v;
        f.set(v);
      }
      return true;
    },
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

document.addEventListener('pointerdown', (e) => {
  if (openPopover && !openPopover.contains(e.target as Node)) closePopover();
});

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
  const paint = (id: string | null): void => {
    btn.replaceChildren(materialSwatch(id), el('span', 'mat-name', id ? materialDefs.get(id)?.name ?? id : 'Default'));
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
        const row = el('button', 'mat-row' + (id === current ? ' active' : ''));
        row.type = 'button';
        row.append(materialSwatch(id), el('span', '', name));
        row.addEventListener('click', () => {
          current = id;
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
    case 'text': {
      if (f.multiline) {
        const ta = el('textarea', 'fld-input');
        ta.rows = 3;
        let cur = f.value;
        wireText(
          ta,
          () => cur,
          (t) => {
            cur = t;
            f.set(t);
            return true;
          },
          true,
        );
        widget = ta;
      } else {
        const input = el('input', 'fld-input');
        let cur = f.value;
        wireText(
          input,
          () => cur,
          (t) => {
            cur = t;
            f.set(t);
            return true;
          },
        );
        widget = input;
      }
      break;
    }
    case 'select': {
      const sel = el('select', 'fld-input');
      for (const o of f.options) {
        const opt = el('option', '', o.label);
        opt.value = o.value;
        sel.append(opt);
      }
      sel.value = f.value;
      sel.addEventListener('keydown', (e) => e.stopPropagation());
      sel.addEventListener('change', () => {
        f.set(sel.value);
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
      cb.checked = f.value;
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
      widget = c;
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
  if (label) row.append(label);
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
