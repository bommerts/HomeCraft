// The Layout workspace: the page list (page 0, the page template, then the
// numbered pages, with thumbnails) with the selected item's (or the page's)
// properties below it on the left, and the page canvas on the right (vector
// SVG preview with zoom and pan; select, move and resize items with handles,
// snapping to the margins, title strip and other items). The layout's own
// tools draw text, callouts, manual dimensions, lines, arrows, boxes,
// circles, revision clouds and layout tables on the page; views sent to
// layout are attached to the pointer and clicked into place.

import type { App } from '../../core/app';
import { schedules, type Field, type PropSection } from '../../core/registry';
import { renderSections } from '../../core/ui/fields';
import * as A from './actions';
import { currentPose, toJpegDataUrl } from './capture';
import { composeSheet, MASTER_PREFIX, type ComposedGroup, type ComposedSheet } from './compose';
import { composeContext } from './context';
import * as D from './dialogs';
import type { Rect } from './elements';
import { linkedSize, linkedState } from './linked';
import { isTwoPoint, ITEM_LABELS, LINE_WEIGHTS, layoutId, planTitleFor, type CalloutItem, type DimItem, type ImageItem, type Sheet, type SheetItem, type TableItem, type TextItem } from './model';
import { PAPERS, scaleById, sheetSize, type Orientation, type PaperId } from './paper';
import { scheduleSpecDialog } from './spec-dialog';
import {
  beginLayoutPreview,
  cancelLayoutPreview,
  currentSheet,
  editingMaster,
  editLayout,
  endLayoutPreview,
  findItem,
  getLayout,
  MASTER_ID,
  previewLayout,
  selectItem,
  selectedItem,
  setCurrentSheet,
  setLayoutImage,
  setPlacer,
} from './state';
import { svgFragment } from './svg';

const SVGNS = 'http://www.w3.org/2000/svg';
const PAD = 36;
const HANDLE = 8;
const SNAP_PX = 7;
/** Layout snap grid: 1/16" [M p.122]. */
const GRID = 1 / 16;

export type ToolMode = 'select' | 'text' | 'line' | 'arrow' | 'rect' | 'circle' | 'cloud' | 'dim' | 'callout' | 'pageTable' | 'revisionTable';
type HandleId = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w' | 'a' | 'b' | 'o';
interface P {
  x: number;
  y: number;
}

interface Drag {
  kind: 'move' | 'resize' | 'pan-plan' | 'draw' | 'scroll';
  id?: string;
  handle?: HandleId;
  start: P;
  client: P;
  orig?: SheetItem;
  origBounds?: Rect;
  scroll?: P;
  end?: P;
  started: boolean;
  /** Drawing by clicks: the first click set `start`, the next one finishes. */
  click?: boolean;
}

/** Tools drawn by dragging (two points or a box); the others place with a click. */
const DRAG_TOOLS = new Set<ToolMode>(['line', 'arrow', 'rect', 'circle', 'cloud', 'dim']);

const DEFAULT_HINT = 'Layout: send views to the page from the plan or 3D (Send to Layout); Page Up / Page Down change pages.';

const HINTS: Record<ToolMode, string> = {
  select: '',
  text: 'Click on the page to place a text box. Esc to cancel.',
  line: 'Click the start and end of the line, or drag (Shift: 45° steps).',
  arrow: 'Click the tail and then the head of the arrow, or drag (Shift: 45° steps).',
  rect: 'Click two opposite corners of the box, or drag.',
  circle: 'Click two opposite corners of the circle or oval, or drag (Shift: circle).',
  cloud: 'Click two opposite corners around the change, or drag, to draw a revision cloud.',
  dim: 'Click the two points to dimension, or drag between them (Shift: 45° steps). Over a view the dimension measures at its scale.',
  callout: 'Click on the page to place a callout.',
  pageTable: 'Click on the page to place the Layout Page Table.',
  revisionTable: 'Click on the page to place the Layout Revision Table.',
};

/** Plan tools chosen in the layout tab and the layout tool that does their job. */
const PLAN_TOOL_MAP: Record<string, ToolMode> = {
  'dim-manual': 'dim',
  'dim-end-to-end': 'dim',
  'dim-interior': 'dim',
  'dim-tape': 'dim',
  text: 'text',
  label: 'text',
  callout: 'callout',
  arrow: 'arrow',
  'revision-cloud': 'cloud',
  'cad-line': 'line',
  'cad-polyline': 'line',
  'cad-rect': 'rect',
  'cad-circle': 'circle',
  'cad-arc': 'circle',
};

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

const ICONS: Record<string, string> = {
  add: '<svg viewBox="0 0 16 16"><path d="M8 3v10 M3 8h10" stroke="currentColor" stroke-width="1.5"/></svg>',
  dup: '<svg viewBox="0 0 16 16"><path d="M5.5 5.5h8v8h-8z M3 10.5H2.5v-8h8V3" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>',
  up: '<svg viewBox="0 0 16 16"><path d="m4 9.5 4-4 4 4" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>',
  down: '<svg viewBox="0 0 16 16"><path d="m4 6.5 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>',
  del: '<svg viewBox="0 0 16 16"><path d="M3 4.5h10 M6.5 4.5V2.8h3v1.7 M4.5 4.5l.7 9h5.6l.7-9" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>',
};

function iconButton(icon: string, label: string, onClick: () => void): HTMLButtonElement {
  const b = h('button', 'lay-btn');
  b.type = 'button';
  b.title = label;
  b.innerHTML = ICONS[icon] ?? '';
  b.setAttribute('aria-label', label);
  b.addEventListener('click', () => {
    onClick();
    b.blur();
  });
  return b;
}

let clipboard: SheetItem | null = null;

export class LayoutView {
  readonly root: HTMLElement;
  private listEl: HTMLElement;
  private scrollEl: HTMLElement;
  private pageEl: HTMLElement;
  private svgEl: SVGSVGElement;
  private paperRect: SVGRectElement;
  private ovlEl: SVGSVGElement;
  private propsEl: HTMLElement;
  private emptyEl: HTMLElement;
  private ppi = 48;
  private fit = true;
  private composed: ComposedSheet | null = null;
  private groupEls = new Map<string, { svg: string; el: SVGGElement; dx: number; dy: number }>();
  tool: ToolMode = 'select';
  private drag: Drag | null = null;
  private guides: { x?: number; y?: number }[] = [];
  private hoverId: string | null = null;
  private space = false;
  private renderPending = false;
  private propsDirty = true;
  private listSig = '';
  private shownSheet: string | null = null;
  private disposed = false;
  private ro: ResizeObserver;
  /** A view sent to layout, following the pointer until a click places it. */
  private placing: { item: SheetItem; sheetId: string; at: P | null } | null = null;
  private focusTextField = false;
  private onKeyUp = (e: KeyboardEvent): void => {
    if (e.key === ' ') this.space = false;
  };

  constructor(private app: App) {
    this.root = h('div', 'lay');
    // Page list
    const side = h('aside', 'lay-sheets');
    const head = h('div', 'lay-head');
    head.append(h('span', 'lay-title', 'Pages'));
    const hb = h('div', 'lay-head-btns');
    hb.append(
      iconButton('add', 'Insert page after', () => this.withSheet((s) => A.addSheet(app, 'Sheet', s.id), () => A.addSheet(app, 'Sheet'))),
      iconButton('dup', 'Duplicate page', () => this.withSheet((s) => A.duplicateSheet(app, s.id))),
      iconButton('up', 'Exchange with previous page', () => this.withSheet((s) => A.moveSheet(app, s.id, -1))),
      iconButton('down', 'Exchange with next page', () => this.withSheet((s) => A.moveSheet(app, s.id, 1))),
      iconButton('del', 'Delete page', () => this.withSheet((s) => void A.deleteSheet(app, s.id))),
    );
    head.append(hb);
    this.listEl = h('div', 'lay-sheet-list');

    // Canvas
    const main = h('section', 'lay-main');
    this.scrollEl = h('div', 'lay-scroll');
    const wrap = h('div', 'lay-wrap');
    this.pageEl = h('div', 'lay-page');
    this.svgEl = document.createElementNS(SVGNS, 'svg');
    this.svgEl.setAttribute('class', 'lay-svg');
    this.svgEl.setAttribute('font-family', 'Helvetica, Arial, sans-serif');
    this.paperRect = document.createElementNS(SVGNS, 'rect');
    this.paperRect.setAttribute('fill', '#ffffff');
    this.svgEl.append(this.paperRect);
    this.ovlEl = document.createElementNS(SVGNS, 'svg');
    this.ovlEl.setAttribute('class', 'lay-ovl');
    this.pageEl.append(this.svgEl, this.ovlEl);
    wrap.append(this.pageEl);
    this.scrollEl.append(wrap);
    this.emptyEl = h('div', 'lay-empty');
    const card = h('div', 'lay-empty-card');
    card.append(h('h3', '', 'No layout pages yet'));
    card.append(h('p', 'muted', 'Layout pages hold scaled floor plans, elevations, 3D views, schedules and notes inside a border with a title block, ready to print or save as PDF. Use File > Send to Layout (Ctrl+U) in a plan or 3D view to send it here.'));
    const cta = h('button', 'primary', 'Create Default Pages');
    cta.type = 'button';
    cta.addEventListener('click', () => app.runCommand('layout.defaultSheets'));
    const blank = h('button', '', 'New Blank Page');
    blank.type = 'button';
    blank.addEventListener('click', () => A.addSheet(app));
    const row = h('div', 'lay-empty-btns');
    row.append(cta, blank);
    card.append(row);
    this.emptyEl.append(card);
    main.append(this.scrollEl, this.emptyEl);

    // Properties (below the page list)
    this.propsEl = h('div', 'lay-props');
    this.propsEl.addEventListener('focusout', () => {
      setTimeout(() => {
        if (this.propsDirty && !this.propsEl.contains(document.activeElement)) this.renderProps();
      }, 0);
    });

    side.append(head, this.listEl, this.propsEl);
    this.root.append(side, main);

    const sc = this.scrollEl;
    sc.addEventListener('pointerdown', (e) => this.onDown(e));
    sc.addEventListener('pointermove', (e) => this.onMove(e));
    sc.addEventListener('pointerup', (e) => this.onUp(e));
    sc.addEventListener('pointercancel', (e) => this.onUp(e));
    sc.addEventListener('pointerleave', () => {
      if (this.placing) {
        this.placing.at = null;
        this.renderOverlay();
      }
    });
    sc.addEventListener('dblclick', (e) => this.onDblClick(e));
    sc.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    sc.addEventListener('contextmenu', (e) => e.preventDefault());
    window.addEventListener('keyup', this.onKeyUp);
    this.ro = new ResizeObserver(() => {
      if (this.fit) this.fitView();
    });
    this.ro.observe(sc);
  }

