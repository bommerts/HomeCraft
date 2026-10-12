// The MOLDINGS panel widget (Chief's Moldings / Profiles panel [M p.970–973])
// shared by the Room Specification, Room Type Defaults and Molding Polyline
// dialogs: "Use Floor Default", the profiles table with Add New / Make Copy
// / Replace / Delete / Move Up / Move Down, and the selected profile's
// options with a cross-section preview. Add New and Replace open the
// Moldings library (a Select Library Object dialog).

import type { App } from '../../core/app';
import type { Field } from '../../core/registry';
import { dialogButton, openFrame } from '../../core/ui/dialog';
import { formatLength } from '../../core/units';
import { itemOutline } from './plan';
import { profileById, profileFolders, type MoldingProfile } from './profiles';
import { MOLDING_TYPES, newItem, type MoldingDefaults, type MoldingItem, type MoldingType } from './settings';

export interface MoldingListOptions {
  /** Remembers the selected row across re-renders (e.g. `room:<id>`). */
  key: string;
  /** The object's own list, or undefined while it uses the default. */
  own(): MoldingItem[] | undefined;
  /** What the default gives (shown while "Use … Default" is checked). */
  fallback(): MoldingItem[];
  /** Label of the default check box; omit for objects that always have their own list (molding polylines). */
  defaultLabel?: string;
  /** Where the default comes from, for the note under the table. */
  defaultNote?: string;
  set(list: MoldingItem[] | undefined): void;
  defaults: MoldingDefaults;
  /** Vertical offset field label per type. */
  offsetLabel?(type: MoldingType): string;
  /** Vertical offset a new (or retyped) molding gets (default: chair rail height for chair rails, else 0). */
  startOffset?(type: MoldingType): number;
}

const selected = new Map<string, number>();

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

const SVG_NS = 'http://www.w3.org/2000/svg';

/** A cross-section drawing of profiles against a wall (the wall on the left). */
export function profileSvg(items: { outline: { x: number; y: number }[]; y: number; active?: boolean }[], opts: { width: number; height: number; ceiling?: boolean }): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('class', 'mold-svg');
  svg.setAttribute('width', String(opts.width));
  svg.setAttribute('height', String(opts.height));
  svg.setAttribute('role', 'img');
  let x1 = 1;
  let y0 = Infinity;
  let y1 = -Infinity;
  for (const it of items)
    for (const q of it.outline) {
      x1 = Math.max(x1, q.x);
      y0 = Math.min(y0, q.y + it.y);
      y1 = Math.max(y1, q.y + it.y);
    }
  if (!Number.isFinite(y0)) {
    y0 = 0;
    y1 = 1;
  }
  const W = opts.width;
  const H = opts.height;
  const wall = Math.max(0.3, x1 * 0.2);
  const pad = 8;
  const s = Math.min((W - 2 * pad) / (x1 + wall), (H - 2 * pad) / Math.max(1e-6, y1 - y0));
  const ox = (W - (x1 + wall) * s) / 2;
  const oy = (H - (y1 - y0) * s) / 2;
  const X = (x: number): number => ox + (x + wall) * s;
  const Y = (y: number): number => oy + (y1 - y) * s;
  svg.setAttribute('viewBox', `0 0 ${W} ${H}`);
  const wallRect = document.createElementNS(SVG_NS, 'rect');
  wallRect.setAttribute('x', X(-wall).toFixed(2));
  wallRect.setAttribute('y', '0');
  wallRect.setAttribute('width', (wall * s).toFixed(2));
  wallRect.setAttribute('height', String(H));
  wallRect.setAttribute('class', 'mold-svg-wall');
  svg.append(wallRect);
  for (const it of items) {
    if (it.outline.length < 3) continue;
    const path = document.createElementNS(SVG_NS, 'path');
    path.setAttribute('d', `M${it.outline.map((q) => `${X(q.x).toFixed(2)} ${Y(q.y + it.y).toFixed(2)}`).join('L')}Z`);
    path.setAttribute('class', `mold-svg-profile${it.active ? ' active' : ''}`);
    svg.append(path);
  }
  return svg;
}

