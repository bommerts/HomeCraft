// The Wall Types dialog (Build > Walls > Wall Types…): the plan's wall type
// library. Types are listed on the left; the selected type's layers are
// edited in a table (exterior at the top, interior at the bottom) with a
// plan-section preview. Edits apply to a draft; OK commits them as one
// undoable step and resizes every wall of an edited type.

import type { App } from '../../core/app';
import { clone, newId } from '../../core/model';
import { materialDefs } from '../../core/registry';
import type { WallLayer, WallType } from '../../core/shared';
import { formatLength, parseLength, unitSystem } from '../../core/units';
import { inchFraction, layerHatch, materialClass, STUD_SPACINGS, STUDS } from './library';
import { applyTypeThickness, baseName, mainAfter, MIN_MAIN, typeThickness, uniqueName } from './logic';

/** Thickness text: 1/16" precision in imperial units, the user's units otherwise. */
export function fmtThk(inches: number): string {
  const u = unitSystem();
  return u === 'ft-in' || u === 'in' ? inchFraction(inches) : formatLength(inches);
}

const ROLES: { value: WallLayer['role']; label: string }[] = [
  { value: 'standard', label: 'Standard' },
  { value: 'framing', label: 'Framing' },
  { value: 'cladding', label: 'Cladding' },
  { value: 'air', label: 'Air gap' },
];

const USES: { value: string; label: string }[] = [
  { value: 'exterior', label: 'Exterior wall' },
  { value: 'interior', label: 'Interior wall' },
  { value: 'foundation', label: 'Foundation wall' },
  { value: 'railing', label: 'Railing' },
  { value: 'other', label: 'Other' },
];

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function button(label: string, run: () => void, opts: { title?: string; disabled?: boolean; cls?: string } = {}): HTMLButtonElement {
  const b = h('button', `wt-btn${opts.cls ? ` ${opts.cls}` : ''}`, label);
  b.type = 'button';
  if (opts.title) b.title = opts.title;
  if (opts.disabled) b.disabled = true;
  b.addEventListener('click', run);
  return b;
}

/** A text input that commits on change (Enter/blur) and reverts on invalid input. */
function textInput(value: string, commit: (v: string) => boolean | void, opts: { cls?: string; label?: string } = {}): HTMLInputElement {
  const i = h('input', `fld-input${opts.cls ? ` ${opts.cls}` : ''}`);
  i.value = value;
  i.spellcheck = false;
  if (opts.label) i.setAttribute('aria-label', opts.label);
  let current = value;
  i.addEventListener('keydown', (e) => e.stopPropagation());
  i.addEventListener('change', () => {
    if (i.value === current) return;
    if (commit(i.value) === false) {
      i.classList.add('invalid');
      setTimeout(() => i.classList.remove('invalid'), 700);
      i.value = current;
    } else current = i.value;
  });
  return i;
}

function thicknessInput(value: number, commit: (v: number) => boolean, label: string): HTMLInputElement {
  const i = textInput(
    fmtThk(value),
    (text) => {
      const v = parseLength(text);
      if (v === null || !Number.isFinite(v) || v < 0) return false;
      if (!commit(v)) return false;
      i.value = fmtThk(v);
      return true;
    },
    { cls: 'wt-thk', label },
  );
  return i;
}

function select(options: { value: string; label: string }[], value: string, set: (v: string) => void, label: string): HTMLSelectElement {
  const s = h('select', 'fld-input');
  for (const o of options) {
    const opt = h('option', '', o.label);
    opt.value = o.value;
    s.append(opt);
  }
  s.value = value;
  s.setAttribute('aria-label', label);
  s.addEventListener('keydown', (e) => e.stopPropagation());
  s.addEventListener('change', () => set(s.value));
  return s;
}

// Enter in the dialog's inputs commits the field instead of closing the dialog
// (the dialog's own handler would press OK). Registered before any dialog
// opens, so it runs first.
if (typeof window !== 'undefined') {
  window.addEventListener(
    'keydown',
    (e) => {
      if (e.key !== 'Enter' || !document.querySelector('.wt-dialog')) return;
      const t = e.target as HTMLElement | null;
      if (!t || !(t instanceof HTMLInputElement)) return;
      if (!t.closest('.wt-dialog') && !t.closest('.mat-popover')) return;
      e.stopImmediatePropagation();
      e.preventDefault();
      if (t.closest('.wt-dialog')) t.blur();
    },
    true,
  );
}