  dispose(): void {
    this.disposed = true;
    if (this.drag?.started && this.drag.kind !== 'scroll' && this.drag.kind !== 'draw') cancelLayoutPreview(this.app);
    this.drag = null;
    if (this.placing) this.finishPlacing(null);
    this.ro.disconnect();
    window.removeEventListener('keyup', this.onKeyUp);
    this.app.ui.setHint('');
  }

  private withSheet(fn: (s: Sheet) => void, none?: () => void): void {
    const s = currentSheet(this.app);
    if (s && s.id !== MASTER_ID) fn(s);
    else none?.();
  }

  // ---------------------------------------------------------------- rendering

  /** Something changed (plan, layout state): re-render soon. */
  invalidate(props = true): void {
    if (props) this.propsDirty = true;
    if (this.renderPending || this.disposed) return;
    this.renderPending = true;
    setTimeout(() => {
      this.renderPending = false;
      if (!this.disposed) this.render();
    }, 0);
  }

  render(): void {
    const app = this.app;
    const sheet = currentSheet(app);
    this.renderList(sheet);
    if (!sheet) {
      this.composed = null;
      this.scrollEl.hidden = true;
      this.emptyEl.hidden = false;
      this.renderPropsIfFree();
      return;
    }
    this.scrollEl.hidden = false;
    this.emptyEl.hidden = true;
    if (this.shownSheet !== sheet.id) {
      this.shownSheet = sheet.id;
      this.fit = true;
    }
    const sheets = getLayout(app).sheets;
    const idx = sheets.indexOf(sheets.find((s) => s.id === sheet.id)!);
    // Linked views are requested (rendered in the background) only while nothing is being dragged.
    const ctx = composeContext(app, { screen: true, request: !this.drag?.started });
    this.composed = composeSheet(ctx, sheet, idx + 1, sheets.length, { master: sheet.id === MASTER_ID });
    const c = this.composed;
    if (this.fit) this.ppi = this.fitPpi(c.w, c.h);
    this.layoutPage();
    // Groups: re-use DOM for unchanged items; moves only change a transform.
    const seen = new Set<string>();
    let prev: Element = this.paperRect;
    for (const g of c.groups) {
      const key = g.id;
      seen.add(key);
      const frag = svgFragment(g.elements, { idPrefix: `k${key.replace(/[^A-Za-z0-9_-]/g, '')}_` });
      let entry = this.groupEls.get(key);
      if (!entry) {
        const el = document.createElementNS(SVGNS, 'g');
        el.innerHTML = frag;
        entry = { svg: frag, el, dx: NaN, dy: NaN };
        this.groupEls.set(key, entry);
      } else if (entry.svg !== frag) {
        entry.el.innerHTML = frag;
        entry.svg = frag;
      }
      if (entry.dx !== g.dx || entry.dy !== g.dy) {
        entry.el.setAttribute('transform', `translate(${g.dx * 72} ${g.dy * 72})`);
        entry.dx = g.dx;
        entry.dy = g.dy;
      }
      // Page template items are drawn faded while another page is edited.
      entry.el.setAttribute('opacity', key.startsWith(MASTER_PREFIX) ? '0.55' : '1');
      if (prev.nextSibling !== entry.el) prev.after(entry.el);
      prev = entry.el;
    }
    for (const [k, v] of this.groupEls) {
      if (!seen.has(k)) {
        v.el.remove();
        this.groupEls.delete(k);
      }
    }
    this.renderOverlay();
    this.renderPropsIfFree();
    this.showHint();
  }

  private layoutPage(): void {
    const c = this.composed;
    if (!c) return;
    const w = Math.round(c.w * this.ppi);
    const hh = Math.round(c.h * this.ppi);
    this.pageEl.style.width = `${w}px`;
    this.pageEl.style.height = `${hh}px`;
    for (const s of [this.svgEl, this.ovlEl]) {
      s.setAttribute('width', String(w));
      s.setAttribute('height', String(hh));
    }
    this.svgEl.setAttribute('viewBox', `0 0 ${c.w * 72} ${c.h * 72}`);
    this.paperRect.setAttribute('width', String(c.w * 72));
    this.paperRect.setAttribute('height', String(c.h * 72));
  }

  private fitPpi(w: number, hh: number): number {
    const r = this.scrollEl.getBoundingClientRect();
    if (r.width < 50 || r.height < 50) return this.ppi;
    return Math.max(4, Math.min((r.width - PAD * 2) / w, (r.height - PAD * 2) / hh));
  }

  fitView(): void {
    this.fit = true;
    if (this.composed) {
      this.ppi = this.fitPpi(this.composed.w, this.composed.h);
      this.layoutPage();
      this.renderOverlay();
    }
  }

  zoomBy(f: number, at?: { clientX: number; clientY: number }): void {
    if (!this.composed) return;
    const r = this.scrollEl.getBoundingClientRect();
    const cx = at?.clientX ?? r.left + r.width / 2;
    const cy = at?.clientY ?? r.top + r.height / 2;
    const before = this.toPaper(cx, cy);
    this.fit = false;
    this.ppi = Math.max(4, Math.min(600, this.ppi * f));
    this.layoutPage();
    const pr = this.pageEl.getBoundingClientRect();
    this.scrollEl.scrollLeft += pr.left + before.x * this.ppi - cx;
    this.scrollEl.scrollTop += pr.top + before.y * this.ppi - cy;
    this.renderOverlay();
  }

  private toPaper(clientX: number, clientY: number): P {
    const r = this.pageEl.getBoundingClientRect();
    return { x: (clientX - r.left) / this.ppi, y: (clientY - r.top) / this.ppi };
  }

  /** A schematic thumbnail of a page: border, title strip and its items' frames. */
  private thumb(s: Sheet, size: number): HTMLElement {
    const { w, h: hh } = sheetSize(s.paper, s.orientation);
    const k = size / Math.max(w, hh);
    const box = h('span', 'lay-sheet-thumb');
    box.style.width = `${Math.round(w * k)}px`;
    box.style.height = `${Math.round(hh * k)}px`;
    const frame = composeSheet(composeContext(this.app, { request: false }), { ...s, items: [] }, 1, 1);
    const parts: string[] = [];
    const rect = (r: Rect, cls: string): void => {
      parts.push(`<rect class="${cls}" x="${(r.x * k).toFixed(1)}" y="${(r.y * k).toFixed(1)}" width="${Math.max(0.6, r.w * k).toFixed(1)}" height="${Math.max(0.6, r.h * k).toFixed(1)}"/>`);
    };
    rect(frame.border, 'tb');
    if (frame.strip) rect(frame.strip, 'ts');
    const items = s.id === MASTER_ID ? s.items : [...(s.noMaster ? [] : getLayout(this.app).master ?? []), ...s.items];
    for (const it of items) {
      const r = { x: Math.min(it.x, it.x + it.w), y: Math.min(it.y, it.y + it.h), w: Math.abs(it.w), h: Math.abs(it.h) };
      const cls = it.kind === 'plan' || it.kind === 'elevation' ? 'tv' : it.kind === 'view3d' || it.kind === 'image' ? 'tp' : it.kind === 'schedule' || it.kind === 'table' ? 'tt' : 'tc';
      rect(r, cls);
    }
    box.innerHTML = `<svg width="100%" height="100%" viewBox="0 0 ${(w * k).toFixed(1)} ${(hh * k).toFixed(1)}">${parts.join('')}</svg>`;
    return box;
  }

  private renderList(current: Sheet | null): void {
    const layout = getLayout(this.app);
    const sheets = layout.sheets;
    const itemSig = (s: Sheet): string => s.items.map((i) => `${i.kind}${Math.round(i.x * 4)},${Math.round(i.y * 4)},${Math.round(i.w * 4)},${Math.round(i.h * 4)}`).join(';');
    const sig = `${current?.id}|${(layout.master ?? []).length}|${sheets.map((s) => `${s.id}:${s.number}:${s.name}:${s.paper}:${s.orientation}:${s.noMaster ? 1 : 0}:${itemSig(s)}`).join('|')}`;
    if (sig === this.listSig) return;
    this.listSig = sig;
    this.listEl.replaceChildren();
    const row = (s: Sheet, meta: string, title: string): HTMLButtonElement => {
      const b = h('button', 'lay-sheet' + (s.id === current?.id ? ' active' : '') + (s.id === MASTER_ID ? ' master' : ''));
      b.type = 'button';
      const text = h('span', 'lay-sheet-text');
      text.append(h('span', 'lay-sheet-num', s.number), h('span', 'lay-sheet-name', s.name), h('span', 'lay-sheet-meta', meta));
      b.append(this.thumb(s, 30), text);
      b.title = title;
      b.addEventListener('click', () => {
        setCurrentSheet(s.id);
        b.blur();
      });
      return b;
    };
    if (sheets.length || (layout.master ?? []).length) {
      const m = A.masterAsSheet(this.app);
      this.listEl.append(row(m, `Page template · ${m.items.length} item${m.items.length === 1 ? '' : 's'}`, 'Page 0: items drawn on every page (title block art, border, logo, notes)'));
    }
    for (const s of sheets) {
      const b = row(s, `${PAPERS.find((p) => p.id === s.paper)?.label.replace(/\s*\(.*\)/, '') ?? s.paper} · ${s.items.length} item${s.items.length === 1 ? '' : 's'}`, 'Click to open; double-click for Layout Page Information');
      b.addEventListener('dblclick', () => void D.pageInfoDialog(this.app, s.id));
      this.listEl.append(b);
    }
    if (!sheets.length) this.listEl.append(h('p', 'muted lay-hint', 'No pages. Use Create Default Pages or + to add one.'));
  }

  // ---------------------------------------------------------------- overlay

  private group(id: string | null | undefined): ComposedGroup | undefined {
    return id ? this.composed?.groups.find((g) => g.id === id) : undefined;
  }