/** A profile's thumbnail at its natural size. */
export function profileThumb(p: MoldingProfile, size = 64): SVGSVGElement {
  return profileSvg([{ outline: p.pts, y: 0, active: true }], { width: size, height: size });
}

/**
 * The Moldings library: a Select Library Object dialog listing the molding
 * profiles by folder. Resolves with the chosen profile id, or null.
 */
export function pickProfile(title = 'Select Library Object', current?: string): Promise<string | null> {
  return new Promise((resolve) => {
    let choice: string | null = current && profileById(current) ? current : null;
    let done = false;
    const finish = (ok: boolean): void => {
      if (done) return;
      done = true;
      frame.close();
      resolve(ok ? choice : null);
    };
    const frame = openFrame({ title, key: 'moldings-library', className: 'mold-library', width: 620, height: 520, resizable: true, onCancel: () => finish(false) });
    const folders = profileFolders();
    let folder = (choice ? profileById(choice)?.folder : undefined) ?? folders[0]?.folder ?? '';
    const tree = h('div', 'cdlg-tree mold-lib-tree');
    tree.setAttribute('role', 'tree');
    const grid = h('div', 'mold-lib-grid');
    grid.setAttribute('role', 'listbox');
    const info = h('div', 'mold-lib-info');
    const ok = dialogButton('OK', () => finish(true), { primary: true });
    const render = (): void => {
      tree.replaceChildren();
      const root = h('div', 'cdlg-tree-item mold-lib-root', 'Moldings');
      tree.append(root);
      for (const f of folders) {
        const row = h('div', `cdlg-tree-item${f.folder === folder ? ' active' : ''}`, f.folder);
        row.setAttribute('role', 'treeitem');
        row.style.paddingLeft = '22px';
        row.addEventListener('click', () => {
          folder = f.folder;
          render();
        });
        tree.append(row);
      }
      grid.replaceChildren();
      for (const p of folders.find((f) => f.folder === folder)?.profiles ?? []) {
        const tile = h('button', `mold-lib-tile${p.id === choice ? ' active' : ''}`);
        tile.type = 'button';
        tile.setAttribute('role', 'option');
        tile.setAttribute('aria-selected', String(p.id === choice));
        tile.title = `${p.label} — ${formatLength(p.size)} x ${formatLength(p.depth)}`;
        tile.append(profileThumb(p, 72), h('span', 'mold-lib-label', p.label));
        tile.addEventListener('click', () => {
          choice = p.id;
          render();
        });
        tile.addEventListener('dblclick', () => {
          choice = p.id;
          finish(true);
        });
        grid.append(tile);
      }
      const sel = profileById(choice ?? undefined);
      info.textContent = sel ? `${sel.label}: ${formatLength(sel.size)} high, ${formatLength(sel.depth)} deep` : 'Select a profile.';
      ok.disabled = !sel;
    };
    const cols = h('div', 'mold-lib-cols');
    cols.append(tree, grid);
    frame.body.classList.add('mold-lib-body');
    frame.body.append(cols, info);
    frame.footerRight.append(ok, dialogButton('Cancel', () => finish(false)));
    frame.onKey = (e) => {
      if (e.key === 'Enter' && choice) {
        finish(true);
        return true;
      }
      return false;
    };
    render();
  });
}

const SHORT_TYPE: Record<MoldingType, string> = { base: 'Base', chair: 'Chair Rail', crown: 'Crown' };

const kindToType = (p: MoldingProfile | undefined): MoldingType => (p?.kind === 'crown' ? 'crown' : p?.kind === 'chair' ? 'chair' : 'base');