// ---------------------------------------------------------------------------
// Preview: a plan section through a short length of the wall

const SVG = 'http://www.w3.org/2000/svg';

function svg<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>, parent?: Element): SVGElementTagNameMap[K] {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  parent?.append(e);
  return e;
}

/** Mix a CSS hex colour with white (t = 0..1 amount of white). */
function tint(hex: string, t: number): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex);
  if (!m) return '#eeeeee';
  const n = parseInt(m[1], 16);
  const c = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((x) => Math.round(x + (255 - x) * t));
  return `rgb(${c[0]}, ${c[1]}, ${c[2]})`;
}

const previewColors: Record<string, string> = {
  brick: '#b5654c',
  stone: '#9c9182',
  block: '#a8a39a',
  concrete: '#b9b5ad',
  siding: '#c8c4b8',
  stucco: '#ddd7ca',
  sheathing: '#d6b47c',
  drywall: '#f3f1ec',
  insulation: '#efb7ad',
  lumber: '#e0c99c',
};

/** A flat colour that reads as a layer's material (textured materials often have a white base colour). */
export function layerSwatch(layer: WallLayer): string {
  const def = materialDefs.get(layer.material);
  if (def && def.color.toLowerCase() !== '#ffffff') return def.color;
  return previewColors[materialClass(layer.material)] ?? def?.color ?? '#d8d4cc';
}

function layerColor(layer: WallLayer): string {
  if (layer.role === 'air') return '#ffffff';
  const cls = materialClass(layer.material);
  const base = previewColors[cls] ?? layerSwatch(layer);
  return tint(base, cls === 'drywall' ? 0 : 0.35);
}