  private handles(g: ComposedGroup): { id: HandleId; x: number; y: number }[] {
    const it = g.item!;
    if (isTwoPoint(it.kind)) {
      const out: { id: HandleId; x: number; y: number }[] = [
        { id: 'a', x: it.x, y: it.y },
        { id: 'b', x: it.x + it.w, y: it.y + it.h },
      ];
      if (it.kind === 'dim') {
        const o = dimOffsetPoint(it);
        out.push({ id: 'o', x: o.x, y: o.y });
      }
      return out;
    }
    const b = g.bounds;
    const xm = b.x + b.w / 2;
    const ym = b.y + b.h / 2;
    if (it.kind === 'schedule' || it.kind === 'text' || it.kind === 'table') {
      return [
        { id: 'w', x: b.x, y: ym },
        { id: 'e', x: b.x + b.w, y: ym },
        ...(it.kind === 'schedule' ? [{ id: 's' as HandleId, x: xm, y: b.y + b.h }] : []),
      ];
    }
    return [
      { id: 'nw', x: b.x, y: b.y },
      { id: 'n', x: xm, y: b.y },
      { id: 'ne', x: b.x + b.w, y: b.y },
      { id: 'e', x: b.x + b.w, y: ym },
      { id: 'se', x: b.x + b.w, y: b.y + b.h },
      { id: 's', x: xm, y: b.y + b.h },
      { id: 'sw', x: b.x, y: b.y + b.h },
      { id: 'w', x: b.x, y: ym },
    ];
  }

  private renderOverlay(): void {
    const c = this.composed;
    if (!c) return;
    const k = this.ppi;
    const px = (v: number): string => (Math.round(v * k * 10) / 10).toString();
    const parts: string[] = [];
    const sel = selectedItem(this.app);
    const accent = '#2f7de1';
    // Frames of borderless plan and elevation views (screen only).
    for (const g of c.groups) {
      if ((g.item?.kind === 'plan' || g.item?.kind === 'elevation') && !g.item.border && g.id !== sel?.id) {
        const b = g.bounds;
        parts.push(`<rect x="${px(b.x)}" y="${px(b.y)}" width="${px(b.w)}" height="${px(b.h)}" fill="none" stroke="#9cbbe6" stroke-width="1" stroke-dasharray="5 4"/>`);
      }
    }
    // The drawable area of page 0 (screen only), so its border art lines up.
    if (editingMaster()) {
      const d = c.drawable;
      parts.push(`<rect x="${px(d.x)}" y="${px(d.y)}" width="${px(d.w)}" height="${px(d.h)}" fill="none" stroke="#b07a00" stroke-width="1" stroke-dasharray="2 4"/>`);
    }
    const hov = this.group(this.hoverId);
    if (hov && hov.id !== sel?.id && !this.drag) {
      const b = hov.extent;
      parts.push(`<rect x="${px(b.x)}" y="${px(b.y)}" width="${px(b.w)}" height="${px(b.h)}" fill="none" stroke="${accent}" stroke-opacity="0.45" stroke-width="1"/>`);
    }
    const g = this.group(sel?.id);
    if (g?.item) {
      if (isTwoPoint(g.item.kind)) {
        const it = g.item;
        parts.push(`<line x1="${px(it.x)}" y1="${px(it.y)}" x2="${px(it.x + it.w)}" y2="${px(it.y + it.h)}" stroke="${accent}" stroke-width="1" stroke-dasharray="4 3"/>`);
      } else {
        const b = g.bounds;
        parts.push(`<rect x="${px(b.x)}" y="${px(b.y)}" width="${px(b.w)}" height="${px(b.h)}" fill="none" stroke="${accent}" stroke-width="1.25"/>`);
        const e = g.extent;
        if (e.h > b.h + 1e-6 || e.w > b.w + 1e-6) parts.push(`<rect x="${px(e.x)}" y="${px(e.y)}" width="${px(e.w)}" height="${px(e.h)}" fill="none" stroke="${accent}" stroke-opacity="0.5" stroke-width="1" stroke-dasharray="3 3"/>`);
      }
      for (const hd of this.handles(g)) {
        const s = HANDLE;
        if (hd.id === 's' && g.item.kind === 'schedule') {
          // Chief's diamond Wrap Schedule handle.
          const cx = Math.round(hd.x * k);
          const cy = Math.round(hd.y * k);
          parts.push(`<path d="M${cx} ${cy - 6}L${cx + 6} ${cy}L${cx} ${cy + 6}L${cx - 6} ${cy}Z" fill="#ffffff" stroke="${accent}" stroke-width="1.25"/>`);
          continue;
        }
        if (hd.id === 'o') {
          parts.push(`<circle cx="${Math.round(hd.x * k)}" cy="${Math.round(hd.y * k)}" r="4.5" fill="#ffffff" stroke="${accent}" stroke-width="1.25"/>`);
          continue;
        }
        parts.push(`<rect x="${Math.round(hd.x * k - s / 2)}" y="${Math.round(hd.y * k - s / 2)}" width="${s}" height="${s}" fill="#ffffff" stroke="${accent}" stroke-width="1.25"/>`);
      }
    }
    for (const gd of this.guides) {
      if (gd.x !== undefined) parts.push(`<line x1="${px(gd.x)}" y1="0" x2="${px(gd.x)}" y2="${px(c.h)}" stroke="#e0368a" stroke-width="1" stroke-dasharray="4 3"/>`);
      if (gd.y !== undefined) parts.push(`<line x1="0" y1="${px(gd.y)}" x2="${px(c.w)}" y2="${px(gd.y)}" stroke="#e0368a" stroke-width="1" stroke-dasharray="4 3"/>`);
    }
    const d = this.drag;
    if (d?.kind === 'draw' && d.end && d.started) {
      const a = d.start;
      const b = d.end;
      if (this.tool === 'line' || this.tool === 'arrow' || this.tool === 'dim') parts.push(`<line x1="${px(a.x)}" y1="${px(a.y)}" x2="${px(b.x)}" y2="${px(b.y)}" stroke="${accent}" stroke-width="1.5"/>`);
      else if (this.tool === 'circle') parts.push(`<ellipse cx="${px((a.x + b.x) / 2)}" cy="${px((a.y + b.y) / 2)}" rx="${px(Math.abs(b.x - a.x) / 2)}" ry="${px(Math.abs(b.y - a.y) / 2)}" fill="rgba(47,125,225,0.08)" stroke="${accent}" stroke-width="1.5"/>`);
      else parts.push(`<rect x="${px(Math.min(a.x, b.x))}" y="${px(Math.min(a.y, b.y))}" width="${px(Math.abs(b.x - a.x))}" height="${px(Math.abs(b.y - a.y))}" fill="rgba(47,125,225,0.08)" stroke="${accent}" stroke-width="1.5"/>`);
    }
    // A sent view following the pointer.
    const pl = this.placing;
    if (pl?.at) {
      const r = this.placeRect(pl.item, pl.at);
      parts.push(`<rect x="${px(r.x)}" y="${px(r.y)}" width="${px(r.w)}" height="${px(r.h)}" fill="rgba(47,125,225,0.10)" stroke="${accent}" stroke-width="1.5" stroke-dasharray="6 4"/>`);
      parts.push(`<text x="${px(r.x) }" y="${Math.max(12, Math.round(r.y * k) - 6)}" font-size="12" fill="${accent}" font-family="Segoe UI, Arial, sans-serif">${escapeText(ITEM_LABELS[pl.item.kind])}: click to place</text>`);
    }
    this.ovlEl.innerHTML = parts.join('');
  }

  // ---------------------------------------------------------------- placing sent views

  /** Attach an item to the pointer; a click on the page places it (Esc places it where it is). */
  beginPlace(item: SheetItem, sheetId: string): boolean {
    if (this.disposed) return false;
    if (currentSheet(this.app)?.id !== sheetId) setCurrentSheet(sheetId);
    this.setTool('select');
    this.placing = { item, sheetId, at: null };
    this.showHint();
    this.scrollEl.style.cursor = 'copy';
    this.renderOverlay();
    return true;
  }

  /** Where an item being placed goes when the pointer is at p: centred on it, snapped, kept on the page. */
  private placeRect(item: SheetItem, p: P): Rect {
    const c = this.composed;
    const w = Math.abs(item.w);
    const hh = Math.abs(item.h);
    let x = Math.round((p.x - w / 2) / GRID) * GRID;
    let y = Math.round((p.y - hh / 2) / GRID) * GRID;
    if (c) {
      const a = c.drawable;
      x = Math.max(a.x, Math.min(a.x + a.w - w, x));
      y = Math.max(a.y, Math.min(a.y + a.h - hh, y));
    }
    return { x, y, w, h: hh };
  }

  private finishPlacing(at: P | null): void {
    const pl = this.placing;
    if (!pl) return;
    this.placing = null;
    this.showHint();
    this.scrollEl.style.cursor = '';
    if (this.disposed) {
      A.addItem(this.app, pl.item, pl.sheetId);
      return;
    }
    const item = { ...pl.item };
    if (at) {
      const r = this.placeRect(item, at);
      item.x = r.x;
      item.y = r.y;
    } else if (this.composed) {
      const a = this.composed.drawable;
      item.x = a.x + (a.w - Math.abs(item.w)) / 2;
      item.y = a.y + (a.h - Math.abs(item.h)) / 2;
    }
    A.addItem(this.app, item as SheetItem, pl.sheetId);
  }

  // ---------------------------------------------------------------- tools and input

  setTool(mode: ToolMode): void {
    this.tool = mode;
    this.scrollEl.style.cursor = mode === 'select' ? '' : 'crosshair';
    this.showHint();
    this.app.ui.rebuildChrome();
  }

  private lastHint = '';

  /** Put the layout's Active Status text in the status bar. */
  showHint(): void {
    const t = this.hint() ?? DEFAULT_HINT;
    if (t === this.lastHint) return;
    this.lastHint = t;
    this.app.ui.setHint(t);
  }

  /** Active Status text: placing a sent view, the active drawing tool, or the selection. */
  hint(): string | null {
    if (this.placing) return `Click on the page to place the ${ITEM_LABELS[this.placing.item.kind].toLowerCase()}. Esc places it in the middle of the page.`;
    if (this.tool !== 'select') return HINTS[this.tool];
    const sel = selectedItem(this.app);
    if (sel) return `${ITEM_LABELS[sel.kind]} selected: drag to move, handles resize; Delete removes it; double-click or Ctrl+E to edit.`;
    if (editingMaster()) return 'Page 0 (page template): what you draw here appears on every page.';
    return null;
  }

  /** A plan tool chosen while the layout is showing: run the layout's own version. */
  takeTool(id: string): boolean {
    const mode = PLAN_TOOL_MAP[id];
    if (!mode) return false;
    this.setTool(mode);
    return true;
  }