/** The Moldings panel widget. */
export function moldingListField(app: App, o: MoldingListOptions): Field {
  return {
    kind: 'custom',
    render(el) {
      el.classList.add('mold-editor');
      const own = o.own();
      const usingDefault = !!o.defaultLabel && own === undefined;
      const list = own ?? o.fallback();
      let sel = Math.min(selected.get(o.key) ?? 0, list.length - 1);
      if (sel < 0) sel = 0;
      const commit = (next: MoldingItem[] | undefined, nextSel?: number): void => {
        if (nextSel !== undefined) selected.set(o.key, nextSel);
        o.set(next);
      };
      const editable = (): MoldingItem[] => (own ?? o.fallback()).map((m) => ({ ...m }));
      const startOffset = (type: MoldingType): number => o.startOffset?.(type) ?? (type === 'chair' ? o.defaults.chairRailHeight : 0);

      if (o.defaultLabel) {
        const row = h('label', 'mold-default');
        const cb = h('input');
        cb.type = 'checkbox';
        cb.checked = usingDefault;
        cb.addEventListener('change', () => commit(cb.checked ? undefined : o.fallback().map((m) => ({ ...m }))));
        row.append(cb, document.createTextNode(` ${o.defaultLabel}`));
        el.append(row);
      }

      const wrap = h('div', `mold-table-wrap${usingDefault ? ' disabled' : ''}`);
      const table = h('table', 'mold-table');
      const head = h('tr');
      const heads: [string, string][] = [
        ['Type', 'Molding type'],
        ['Profile', 'Library profile'],
        ['Height', 'Height of the profile'],
        ['V. Off.', 'Vertical offset'],
        ['H. Off.', 'Horizontal offset'],
      ];
      for (const [t, title] of heads) {
        const th = h('th', t === 'Type' || t === 'Profile' ? '' : 'num', t);
        th.title = title;
        head.append(th);
      }
      table.append(head);
      list.forEach((m, i) => {
        const p = profileById(m.profile);
        const tr = h('tr', i === sel && !usingDefault ? 'active' : '');
        const name = p?.label ?? m.profile;
        const nameTd = h('td', 'mold-name', name);
        nameTd.title = name;
        tr.append(
          h('td', '', SHORT_TYPE[m.type]),
          nameTd,
          h('td', 'num', formatLength(m.height)),
          h('td', 'num', formatLength(m.vOffset ?? 0)),
          h('td', 'num', formatLength(m.hOffset ?? 0)),
        );
        if (!usingDefault)
          tr.addEventListener('click', () => {
            selected.set(o.key, i);
            sel = i;
            for (const r of table.querySelectorAll('tr')) r.classList.remove('active');
            tr.classList.add('active');
            renderSelected();
          });
        table.append(tr);
      });
      if (!list.length) {
        const tr = h('tr', 'mold-empty');
        const td = h('td', '', usingDefault ? 'No moldings by default.' : 'No moldings. Click Add New to add one from the library.');
        td.colSpan = 5;
        tr.append(td);
        table.append(tr);
      }
      wrap.append(table);

      const buttons = h('div', 'mold-buttons');
      const btn = (label: string, run: () => void, enabled: boolean): void => {
        const b = h('button', 'cdlg-btn', label);
        b.type = 'button';
        b.disabled = !enabled;
        b.addEventListener('click', run);
        buttons.append(b);
      };
      const can = !usingDefault;
      const has = can && list.length > 0;
      btn('Add New…', () => {
        void pickProfile('Select Library Object').then((id) => {
          if (!id) return;
          const p = profileById(id);
          const next = editable();
          const type = kindToType(p);
          next.push({ ...newItem(type, o.defaults, id), height: p?.size ?? 1, vOffset: startOffset(type) });
          commit(next, next.length - 1);
        });
      }, can);
      btn('Make Copy', () => {
        const next = editable();
        next.push({ ...next[sel] });
        commit(next, next.length - 1);
      }, has);
      btn('Replace…', () => {
        void pickProfile('Replace Molding', list[sel]?.profile).then((id) => {
          if (!id) return;
          const p = profileById(id);
          const next = editable();
          if (!next[sel] || !p) return;
          next[sel] = { ...next[sel], profile: id, height: p.size };
          delete next[sel].width;
          commit(next, sel);
        });
      }, has);
      btn('Delete', () => {
        const next = editable();
        next.splice(sel, 1);
        commit(next, Math.max(0, sel - 1));
      }, has);
      btn('Move Up', () => {
        const next = editable();
        [next[sel - 1], next[sel]] = [next[sel], next[sel - 1]];
        commit(next, sel - 1);
      }, has && sel > 0);
      btn('Move Down', () => {
        const next = editable();
        [next[sel + 1], next[sel]] = [next[sel], next[sel + 1]];
        commit(next, sel + 1);
      }, has && sel < list.length - 1);

      const top = h('div', 'mold-top');
      top.append(wrap, buttons);
      el.append(top);

      const selBox = h('fieldset', 'cdlg-group mold-selected');
      selBox.append(h('legend', '', 'Selected Profile Options'));
      const selInner = h('div', 'mold-selected-inner');
      selBox.append(selInner);
      el.append(selBox);
      if (usingDefault && o.defaultNote) el.append(h('p', 'cdlg-note mold-note', o.defaultNote));

      function renderSelected(): void {
        selInner.replaceChildren();
        const m = list[sel];
        // Preview: every molding of the list against the wall, the selected one emphasised.
        const sameRef = list.filter((x) => (x.type === 'crown') === (m?.type === 'crown'));
        const preview = profileSvg(
          sameRef.map((x) => ({ outline: itemOutline(x), y: x.type === 'crown' ? -(x.vOffset ?? 0) : x.vOffset ?? 0, active: x === m })),
          { width: 124, height: 124 },
        );
        const pv = h('div', 'mold-preview');
        pv.append(preview);
        selInner.append(pv);
        const fieldsEl = h('div', 'mold-fields');
        selInner.append(fieldsEl);
        if (!m || usingDefault) {
          fieldsEl.append(h('p', 'cdlg-note', usingDefault ? 'Uncheck the default box to edit these moldings.' : 'No molding selected.'));
          return;
        }
        const edit = (fn: (x: MoldingItem) => void): void => {
          const next = editable();
          if (!next[sel]) return;
          fn(next[sel]);
          commit(next, sel);
        };
        const p = profileById(m.profile);
        const fields: Field[] = [
          { kind: 'info', label: 'Profile', value: p?.label ?? m.profile },
          {
            kind: 'select',
            label: 'Type',
            value: m.type,
            options: MOLDING_TYPES.map((t) => ({ value: t.value, label: t.label })),
            set: (v) =>
              edit((x) => {
                x.type = v as MoldingType;
                x.vOffset = startOffset(v as MoldingType);
              }),
          },
          { kind: 'length', label: 'Height', value: m.height, min: 0.25, max: 48, set: (v) => edit((x) => (x.height = v)) },
          {
            kind: 'length',
            label: 'Width',
            value: m.width ?? Math.max(...itemOutline({ ...m, hOffset: 0 }).map((q) => q.x)),
            min: 0.125,
            max: 24,
            set: (v) => edit((x) => (x.width = v)),
          },
          {
            kind: 'length',
            label: o.offsetLabel?.(m.type) ?? (m.type === 'crown' ? 'Vertical offset (from ceiling)' : 'Vertical offset (from floor)'),
            value: m.vOffset ?? 0,
            min: -120,
            max: 240,
            set: (v) => edit((x) => (x.vOffset = v)),
          },
          { kind: 'length', label: 'Horizontal offset', value: m.hOffset ?? 0, min: -12, max: 48, set: (v) => edit((x) => (x.hOffset = v || undefined)) },
        ];
        app.ui.renderFields(fieldsEl, fields);
      }
      renderSelected();
    },
  };
}