export function renderPreview(t: WallType, width = 560, height = 176): SVGSVGElement {
  const root = svg('svg', { viewBox: `0 0 ${width} ${height}`, width, height, class: 'wt-preview-svg', role: 'img' });
  const total = typeThickness(t);
  if (total <= 0) return root;
  const padTop = 26;
  const padBottom = 26;
  const dimW = 70;
  const scale = Math.min((height - padTop - padBottom) / total, 16);
  const x0 = 8;
  const x1 = width - dimW;
  const len = x1 - x0;
  const defs = svg('defs', {}, root);
  let y = padTop;
  const idBase = `wtp${Math.random().toString(36).slice(2, 7)}`;
  svg('text', { x: x0, y: padTop - 9, class: 'wt-pv-label' }, root).textContent = 'EXTERIOR';
  t.layers.forEach((layer, i) => {
    const th = Math.max(0, layer.thickness) * scale;
    if (th <= 0) return;
    const g = svg('g', {}, root);
    svg('rect', { x: x0, y, width: len, height: th, fill: layerColor(layer) }, g);
    const hatch = layerHatch(layer);
    if (hatch) {
      const pid = `${idBase}h${i}`;
      const sp = Math.max(3, hatch.spacing * scale);
      const pat = svg('pattern', { id: pid, width: sp, height: sp, patternUnits: 'userSpaceOnUse', patternTransform: `rotate(${-hatch.angle})` }, defs);
      svg('line', { x1: 0, y1: 0, x2: 0, y2: sp, stroke: 'rgba(60,50,40,0.55)', 'stroke-width': 0.8 }, pat);
      if (hatch.cross) svg('line', { x1: 0, y1: sp / 2, x2: sp, y2: sp / 2, stroke: 'rgba(60,50,40,0.55)', 'stroke-width': 0.8 }, pat);
      svg('rect', { x: x0, y, width: len, height: th, fill: `url(#${pid})` }, g);
    }
    if (layer.role === 'framing') {
      const spacing = (layer.spacing ?? 16) * scale;
      const studW = 1.5 * scale;
      for (let sx = x0 + spacing * 0.5; sx < x1 - studW; sx += spacing) {
        svg('rect', { x: sx, y, width: studW, height: th, fill: tint('#d9bf8e', 0.1), stroke: '#6d6252', 'stroke-width': 0.8 }, g);
        svg('path', { d: `M${sx} ${y}L${sx + studW} ${y + th}M${sx + studW} ${y}L${sx} ${y + th}`, stroke: '#6d6252', 'stroke-width': 0.6 }, g);
        // Batt insulation between studs: a loop line across the cavity.
        if (layer.insulation) {
          const cx0 = sx + studW + 2;
          const cx1 = Math.min(sx + spacing - 2, x1 - 2);
          if (cx1 - cx0 > 8) {
            // The batt symbol: a looping line (prolate cycloid) filling the cavity.
            const b = th / 2 - 1.5;
            const a = b * 0.18;
            const mid = y + th / 2;
            const pts: string[] = [];
            const tMax = (cx1 - cx0 - 2 * b) / a;
            for (let tt = 0; tt <= tMax; tt += 0.25) pts.push(`${(cx0 + b + a * tt - b * Math.sin(tt)).toFixed(1)},${(mid + b * Math.cos(tt)).toFixed(1)}`);
            if (pts.length > 2) svg('polyline', { points: pts.join(' '), fill: 'none', stroke: '#c9746a', 'stroke-width': 0.9 }, g);
          }
        }
      }
    }
    if (i === t.main) svg('rect', { x: x0, y, width: len, height: th, fill: 'none', stroke: '#2a2925', 'stroke-width': 1.6 }, g);
    y += th;
    if (i < t.layers.length - 1) svg('line', { x1: x0, y1: y, x2: x1, y2: y, stroke: '#4a4740', 'stroke-width': 0.7 }, root);
  });
  svg('rect', { x: x0, y: padTop, width: len, height: total * scale, fill: 'none', stroke: '#2a2925', 'stroke-width': 1.2 }, root);
  svg('text', { x: x0, y: y + 17, class: 'wt-pv-label' }, root).textContent = 'INTERIOR';
  // Overall dimension
  const dx = x1 + 18;
  svg('line', { x1: dx, y1: padTop, x2: dx, y2: y, stroke: '#2f7de1', 'stroke-width': 1 }, root);
  for (const yy of [padTop, y]) {
    svg('line', { x1: x1 + 4, y1: yy, x2: dx + 6, y2: yy, stroke: '#2f7de1', 'stroke-width': 0.8 }, root);
    svg('line', { x1: dx - 4, y1: yy + 4, x2: dx + 4, y2: yy - 4, stroke: '#2f7de1', 'stroke-width': 1.2 }, root);
  }
  svg('text', { x: dx + 8, y: (padTop + y) / 2 + 4, class: 'wt-pv-dim' }, root).textContent = fmtThk(total);
  return root;
}

// ---------------------------------------------------------------------------
// Dialog

interface Draft {
  types: WallType[];
  ext: string;
  int: string;
}

function newType(types: WallType[]): WallType {
  return {
    id: newId('wt'),
    name: uniqueName(types, 'New Wall Type'),
    layers: [
      { name: 'Drywall', thickness: 0.5, material: 'drywall', role: 'standard' },
      { name: '2x4 Studs', thickness: 3.5, material: 'lumber-spf', role: 'framing', stud: '2x4', spacing: 16 },
      { name: 'Drywall', thickness: 0.5, material: 'drywall', role: 'standard' },
    ],
    main: 1,
    use: 'interior',
  };
}