  private hitTest(p: P): ComposedGroup | null {
    const c = this.composed;
    if (!c) return null;
    const tol = 5 / this.ppi;
    for (let i = c.groups.length - 1; i >= 0; i--) {
      const g = c.groups[i];
      if (!g.item) continue;
      if (isTwoPoint(g.item.kind)) {
        const it = g.item;
        const segs: [P, P][] = [[{ x: it.x, y: it.y }, { x: it.x + it.w, y: it.y + it.h }]];
        if (it.kind === 'dim') {
          const o = dimLine(it);
          segs.push(o);
        }
        const wd = it.kind === 'line' ? it.weight / 25.4 / 2 : 0.02;
        if (segs.some(([a, b]) => segDist(p, a, b) <= tol + wd)) return g;
        if (it.kind === 'dim') {
          const e = g.extent;
          if (p.x >= e.x && p.x <= e.x + e.w && p.y >= e.y && p.y <= e.y + e.h && segDist(p, ...dimLine(it)) <= 0.25) return g;
        }
        continue;
      }
      const e = g.extent;
      if (p.x >= e.x - tol && p.x <= e.x + e.w + tol && p.y >= e.y - tol && p.y <= e.y + e.h + tol) return g;
    }
    return null;
  }

  private handleAt(clientX: number, clientY: number): HandleId | null {
    const sel = selectedItem(this.app);
    const g = this.group(sel?.id);
    if (!g?.item) return null;
    const p = this.toPaper(clientX, clientY);
    const tol = (HANDLE / 2 + 3) / this.ppi;
    for (const hd of this.handles(g)) if (Math.abs(p.x - hd.x) <= tol && Math.abs(p.y - hd.y) <= tol) return hd.id;
    return null;
  }

  /** Snap targets: border, drawable area, title strip, other items. */
  private targets(excludeId?: string): { xs: number[]; ys: number[] } {
    const c = this.composed!;
    const xs: number[] = [];
    const ys: number[] = [];
    const add = (r: Rect, centre = true): void => {
      xs.push(r.x, r.x + r.w);
      ys.push(r.y, r.y + r.h);
      if (centre) {
        xs.push(r.x + r.w / 2);
        ys.push(r.y + r.h / 2);
      }
    };
    add(c.drawable);
    add(c.border, false);
    if (c.strip) add(c.strip, false);
    for (const g of c.groups) if (g.id !== excludeId && g.id !== '__frame') add(g.bounds);
    return { xs, ys };
  }

  private snapAxis(values: number[], targets: number[]): { d: number; at: number } | null {
    const tol = SNAP_PX / this.ppi;
    let best: { d: number; at: number } | null = null;
    for (const v of values) {
      for (const t of targets) {
        const d = t - v;
        if (Math.abs(d) <= tol && (!best || Math.abs(d) < Math.abs(best.d))) best = { d, at: t };
      }
    }
    return best;
  }

  private snapPoint(p: P, excludeId?: string, free = false): P {
    this.guides = [];
    if (free || !this.composed) return p;
    const t = this.targets(excludeId);
    const sx = this.snapAxis([p.x], t.xs);
    const sy = this.snapAxis([p.y], t.ys);
    if (sx) this.guides.push({ x: sx.at });
    if (sy) this.guides.push({ y: sy.at });
    return { x: sx ? p.x + sx.d : Math.round(p.x / GRID) * GRID, y: sy ? p.y + sy.d : Math.round(p.y / GRID) * GRID };
  }

  private onDown(e: PointerEvent): void {
    if (!this.composed) return;
    try {
      this.scrollEl.setPointerCapture(e.pointerId);
    } catch {
      // synthetic event
    }
    const client = { x: e.clientX, y: e.clientY };
    if (e.button === 1 || e.button === 2 || (e.button === 0 && this.space)) {
      this.drag = { kind: 'scroll', start: { x: 0, y: 0 }, client, scroll: { x: this.scrollEl.scrollLeft, y: this.scrollEl.scrollTop }, started: false };
      return;
    }
    if (e.button !== 0) return;
    const p = this.toPaper(e.clientX, e.clientY);
    if (this.placing) {
      this.finishPlacing(p);
      return;
    }
    if (this.drag?.kind === 'draw' && this.drag.click) {
      // Second click of a click-click drawing.
      const d = this.drag;
      let q = this.snapPoint(p, undefined, e.altKey);
      if ((this.tool === 'line' || this.tool === 'arrow' || this.tool === 'dim') && e.shiftKey) q = constrain45(d.start, q);
      d.end = q;
      this.drag = null;
      this.guides = [];
      this.finishDraw(d);
      this.invalidate();
      return;
    }
    if (this.tool === 'text' || this.tool === 'callout' || this.tool === 'pageTable' || this.tool === 'revisionTable') {
      const q = this.snapPoint(p, undefined, e.altKey);
      this.guides = [];
      this.placeClickTool(this.tool, q);
      return;
    }
    if (DRAG_TOOLS.has(this.tool)) {
      const q = this.snapPoint(p, undefined, e.altKey);
      this.drag = { kind: 'draw', start: q, end: q, client, started: false };
      return;
    }
    const hd = this.handleAt(e.clientX, e.clientY);
    const sel = selectedItem(this.app);
    if (hd && sel) {
      this.drag = { kind: 'resize', id: sel.id, handle: hd, start: p, client, orig: JSON.parse(JSON.stringify(sel)), origBounds: this.group(sel.id)!.bounds, started: false };
      return;
    }
    const hit = this.hitTest(p);
    if (hit?.item) {
      selectItem(hit.id);
      const kind = e.altKey && hit.item.kind === 'plan' ? 'pan-plan' : 'move';
      this.drag = { kind, id: hit.id, start: p, client, orig: JSON.parse(JSON.stringify(hit.item)), origBounds: hit.bounds, started: false };
    } else {
      selectItem(null);
      this.drag = { kind: 'scroll', start: p, client, scroll: { x: this.scrollEl.scrollLeft, y: this.scrollEl.scrollTop }, started: false };
    }
  }

  /** Tools that place an item with one click. */
  private placeClickTool(mode: ToolMode, q: P): void {
    const app = this.app;
    const sheet = currentSheet(app);
    const font = sheet ? A.scheduleFontFor(sheet) : 8;
    let it: SheetItem | null = null;
    if (mode === 'text') {
      it = { id: layoutId('it'), kind: 'text', x: q.x, y: q.y, w: 3, h: 0.3, text: 'Text', fontSize: 12 } satisfies TextItem;
      this.focusTextField = true;
    } else if (mode === 'callout') {
      const d = 0.5;
      it = { id: layoutId('it'), kind: 'callout', shape: 'split', x: q.x - d / 2, y: q.y - d / 2, w: d, h: d, text: '1', sub: sheet && sheet.id !== MASTER_ID ? sheet.number : '', fontSize: 10, weight: 0.35 } satisfies CalloutItem;
    } else if (mode === 'pageTable' || mode === 'revisionTable') {
      it = { id: layoutId('it'), kind: 'table', table: mode === 'pageTable' ? 'pages' : 'revisions', x: q.x, y: q.y, w: mode === 'pageTable' ? 4.5 : 5, h: 1, fontSize: font, showTitle: true } satisfies TableItem;
    }
    if (it) A.addItem(app, it);
    this.setTool('select');
  }

  private onMove(e: PointerEvent): void {
    const d = this.drag;
    if (this.placing && !d) {
      this.placing.at = this.toPaper(e.clientX, e.clientY);
      this.renderOverlay();
      return;
    }
    if (!d) {
      this.updateHover(e);
      return;
    }
    if (!d.started) {
      if (Math.hypot(e.clientX - d.client.x, e.clientY - d.client.y) < 3) return;
      d.started = true;
      if (d.kind === 'move' || d.kind === 'resize' || d.kind === 'pan-plan') beginLayoutPreview(this.app);
    }
    const p = this.toPaper(e.clientX, e.clientY);
    switch (d.kind) {
      case 'scroll':
        this.scrollEl.scrollLeft = d.scroll!.x - (e.clientX - d.client.x);
        this.scrollEl.scrollTop = d.scroll!.y - (e.clientY - d.client.y);
        return;
      case 'draw': {
        let q = this.snapPoint(p, undefined, e.altKey);
        if ((this.tool === 'line' || this.tool === 'arrow' || this.tool === 'dim') && e.shiftKey) q = constrain45(d.start, q);
        if (this.tool === 'circle' && e.shiftKey) {
          const s = Math.max(Math.abs(q.x - d.start.x), Math.abs(q.y - d.start.y));
          q = { x: d.start.x + Math.sign(q.x - d.start.x || 1) * s, y: d.start.y + Math.sign(q.y - d.start.y || 1) * s };
        }
        d.end = q;
        this.renderOverlay();
        return;
      }
      case 'move':
        this.dragMove(d, p, e);
        return;
      case 'resize':
        this.dragResize(d, p, e);
        return;
      case 'pan-plan': {
        const o = d.orig;
        if (o?.kind !== 'plan') return;
        const s = scaleById(o.scale).ratio;
        previewLayout(this.app, (l) => {
          const f = findItem(l, d.id!);
          if (f?.item.kind === 'plan') {
            f.item.cx = o.cx - (p.x - d.start.x) / s;
            f.item.cy = o.cy - (p.y - d.start.y) / s;
          }
        });
        return;
      }
    }
  }

  private dragMove(d: Drag, p: P, e: PointerEvent): void {
    const o = d.orig!;
    const b = d.origBounds!;
    let dx = p.x - d.start.x;
    let dy = p.y - d.start.y;
    if (e.shiftKey) {
      if (Math.abs(dx) > Math.abs(dy)) dy = 0;
      else dx = 0;
    }
    this.guides = [];
    if (!e.altKey) {
      const t = this.targets(o.id);
      const sx = e.shiftKey && dx === 0 ? null : this.snapAxis([b.x + dx, b.x + b.w / 2 + dx, b.x + b.w + dx], t.xs);
      const sy = e.shiftKey && dy === 0 ? null : this.snapAxis([b.y + dy, b.y + b.h / 2 + dy, b.y + b.h + dy], t.ys);
      if (sx) {
        dx += sx.d;
        this.guides.push({ x: sx.at });
      } else if (!(e.shiftKey && dx === 0)) dx = Math.round((o.x + dx) / GRID) * GRID - o.x;
      if (sy) {
        dy += sy.d;
        this.guides.push({ y: sy.at });
      } else if (!(e.shiftKey && dy === 0)) dy = Math.round((o.y + dy) / GRID) * GRID - o.y;
    }
    previewLayout(this.app, (l) => {
      const f = findItem(l, d.id!);
      if (!f) return;
      f.item.x = o.x + dx;
      f.item.y = o.y + dy;
    });
  }

