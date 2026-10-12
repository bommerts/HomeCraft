// The Layout workspace: the sheet list with the selected item's (or the
// sheet's) properties below it on the left, and the sheet canvas on the
// right (vector SVG preview with zoom and pan; select, move and resize items
// with handles, snapping to the margins, title strip and other items; text,
// line and box drawing tools).

import type { App } from '../../core/app';
import { registerCommand, schedules, type Field, type PropSection } from '../../core/registry';
import { renderSections } from '../../core/ui/fields';
import * as A from './actions';
import { currentPose, toJpegDataUrl } from './capture';
import { composeSheet, type ComposedGroup, type ComposedSheet } from './compose';
import { composeContext } from './context';
import type { Rect } from './elements';
import { ITEM_LABELS, LINE_WEIGHTS, layoutId, planTitleFor, type ImageItem, type PlanViewItem, type Sheet, type SheetItem, type TextItem, type View3DItem } from './model';
import { PAPERS, scaleById, sheetSize, type Orientation, type PaperId } from './paper';
import {
  beginLayoutPreview,
  cancelLayoutPreview,
  currentSheet,
  editLayout,
  endLayoutPreview,
  findItem,
  getLayout,
  previewLayout,
  selectItem,
  selectedItem,
  setCurrentSheet,
  setLayoutImage,
} from './state';
import { svgFragment } from './svg';

const SVGNS = 'http://www.w3.org/2000/svg';
const PAD = 36;
const HANDLE = 8;
const SNAP_PX = 7;
const GRID = 1 / 16;

type ToolMode = 'select' | 'text' | 'line' | 'rect';
type HandleId = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w' | 'a' | 'b';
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
}