/** Open the Wall Types dialog, optionally with a type selected. Resolves when it closes. */
export async function openWallTypesDialog(app: App, selectId?: string): Promise<void> {
  const d0 = app.store.data;
  const draft: Draft = {
    types: clone(d0.wallTypes ?? []),
    ext: d0.settings.exteriorWallType ?? '',
    int: d0.settings.interiorWallType ?? '',
  };
  if (!draft.types.length) return;
  // Walls using each type (upper or pony lower part), from the plan as it is.
  const usage = new Map<string, number>();
  for (const w of d0.walls) {
    if (w.typeId) usage.set(w.typeId, (usage.get(w.typeId) ?? 0) + 1);
    if (w.pony?.lowerTypeId && w.pony.lowerTypeId !== w.typeId) usage.set(w.pony.lowerTypeId, (usage.get(w.pony.lowerTypeId) ?? 0) + 1);
  }
  let sel = draft.types.find((t) => t.id === selectId)?.id ?? draft.types.find((t) => t.id === draft.ext)?.id ?? draft.types[0].id;
  const cur = (): WallType => draft.types.find((t) => t.id === sel) ?? draft.types[0];

  let listEl: HTMLElement;
  let mainEl: HTMLElement;
  let actionsEl: HTMLElement;

  const renderList = (): void => {
    listEl.replaceChildren();
    for (const t of draft.types) {
      const row = h('button', `wt-item${t.id === sel ? ' active' : ''}`);
      row.type = 'button';
      const name = h('span', 'wt-item-name', t.name);
      const meta = h('span', 'wt-item-meta', fmtThk(typeThickness(t)));
      row.append(name, meta);
      const tags: string[] = [];
      if (t.id === draft.ext) tags.push('Exterior default');
      if (t.id === draft.int) tags.push('Interior default');
      if (tags.length) row.append(h('span', 'wt-item-tag', tags.join(' · ')));
      row.addEventListener('click', () => {
        sel = t.id;
        renderAll();
      });
      listEl.append(row);
    }
  };

  /** Refresh what depends on layer values without rebuilding the inputs being edited. */
  let refreshValues = (): void => {};

  const renderMain = (): void => {
    const t = cur();
    mainEl.replaceChildren();
    // Header: name, use, total thickness, defaults
    const head = h('div', 'wt-head');
    const nameIn = textInput(
      t.name,
      (v) => {
        const want = v.trim();
        if (!want) return false;
        t.name = uniqueName(draft.types, want, t.id);
        nameIn.value = t.name;
        renderList();
        return true;
      },
      { label: 'Wall type name' },
    );
    const totalIn = thicknessInput(
      typeThickness(t),
      (v) => {
        const m = mainAfter(t, v);
        if (m < MIN_MAIN) return false;
        t.layers[t.main].thickness = Math.round(m * 1e4) / 1e4;
        renderMain();
        renderList();
        return true;
      },
      'Total thickness',
    );
    const used = usage.get(t.id) ?? 0;
    const field = (label: string, el: HTMLElement): HTMLElement => {
      const f = h('label', 'wt-field');
      f.append(h('span', 'wt-field-label', label), el);
      return f;
    };
    head.append(
      field('Name', nameIn),
      field(
        'Use',
        select(USES, t.use ?? 'other', (v) => {
          t.use = v as WallType['use'];
        }, 'Use'),
      ),
      field('Total thickness', totalIn),
    );
    mainEl.append(head);

    const sub = h('div', 'wt-sub');
    sub.append(h('span', 'muted', used ? `Used by ${used} wall${used === 1 ? '' : 's'} in this plan.` : 'Not used by any wall yet.'));
    const defBtn = (which: 'ext' | 'int', label: string): HTMLElement => {
      const on = draft[which] === t.id;
      return button(on ? `✓ ${label}` : `Set as ${label.toLowerCase()}`, () => {
        draft[which] = t.id;
        renderAll();
      }, { cls: on ? 'on' : '', disabled: on, title: on ? `New ${which === 'ext' ? 'exterior' : 'interior'} walls use this type.` : undefined });
    };
    sub.append(defBtn('ext', 'Exterior default'), defBtn('int', 'Interior default'));
    mainEl.append(sub);

    // Layers table
    const table = h('table', 'wt-layers');
    const headRow = h('tr');
    for (const [label, cls] of [
      ['Main', 'c'],
      ['Layer', ''],
      ['Material', ''],
      ['Role', ''],
      ['Thickness', ''],
      ['Framing / insulation', ''],
      ['', ''],
    ])
      headRow.append(h('th', cls, label));
    const thead = h('thead');
    thead.append(headRow);
    table.append(thead);
    const body = h('tbody');
    const sideRow = (text: string): void => {
      const tr = h('tr', 'wt-side');
      const td = h('td', '', text);
      td.colSpan = 7;
      tr.append(td);
      body.append(tr);
    };
    sideRow('Exterior');
    const n = t.layers.length;
    t.layers.forEach((layer, i) => {
      const tr = h('tr', i === t.main ? 'main' : '');
      // Main
      const mainTd = h('td', 'c');
      const radio = h('input');
      radio.type = 'radio';
      radio.name = `wt-main-${t.id}`;
      radio.checked = i === t.main;
      radio.title = 'Main (structural) layer: thickness changes go here';
      radio.setAttribute('aria-label', `Main layer: ${layer.name}`);
      radio.addEventListener('change', () => {
        t.main = i;
        renderMain();
      });
      mainTd.append(radio);
      // Name
      const nameTd = h('td');
      nameTd.append(
        textInput(layer.name, (v) => {
          if (!v.trim()) return false;
          layer.name = v.trim();
          return true;
        }, { label: 'Layer name' }),
      );
      // Material
      const matTd = h('td', 'wt-mat');
      if (layer.role === 'air') matTd.append(h('span', 'muted', '—'));
      else
        app.ui.renderFields(matTd, [
          {
            kind: 'material',
            label: '',
            value: layer.material,
            set: (v) => {
              layer.material = v ?? 'default';
              refreshValues();
            },
          },
        ]);
      // Role
      const roleTd = h('td');
      roleTd.append(
        select(ROLES, layer.role, (v) => {
          layer.role = v as WallLayer['role'];
          if (layer.role === 'framing') {
            const near = [...STUDS].sort((p, q) => Math.abs(p.depth - layer.thickness) - Math.abs(q.depth - layer.thickness))[0];
            layer.stud ??= near.id;
            layer.spacing ??= 16;
          } else {
            delete layer.stud;
            delete layer.spacing;
          }
          renderMain();
        }, 'Layer role'),
      );
      // Thickness
      const thkTd = h('td');
      thkTd.append(
        thicknessInput(layer.thickness, (v) => {
          if (i === t.main && v < MIN_MAIN) return false;
          layer.thickness = v;
          refreshValues();
          return true;
        }, 'Layer thickness'),
      );
      // Framing
      const frTd = h('td');
      const fr = h('div', 'wt-framing');
      frTd.append(fr);
      if (layer.role === 'framing') {
        const studOpts = STUDS.map((s) => ({ value: s.id, label: s.id }));
        if (layer.stud && !STUDS.some((s) => s.id === layer.stud)) studOpts.push({ value: layer.stud, label: layer.stud });
        fr.append(
          select(studOpts, layer.stud ?? '2x4', (v) => {
            const prev = layer.stud;
            layer.stud = v;
            const depth = STUDS.find((s) => s.id === v)?.depth;
            if (depth) layer.thickness = depth;
            if (prev && layer.name.startsWith(prev)) layer.name = v + layer.name.slice(prev.length);
            renderMain();
          }, 'Stud size'),
          select(
            STUD_SPACINGS.map((s) => ({ value: String(s), label: `${s}" o.c.` })),
            String(layer.spacing ?? 16),
            (v) => {
              layer.spacing = Number(v);
              refreshValues();
            },
            'Stud spacing',
          ),
        );
      }
      if (layer.role !== 'air') {
        const lab = h('label', 'wt-check');
        const cb = h('input');
        cb.type = 'checkbox';
        cb.checked = !!layer.insulation;
        cb.addEventListener('change', () => {
          if (cb.checked) layer.insulation = true;
          else delete layer.insulation;
          refreshValues();
        });
        lab.append(cb, h('span', '', 'Insulated'));
        fr.append(lab);
      }
      // Row actions
      const actTd = h('td', 'wt-row-actions');
      const move = (to: number): void => {
        const [l] = t.layers.splice(i, 1);
        t.layers.splice(to, 0, l);
        if (t.main === i) t.main = to;
        else if (t.main === to) t.main = i;
        renderMain();
      };
      actTd.append(
        button('↑', () => move(i - 1), { title: 'Move toward the exterior', disabled: i === 0, cls: 'icon' }),
        button('↓', () => move(i + 1), { title: 'Move toward the interior', disabled: i === n - 1, cls: 'icon' }),
        button('+', () => {
          t.layers.splice(i + 1, 0, clone(layer));
          if (t.main > i) t.main += 1;
          renderMain();
        }, { title: 'Insert a copy of this layer below it', cls: 'icon' }),
        button('✕', () => {
          t.layers.splice(i, 1);
          if (t.main === i) {
            // The thickest remaining framing (or any) layer becomes the main layer.
            const pick = t.layers.reduce((best, l, k) => (score(l) > score(t.layers[best]) ? k : best), 0);
            t.main = pick;
          } else if (t.main > i) t.main -= 1;
          renderMain();
        }, { title: n === 1 ? 'A wall type needs at least one layer' : 'Delete this layer', disabled: n === 1, cls: 'icon danger' }),
      );
      tr.append(mainTd, nameTd, matTd, roleTd, thkTd, frTd, actTd);
      body.append(tr);
    });
    sideRow('Interior');
    table.append(body);
    mainEl.append(table);

    const pv = h('div', 'wt-preview');
    mainEl.append(pv);
    refreshValues = () => {
      totalIn.value = fmtThk(typeThickness(t));
      pv.replaceChildren(renderPreview(t));
      renderList();
    };
    refreshValues();
  };

  const score = (l: WallLayer): number => (l.role === 'framing' ? 1000 : 0) + l.thickness;

  const inUse = (t: WallType): string | null => {
    if (t.id === draft.ext || t.id === draft.int) return 'it is a plan default';
    const n = usage.get(t.id);
    if (n) return `${n} wall${n === 1 ? ' uses' : 's use'} it`;
    return null;
  };

  const body = (el: HTMLElement): void => {
    const wrap = h('div', 'wt-dialog');
    const side = h('div', 'wt-sidebar');
    listEl = h('div', 'wt-list');
    actionsEl = h('div', 'wt-list-actions');
    side.append(h('div', 'wt-list-title', 'Wall types'), listEl, actionsEl);
    mainEl = h('div', 'wt-main');
    wrap.append(side, mainEl);
    el.append(wrap);
    renderAll();
  };

  const renderAll = (): void => {
    renderList();
    renderMain();
    renderActions();
  };

  const renderActions = (): void => {
    const reason = inUse(cur());
    actionsEl.replaceChildren(
      button('New', () => {
        const t = newType(draft.types);
        draft.types.push(t);
        sel = t.id;
        renderAll();
      }, { title: 'A new wall type (drywall, 2x4 studs, drywall)' }),
      button('Copy', () => {
        const src = cur();
        const t: WallType = { ...clone(src), id: newId('wt'), name: uniqueName(draft.types, `${baseName(src.name)} Copy`) };
        draft.types.push(t);
        sel = t.id;
        renderAll();
      }, { title: 'Copy the selected wall type' }),
      button('Delete', async () => {
        const t = cur();
        if (inUse(t) || draft.types.length <= 1) return;
        if (!(await app.ui.confirm(`Delete the wall type "${t.name}"?`, 'Delete'))) return;
        draft.types = draft.types.filter((x) => x.id !== t.id);
        sel = draft.types[0].id;
        renderAll();
      }, {
        disabled: !!reason || draft.types.length <= 1,
        title: reason ? `Can't delete this type: ${reason}.` : 'Delete the selected wall type',
        cls: 'danger',
      }),
      button('Delete unused', async () => {
        const unused = draft.types.filter((t) => !inUse(t));
        if (!unused.length) {
          app.ui.toast('Every wall type is in use or a plan default.');
          return;
        }
        if (!(await app.ui.confirm(`Delete ${unused.length} unused wall type${unused.length === 1 ? '' : 's'} (${unused.map((t) => t.name).join(', ')})?`, 'Delete')))
          return;
        const gone = new Set(unused.map((t) => t.id));
        draft.types = draft.types.filter((t) => !gone.has(t.id));
        if (gone.has(sel)) sel = draft.types[0].id;
        renderAll();
      }, { title: 'Delete every type that no wall uses (plan defaults are kept)' }),
    );
  };

  const result = await app.ui.dialog({
    title: 'Wall Types',
    width: '1120px',
    body,
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  if (result !== 'ok') return;
  const before = JSON.stringify({ t: d0.wallTypes, e: d0.settings.exteriorWallType, i: d0.settings.interiorWallType });
  if (before === JSON.stringify({ t: draft.types, e: draft.ext, i: draft.int })) return;
  app.store.commit((d) => {
    d.wallTypes = clone(draft.types);
    d.settings.exteriorWallType = draft.ext;
    d.settings.interiorWallType = draft.int;
    applyTypeThickness(d);
  });
  app.ui.toast('Wall types updated.', 'success');
}