  private dragResize(d: Drag, p: P, e: PointerEvent): void {
    const o = d.orig!;
    const b = d.origBounds!;
    const hd = d.handle!;
    this.guides = [];
    if (isTwoPoint(o.kind)) {
      if (hd === 'o' && o.kind === 'dim') {
        // Offset: the pointer's distance from the measured line, along its normal.
        const len = Math.hypot(o.w, o.h) || 1;
        const nx = o.h / len;
        const ny = -o.w / len;
        let off = (p.x - o.x) * nx + (p.y - o.y) * ny;
        if (!e.altKey) off = Math.round(off / GRID) * GRID;
        previewLayout(this.app, (l) => {
          const f = findItem(l, o.id);
          if (f?.item.kind === 'dim') f.item.offset = off;
        });
        return;
      }
      let q = this.snapPoint(p, o.id, e.altKey);
      const ax = o.x;
      const ay = o.y;
      const bx = o.x + o.w;
      const by = o.y + o.h;
      if (e.shiftKey) q = constrain45(hd === 'a' ? { x: bx, y: by } : { x: ax, y: ay }, q);
      previewLayout(this.app, (l) => {
        const f = findItem(l, o.id);
        if (!f) return;
        if (hd === 'a') Object.assign(f.item, { x: q.x, y: q.y, w: bx - q.x, h: by - q.y });
        else Object.assign(f.item, { w: q.x - ax, h: q.y - ay });
      });
      return;
    }
    if (o.kind === 'schedule' && hd === 's') {
      // Wrap Schedule handle: drag up to wrap into side-by-side tables, down to unwrap.
      const wrap = Math.max(0.75, p.y - b.y);
      previewLayout(this.app, (l) => {
        const f = findItem(l, o.id);
        if (f?.item.kind !== 'schedule') return;
        if (wrap >= (o.wrap ?? Infinity) + 0.01 || (!o.wrap && wrap >= b.h - 0.05)) delete f.item.wrap;
        else f.item.wrap = wrap;
      });
      return;
    }
    const t = this.targets(o.id);
    const snapX = (v: number): number => {
      if (e.altKey) return v;
      const s = this.snapAxis([v], t.xs);
      if (s) {
        this.guides.push({ x: s.at });
        return v + s.d;
      }
      return Math.round(v / GRID) * GRID;
    };
    const snapY = (v: number): number => {
      if (e.altKey) return v;
      const s = this.snapAxis([v], t.ys);
      if (s) {
        this.guides.push({ y: s.at });
        return v + s.d;
      }
      return Math.round(v / GRID) * GRID;
    };
    let x0 = b.x;
    let y0 = b.y;
    let x1 = b.x + b.w;
    let y1 = b.y + b.h;
    if (hd.includes('w')) x0 = snapX(p.x);
    if (hd.includes('e')) x1 = snapX(p.x);
    if (hd.includes('n')) y0 = snapY(p.y);
    if (hd.includes('s')) y1 = snapY(p.y);
    const min = 0.25;
    if (x1 - x0 < min) hd.includes('w') ? (x0 = x1 - min) : (x1 = x0 + min);
    if (y1 - y0 < min) hd.includes('n') ? (y0 = y1 - min) : (y1 = y0 + min);
    const corner = hd.length === 2;
    if ((o.kind === 'image' || o.kind === 'callout' || ((o.kind === 'view3d' || o.kind === 'circle') && e.shiftKey)) && corner) {
      // Keep the aspect ratio from the opposite corner.
      const k = Math.max((x1 - x0) / b.w, (y1 - y0) / b.h);
      const w = b.w * k;
      const hh = b.h * k;
      if (hd.includes('w')) x0 = x1 - w;
      else x1 = x0 + w;
      if (hd.includes('n')) y0 = y1 - hh;
      else y1 = y0 + hh;
    }
    previewLayout(this.app, (l) => {
      const f = findItem(l, o.id);
      if (!f) return;
      const it = f.item;
      it.x = x0;
      if (it.kind === 'schedule' && o.kind === 'schedule') {
        // A wrapped schedule's width is per table.
        const tables = Math.max(1, Math.round((b.w + 0.25) / (o.w + 0.25)));
        it.w = Math.max(0.5, (x1 - x0 - 0.25 * (tables - 1)) / tables);
      } else it.w = x1 - x0;
      if (it.kind !== 'schedule' && it.kind !== 'text' && it.kind !== 'table') {
        it.y = y0;
        it.h = y1 - y0;
      }
      if ((it.kind === 'plan' && o.kind === 'plan') || (it.kind === 'elevation' && o.kind === 'elevation')) {
        // Crop: the drawing stays where it is on the paper.
        const s = scaleById(o.scale).ratio;
        it.cx = o.cx + (x0 + x1 - (b.x * 2 + b.w)) / 2 / s;
        it.cy = o.cy + ((it.kind === 'elevation' ? -1 : 1) * (y0 + y1 - (b.y * 2 + b.h))) / 2 / s;
      }
    });
  }

  private onUp(e: PointerEvent): void {
    try {
      if (this.scrollEl.hasPointerCapture(e.pointerId)) this.scrollEl.releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
    const d = this.drag;
    if (d?.kind === 'draw' && d.click) return;
    this.drag = null;
    this.guides = [];
    if (!d) return;
    if (d.started && (d.kind === 'move' || d.kind === 'resize' || d.kind === 'pan-plan')) {
      endLayoutPreview(this.app, d.kind === 'move' ? 'Move Layout Item' : d.kind === 'resize' ? 'Resize Layout Item' : 'Pan Layout View');
    } else if (d.kind === 'draw') {
      if (!d.started) {
        // A click without a drag: the next click sets the second point.
        this.drag = { ...d, started: true, click: true };
        return;
      }
      this.finishDraw(d);
    }
    this.invalidate();
  }

  private finishDraw(d: Drag): void {
    const a = d.start;
    let b = d.end ?? a;
    const tiny = Math.hypot(b.x - a.x, b.y - a.y) < 0.1;
    const id = layoutId('it');
    const box = (dw: number, dh: number): Rect => {
      if (tiny) b = { x: a.x + dw, y: a.y + dh };
      return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(b.x - a.x), h: Math.abs(b.y - a.y) };
    };
    switch (this.tool) {
      case 'line':
      case 'arrow':
        if (tiny) b = { x: a.x + 2, y: a.y };
        A.addItem(this.app, { id, kind: 'line', x: a.x, y: a.y, w: b.x - a.x, h: b.y - a.y, weight: 0.35, color: '#000000', ...(this.tool === 'arrow' ? { arrowEnd: true } : {}) });
        break;
      case 'dim':
        if (tiny) b = { x: a.x + 2, y: a.y };
        A.addItem(this.app, { id, kind: 'dim', x: a.x, y: a.y, w: b.x - a.x, h: b.y - a.y, offset: 0.375, measure: 'auto', fontSize: 9 } satisfies DimItem);
        break;
      case 'rect':
        A.addItem(this.app, { id, kind: 'rect', ...box(2, 1.25), weight: 0.35, color: '#000000' });
        break;
      case 'circle':
        A.addItem(this.app, { id, kind: 'circle', ...box(1, 1), weight: 0.35, color: '#000000' });
        break;
      case 'cloud':
        A.addItem(this.app, { id, kind: 'cloud', ...box(2, 1.25), weight: 0.35, color: '#c62828' });
        break;
    }
    this.setTool('select');
  }

  private updateHover(e: PointerEvent): void {
    if (!this.composed) return;
    let cursor = this.tool === 'select' ? '' : 'crosshair';
    let hover: string | null = null;
    if (this.tool === 'select') {
      const hd = this.handleAt(e.clientX, e.clientY);
      if (hd) cursor = hd === 'a' || hd === 'b' ? 'crosshair' : hd === 'o' ? 'move' : `${hd}-resize`;
      else {
        const g = this.hitTest(this.toPaper(e.clientX, e.clientY));
        hover = g?.id ?? null;
        if (g) cursor = e.altKey && g.item?.kind === 'plan' ? 'grab' : 'move';
      }
    }
    this.scrollEl.style.cursor = this.space ? 'grab' : cursor;
    if (hover !== this.hoverId) {
      this.hoverId = hover;
      this.renderOverlay();
    }
  }

  private onDblClick(e: MouseEvent): void {
    const g = this.hitTest(this.toPaper(e.clientX, e.clientY));
    if (!g?.item) return;
    selectItem(g.id);
    const it = g.item;
    if (it.kind === 'text' || it.kind === 'callout') {
      this.focusTextField = true;
      this.propsDirty = true;
      this.renderProps();
    } else if (it.kind === 'schedule') void scheduleSpecDialog(this.app, it.id);
    else if (it.kind === 'view3d' || it.kind === 'elevation') void A.updateViews(this.app, [it.id]);
  }

  private onWheel(e: WheelEvent): void {
    e.preventDefault();
    if (!this.composed) return;
    this.zoomBy(Math.exp(-e.deltaY * 0.0015), e);
  }