const ICONS: Record<string, string> = {
  plan: '<svg viewBox="0 0 16 16"><path d="M2 2.5h12v11H2z M2 8h5 M9 2.5v4 M9 9.5v4" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>',
  view3d: '<svg viewBox="0 0 16 16"><path d="M8 1.8 13.8 5v6L8 14.2 2.2 11V5z M2.2 5 8 8.2 13.8 5 M8 8.2v6" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>',
  schedule: '<svg viewBox="0 0 16 16"><path d="M2 2.5h12v11H2z M2 6h12 M2 9.5h12 M6.5 2.5v11" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>',
  text: '<svg viewBox="0 0 16 16"><path d="M3 3.5h10 M8 3.5v10 M6 13.5h4" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>',
  image: '<svg viewBox="0 0 16 16"><path d="M2 3h12v10H2z" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="m2.5 12 4-4.5 3 3 1.8-1.8 2.2 2.3" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="11" cy="6" r="1.2" fill="currentColor"/></svg>',
  line: '<svg viewBox="0 0 16 16"><path d="M3 13 13 3" stroke="currentColor" stroke-width="1.5"/></svg>',
  rect: '<svg viewBox="0 0 16 16"><path d="M2.5 4h11v8h-11z" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>',
  zoomIn: '<svg viewBox="0 0 16 16"><circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M10.5 10.5 14 14 M5 7h4 M7 5v4" stroke="currentColor" stroke-width="1.3"/></svg>',
  zoomOut: '<svg viewBox="0 0 16 16"><circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M10.5 10.5 14 14 M5 7h4" stroke="currentColor" stroke-width="1.3"/></svg>',
  fit: '<svg viewBox="0 0 16 16"><path d="M2 5.5V2h3.5 M10.5 2H14v3.5 M14 10.5V14h-3.5 M5.5 14H2v-3.5" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>',
  pdf: '<svg viewBox="0 0 16 16"><path d="M3.5 1.5h6l3 3v10h-9z M9.5 1.5v3h3" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M5.5 11.5h5 M5.5 9h5" stroke="currentColor" stroke-width="1.1"/></svg>',
  print: '<svg viewBox="0 0 16 16"><path d="M4.5 6V2h7v4 M4.5 11.5h-2.5v-5.5h12v5.5h-2.5 M4.5 9.5h7V14h-7z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>',
  add: '<svg viewBox="0 0 16 16"><path d="M8 3v10 M3 8h10" stroke="currentColor" stroke-width="1.5"/></svg>',
  dup: '<svg viewBox="0 0 16 16"><path d="M5.5 5.5h8v8h-8z M3 10.5H2.5v-8h8V3" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>',
  up: '<svg viewBox="0 0 16 16"><path d="m4 9.5 4-4 4 4" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>',
  down: '<svg viewBox="0 0 16 16"><path d="m4 6.5 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>',
  del: '<svg viewBox="0 0 16 16"><path d="M3 4.5h10 M6.5 4.5V2.8h3v1.7 M4.5 4.5l.7 9h5.6l.7-9" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>',
};

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function iconButton(icon: string, label: string, title: string, onClick: () => void, showLabel = true): HTMLButtonElement {
  const b = h('button', 'lay-btn');
  b.type = 'button';
  b.title = title;
  b.innerHTML = ICONS[icon] ?? '';
  if (showLabel) b.append(h('span', '', label));
  else b.setAttribute('aria-label', label);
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
  private zoomLabel: HTMLElement;
  private toolButtons = new Map<ToolMode, HTMLButtonElement>();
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
  private onKeyUp = (e: KeyboardEvent): void => {
    if (e.key === ' ') this.space = false;
  };

  constructor(private app: App) {
    this.root = h('div', 'lay');
    // Sheet list
    const side = h('aside', 'lay-sheets');
    const head = h('div', 'lay-head');
    head.append(h('span', 'lay-title', 'Sheets'));
    const hb = h('div', 'lay-head-btns');
    hb.append(
      iconButton('add', 'New sheet', 'New sheet', () => A.addSheet(app, 'Sheet', currentSheet(app)?.id), false),
      iconButton('dup', 'Duplicate sheet', 'Duplicate sheet', () => this.withSheet((s) => A.duplicateSheet(app, s.id)), false),
      iconButton('up', 'Move up', 'Move sheet up', () => this.withSheet((s) => A.moveSheet(app, s.id, -1)), false),
      iconButton('down', 'Move down', 'Move sheet down', () => this.withSheet((s) => A.moveSheet(app, s.id, 1)), false),
      iconButton('del', 'Delete sheet', 'Delete sheet', () => this.withSheet((s) => void A.deleteSheet(app, s.id)), false),
    );
    head.append(hb);
    this.listEl = h('div', 'lay-sheet-list');
    const foot = h('div', 'lay-sheets-foot');
    const def = h('button', 'lay-wide', 'Create Default Sheets');
    def.type = 'button';
    def.title = 'One plan sheet per floor, a 3D views sheet and a schedules sheet';
    def.addEventListener('click', () => void A.createDefaultSheets(app));
    const tb = h('button', 'lay-wide', 'Title Block…');
    tb.type = 'button';
    tb.addEventListener('click', () => void A.titleBlockDialog(app));
    // "Create Default Sheets" is offered once (the empty-layout card); the footer keeps Title Block.
    void def;
    foot.append(tb);

    // Canvas
    const main = h('section', 'lay-main');
    const bar = h('div', 'lay-bar');
    const insert = h('div', 'lay-group');
    insert.append(
      iconButton('plan', 'Plan View', 'Add a plan view of a floor at a scale', () => void A.addPlanViewDialog(app)),
      iconButton('view3d', '3D View', 'Add a rendered 3D view', () => void A.add3DViewDialog(app, () => currentPose(app))),
      iconButton('schedule', 'Schedule', 'Add a schedule table', () => void A.addScheduleDialog(app)),
      iconButton('image', 'Image', 'Add an image or logo', () => void this.addImage()),
    );
    const draw = h('div', 'lay-group');
    for (const [mode, icon, label, title] of [
      ['text', 'text', 'Text', 'Text: click on the sheet to place a text box'],
      ['line', 'line', 'Line', 'Line: drag on the sheet'],
      ['rect', 'rect', 'Box', 'Rectangle: drag on the sheet'],
    ] as const) {
      const b = iconButton(icon, label, title, () => this.setTool(this.tool === mode ? 'select' : mode));
      this.toolButtons.set(mode, b);
      draw.append(b);
    }
    const zoom = h('div', 'lay-group');
    this.zoomLabel = h('span', 'lay-zoom', '100%');
    zoom.append(
      iconButton('zoomOut', 'Zoom out', 'Zoom out (-)', () => this.zoomBy(1 / 1.25), false),
      this.zoomLabel,
      iconButton('zoomIn', 'Zoom in', 'Zoom in (=)', () => this.zoomBy(1.25), false),
      iconButton('fit', 'Fit', 'Fit sheet to window (Home)', () => this.fitView(), false),
    );
    const out = h('div', 'lay-group lay-right');
    out.append(
      iconButton('pdf', 'Export PDF', 'Export sheets as PDF', () => this.exportMenu()),
      iconButton('print', 'Print', 'Print sheets', () => this.printMenu()),
    );
    bar.append(insert, draw, zoom, out);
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
    card.append(h('h3', '', 'No sheets yet'));
    card.append(h('p', 'muted', 'Layout sheets hold scaled floor plans, 3D views, schedules and notes inside a border with a title block, ready to print or save as PDF.'));
    const cta = h('button', 'primary', 'Create Default Sheets');
    cta.type = 'button';
    cta.addEventListener('click', () => void A.createDefaultSheets(app));
    const blank = h('button', '', 'New Blank Sheet');
    blank.type = 'button';
    blank.addEventListener('click', () => A.addSheet(app));
    const row = h('div', 'lay-empty-btns');
    row.append(blank, cta);
    card.append(row);
    this.emptyEl.append(card);
    // The insert, draw, zoom and output buttons live on Chief's Layout toolbar row (the commands below), not in a third row here.
    void bar;
    main.append(this.scrollEl, this.emptyEl);

    // Properties (below the sheet list)
    this.propsEl = h('div', 'lay-props');
    this.propsEl.addEventListener('focusout', () => {
      setTimeout(() => {
        if (this.propsDirty && !this.propsEl.contains(document.activeElement)) this.renderProps();
      }, 0);
    });

    side.append(head, this.listEl, foot, this.propsEl);
    this.root.append(side, main);

    const sc = this.scrollEl;
    sc.addEventListener('pointerdown', (e) => this.onDown(e));
    sc.addEventListener('pointermove', (e) => this.onMove(e));
    sc.addEventListener('pointerup', (e) => this.onUp(e));
    sc.addEventListener('pointercancel', (e) => this.onUp(e));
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
    this.ro.disconnect();
    window.removeEventListener('keyup', this.onKeyUp);
    this.app.ui.setHint('');
  }

  private withSheet(fn: (s: Sheet) => void): void {
    const s = currentSheet(this.app);
    if (s) fn(s);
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
    const idx = sheets.indexOf(sheet);
    this.composed = composeSheet(composeContext(app, { screen: true }), sheet, idx + 1, sheets.length);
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
    for (const [mode, b] of this.toolButtons) b.classList.toggle('active', this.tool === mode);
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
    this.zoomLabel.textContent = `${Math.round((this.ppi / 96) * 100)}%`;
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

  private renderList(current: Sheet | null): void {
    const sheets = getLayout(this.app).sheets;
    const sig = `${current?.id}|${sheets.map((s) => `${s.id}:${s.number}:${s.name}:${s.paper}:${s.orientation}:${s.items.length}`).join('|')}`;
    if (sig === this.listSig) return;
    this.listSig = sig;
    this.listEl.replaceChildren();
    for (const s of sheets) {
      const row = h('button', 'lay-sheet' + (s.id === current?.id ? ' active' : ''));
      row.type = 'button';
      const { w, h: hh } = sheetSize(s.paper, s.orientation);
      const thumb = h('span', 'lay-sheet-thumb');
      const k = 26 / Math.max(w, hh);
      thumb.style.width = `${Math.round(w * k)}px`;
      thumb.style.height = `${Math.round(hh * k)}px`;
      const text = h('span', 'lay-sheet-text');
      text.append(h('span', 'lay-sheet-num', s.number), h('span', 'lay-sheet-name', s.name));
      const paper = PAPERS.find((p) => p.id === s.paper);
      text.append(h('span', 'lay-sheet-meta', `${paper?.label.replace(/\s*\(.*\)/, '') ?? s.paper} · ${s.items.length} item${s.items.length === 1 ? '' : 's'}`));
      row.append(thumb, text);
      row.title = 'Click to open; double-click to rename';
      row.addEventListener('click', () => {
        setCurrentSheet(s.id);
        row.blur();
      });
      row.addEventListener('dblclick', async () => {
        const name = await this.app.ui.prompt('Sheet name', s.name);
        if (name && name.trim()) editLayout(this.app, (l) => {
          const x = l.sheets.find((q) => q.id === s.id);
          if (x) x.name = name.trim();
        });
      });
      this.listEl.append(row);
    }
    if (!sheets.length) this.listEl.append(h('p', 'muted lay-hint', 'No sheets. Use Create Default Sheets or + to add one.'));
  }

  // ---------------------------------------------------------------- overlay

  private group(id: string | null | undefined): ComposedGroup | undefined {
    return id ? this.composed?.groups.find((g) => g.id === id) : undefined;
  }

  private handles(g: ComposedGroup): { id: HandleId; x: number; y: number }[] {
    const it = g.item!;
    if (it.kind === 'line') {
      return [
        { id: 'a', x: it.x, y: it.y },
        { id: 'b', x: it.x + it.w, y: it.y + it.h },
      ];
    }
    const b = g.bounds;
    const xm = b.x + b.w / 2;
    const ym = b.y + b.h / 2;
    if (it.kind === 'schedule' || it.kind === 'text') {
      return [
        { id: 'w', x: b.x, y: ym },
        { id: 'e', x: b.x + b.w, y: ym },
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
    // Frames of borderless plan views (screen only).
    for (const g of c.groups) {
      if (g.item?.kind === 'plan' && !g.item.border && g.id !== sel?.id) {
        const b = g.bounds;
        parts.push(`<rect x="${px(b.x)}" y="${px(b.y)}" width="${px(b.w)}" height="${px(b.h)}" fill="none" stroke="#9cbbe6" stroke-width="1" stroke-dasharray="5 4"/>`);
      }
    }
    const hov = this.group(this.hoverId);
    if (hov && hov.id !== sel?.id && !this.drag) {
      const b = hov.extent;
      parts.push(`<rect x="${px(b.x) }" y="${px(b.y)}" width="${px(b.w)}" height="${px(b.h)}" fill="none" stroke="#2f7de1" stroke-opacity="0.45" stroke-width="1"/>`);
    }
    const g = this.group(sel?.id);
    if (g?.item) {
      if (g.item.kind === 'line') {
        const it = g.item;
        parts.push(`<line x1="${px(it.x)}" y1="${px(it.y)}" x2="${px(it.x + it.w)}" y2="${px(it.y + it.h)}" stroke="#2f7de1" stroke-width="1" stroke-dasharray="4 3"/>`);
      } else {
        const b = g.bounds;
        parts.push(`<rect x="${px(b.x)}" y="${px(b.y)}" width="${px(b.w)}" height="${px(b.h)}" fill="none" stroke="#2f7de1" stroke-width="1.25"/>`);
        const e = g.extent;
        if (e.h > b.h + 1e-6 || e.w > b.w + 1e-6) parts.push(`<rect x="${px(e.x)}" y="${px(e.y)}" width="${px(e.w)}" height="${px(e.h)}" fill="none" stroke="#2f7de1" stroke-opacity="0.5" stroke-width="1" stroke-dasharray="3 3"/>`);
      }
      for (const hd of this.handles(g)) {
        const s = HANDLE;
        parts.push(`<rect x="${Math.round(hd.x * k - s / 2)}" y="${Math.round(hd.y * k - s / 2)}" width="${s}" height="${s}" fill="#ffffff" stroke="#2f7de1" stroke-width="1.25"/>`);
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
      if (this.tool === 'line') parts.push(`<line x1="${px(a.x)}" y1="${px(a.y)}" x2="${px(b.x)}" y2="${px(b.y)}" stroke="#2f7de1" stroke-width="1.5"/>`);
      else parts.push(`<rect x="${px(Math.min(a.x, b.x))}" y="${px(Math.min(a.y, b.y))}" width="${px(Math.abs(b.x - a.x))}" height="${px(Math.abs(b.y - a.y))}" fill="rgba(47,125,225,0.08)" stroke="#2f7de1" stroke-width="1.5"/>`);
    }
    this.ovlEl.innerHTML = parts.join('');
  }

  // ---------------------------------------------------------------- tools and input

  setTool(mode: ToolMode): void {
    this.tool = mode;
    this.scrollEl.style.cursor = mode === 'select' ? '' : 'crosshair';
    this.app.ui.setHint(
      mode === 'text' ? 'Click on the sheet to place a text box. Esc to cancel.' : mode === 'line' ? 'Drag on the sheet to draw a line (Shift: 45° steps).' : mode === 'rect' ? 'Drag on the sheet to draw a rectangle.' : '',
    );
    for (const [m, b] of this.toolButtons) b.classList.toggle('active', this.tool === m);
  }

  private hitTest(p: P): ComposedGroup | null {
    const c = this.composed;
    if (!c) return null;
    const tol = 5 / this.ppi;
    for (let i = c.groups.length - 1; i >= 0; i--) {
      const g = c.groups[i];
      if (!g.item) continue;
      if (g.item.kind === 'line') {
        const it = g.item;
        const ax = it.x;
        const ay = it.y;
        const bx = it.x + it.w;
        const by = it.y + it.h;
        const L2 = (bx - ax) ** 2 + (by - ay) ** 2;
        const t = L2 > 0 ? Math.max(0, Math.min(1, ((p.x - ax) * (bx - ax) + (p.y - ay) * (by - ay)) / L2)) : 0;
        const d = Math.hypot(p.x - (ax + t * (bx - ax)), p.y - (ay + t * (by - ay)));
        if (d <= tol + (it.weight / 25.4) / 2) return g;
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
    for (const g of c.groups) if (g.item && g.id !== excludeId) add(g.bounds);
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
    if (this.tool === 'text') {
      const q = this.snapPoint(p, undefined, e.altKey);
      this.guides = [];
      const it: TextItem = { id: layoutId('it'), kind: 'text', x: q.x, y: q.y, w: 3, h: 0.3, text: 'Text', fontSize: 12 };
      A.addItem(this.app, it);
      this.setTool('select');
      this.focusTextField = true;
      return;
    }
    if (this.tool === 'line' || this.tool === 'rect') {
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

  private focusTextField = false;

  private onMove(e: PointerEvent): void {
    const d = this.drag;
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
        if (this.tool === 'line' && e.shiftKey) q = constrain45(d.start, q);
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
        const o = d.orig as PlanViewItem;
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
    if (o.kind === 'line') {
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
    if ((o.kind === 'image' || (o.kind === 'view3d' && e.shiftKey)) && corner) {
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
      it.w = x1 - x0;
      if (it.kind !== 'schedule' && it.kind !== 'text') {
        it.y = y0;
        it.h = y1 - y0;
      }
      if (it.kind === 'plan' && o.kind === 'plan') {
        // Crop: the drawing stays where it is on the paper.
        const s = scaleById(o.scale).ratio;
        it.cx = o.cx + (x0 + x1 - (b.x * 2 + b.w)) / 2 / s;
        it.cy = o.cy + (y0 + y1 - (b.y * 2 + b.h)) / 2 / s;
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
    this.drag = null;
    this.guides = [];
    if (!d) return;
    if (d.started && (d.kind === 'move' || d.kind === 'resize' || d.kind === 'pan-plan')) {
      endLayoutPreview(this.app);
    } else if (d.kind === 'draw') {
      const a = d.start;
      let b = d.end ?? a;
      const tiny = Math.hypot(b.x - a.x, b.y - a.y) < 0.1;
      if (this.tool === 'line') {
        if (tiny) b = { x: a.x + 2, y: a.y };
        A.addItem(this.app, { id: layoutId('it'), kind: 'line', x: a.x, y: a.y, w: b.x - a.x, h: b.y - a.y, weight: 0.35, color: '#000000' });
      } else {
        if (tiny) b = { x: a.x + 2, y: a.y + 1.25 };
        A.addItem(this.app, { id: layoutId('it'), kind: 'rect', x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(b.x - a.x), h: Math.abs(b.y - a.y), weight: 0.35, color: '#000000' });
      }
      this.setTool('select');
    }
    this.invalidate();
  }

  private updateHover(e: PointerEvent): void {
    if (!this.composed) return;
    let cursor = this.tool === 'select' ? '' : 'crosshair';
    let hover: string | null = null;
    if (this.tool === 'select') {
      const hd = this.handleAt(e.clientX, e.clientY);
      if (hd) cursor = hd === 'a' || hd === 'b' ? 'crosshair' : `${hd}-resize`;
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
    if (g.item.kind === 'text') {
      this.focusTextField = true;
      this.propsDirty = true;
      this.renderProps();
    } else if (g.item.kind === 'view3d') void A.refreshViews(this.app, [g.id]);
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
    if (this.drag) return false;
    if (!ctrl && (e.key === 'Delete' || e.key === 'Backspace') && sel) {
      this.deleteItem(sel.id);
      return true;
    }
    if (!ctrl && e.key.startsWith('Arrow') && sel) {
      const s = e.shiftKey ? 0.5 : GRID;
      const dx = e.key === 'ArrowLeft' ? -s : e.key === 'ArrowRight' ? s : 0;
      const dy = e.key === 'ArrowUp' ? -s : e.key === 'ArrowDown' ? s : 0;
      editLayout(app, (l) => {
        const f = findItem(l, sel.id);
        if (f) {
          f.item.x += dx;
          f.item.y += dy;
        }
      });
      return true;
    }
    if (ctrl && !e.shiftKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 'd' && sel) {
        A.addItem(app, A.cloneItem(app, sel, 0.25, 0.25));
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
        A.addItem(app, A.cloneItem(app, clipboard, same ? 0.25 : 0, same ? 0.25 : 0));
        return true;
      }
    }
    if (!ctrl && (e.key === 'PageUp' || e.key === 'PageDown')) {
      const sheets = getLayout(app).sheets;
      const i = sheets.findIndex((s) => s.id === currentSheet(app)?.id);
      const next = sheets[i + (e.key === 'PageUp' ? -1 : 1)];
      if (next) setCurrentSheet(next.id);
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

  private deleteItem(id: string): void {
    editLayout(this.app, (l) => {
      const f = findItem(l, id);
      if (f) f.sheet.items.splice(f.index, 1);
    });
    selectItem(null);
  }

  private exportMenu(): void {
    const sheets = getLayout(this.app).sheets;
    const cur = currentSheet(this.app);
    this.popMenu([
      { label: `All sheets (${sheets.length})…`, run: () => void A.exportPdf(this.app, sheets, getLayout(this.app).titleBlock.project || 'Plans'), disabled: !sheets.length },
      { label: cur ? `This sheet (${cur.number})…` : 'This sheet…', run: () => cur && void A.exportPdf(this.app, [cur], `${cur.number} ${cur.name}`), disabled: !cur },
      { label: 'Floor plan only (quick)…', run: () => void A.quickPlanDialog(this.app, 'pdf') },
    ]);
  }

  private printMenu(): void {
    const sheets = getLayout(this.app).sheets;
    const cur = currentSheet(this.app);
    this.popMenu([
      { label: `All sheets (${sheets.length})…`, run: () => void A.printSheets(this.app, sheets, getLayout(this.app).titleBlock.project || 'Plans'), disabled: !sheets.length },
      { label: cur ? `This sheet (${cur.number})…` : 'This sheet…', run: () => cur && void A.printSheets(this.app, [cur], `${cur.number} ${cur.name}`), disabled: !cur },
      { label: 'Floor plan only (quick)…', run: () => void A.quickPlanDialog(this.app, 'print') },
    ]);
  }

  private popMenu(items: { label: string; run: () => void; disabled?: boolean }[]): void {
    const active = document.activeElement as HTMLElement | null;
    const anchor = active && this.root.contains(active) ? active : null;
    const pop = h('div', 'popover lay-menu');
    for (const it of items) {
      const b = h('button', 'menu-item');
      b.type = 'button';
      b.disabled = !!it.disabled;
      b.append(h('span', ''), h('span', 'menu-label', it.label), h('span', ''));
      b.addEventListener('click', () => {
        close();
        it.run();
      });
      pop.append(b);
    }
    const close = (): void => {
      pop.remove();
      document.removeEventListener('pointerdown', outside, true);
    };
    const outside = (ev: Event): void => {
      if (!pop.contains(ev.target as Node)) close();
    };
    document.body.append(pop);
    const r = (anchor ?? this.root).getBoundingClientRect();
    pop.style.top = `${r.bottom + 4}px`;
    pop.style.left = `${Math.max(8, Math.min(r.right - 230, window.innerWidth - 240))}px`;
    setTimeout(() => document.addEventListener('pointerdown', outside, true), 0);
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
      const sid = A.ensureSheet(this.app);
      const sheet = getLayout(this.app).sheets.find((s) => s.id === sid)!;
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
      el.append(h('p', 'muted hint', 'Create sheets to lay out floor plans, 3D views and schedules for printing.'));
      renderSections(el, [this.titleBlockSection()]);
      return;
    }
    const sel = selectedItem(app);
    if (sel) {
      el.append(h('h3', 'panel-title', ITEM_LABELS[sel.kind]));
      renderSections(el, this.itemSections(sel));
    } else {
      el.append(h('h3', 'panel-title', `Sheet ${sheet.number}`));
      renderSections(el, this.sheetSections(sheet));
      el.append(h('p', 'muted hint', 'Click an item on the sheet to edit it. Drag to move, use the handles to resize; Alt+drag pans a plan view inside its frame.'));
    }
    el.scrollTop = scroll;
    if (this.focusTextField) {
      this.focusTextField = false;
      const ta = el.querySelector('textarea');
      if (ta) {
        ta.focus();
        ta.select();
      }
    }
  }

  private titleBlockSection(): PropSection {
    return { title: 'Title Block', order: 50, fields: [{ kind: 'button', label: 'Edit title block…', run: () => void A.titleBlockDialog(this.app) }] };
  }

  private sheetSections(sheet: Sheet): PropSection[] {
    const app = this.app;
    const edit = (fn: (s: Sheet) => void): void =>
      editLayout(app, (l) => {
        const s = l.sheets.find((x) => x.id === sheet.id);
        if (s) fn(s);
      });
    const { w, h: hh } = sheetSize(sheet.paper, sheet.orientation);
    const d = getLayout(app).defaults;
    return [
      {
        title: 'Sheet',
        order: 0,
        fields: [
          { kind: 'text', label: 'Number', value: sheet.number, set: (v) => edit((s) => (s.number = v.trim() || s.number)) },
          { kind: 'text', label: 'Name', value: sheet.name, set: (v) => edit((s) => (s.name = v.trim() || s.name)) },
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
          { kind: 'info', label: 'Size', value: `${fmtIn(w)} × ${fmtIn(hh)}` },
          {
            kind: 'button',
            label: 'Use this paper for all sheets',
            run: () => A.setSheetPaper(app, sheet.id, sheet.paper, sheet.orientation, true),
          },
        ],
      },
      {
        title: 'Border',
        order: 10,
        fields: [
          { kind: 'select', label: 'Title strip', value: d.strip, options: A.stripOptions, set: (v) => editLayout(app, (l) => (l.defaults.strip = v as typeof d.strip)) },
          A.paperLengthField('Margin', d.margin, (v) => editLayout(app, (l) => (l.defaults.margin = Math.max(0.1, Math.min(2, v)))), 0.1),
        ],
      },
      this.titleBlockSection(),
      {
        title: 'Output',
        order: 60,
        fields: [
          { kind: 'button', label: 'Export this sheet as PDF…', run: () => void A.exportPdf(app, [sheet], `${sheet.number} ${sheet.name}`) },
          { kind: 'button', label: 'Print this sheet…', run: () => void A.printSheets(app, [sheet], `${sheet.number} ${sheet.name}`) },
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
      A.paperLengthField('X', it.x, (v) => edit((x) => (x.x = v))),
      A.paperLengthField('Y', it.y, (v) => edit((x) => (x.y = v))),
      ...(withSize !== 'none' ? [A.paperLengthField('Width', it.w, (v) => edit((x) => (x.w = Math.max(0.25, v))), 0.25)] : []),
      ...(withSize === 'both' ? [A.paperLengthField('Height', it.h, (v) => edit((x) => (x.h = Math.max(0.25, v))), 0.25)] : []),
    ];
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
              options: [...A.levelOptions(app), ...(app.store.level(it.levelId) ? [] : [{ value: it.levelId, label: '(deleted floor)' }])],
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
            {
              kind: 'select',
              label: 'Scale',
              value: it.scale,
              options: A.scaleOptions(),
              set: (v) =>
                edit((x) => {
                  if (x.kind === 'plan') x.scale = v;
                }),
            },
            { kind: 'select', label: 'Layer set', value: it.layerSetId ?? '', options: A.layerSetOptions(app), set: (v) => edit((x) => x.kind === 'plan' && (v ? (x.layerSetId = v) : delete x.layerSetId)) },
            { kind: 'text', label: 'Title', value: it.title, set: (v) => edit((x) => x.kind === 'plan' && (x.title = v)) },
            { kind: 'checkbox', label: 'Show title and scale', value: it.showTitle, set: (v) => edit((x) => x.kind === 'plan' && (x.showTitle = v)) },
            { kind: 'checkbox', label: 'Frame border', value: !!it.border, set: (v) => edit((x) => x.kind === 'plan' && (x.border = v)) },
            { kind: 'checkbox', label: 'Black & white', value: !!it.mono, set: (v) => edit((x) => x.kind === 'plan' && (x.mono = v)) },
            { kind: 'button', label: 'Fit floor in frame (largest scale)', run: () => A.refitPlanView(app, it.id) },
            { kind: 'button', label: 'Centre floor in frame', run: () => A.centerPlanView(app, it.id) },
            A.noteField(`1 paper inch = ${fmtPlan(1 / sc.ratio)} on the plan. Alt+drag pans the drawing inside its frame.`),
          ],
        });
        out.push({ title: 'Frame', order: 10, fields: frameFields('both') });
        break;
      }
      case 'view3d': {
        const cams = app.store.data.cameras ?? [];
        out.push({
          title: '3D View',
          order: 0,
          fields: [
            {
              kind: 'select',
              label: 'Camera',
              value: it.cameraId ?? '',
              options: [{ value: '', label: 'Captured view' }, ...cams.map((c) => ({ value: c.id, label: c.name }))],
              set: (v) => {
                edit((x) => {
                  if (x.kind === 'view3d') x.cameraId = v || null;
                });
                void A.refreshViews(app, [it.id]);
              },
            },
            { kind: 'button', label: 'Refresh rendering', primary: true, run: () => void A.refreshViews(app, [it.id]) },
            { kind: 'button', label: 'Use the current 3D view', run: () => void A.useCurrent3DView(app, it.id, currentPose(app)) },
            { kind: 'text', label: 'Title', value: it.title, set: (v) => edit((x) => x.kind === 'view3d' && (x.title = v)) },
            { kind: 'checkbox', label: 'Show title', value: it.showTitle, set: (v) => edit((x) => x.kind === 'view3d' && (x.showTitle = v)) },
            { kind: 'checkbox', label: 'Frame border', value: it.border !== false, set: (v) => edit((x) => x.kind === 'view3d' && (x.border = v)) },
            A.noteField(renderedInfo(app, it)),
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
              set: (v) => edit((x) => x.kind === 'schedule' && (x.scheduleId = v)),
            },
            { kind: 'checkbox', label: 'Sum similar rows', value: it.sumSimilar, set: (v) => edit((x) => x.kind === 'schedule' && (x.sumSimilar = v)) },
            { kind: 'checkbox', label: 'Show title', value: it.showTitle, set: (v) => edit((x) => x.kind === 'schedule' && (x.showTitle = v)) },
            { kind: 'number', label: 'Text size', value: it.fontSize, min: 4, max: 24, step: 0.5, unit: 'pt', set: (v) => edit((x) => x.kind === 'schedule' && (x.fontSize = v)) },
            {
              kind: 'button',
              label: 'Fit width to contents',
              run: () => {
                const fresh = A.newScheduleItem(app, it.scheduleId, it.sumSimilar, it.fontSize, 100);
                edit((x) => (x.w = fresh.w));
              },
            },
          ],
        });
        out.push({ title: 'Position', order: 10, fields: frameFields('width') });
        break;
      }
      case 'text':
        out.push({
          title: 'Text',
          order: 0,
          fields: [
            { kind: 'text', label: 'Text', value: it.text, multiline: true, set: (v) => edit((x) => x.kind === 'text' && (x.text = v)) },
            A.noteField('Macros: %project% %address% %client% %designer% %company% %date% %page% %numpages% %sheet_name% %sheet_number% %scale%. Ctrl+Enter applies.'),
            { kind: 'number', label: 'Size', value: it.fontSize, min: 3, max: 144, step: 1, unit: 'pt', set: (v) => edit((x) => x.kind === 'text' && (x.fontSize = v)) },
            { kind: 'checkbox', label: 'Bold', value: !!it.bold, set: (v) => edit((x) => x.kind === 'text' && (x.bold = v)) },
            {
              kind: 'select',
              label: 'Align',
              value: it.align ?? 'left',
              options: [
                { value: 'left', label: 'Left' },
                { value: 'center', label: 'Centre' },
                { value: 'right', label: 'Right' },
              ],
              set: (v) => edit((x) => x.kind === 'text' && (x.align = v as TextItem['align'])),
            },
            { kind: 'color', label: 'Colour', value: it.color ?? '#000000', set: (v) => edit((x) => x.kind === 'text' && (x.color = v)) },
            { kind: 'checkbox', label: 'Box around text', value: !!it.border, set: (v) => edit((x) => x.kind === 'text' && (x.border = v)) },
          ],
        });
        out.push({ title: 'Position', order: 10, fields: frameFields('width') });
        break;
      case 'image':
        out.push({
          title: 'Image',
          order: 0,
          fields: [
            { kind: 'button', label: 'Replace image…', run: () => void this.replaceImage(it.id) },
            { kind: 'checkbox', label: 'Frame border', value: !!it.border, set: (v) => edit((x) => x.kind === 'image' && (x.border = v)) },
            A.noteField('Corner handles keep the proportions.'),
          ],
        });
        out.push({ title: 'Frame', order: 10, fields: frameFields('both') });
        break;
      case 'line':
      case 'rect': {
        const weights = it.kind === 'rect' ? [0, ...LINE_WEIGHTS] : LINE_WEIGHTS;
        const fields: Field[] = [
          {
            kind: 'select',
            label: 'Line weight',
            value: String(it.weight),
            options: [...weights.map((w) => ({ value: String(w), label: w === 0 ? 'No outline' : `${w} mm` })), ...(weights.includes(it.weight) ? [] : [{ value: String(it.weight), label: `${it.weight} mm` }])],
            set: (v) => edit((x) => (x.kind === 'line' || x.kind === 'rect') && (x.weight = Number(v))),
          },
          { kind: 'color', label: 'Colour', value: it.color, set: (v) => edit((x) => (x.kind === 'line' || x.kind === 'rect') && (x.color = v)) },
        ];
        if (it.kind === 'line') fields.push({ kind: 'checkbox', label: 'Dashed', value: !!it.dash, set: (v) => edit((x) => x.kind === 'line' && (x.dash = v)) });
        else {
          fields.push({ kind: 'checkbox', label: 'Filled', value: !!it.fill, set: (v) => edit((x) => x.kind === 'rect' && (v ? (x.fill = x.fill ?? '#e8e6e0') : delete x.fill)) });
          if (it.fill) fields.push({ kind: 'color', label: 'Fill colour', value: it.fill, set: (v) => edit((x) => x.kind === 'rect' && (x.fill = v)) });
        }
        out.push({ title: ITEM_LABELS[it.kind], order: 0, fields });
        out.push({
          title: it.kind === 'line' ? 'Ends' : 'Frame',
          order: 10,
          fields:
            it.kind === 'line'
              ? [
                  A.paperLengthField('Start X', it.x, (v) => edit((x) => ((x.w += x.x - v), (x.x = v)))),
                  A.paperLengthField('Start Y', it.y, (v) => edit((x) => ((x.h += x.y - v), (x.y = v)))),
                  A.paperLengthField('End X', it.x + it.w, (v) => edit((x) => (x.w = v - x.x))),
                  A.paperLengthField('End Y', it.y + it.h, (v) => edit((x) => (x.h = v - x.y))),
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
        { kind: 'button', label: 'Duplicate (Ctrl+D)', run: () => A.addItem(app, A.cloneItem(app, it, 0.25, 0.25)) },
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
  editLayout(app, (l) => {
    const f = findItem(l, id);
    if (!f) return;
    f.sheet.items.splice(f.index, 1);
    if (where === 'front') f.sheet.items.push(f.item);
    else f.sheet.items.unshift(f.item);
  });
}

function constrain45(from: P, to: P): P {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const L = Math.hypot(dx, dy);
  const a = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
  return { x: from.x + Math.cos(a) * L, y: from.y + Math.sin(a) * L };
}

function fmtIn(v: number): string {
  return `${Math.round(v * 100) / 100}"`;
}

function fmtPlan(inches: number): string {
  const ft = inches / 12;
  return Number.isInteger(Math.round(ft * 100) / 100) ? `${Math.round(ft)}'` : `${Math.round(inches)}"`;
}

function renderedInfo(app: App, it: View3DItem): string {
  const src = it.imageId ? app.store.data.layoutImages?.[it.imageId] : undefined;
  if (!src) return 'Not rendered yet.';
  return `Rendered image ${Math.round((src.length * 0.75) / 1024)} KB. Refresh after changing the model.`;
}

// Workspace view plumbing ------------------------------------------------------

let active: LayoutView | null = null;

export function mountLayout(app: App, el: HTMLElement): void {
  active?.dispose();
  active = new LayoutView(app);
  el.append(active.root);
  active.render();
  requestAnimationFrame(() => active?.fitView());
}

export function unmountLayout(): void {
  active?.dispose();
  active = null;
}

export function layoutKeyDown(e: KeyboardEvent): boolean {
  return active ? active.keyDown(e) : false;
}

/** Re-render the open layout view (no-op when it isn't showing). */
export function refreshLayoutView(props = true): void {
  active?.invalidate(props);
}

export function activeLayoutView(): LayoutView | null {
  return active;
}


// ---------------------------------------------------------------- Layout toolbar commands (Chief's Layout row 2)

const onLayout = (): boolean => !!active;
for (const [mode, label, desc] of [
  ['text', 'Layout Text', 'Click on the sheet to place a text box.'],
  ['line', 'Layout Line', 'Drag on the sheet to draw a line.'],
  ['rect', 'Layout Box', 'Drag on the sheet to draw a rectangle.'],
] as const) {
  registerCommand({
    id: `layout.draw.${mode}`,
    label,
    menu: 'Tools/Layout',
    order: 630,
    description: desc,
    enabled: onLayout,
    checked: () => active?.tool === mode,
    run: () => active?.setTool(active.tool === mode ? 'select' : mode),
  });
}
registerCommand({ id: 'layout.addImage', label: 'Add Image…', menu: 'Tools/Layout', order: 614, description: 'Add an image or logo to the sheet.', enabled: onLayout, run: () => void active?.addImage() });
registerCommand({ id: 'layout.zoomIn', label: 'Zoom In (Layout)', menu: 'Tools/Layout', order: 640, enabled: onLayout, run: () => active?.zoomBy(1.25) });
registerCommand({ id: 'layout.zoomOut', label: 'Zoom Out (Layout)', menu: 'Tools/Layout', order: 641, enabled: onLayout, run: () => active?.zoomBy(1 / 1.25) });
registerCommand({ id: 'layout.fitSheet', label: 'Fill Window (Layout)', menu: 'Tools/Layout', order: 642, description: 'Fit the sheet to the window.', enabled: onLayout, run: () => active?.fitView() });
