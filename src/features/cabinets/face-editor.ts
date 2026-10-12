// The Front/Sides/Back panel of the Cabinet Specification dialog [M p.673-677]:
// pick a Cabinet Side; for the front, a numbered list of face items (top to
// bottom) beside an elevation of the front where items can be clicked, with
// Add New, Delete, Move Up / Down, Split Vertical / Horizontal, Equalize and
// Use Automatic, and the selected item's type, height, count and hinge. Back,
// left and right sides take a Side Type (Paneled, Match Front...).
//
// Every change is a store commit on the cabinet (the dialog groups them into
// one undo step). The first edit of an automatic front copies it into the
// cabinet as custom face rows.

import type { App } from '../../core/app';
import type { PlacedObject, PlanData } from '../../core/model';
import type { Field } from '../../core/registry';
import { formatLength } from '../../core/units';
import { cabinetFaces, faceRowsOf, rowHeights, type FrontContext, type FrontItem } from './fronts';
import {
  DOOR_STYLES,
  doorStyleOf,
  drawerStyleOf,
  FACE_ITEM_TYPES,
  hasEditableFront,
  kindOf,
  labelOfOption,
  propsOf,
  SIDE_TYPES,
  toeHeightOf,
  type CabinetProps,
  type DoorStyle,
  type FaceItemType,
  type FaceRow,
  type SideType,
} from './spec';

type Side = 'front' | 'back' | 'left' | 'right';

/** Selection kept across re-renders (the dialog re-renders after every change). */
const state = new Map<string, { side: Side; row: number }>();

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