  /** Keys while the layout is showing; true when handled. */
  keyDown(e: KeyboardEvent): boolean {
    const app = this.app;
    const ctrl = e.ctrlKey || e.metaKey;
    const sel = selectedItem(app);
    if (e.key === ' ') {
      this.space = true;
      this.scrollEl.style.cursor = 'grab';
      return true;
    }
    if (e.key === 'Escape') {
      if (this.placing) {
        this.finishPlacing(null);
        return true;
      }
      if (this.drag) {
        if (this.drag.started && this.drag.kind !== 'scroll' && this.drag.kind !== 'draw') cancelLayoutPreview(app);
        this.drag = null;
        this.guides = [];
        this.invalidate();
        return true;
      }
      if (this.tool !== 'select') {
        this.setTool('select');
        return true;
      }
      if (sel) {
        selectItem(null);
        return true;
      }
      return false;
    }
    if (this.drag || this.placing) return false;
    if (!ctrl && (e.key === 'Delete' || e.key === 'Backspace') && sel) {
      this.deleteItem(sel.id);
      return true;
    }
    if (!ctrl && e.key.startsWith('Arrow') && sel) {
      const s = e.shiftKey ? 0.5 : GRID;
      const dx = e.key === 'ArrowLeft' ? -s : e.key === 'ArrowRight' ? s : 0;
      const dy = e.key === 'ArrowUp' ? -s : e.key === 'ArrowDown' ? s : 0;
      editLayout(
        app,
        (l) => {
          const f = findItem(l, sel.id);
          if (f) {
            f.item.x += dx;
            f.item.y += dy;
          }
        },
        'Move Layout Item',
      );
      return true;
    }
    if (ctrl && !e.shiftKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 'd' && sel) {
        A.addItem(app, A.cloneItem(app, sel, 0.25, 0.25), currentSheet(app)?.id);
        return true;
      }
      if (k === 'c' && sel) {
        clipboard = JSON.parse(JSON.stringify(sel)) as SheetItem;
        app.ui.toast(`${ITEM_LABELS[sel.kind]} copied`);
        return true;
      }
      if (k === 'x' && sel) {
        clipboard = JSON.parse(JSON.stringify(sel)) as SheetItem;
        this.deleteItem(sel.id);
        return true;
      }
      if (k === 'v' && clipboard) {
        const same = currentSheet(app)?.items.some((i) => i.id === clipboard!.id);
        A.addItem(app, A.cloneItem(app, clipboard, same ? 0.25 : 0, same ? 0.25 : 0), currentSheet(app)?.id);
        return true;
      }
      if (k === 'e' && sel) {
        this.openSpec(sel);
        return true;
      }
    }
    if (!ctrl && e.key === 'Enter' && sel) {
      this.openSpec(sel);
      return true;
    }
    if (!ctrl && (e.key === 'PageUp' || e.key === 'PageDown')) {
      app.runCommand(e.key === 'PageUp' ? 'layout.prevSheet' : 'layout.nextSheet');
      return true;
    }
    if (!ctrl && !e.altKey && (e.key === '=' || e.key === '+')) {
      this.zoomBy(1.25);
      return true;
    }
    if (!ctrl && !e.altKey && e.key === '-') {
      this.zoomBy(1 / 1.25);
      return true;
    }
    if (!ctrl && e.key === 'Home') {
      this.fitView();
      return true;
    }
    return false;
  }

  /** Open Object on a layout item: a schedule's specification, else its properties. */
  private openSpec(it: SheetItem): void {
    if (it.kind === 'schedule') void scheduleSpecDialog(this.app, it.id);
    else {
      this.propsDirty = true;
      this.renderProps();
      this.propsEl.querySelector<HTMLElement>('input, select, textarea')?.focus();
    }
  }

  private deleteItem(id: string): void {
    editLayout(
      this.app,
      (l) => {
        const f = findItem(l, id);
        if (f) f.sheet.items.splice(f.index, 1);
      },
      'Delete Layout Item',
    );
    selectItem(null);
  }

  async addImage(): Promise<void> {
    const f = await this.app.files.open([{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'svg'] }], true);
    if (!f?.data) return;
    const ext = f.name.split('.').pop()?.toLowerCase() ?? 'png';
    const mime = ext === 'jpg' || ext === 'jpeg' ? 'image/jpeg' : ext === 'svg' ? 'image/svg+xml' : `image/${ext}`;
    const url = URL.createObjectURL(new Blob([f.data], { type: mime }));
    try {
      const jpg = await toJpegDataUrl(url, 2400);
      const imageId = layoutId('img');
      setLayoutImage(this.app, imageId, jpg.url);
      const sid = currentSheet(this.app)?.id ?? A.ensureSheet(this.app);
      const sheet = currentSheet(this.app)!;
      const area = A.drawableOf(this.app, sheet);
      const w = Math.min(3, area.w);
      const hh = (w * jpg.h) / jpg.w;
      const item: ImageItem = { id: layoutId('it'), kind: 'image', x: area.x + (area.w - w) / 2, y: area.y + (area.h - hh) / 2, w, h: hh, imageId };
      A.addItem(this.app, item, sid);
    } catch (err) {
      this.app.ui.toast(err instanceof Error ? err.message : String(err), 'error');
    } finally {
      URL.revokeObjectURL(url);
    }
  }

  // ---------------------------------------------------------------- properties

  private renderPropsIfFree(): void {
    if (!this.propsDirty || this.drag?.started) return;
    if (this.propsEl.contains(document.activeElement) && !this.focusTextField) return;
    this.renderProps();
  }

  private renderProps(): void {
    this.propsDirty = false;
    const app = this.app;
    const el = this.propsEl;
    const scroll = el.scrollTop;
    el.replaceChildren();
    const sheet = currentSheet(app);
    if (!sheet) {
      el.append(h('h3', 'panel-title', 'Layout'));
      el.append(h('p', 'muted hint', 'Create pages to lay out floor plans, elevations, 3D views and schedules for printing.'));
      renderSections(el, [D.titleBlockSection(app)]);
      return;
    }
    const sel = selectedItem(app);
    if (sel) {
      el.append(h('h3', 'panel-title', ITEM_LABELS[sel.kind]));
      renderSections(el, this.itemSections(sel));
    } else if (sheet.id === MASTER_ID) {
      el.append(h('h3', 'panel-title', 'Page Template (Page 0)'));
      el.append(h('p', 'muted hint', 'Items drawn here appear on every page (unless a page turns the template off): border art, a logo, a stamp, general notes. Use the layout tools to draw them; text can use macros such as %sheet_number% and %page%.'));
      renderSections(el, [D.titleBlockSection(app)]);
    } else {
      el.append(h('h3', 'panel-title', `Page ${sheet.number}`));
      renderSections(el, this.sheetSections(sheet));
      el.append(h('p', 'muted hint', 'Click an item on the page to edit it. Drag to move, use the handles to resize; Alt+drag pans a plan view inside its frame. Double-click a schedule for its specification.'));
    }
    el.scrollTop = scroll;
    if (this.focusTextField) {
      this.focusTextField = false;
      const ta = el.querySelector('textarea') ?? el.querySelector<HTMLInputElement>('input[type="text"], input:not([type])');
      if (ta) {
        ta.focus();
        ta.select();
      }
    }
  }

  private sheetSections(sheet: Sheet): PropSection[] {
    const app = this.app;
    const edit = (fn: (s: Sheet) => void): void =>
      editLayout(app, (l) => {
        const s = l.sheets.find((x) => x.id === sheet.id);
        if (s) fn(s);
      });
    const { w, h: hh } = sheetSize(sheet.paper, sheet.orientation);
    return [
      {
        title: 'Page',
        order: 0,
        fields: [
          {
            kind: 'text',
            label: 'Label',
            value: sheet.number,
            set: (v) =>
              edit((s) => {
                const t = v.trim();
                if (!t) delete s.customNumber;
                else {
                  s.number = t;
                  s.customNumber = true;
                }
              }),
          },
          { kind: 'text', label: 'Title', value: sheet.name, set: (v) => edit((s) => (s.name = v.trim() || s.name)) },
          { kind: 'select', label: 'Paper', value: sheet.paper, options: PAPERS.map((p) => ({ value: p.id, label: p.label })), set: (v) => A.setSheetPaper(app, sheet.id, v as PaperId) },
          {
            kind: 'select',
            label: 'Orientation',
            value: sheet.orientation,
            options: [
              { value: 'landscape', label: 'Landscape' },
              { value: 'portrait', label: 'Portrait' },
            ],
            set: (v) => A.setSheetPaper(app, sheet.id, undefined, v as Orientation),
          },
          { kind: 'info', label: 'Size', value: `${D.paperText(w)} × ${D.paperText(hh)}` },
          { kind: 'checkbox', label: 'Show the page template (page 0)', value: !sheet.noMaster, set: (v) => edit((s) => (v ? delete s.noMaster : (s.noMaster = true))) },
          { kind: 'button', label: 'Use this paper for all pages', run: () => A.setSheetPaper(app, sheet.id, sheet.paper, sheet.orientation, true) },
          { kind: 'button', label: 'Layout Page Information…', run: () => void D.pageInfoDialog(app, sheet.id) },
        ],
      },
      D.titleBlockSection(app),
      {
        title: 'Output',
        order: 60,
        fields: [
          { kind: 'button', label: 'Export this page as PDF…', run: () => void A.exportPdf(app, [sheet], `${sheet.number} ${sheet.name}`) },
          { kind: 'button', label: 'Print…', run: () => void D.layoutOutputDialog(app, 'print') },
        ],
      },
    ];
  }

  private itemSections(it: SheetItem): PropSection[] {
    const app = this.app;
    const edit = (fn: (x: SheetItem) => void): void =>
      editLayout(app, (l) => {
        const f = findItem(l, it.id);
        if (f) fn(f.item);
      });
    const out: PropSection[] = [];
    const frameFields = (withSize: 'both' | 'width' | 'none'): Field[] => [
      D.paperLengthField('X', it.x, (v) => edit((x) => (x.x = v))),
      D.paperLengthField('Y', it.y, (v) => edit((x) => (x.y = v))),
      ...(withSize !== 'none' ? [D.paperLengthField('Width', it.w, (v) => edit((x) => (x.w = Math.max(0.25, v))), 0.25)] : []),
      ...(withSize === 'both' ? [D.paperLengthField('Height', it.h, (v) => edit((x) => (x.h = Math.max(0.25, v))), 0.25)] : []),
    ];
    const weightField = (value: number, allowNone: boolean, set: (v: number) => void): Field => {
      const weights = allowNone ? [0, ...LINE_WEIGHTS] : LINE_WEIGHTS;
      return {
        kind: 'select',
        label: 'Line weight',
        value: String(value),
        options: [...weights.map((w) => ({ value: String(w), label: w === 0 ? 'No outline' : `${w} mm` })), ...(weights.includes(value) ? [] : [{ value: String(value), label: `${value} mm` }])],
        set: (v) => set(Number(v)),
      };
    };
    switch (it.kind) {
      case 'plan': {
        const sc = scaleById(it.scale);
        out.push({
          title: 'Plan View',
          order: 0,
          fields: [
            {
              kind: 'select',
              label: 'Floor',
              value: it.levelId,
              options: [...D.levelOptions(app), ...(app.store.level(it.levelId) ? [] : [{ value: it.levelId, label: '(deleted floor)' }])],
              set: (v) =>
                edit((x) => {
                  if (x.kind !== 'plan') return;
                  // Keep a custom title; replace the automatic one.
                  const oldName = app.store.level(x.levelId)?.name;
                  const auto = !x.title || !oldName || x.title === planTitleFor(oldName);
                  x.levelId = v;
                  const name = app.store.level(v)?.name;
                  if (name && auto) x.title = planTitleFor(name);
                }),
            },
            { kind: 'select', label: 'Scale', value: it.scale, options: D.scaleOptions(), set: (v) => edit((x) => x.kind === 'plan' && (x.scale = v)) },
            { kind: 'select', label: 'Layer set', value: it.layerSetId ?? app.store.data.activeLayerSet, options: D.layerSetOptions(app, it.layerSetId), set: (v) => edit((x) => x.kind === 'plan' && (x.layerSetId = v)) },
            { kind: 'text', label: 'Title', value: it.title, set: (v) => edit((x) => x.kind === 'plan' && (x.title = v)) },
            { kind: 'checkbox', label: 'Show title and scale', value: it.showTitle, set: (v) => edit((x) => x.kind === 'plan' && (x.showTitle = v)) },
            { kind: 'checkbox', label: 'Frame border', value: !!it.border, set: (v) => edit((x) => x.kind === 'plan' && (x.border = v)) },
            { kind: 'checkbox', label: 'Black & white', value: !!it.mono, set: (v) => edit((x) => x.kind === 'plan' && (x.mono = v)) },
            { kind: 'button', label: 'Fit floor in frame (largest scale)', run: () => A.refitPlanView(app, it.id) },
            { kind: 'button', label: 'Centre floor in frame', run: () => A.centerPlanView(app, it.id) },
            D.noteField(`1 paper inch = ${fmtPlan(1 / sc.ratio)} on the plan. The view keeps its layer set when the plan’s active set changes. Alt+drag pans the drawing inside its frame.`),
          ],
        });
        out.push({ title: 'Frame', order: 10, fields: frameFields('both') });
        break;
      }
      case 'view3d': {
        const cams = app.store.data.cameras ?? [];
        const st = linkedState(app, it);
        out.push({
          title: '3D View',
          order: 0,
          fields: [
            {
              kind: 'select',
              label: 'Camera',
              value: it.cameraId ?? '',
              options: [{ value: '', label: 'Captured view' }, ...cams.map((c) => ({ value: c.id, label: c.name }))],
              set: (v) => edit((x) => x.kind === 'view3d' && (x.cameraId = v || null)),
            },
            {
              kind: 'select',
              label: 'Shown as',
              value: it.style === 'lines' ? 'lines' : it.always ? 'always' : 'image',
              options: [
                { value: 'image', label: 'Live View — Update on Demand' },
                { value: 'always', label: 'Live View — Always Update' },
                { value: 'lines', label: 'Plot Lines' },
              ],
              set: (v) =>
                edit((x) => {
                  if (x.kind !== 'view3d') return;
                  if (v === 'lines') x.style = 'lines';
                  else delete x.style;
                  if (v === 'always') x.always = true;
                  else delete x.always;
                }),
            },
            { kind: 'button', label: 'Update View', primary: true, run: () => void A.updateViews(app, [it.id]) },
            { kind: 'button', label: 'Use the current 3D view', run: () => void A.useCurrent3DView(app, it.id, currentPose(app)) },
            { kind: 'text', label: 'Title', value: it.title, set: (v) => edit((x) => x.kind === 'view3d' && (x.title = v)) },
            { kind: 'checkbox', label: 'Show title', value: it.showTitle, set: (v) => edit((x) => x.kind === 'view3d' && (x.showTitle = v)) },
            { kind: 'checkbox', label: 'Frame border', value: it.border !== false, set: (v) => edit((x) => x.kind === 'view3d' && (x.border = v)) },
            D.noteField(linkedInfo(st.result ? (st.stale ? 'out of date' : 'up to date') : st.pending ? 'updating' : 'not generated yet', linkedSize(it.id))),
          ],
        });
        out.push({ title: 'Frame', order: 10, fields: frameFields('both') });
        break;
      }
      case 'elevation': {
        const st = linkedState(app, it);
        const cams = (app.store.data.cameras ?? []).filter((c) => c.kind === 'orthographic');
        out.push({
          title: 'Elevation View',
          order: 0,
          fields: [
            {
              kind: 'select',
              label: 'View',
              value: it.cameraId ? `cam:${it.cameraId}` : it.side ?? 'front',
              options: [
                { value: 'front', label: 'Front elevation' },
                { value: 'back', label: 'Rear elevation' },
                { value: 'left', label: 'Left elevation' },
                { value: 'right', label: 'Right elevation' },
                ...cams.map((c) => ({ value: `cam:${c.id}`, label: `Saved view: ${c.name}` })),
              ],
              set: (v) =>
                edit((x) => {
                  if (x.kind !== 'elevation') return;
                  if (v.startsWith('cam:')) {
                    x.cameraId = v.slice(4);
                    delete x.side;
                  } else {
                    x.side = v as NonNullable<typeof x.side>;
                    delete x.cameraId;
                  }
                }),
            },
            { kind: 'select', label: 'Scale', value: it.scale, options: D.scaleOptions(), set: (v) => edit((x) => x.kind === 'elevation' && (x.scale = v)) },
            { kind: 'button', label: 'Update View', primary: true, run: () => void A.updateViews(app, [it.id]) },
            { kind: 'text', label: 'Title', value: it.title, set: (v) => edit((x) => x.kind === 'elevation' && (x.title = v)) },
            { kind: 'checkbox', label: 'Show title and scale', value: it.showTitle, set: (v) => edit((x) => x.kind === 'elevation' && (x.showTitle = v)) },
            { kind: 'checkbox', label: 'Frame border', value: !!it.border, set: (v) => edit((x) => x.kind === 'elevation' && (x.border = v)) },
            D.noteField(`Plot Lines (${st.result ? (st.stale ? 'out of date — they update when printed or exported' : 'up to date') : 'generating'}). Draw dimensions over the view with the Manual Dimension tool: they measure at its scale.`),
          ],
        });
        out.push({ title: 'Frame', order: 10, fields: frameFields('both') });
        break;
      }
      case 'schedule': {
        const list = schedules.sorted();
        out.push({
          title: 'Schedule',
          order: 0,
          fields: [
            {
              kind: 'select',
              label: 'Schedule',
              value: it.scheduleId,
              options: [...list.map((s) => ({ value: s.id, label: s.title })), ...(list.some((s) => s.id === it.scheduleId) ? [] : [{ value: it.scheduleId, label: `${it.scheduleId} (unavailable)` }])],
              set: (v) => edit((x) => x.kind === 'schedule' && ((x.scheduleId = v), delete x.spec)),
            },
            { kind: 'button', label: 'Schedule Specification…', primary: true, run: () => void scheduleSpecDialog(app, it.id) },
            { kind: 'checkbox', label: 'Sum similar rows', value: it.sumSimilar, set: (v) => edit((x) => x.kind === 'schedule' && (x.sumSimilar = v)) },
            { kind: 'checkbox', label: 'Show title', value: it.showTitle, set: (v) => edit((x) => x.kind === 'schedule' && (x.showTitle = v)) },
            D.textSizeField('Text size', it.fontSize, (v) => edit((x) => x.kind === 'schedule' && (x.fontSize = v))),
            {
              kind: 'checkbox',
              label: 'Wrapping (tables side by side)',
              value: !!it.wrap,
              set: (v) => edit((x) => x.kind === 'schedule' && (v ? (x.wrap = Math.max(1, x.h / 2)) : delete x.wrap)),
            },
            ...(it.wrap ? [D.paperLengthField('Max table height', it.wrap, (v) => edit((x) => x.kind === 'schedule' && (x.wrap = Math.max(0.75, v))), 0.75)] : []),
            {
              kind: 'button',
              label: 'Fit width to contents',
              run: () => {
                const fresh = A.newScheduleItem(app, it.scheduleId, it.sumSimilar, it.fontSize, 100);
                edit((x) => (x.w = fresh.w));
              },
            },
            D.noteField('Drag the diamond handle on the bottom edge up to wrap the schedule into side-by-side tables.'),
          ],
        });
        out.push({ title: 'Position', order: 10, fields: frameFields('width') });
        break;
      }
      case 'table':
        out.push({
          title: it.table === 'pages' ? 'Layout Page Table' : 'Layout Revision Table',
          order: 0,
          fields: [
            { kind: 'checkbox', label: 'Show title', value: it.showTitle, set: (v) => edit((x) => x.kind === 'table' && (x.showTitle = v)) },
            D.textSizeField('Text size', it.fontSize, (v) => edit((x) => x.kind === 'table' && (x.fontSize = v))),
            ...(it.table === 'revisions' ? [{ kind: 'button', label: 'Add Layout Revision…', run: () => void D.revisionDialog(app) } as Field] : []),
            D.noteField(it.table === 'pages' ? 'Lists every page whose Layout Page Information includes it in the table.' : 'Lists the revisions of the page it is on (placed on page 0, each page lists its own).'),
          ],
        });
        out.push({ title: 'Position', order: 10, fields: frameFields('width') });
        break;
      case 'text':
        out.push({
          title: 'Text',
          order: 0,
          fields: [
            { kind: 'text', label: 'Text', value: it.text, multiline: true, set: (v) => edit((x) => x.kind === 'text' && (x.text = v)) },
            D.noteField('Macros: %project% %address% %client% %designer% %company% %date% %page% %numpages% %sheet_name% %sheet_number% %scale%. Ctrl+Enter applies.'),
            D.textSizeField('Character height', it.fontSize, (v) => edit((x) => x.kind === 'text' && (x.fontSize = v))),
            { kind: 'checkbox', label: 'Bold', value: !!it.bold, set: (v) => edit((x) => x.kind === 'text' && (x.bold = v)) },
            {
              kind: 'select',
              label: 'Justification',
              value: it.align ?? 'left',
              options: [
                { value: 'left', label: 'Left' },
                { value: 'center', label: 'Center' },
                { value: 'right', label: 'Right' },
              ],
              set: (v) => edit((x) => x.kind === 'text' && (x.align = v as TextItem['align'])),
            },
            { kind: 'color', label: 'Color', value: it.color ?? '#000000', set: (v) => edit((x) => x.kind === 'text' && (x.color = v)) },
            { kind: 'checkbox', label: 'Box around text', value: !!it.border, set: (v) => edit((x) => x.kind === 'text' && (x.border = v)) },
          ],
        });
        out.push({ title: 'Position', order: 10, fields: frameFields('width') });
        break;
      case 'callout':
        out.push({
          title: 'Callout',
          order: 0,
          fields: [
            {
              kind: 'select',
              label: 'Shape',
              value: it.shape,
              options: [
                { value: 'split', label: 'Circle, split (detail / page)' },
                { value: 'circle', label: 'Circle' },
                { value: 'hexagon', label: 'Hexagon' },
                { value: 'box', label: 'Box' },
              ],
              set: (v) => edit((x) => x.kind === 'callout' && (x.shape = v as CalloutItem['shape'])),
            },
            { kind: 'text', label: it.shape === 'split' ? 'Upper text' : 'Text', value: it.text, set: (v) => edit((x) => x.kind === 'callout' && (x.text = v)) },
            ...(it.shape === 'split' ? [{ kind: 'text', label: 'Lower text', value: it.sub ?? '', set: (v: string) => edit((x) => x.kind === 'callout' && (x.sub = v)) } as Field] : []),
            D.textSizeField('Character height', it.fontSize, (v) => edit((x) => x.kind === 'callout' && (x.fontSize = v))),
            weightField(it.weight, false, (v) => edit((x) => x.kind === 'callout' && (x.weight = v))),
          ],
        });
        out.push({ title: 'Frame', order: 10, fields: frameFields('both') });
        break;
      case 'dim': {
        const views = (currentSheet(app)?.items ?? []).some((v) => v.kind === 'plan' || v.kind === 'elevation');
        out.push({
          title: 'Dimension',
          order: 0,
          fields: [
            {
              kind: 'select',
              label: 'Measures',
              value: it.measure ?? 'auto',
              options: [
                { value: 'auto', label: views ? 'At the scale of the view under it' : 'Automatic (view under it, else the page)' },
                { value: 'page', label: 'The page (paper inches)' },
                ...D.scaleOptions().map((s) => ({ value: s.value, label: `At ${s.label}` })),
              ],
              set: (v) => edit((x) => x.kind === 'dim' && (x.measure = v)),
            },
            D.paperLengthField('Offset', it.offset, (v) => edit((x) => x.kind === 'dim' && (x.offset = v))),
            D.textSizeField('Number height', it.fontSize, (v) => edit((x) => x.kind === 'dim' && (x.fontSize = v))),
          ],
        });
        out.push({
          title: 'Ends',
          order: 10,
          fields: [
            D.paperLengthField('Start X', it.x, (v) => edit((x) => ((x.w += x.x - v), (x.x = v)))),
            D.paperLengthField('Start Y', it.y, (v) => edit((x) => ((x.h += x.y - v), (x.y = v)))),
            D.paperLengthField('End X', it.x + it.w, (v) => edit((x) => (x.w = v - x.x))),
            D.paperLengthField('End Y', it.y + it.h, (v) => edit((x) => (x.h = v - x.y))),
          ],
        });
        break;
      }
      case 'image':
        out.push({
          title: 'Picture',
          order: 0,
          fields: [
            { kind: 'button', label: 'Replace picture…', run: () => void this.replaceImage(it.id) },
            { kind: 'checkbox', label: 'Frame border', value: !!it.border, set: (v) => edit((x) => x.kind === 'image' && (x.border = v)) },
            D.noteField('Corner handles keep the proportions.'),
          ],
        });
        out.push({ title: 'Frame', order: 10, fields: frameFields('both') });
        break;
      case 'line':
      case 'rect':
      case 'circle':
      case 'cloud': {
        const fields: Field[] = [
          weightField(it.weight, it.kind === 'rect' || it.kind === 'circle', (v) => edit((x) => (x.kind === 'line' || x.kind === 'rect' || x.kind === 'circle' || x.kind === 'cloud') && (x.weight = v))),
          { kind: 'color', label: 'Color', value: it.color, set: (v) => edit((x) => (x.kind === 'line' || x.kind === 'rect' || x.kind === 'circle' || x.kind === 'cloud') && (x.color = v)) },
        ];
        if (it.kind === 'line') {
          fields.push(
            { kind: 'checkbox', label: 'Dashed', value: !!it.dash, set: (v) => edit((x) => x.kind === 'line' && (x.dash = v)) },
            { kind: 'checkbox', label: 'Arrow at start', value: !!it.arrowStart, set: (v) => edit((x) => x.kind === 'line' && (v ? (x.arrowStart = true) : delete x.arrowStart)) },
            { kind: 'checkbox', label: 'Arrow at end', value: !!it.arrowEnd, set: (v) => edit((x) => x.kind === 'line' && (v ? (x.arrowEnd = true) : delete x.arrowEnd)) },
          );
        } else if (it.kind === 'rect' || it.kind === 'circle') {
          fields.push({ kind: 'checkbox', label: 'Filled', value: !!it.fill, set: (v) => edit((x) => (x.kind === 'rect' || x.kind === 'circle') && (v ? (x.fill = x.fill ?? '#e8e6e0') : delete x.fill)) });
          if (it.fill) fields.push({ kind: 'color', label: 'Fill color', value: it.fill, set: (v) => edit((x) => (x.kind === 'rect' || x.kind === 'circle') && (x.fill = v)) });
        }
        out.push({ title: ITEM_LABELS[it.kind], order: 0, fields });
        out.push({
          title: it.kind === 'line' ? 'Ends' : 'Frame',
          order: 10,
          fields:
            it.kind === 'line'
              ? [
                  D.paperLengthField('Start X', it.x, (v) => edit((x) => ((x.w += x.x - v), (x.x = v)))),
                  D.paperLengthField('Start Y', it.y, (v) => edit((x) => ((x.h += x.y - v), (x.y = v)))),
                  D.paperLengthField('End X', it.x + it.w, (v) => edit((x) => (x.w = v - x.x))),
                  D.paperLengthField('End Y', it.y + it.h, (v) => edit((x) => (x.h = v - x.y))),
                ]
              : frameFields('both'),
        });
        break;
      }
    }
    out.push({
      title: 'Arrange',
      order: 20,
      fields: [
        { kind: 'button', label: 'Bring to front', run: () => reorder(app, it.id, 'front') },
        { kind: 'button', label: 'Send to back', run: () => reorder(app, it.id, 'back') },
        { kind: 'button', label: 'Duplicate (Ctrl+D)', run: () => A.addItem(app, A.cloneItem(app, it, 0.25, 0.25), currentSheet(app)?.id) },
        { kind: 'button', label: 'Delete (Del)', danger: true, run: () => this.deleteItem(it.id) },
      ],
    });
    return out;
  }

  private async replaceImage(id: string): Promise<void> {
    const f = await this.app.files.open([{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'svg'] }], true);
    if (!f?.data) return;
    const ext = f.name.split('.').pop()?.toLowerCase() ?? 'png';
    const mime = ext === 'jpg' || ext === 'jpeg' ? 'image/jpeg' : ext === 'svg' ? 'image/svg+xml' : `image/${ext}`;
    const url = URL.createObjectURL(new Blob([f.data], { type: mime }));
    try {
      const jpg = await toJpegDataUrl(url, 2400);
      const imageId = layoutId('img');
      setLayoutImage(this.app, imageId, jpg.url);
      editLayout(this.app, (l) => {
        const g = findItem(l, id);
        if (g?.item.kind === 'image') {
          g.item.imageId = imageId;
          g.item.h = (g.item.w * jpg.h) / jpg.w;
        }
      });
    } catch (err) {
      this.app.ui.toast(err instanceof Error ? err.message : String(err), 'error');
    } finally {
      URL.revokeObjectURL(url);
    }
  }
}

function reorder(app: App, id: string, where: 'front' | 'back'): void {
  editLayout(
    app,
    (l) => {
      const f = findItem(l, id);
      if (!f) return;
      f.sheet.items.splice(f.index, 1);
      if (where === 'front') f.sheet.items.push(f.item);
      else f.sheet.items.unshift(f.item);
    },
    where === 'front' ? 'Bring to Front' : 'Send to Back',
  );
}

function constrain45(from: P, to: P): P {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const L = Math.hypot(dx, dy);
  const a = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
  return { x: from.x + Math.cos(a) * L, y: from.y + Math.sin(a) * L };
}

function segDist(p: P, a: P, b: P): number {
  const L2 = (b.x - a.x) ** 2 + (b.y - a.y) ** 2;
  const t = L2 > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * (b.x - a.x) + (p.y - a.y) * (b.y - a.y)) / L2)) : 0;
  return Math.hypot(p.x - (a.x + t * (b.x - a.x)), p.y - (a.y + t * (b.y - a.y)));
}

/** A dimension's dimension line on the page. */
function dimLine(it: DimItem): [P, P] {
  const len = Math.hypot(it.w, it.h) || 1;
  const nx = it.h / len;
  const ny = -it.w / len;
  return [
    { x: it.x + nx * it.offset, y: it.y + ny * it.offset },
    { x: it.x + it.w + nx * it.offset, y: it.y + it.h + ny * it.offset },
  ];
}