const SVGNS = 'http://www.w3.org/2000/svg';
function svg<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>): SVGElementTagNameMap[K] {
  const e = document.createElementNS(SVGNS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  return e;
}

/** Row index of a front item: its own (custom fronts), else its band from the top (automatic fronts). */
function rowOfItem(items: FrontItem[], it: FrontItem): number {
  if (it.row !== undefined) return it.row;
  const bands = [...new Set(items.filter((i) => i.kind !== 'apron').map((i) => `${i.y1.toFixed(2)}|${i.y0.toFixed(2)}`))].sort((a, b) => Number(b.split('|')[0]) - Number(a.split('|')[0]));
  return bands.indexOf(`${it.y1.toFixed(2)}|${it.y0.toFixed(2)}`);
}

function rowName(r: FaceRow): string {
  const n = Math.max(1, r.n ?? 1);
  let name = labelOfOption(FACE_ITEM_TYPES, r.type);
  if (r.type === 'drawer' && n === 2) name = 'Double Drawer';
  else if (r.type === 'false-drawer' && n === 2) name = 'False Double Drawer';
  else if (n > 1) name = `${n} × ${name}`;
  if (r.type === 'door' && r.hinge && n === 1) name = r.hinge === 'left' ? 'Auto Left Door' : 'Auto Right Door';
  return name;
}

export interface FaceEditorDeps {
  app: App;
  objectId: string;
  /** Plan-dependent front context (blind portions) of the cabinet. */
  ctx(plan: PlanData, o: PlacedObject): FrontContext;
}

/** The face item editor as a custom property field. */
export function faceEditorField(deps: FaceEditorDeps): Field {
  return { kind: 'custom', render: (host) => renderEditor(host, deps) };
}

function renderEditor(host: HTMLElement, deps: FaceEditorDeps): void {
  const { app, objectId } = deps;
  const plan = app.store.data;
  const o = app.store.object(objectId);
  if (!o) return;
  const k = kindOf(o);
  const st = state.get(objectId) ?? { side: 'front' as Side, row: 0 };
  state.set(objectId, st);
  const root = el('div', 'cab-face');
  host.append(root);

  const commit = (fn: (x: PlacedObject, p: CabinetProps) => void): void =>
    app.store.commit((d) => {
      const x = d.objects.find((q) => q.id === objectId);
      if (!x) return;
      fn(x, (x.props ??= {}) as CabinetProps);
    });
  /** Edit the face rows (copying the automatic front first). */
  const editRows = (fn: (rows: FaceRow[]) => void): void =>
    commit((x, p) => {
      const rows = faceRowsOf(app.store.data, x).map((r) => ({ ...r }));
      fn(rows);
      p.face = rows;
    });

  // ---- Cabinet Side
  const sideRow = el('div', 'cab-face-bar');
  const sideLabel = el('label', 'fld-label', 'Cabinet Side');
  const sideSel = el('select', 'fld-input');
  for (const s of ['front', 'back', 'left', 'right'] as Side[]) {
    const op = el('option', '', s.charAt(0).toUpperCase() + s.slice(1));
    op.value = s;
    sideSel.append(op);
  }
  sideSel.value = st.side;
  sideSel.addEventListener('keydown', (e) => e.stopPropagation());
  sideSel.addEventListener('change', () => {
    st.side = sideSel.value as Side;
    host.replaceChildren();
    renderEditor(host, deps);
  });
  sideRow.append(sideLabel, sideSel);
  root.append(sideRow);

  if (st.side !== 'front') {
    const cur = propsOf(o).sides?.[st.side] ?? 'default';
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Side Type',
        value: cur,
        options: SIDE_TYPES,
        set: (v) =>
          commit((_x, p) => {
            const sides = { ...(p.sides ?? {}) };
            if (v === 'default') delete sides[st.side as 'back'];
            else sides[st.side as 'back'] = v as SideType;
            p.sides = Object.keys(sides).length ? sides : undefined;
            if (!p.sides) delete p.sides;
          }),
      },
      {
        kind: 'info',
        label: '',
        value:
          st.side === 'back'
            ? 'Match Front puts the front’s doors and drawers on the back (a peninsula). Paneled applies a door-style panel; Auto Paneled only where the side is exposed.'
            : 'Paneled applies a door-style end panel; Auto Paneled only when the side is not against a wall or another cabinet.',
      },
    ];
    const box = el('div', 'cab-face-props');
    app.ui.renderFields(box, fields);
    root.append(box);
    return;
  }

  if (!hasEditableFront(k)) {
    root.append(el('p', 'cab-face-note', 'This cabinet’s front follows its special shape; its doors and drawers are set by its type and the Door/Drawer panel.'));
    return;
  }

  const custom = !!propsOf(o).face?.length;
  const rows = faceRowsOf(plan, o);
  if (st.row >= rows.length) st.row = Math.max(0, rows.length - 1);
  const face = cabinetFaces(plan, o, deps.ctx(plan, o)).find((f) => (f.side ?? 'front') === 'front');
  const items = face?.items ?? [];

  // ---- List and elevation side by side
  const main = el('div', 'cab-face-main');
  const list = el('div', 'cab-face-list');
  list.setAttribute('role', 'listbox');
  list.tabIndex = 0;
  const head = el('div', 'cab-face-item parent', custom ? 'Vertical Layout (custom)' : 'Vertical Layout (automatic)');
  list.append(head);
  const top = o.height;
  const y0 = k?.family === 'wall' ? 0 : toeHeightOf(plan, o);
  const hs = rowHeights(rows, top - y0);
  rows.forEach((r, i) => {
    const it = el('div', 'cab-face-item' + (i === st.row ? ' active' : ''));
    it.setAttribute('role', 'option');
    it.setAttribute('aria-selected', String(i === st.row));
    it.append(el('span', 'num', `${i + 1}`), el('span', 'name', rowName(r)), el('span', 'size', formatLength(Math.round(hs[i] * 16) / 16)));
    it.addEventListener('click', () => {
      st.row = i;
      host.replaceChildren();
      renderEditor(host, deps);
    });
    list.append(it);
  });
  list.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      e.stopPropagation();
      st.row = Math.max(0, Math.min(rows.length - 1, st.row + (e.key === 'ArrowDown' ? 1 : -1)));
      host.replaceChildren();
      renderEditor(host, deps);
      host.querySelector<HTMLElement>('.cab-face-list')?.focus();
    } else if (e.key === 'Delete') {
      e.preventDefault();
      e.stopPropagation();
      del();
    }
  });

  // Elevation of the front (viewer's left on the left).
  const W = o.width;
  const H = o.height;
  const pad = 2;
  const pic = svg('svg', { viewBox: `${-pad} ${-pad} ${W + pad * 2} ${H + pad * 2}`, class: 'cab-face-svg', role: 'img', 'aria-label': 'Cabinet front' });
  const Y = (y: number): number => H - y;
  pic.append(svg('rect', { x: 0, y: 0, width: W, height: H, class: 'box' }));
  if (y0 > 0) pic.append(svg('rect', { x: 0, y: Y(y0), width: W, height: y0, class: 'toe' }));
  const fl = face?.length ?? W;
  for (const it of items) {
    const sx = W / Math.max(fl, 1e-6);
    const r = rowOfItem(items, it);
    const cls = `item ${it.kind}${r === st.row ? ' sel' : ''}`;
    const rect = svg('rect', { x: it.x0 * sx + 0.25, y: Y(it.y1) + 0.25, width: Math.max(0.1, (it.x1 - it.x0) * sx - 0.5), height: Math.max(0.1, it.y1 - it.y0 - 0.5), class: cls });
    rect.addEventListener('click', () => {
      if (r < 0) return;
      st.row = r;
      host.replaceChildren();
      renderEditor(host, deps);
    });
    pic.append(rect);
    // Hinge marks on doors, pulls on drawers.
    if (it.kind === 'door') {
      const hx = it.hinge === 'left' ? it.x0 * sx + 0.25 : it.x1 * sx - 0.25;
      const fx = it.hinge === 'left' ? it.x1 * sx : it.x0 * sx;
      const my = Y((it.y0 + it.y1) / 2);
      pic.append(svg('path', { d: `M${fx} ${Y(it.y1)} L${hx} ${my} L${fx} ${Y(it.y0)}`, class: 'swing' }));
    } else if (it.kind === 'drawer') {
      const cx = ((it.x0 + it.x1) / 2) * sx;
      const cy = Y((it.y0 + it.y1) / 2);
      pic.append(svg('line', { x1: cx - Math.min(4, (it.x1 - it.x0) * sx * 0.2), y1: cy, x2: cx + Math.min(4, (it.x1 - it.x0) * sx * 0.2), y2: cy, class: 'pull' }));
    }
  }
  main.append(list, pic);
  root.append(main);

  // ---- Buttons
  const bar = el('div', 'cab-face-buttons');
  const btn = (label: string, run: () => void, enabled = true, title?: string): void => {
    const b = el('button', 'fld-button', label);
    b.type = 'button';
    b.disabled = !enabled;
    if (title) b.title = title;
    b.addEventListener('click', run);
    bar.append(b);
  };
  const sel = rows[st.row];
  const del = (): void => {
    if (rows.length <= 1) return;
    editRows((rs) => {
      const r = rs[st.row];
      // A deleted door becomes an opening (Chief); anything else gives its height to the row below.
      if (r.type === 'door' || r.type === 'door-left' || r.type === 'door-right' || r.type === 'double-door') r.type = 'opening';
      else {
        rs.splice(st.row, 1);
        st.row = Math.max(0, st.row - 1);
      }
    });
  };
  btn('Add New', () =>
    editRows((rs) => {
      const at = Math.min(rs.length, st.row + 1);
      rs.splice(at, 0, { type: 'drawer', h: 6 });
      // Keep a flexible row at the bottom.
      if (rs.every((x) => x.h !== undefined)) delete rs[rs.length - 1].h;
      st.row = at;
    }),
  );
  btn('Delete', del, rows.length > 1 && !!sel);
  btn('Move Up', () =>
    editRows((rs) => {
      if (st.row <= 0) return;
      [rs[st.row - 1], rs[st.row]] = [rs[st.row], rs[st.row - 1]];
      st.row -= 1;
    }),
  st.row > 0);
  btn('Move Down', () =>
    editRows((rs) => {
      if (st.row >= rs.length - 1) return;
      [rs[st.row + 1], rs[st.row]] = [rs[st.row], rs[st.row + 1]];
      st.row += 1;
    }),
  st.row < rows.length - 1);
  btn(
    'Split Vertical',
    () => editRows((rs) => (rs[st.row].n = Math.min(6, Math.max(1, rs[st.row].n ?? 1) + 1))),
    !!sel && sel.type !== 'appliance' && (W / Math.max(1, sel.n ?? 1)) / 2 > 1.5,
    'Divide the selected item into side-by-side items',
  );
  btn(
    'Split Horizontal',
    () =>
      editRows((rs) => {
        const h = hs[st.row];
        const half = Math.round((h / 2) * 16) / 16;
        const r = rs[st.row];
        rs.splice(st.row + 1, 0, { ...r, h: r.h === undefined ? undefined : h - half });
        r.h = half;
      }),
    !!sel && sel.type !== 'appliance' && hs[st.row] / 2 > 1.5,
    'Divide the selected item into two stacked items',
  );
  btn('Equalize', () => editRows((rs) => rs.forEach((r, i) => (i === rs.length - 1 ? delete r.h : (r.h = Math.round(((top - y0) / rs.length) * 16) / 16)))), rows.length > 1);
  btn(
    'Use Automatic',
    () =>
      commit((_x, p) => {
        delete p.face;
        st.row = 0;
      }),
    custom,
    'Go back to the automatic front of this cabinet type',
  );
  root.append(bar);

  // ---- Selected item properties
  if (!sel) return;
  const fields: Field[] = [
    {
      kind: 'select',
      label: 'Item Type',
      value: sel.type,
      options: FACE_ITEM_TYPES,
      set: (v) =>
        editRows((rs) => {
          rs[st.row].type = v as FaceItemType;
          if (v !== 'door') delete rs[st.row].hinge;
        }),
    },
    {
      kind: 'length',
      label: 'Item Height',
      value: Math.round(hs[st.row] * 16) / 16,
      min: 1,
      max: top - y0,
      set: (v) =>
        editRows((rs) => {
          rs[st.row].h = Math.max(1, v);
          // Something has to take up the rest: the lowest other flexible row, else the bottom row.
          if (rs.every((x) => x.h !== undefined)) {
            const j = st.row === rs.length - 1 ? rs.length - 2 : rs.length - 1;
            if (j >= 0) delete rs[j].h;
          }
        }),
    },
    {
      kind: 'number',
      label: 'Items Across',
      value: Math.max(1, sel.n ?? 1),
      min: 1,
      max: 6,
      step: 1,
      set: (v) =>
        editRows((rs) => {
          const n = Math.max(1, Math.min(6, Math.round(v)));
          if (n === 1) delete rs[st.row].n;
          else rs[st.row].n = n;
        }),
    },
  ];
  if (sel.type === 'door' && Math.max(1, sel.n ?? 1) === 1) {
    fields.push({
      kind: 'select',
      label: 'Hinge (single door)',
      value: sel.hinge ?? propsOf(o).hinge ?? 'right',
      options: [
        { value: 'left', label: 'Auto Left' },
        { value: 'right', label: 'Auto Right' },
      ],
      set: (v) => editRows((rs) => (rs[st.row].hinge = v as 'left' | 'right')),
    });
  }
  // Each door or drawer item can have its own style [M p.676]; Default follows the Door/Drawer panel.
  const isDoor = sel.type === 'door' || sel.type === 'door-left' || sel.type === 'door-right' || sel.type === 'double-door';
  const isDrawer = sel.type === 'drawer' || sel.type === 'false-drawer';
  if (isDoor || isDrawer) {
    const own = doorStyleOf(plan, o);
    const cabStyle = isDoor ? own : drawerStyleOf(plan, o);
    const choices = DOOR_STYLES.filter((x) => x.value !== 'open' && (isDoor || x.value !== 'glass'));
    fields.push({
      kind: 'select',
      label: isDoor ? 'Door Style' : 'Drawer Style',
      value: sel.style ?? '',
      options: [{ value: '', label: `Default (${labelOfOption(DOOR_STYLES, cabStyle)})` }, ...choices],
      set: (v) =>
        editRows((rs) => {
          if (v) rs[st.row].style = v as DoorStyle;
          else delete rs[st.row].style;
        }),
    });
  }
  const box = el('div', 'cab-face-props');
  const title = el('div', 'cab-heading', `Selected Item ${st.row + 1}: ${rowName(sel)}`);
  box.append(title);
  app.ui.renderFields(box, fields);
  root.append(box);
}

/** For tests: the selection state. */
export const __faceState = state;