function dimOffsetPoint(it: Extract<SheetItem, { kind: 'line' | 'dim' }>): P {
  if (it.kind !== 'dim') return { x: it.x, y: it.y };
  const [a, b] = dimLine(it);
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}

function fmtPlan(inches: number): string {
  const ft = inches / 12;
  return Number.isInteger(Math.round(ft * 100) / 100) ? `${Math.round(ft)}'` : `${Math.round(inches)}"`;
}

function linkedInfo(state: string, bytes: number): string {
  const size = bytes ? ` · ${Math.round(bytes / 1024)} KB in memory` : '';
  return `Linked view: ${state}${size}. Rendered from the model when shown, printed or exported; never stored in the plan file.`;
}

function escapeText(s: string): string {
  return s.replace(/[<&>]/g, (c) => ({ '<': '&lt;', '&': '&amp;', '>': '&gt;' })[c]!);
}

// Workspace view plumbing ------------------------------------------------------

let active: LayoutView | null = null;

export function mountLayout(app: App, el: HTMLElement): void {
  active?.dispose();
  const view = new LayoutView(app);
  active = view;
  el.append(view.root);
  setPlacer((item, sheetId) => (active === view ? view.beginPlace(item, sheetId) : false));
  view.render();
  requestAnimationFrame(() => active?.fitView());
}

export function unmountLayout(): void {
  active?.dispose();
  active = null;
  setPlacer(null);
}

export function layoutKeyDown(e: KeyboardEvent): boolean {
  return active ? active.keyDown(e) : false;
}

/** Active Status text of the layout view (null = the default). */
export function layoutHint(): string | null {
  return active ? active.hint() : null;
}

/** A plan tool chosen while the layout tab is active. */
export function layoutTakeTool(id: string): boolean {
  return active ? active.takeTool(id) : false;
}

/** Re-render the open layout view (no-op when it isn't showing). */
export function refreshLayoutView(props = true): void {
  active?.invalidate(props);
}

export function activeLayoutView(): LayoutView | null {
  return active;
}
