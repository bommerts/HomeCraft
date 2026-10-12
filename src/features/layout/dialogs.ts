// Layout dialogs: Send to Layout (plan, 3D and elevation views), the add-view
// dialogs of the layout toolbar, Layout Page Information and revisions, the
// title block, Print / Export PDF (page range, colour, line weights and a
// preview), Print Preview, Drawing Sheet Setup and Layout Page Display
// Options. Field helpers show paper measurements as inches and fractions
// (millimetres for metric users), like Chief's layout.

import type { App } from '../../core/app';
import { schedules, type Field, type PropSection } from '../../core/registry';
import { isMetric, parseLength } from '../../core/units';
import { planBaseName } from '../cad-exchange/form';
import * as A from './actions';
import { currentPose, renderPose, renderSize, toJpegDataUrl } from './capture';
import { inchText, sheetElements, sheetFrame, type ColorMode } from './compose';
import {
  LAYOUT_LAYERS,
  layoutId,
  newSheet,
  sheetNameFor,
  type CameraPose,
  type ElevationItem,
  type ImageItem,
  type LayoutDefaults,
  type Revision,
  type Sheet,
  type SheetItem,
  type StripPos,
  type TitleBlock,
  type View3DItem,
} from './model';
import { PAPERS, SCALES, scaleById, type Orientation, type PaperId } from './paper';
import { currentSheet, editLayout, getLayout, MASTER_ID, requestPlacement, setCurrentSheet, setLayoutImage, sheetById } from './state';
import { svgDocument } from './svg';

// ---------------------------------------------------------------------------
// Field helpers

const paperOptions = PAPERS.map((p) => ({ value: p.id, label: p.label }));
const orientationOptions = [
  { value: 'landscape', label: 'Landscape' },
  { value: 'portrait', label: 'Portrait' },
];
export const stripOptions: { value: StripPos; label: string }[] = [
  { value: 'auto', label: 'Auto (right, large sheets)' },
  { value: 'right', label: 'Right side' },
  { value: 'bottom', label: 'Bottom' },
  { value: 'none', label: 'None (border only)' },
];

export function scaleOptions(withAuto = false): { value: string; label: string }[] {
  const imperial = SCALES.filter((s) => !s.metric);
  const metric = SCALES.filter((s) => s.metric);
  const list = isMetric() ? [...metric, ...imperial] : [...imperial, ...metric];
  return [...(withAuto ? [{ value: 'auto', label: 'Fit to Sheet (largest scale that fits)' }] : []), ...list.map((s) => ({ value: s.id, label: s.label }))];
}

export function levelOptions(app: App): { value: string; label: string }[] {
  return [...app.store.data.levels].reverse().map((l) => ({ value: l.id, label: l.name }));
}

export function layerSetOptions(app: App, current?: string): { value: string; label: string }[] {
  const sets = app.store.data.layerSets.map((s) => ({ value: s.id, label: s.name }));
  if (current && !sets.some((s) => s.value === current)) sets.push({ value: current, label: '(deleted layer set)' });
  return sets;
}

/** Pages to send a view to: every page, plus "New page". */
export function pageOptions(app: App): { value: string; label: string }[] {
  return [...getLayout(app).sheets.map((s) => ({ value: s.id, label: `${s.number}  ${s.name}` })), { value: 'new', label: 'New page' }];
}

/** A full-width muted note row for property panels and dialogs. */
export function noteField(text: string): Field {
  return {
    kind: 'custom',
    render: (el) => {
      el.className += ' lay-note';
      el.textContent = text;
    },
  };
}

/** Paper inches as text: inches and sixteenths (10 3/16"), or millimetres for metric users. */
export function paperText(inches: number): string {
  if (isMetric()) return `${Math.round(inches * 254) / 10} mm`;
  return inchText(inches);
}

/** Parse a typed paper measurement (inches and fractions, or mm for metric users). */
export function parsePaper(text: string): number | null {
  return parseLength(text, isMetric() ? 'mm' : 'in');
}

/** A paper measurement field shown in the plan's number style for paper: inches and fractions (or mm). */
export function paperLengthField(label: string, inches: number, set: (inches: number) => void, min = -1000): Field {
  return {
    kind: 'text',
    label,
    value: paperText(inches),
    set: (v) => {
      const n = parsePaper(v);
      if (n !== null && Number.isFinite(n)) set(Math.max(min, n));
    },
  };
}

/** Text size as Chief's character height (paper inches), stored as a point size. */
export function textSizeField(label: string, points: number, set: (points: number) => void): Field {
  // Character height is the cap height of the type.
  const toIn = (pt: number): number => (pt / 72) * 0.718;
  return paperLengthField(label, toIn(points), (inches) => set(Math.max(2, Math.min(200, (inches / 0.718) * 72))), 0.02);
}

/** Show the layout tab (for commands run from other views). */
export function openLayout(app: App): void {
  if (app.layout !== 'layout') app.setLayout('layout');
}

// ---------------------------------------------------------------------------
// Send to Layout

let lastSend = { scale: '', style: 'image' as 'image' | 'always' | 'lines' | 'picture', show: true, elevStyle: 'lines' as 'lines' | 'image' | 'picture' };

function sendPosition(app: App, defaultPage: string): { fields: Field[]; get(): { page: string; show: boolean } } {
  let page = defaultPage;
  let show = lastSend.show;
  return {
    fields: [
      { kind: 'select', label: 'Send to Layout Page', value: page, options: pageOptions(app), set: (v) => (page = v) },
      { kind: 'checkbox', label: 'Show Layout Page (click on the page to place the view)', value: show, set: (v) => (show = v) },
    ],
    get: () => ({ page, show }),
  };
}

/** The page a view goes to: an existing page, or a new one named after the view. */
function targetPage(app: App, page: string, name: string): string {
  if (page !== 'new' && sheetById(getLayout(app), page)) return page;
  const last = getLayout(app).sheets[getLayout(app).sheets.length - 1];
  return A.addSheet(app, name, last?.id);
}

/** Put an item on a page: attached to the pointer to click it into place, or straight onto the page. */
function deliver(app: App, item: SheetItem, sheetId: string, show: boolean): void {
  if (show) {
    setCurrentSheet(sheetId);
    openLayout(app);
    requestPlacement(app, item, sheetId);
  } else {
    A.addItem(app, item, sheetId);
    app.ui.toast(`Sent to layout page ${sheetById(getLayout(app), sheetId)?.number ?? ''}`, 'success');
  }
}

/** The default page for a sent view: the current page when nothing is on it yet, else a new page. */
function defaultPlanPage(app: App): string {
  const cur = currentSheet(app);
  return cur && cur.id !== MASTER_ID && !cur.items.length ? cur.id : 'new';
}

/** File > Send to Layout from a plan view [M p.1398]: page, scale and layer set (the active one by default). */
export async function sendPlanDialog(app: App, opts: { levelId?: string } = {}): Promise<void> {
  let levelId = opts.levelId ?? app.levelId;
  let scale = lastSend.scale || drawingScale(app);
  let layerSet = app.store.data.activeLayerSet;
  const pos = sendPosition(app, defaultPlanPage(app));
  const r = await app.ui.dialog({
    title: 'Send to Layout',
    width: '480px',
    sections: [
      {
        title: 'Source View',
        fields: [
          { kind: 'select', label: 'Floor', value: levelId, options: levelOptions(app), set: (v) => (levelId = v) },
          { kind: 'select', label: 'Layer set', value: layerSet, options: layerSetOptions(app), set: (v) => (layerSet = v) },
          noteField('The view keeps this layer set: changing the plan’s active layer set later does not change the page.'),
        ],
      },
      { title: 'Send Position', fields: pos.fields },
      { title: 'Scaling', fields: [{ kind: 'select', label: 'Drawing scale', value: scale, options: scaleOptions(true), set: (v) => (scale = v) }] },
    ],
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  lastSend = { ...lastSend, scale, show: pos.get().show };
  const name = sheetNameFor(app.store.level(levelId)?.name ?? 'Floor');
  const sid = targetPage(app, pos.get().page, name);
  const sheet = sheetById(getLayout(app), sid)!;
  const item = A.fitPlanItem(app, levelId, A.drawableOf(app, sheet), scale, layerSet);
  deliver(app, item, sid, pos.get().show);
}

/** The active 3D tab's camera: its saved camera id (if any), pose, and whether it is an orthographic elevation. */
function active3d(app: App): { camId: string | null; pose: CameraPose; name: string; ortho: boolean; kind: string } {
  const a = app.views.active;
  const camId = a.camId ?? null;
  const cam = camId ? (app.store.data.cameras ?? []).find((c) => c.id === camId) : undefined;
  const pose = currentPose(app);
  return { camId: cam ? cam.id : null, pose, name: cam?.name ?? a.name ?? a.typeLabel ?? '3D View', ortho: pose.kind === 'orthographic', kind: a.kind };
}

/** File > Send to Layout from a 3D view [M p.1399-1401]: Live View, Plot Lines or a picture. */
export async function send3dDialog(app: App): Promise<void> {
  const src = active3d(app);
  const pos = sendPosition(app, defaultPlanPage(app));
  const ortho = src.ortho && !!src.camId;
  let style: string = ortho ? lastSend.elevStyle : lastSend.style;
  let scale = lastSend.scale && lastSend.scale !== 'auto' ? lastSend.scale : drawingScale(app);
  const styles = ortho
    ? [
        { value: 'lines', label: 'Plot Lines, to scale (vector, white background)' },
        { value: 'image', label: 'Live View (rendered, updates on demand)' },
        { value: 'picture', label: 'Current Screen As Image (static)' },
      ]
    : [
        { value: 'image', label: 'Live View — Update on Demand' },
        { value: 'always', label: 'Live View — Always Update' },
        { value: 'lines', label: 'Plot Lines (vector, white background)' },
        { value: 'picture', label: 'Current Screen As Image (static)' },
      ];
  const r = await app.ui.dialog({
    title: 'Send to Layout',
    width: '480px',
    sections: [
      { title: 'Source View', fields: [{ kind: 'info', label: src.kind === 'elevation' ? 'Cross Section/Elevation' : 'Camera view', value: src.name }] },
      { title: 'Send Position', fields: pos.fields },
      {
        title: 'Send Options',
        fields: [
          { kind: 'select', label: 'Send as', value: style, options: styles, set: (v) => (style = v) },
          ...(ortho ? [{ kind: 'select', label: 'Drawing scale', value: scale, options: scaleOptions(false), set: (v: string) => (scale = v) } as Field] : [noteField('Perspective views are sent at about half the page size (Fit to Sheet, no scale); resize them on the page.')]),
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  if (ortho) lastSend = { ...lastSend, elevStyle: style as typeof lastSend.elevStyle, show: pos.get().show, scale };
  else lastSend = { ...lastSend, style: style as typeof lastSend.style, show: pos.get().show };
  const sid = targetPage(app, pos.get().page, ortho ? 'Elevations' : '3D Views');
  const sheet = sheetById(getLayout(app), sid)!;
  const area = A.drawableOf(app, sheet);
  const title = src.name.toUpperCase();
  let item: SheetItem;
  if (style === 'picture') {
    item = await pictureOfView(app, src.pose, area, src.camId);
  } else if (ortho && style === 'lines') {
    item = elevationOfCamera(src.camId!, src.pose, scale, area, title);
  } else {
    const v = A.new3DItem(area, src.camId ? null : src.pose, src.camId, title, style === 'lines' ? 'lines' : 'image');
    if (style === 'always') v.always = true;
    item = v;
  }
  deliver(app, item, sid, pos.get().show);
}

/** An elevation item for a saved orthographic camera (cross section / elevation) at a scale. */
function elevationOfCamera(camId: string, pose: CameraPose, scaleId: string, area: { w: number; h: number }, title: string): ElevationItem {
  const s = scaleById(scaleId).ratio;
  // The camera shows `fov` inches top to bottom; keep the tab's proportions.
  const viewH = Math.max(pose.fov, 24);
  const viewW = viewH * 1.6;
  const w = Math.min(area.w, viewW * s);
  const h = Math.min(area.h - A.LABEL_SPACE, viewH * s);
  // View-plane centre of the camera's target.
  const f = { x: pose.target.x - pose.position.x, y: pose.target.y - pose.position.y, z: pose.target.z - pose.position.z };
  const len = Math.hypot(f.x, f.y, f.z) || 1;
  const fx = f.x / len;
  const fz = f.z / len;
  // right = forward × up (horizontal views): (−fz, 0, fx).
  const rl = Math.hypot(fz, fx) || 1;
  const cx = (-fz / rl) * pose.target.x + (fx / rl) * pose.target.z;
  return { id: layoutId('it'), kind: 'elevation', cameraId: camId, scale: scaleId, cx, cy: pose.target.y, x: 0, y: 0, w, h, title, showTitle: true };
}

/** "Current Screen As Image": a static picture of the view at print resolution (capped). */
async function pictureOfView(app: App, pose: CameraPose, area: { x: number; y: number; w: number; h: number }, camId: string | null): Promise<ImageItem> {
  const cam = camId ? (app.store.data.cameras ?? []).find((c) => c.id === camId) : undefined;
  const w = Math.min(area.w, Math.max(4, area.w * 0.55));
  const h = Math.min(area.h - A.LABEL_SPACE, w * 0.66);
  const size = renderSize(w, h);
  const src = renderPose(app, pose, size.w, size.h, cam?.clip ?? undefined);
  const jpg = await toJpegDataUrl(src, 3000, 0.88);
  const imageId = layoutId('img');
  setLayoutImage(app, imageId, jpg.url);
  return { id: layoutId('it'), kind: 'image', x: area.x + (area.w - w) / 2, y: area.y + (area.h - h) / 2, w, h, imageId, border: true };
}

// ---------------------------------------------------------------------------
// Layout toolbar: add views

export async function addPlanViewDialog(app: App): Promise<void> {
  await sendPlanDialog(app);
}

export async function add3DViewDialog(app: App, current: () => CameraPose): Promise<void> {
  const cams = app.store.data.cameras ?? [];
  let choice = 'front';
  let style = 'image';
  const r = await app.ui.dialog({
    title: 'Add 3D View',
    width: '480px',
    sections: [
      {
        title: '3D view',
        fields: [
          {
            kind: 'select',
            label: 'View',
            value: choice,
            options: [
              { value: 'front', label: 'Front perspective (whole house)' },
              { value: 'rear', label: 'Rear perspective (whole house)' },
              { value: 'current', label: 'Current 3D view' },
              ...cams.map((c) => ({ value: `cam:${c.id}`, label: `Saved camera: ${c.name}` })),
            ],
            set: (v) => (choice = v),
          },
          {
            kind: 'select',
            label: 'Send as',
            value: style,
            options: [
              { value: 'image', label: 'Live View — Update on Demand' },
              { value: 'always', label: 'Live View — Always Update' },
              { value: 'lines', label: 'Plot Lines (vector, white background)' },
            ],
            set: (v) => (style = v),
          },
          noteField('Live views are linked to the model: they render when shown, printed or exported and are not stored in the plan file.'),
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: 'Add', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  const sid = A.ensureSheet(app, '3D Views');
  const sheet = sheetById(getLayout(app), sid)!;
  const area = A.drawableOf(app, sheet);
  const taken = A.takenRects(app, sheet);
  const st = style === 'lines' ? 'lines' : 'image';
  let item: View3DItem;
  if (choice.startsWith('cam:')) {
    const cam = cams.find((c) => `cam:${c.id}` === choice);
    item = A.new3DItem(area, null, cam?.id ?? null, (cam?.name ?? '3D VIEW').toUpperCase(), st);
  } else if (choice === 'front' || choice === 'rear') {
    item = A.new3DItem(area, null, null, choice === 'front' ? 'FRONT PERSPECTIVE' : 'REAR PERSPECTIVE', st);
    item.pose = A.wholeHousePose(app, item.w / item.h, choice);
  } else {
    item = A.new3DItem(area, current(), null, '3D VIEW', st);
  }
  if (style === 'always') item.always = true;
  A.placeInFreeSpace(item, area, taken);
  A.addItem(app, item, sid);
}

/** Add exterior elevations (front, rear, left, right) or a saved section/elevation camera, to scale. */
export async function addElevationDialog(app: App): Promise<void> {
  const cams = (app.store.data.cameras ?? []).filter((c) => c.kind === 'orthographic');
  let choice = 'all';
  let scale = 'auto';
  const pos = sendPosition(app, defaultPlanPage(app));
  const r = await app.ui.dialog({
    title: 'Add Elevation View',
    width: '480px',
    sections: [
      {
        title: 'View',
        fields: [
          {
            kind: 'select',
            label: 'Elevation',
            value: choice,
            options: [
              { value: 'all', label: 'All four exterior elevations' },
              { value: 'front', label: 'Front elevation' },
              { value: 'back', label: 'Rear elevation' },
              { value: 'left', label: 'Left elevation' },
              { value: 'right', label: 'Right elevation' },
              ...cams.map((c) => ({ value: `cam:${c.id}`, label: `Saved view: ${c.name}` })),
            ],
            set: (v) => (choice = v),
          },
          { kind: 'select', label: 'Drawing scale', value: scale, options: scaleOptions(true), set: (v) => (scale = v) },
          noteField('Elevations are Plot Lines: vector line drawings on white, to scale, with hidden lines removed. They update when the page is printed or exported, or with Update View.'),
        ],
      },
      { title: 'Send Position', fields: pos.fields },
    ],
    buttons: [
      { id: 'ok', label: 'Add', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  const sid = targetPage(app, pos.get().page, 'Elevations');
  const sheet = sheetById(getLayout(app), sid)!;
  const area = A.drawableOf(app, sheet);
  if (choice.startsWith('cam:')) {
    const cam = cams.find((c) => `cam:${c.id}` === choice)!;
    const item = elevationOfCamera(cam.id, { kind: 'orthographic', position: cam.position, target: cam.target, fov: cam.fov }, scale === 'auto' ? drawingScale(app) : scale, area, cam.name.toUpperCase());
    deliver(app, item, sid, pos.get().show);
    return;
  }
  const sides = choice === 'all' ? (['front', 'back', 'left', 'right'] as const) : ([choice] as ('front' | 'back' | 'left' | 'right')[]);
  const items = A.elevationItems(app, [...sides], area, sides.length > 1 ? 2 : 1, scale);
  if (items.length === 1) {
    deliver(app, items[0], sid, pos.get().show);
    return;
  }
  editLayout(app, (l) => sheetById(l, sid)?.items.push(...items));
  setCurrentSheet(sid);
  openLayout(app);
}

export async function addScheduleDialog(app: App): Promise<void> {
  const list = schedules.sorted();
  if (!list.length) {
    app.ui.toast('No schedules are available.', 'error');
    return;
  }
  let id = list[0].id;
  let sum = false;
  const r = await app.ui.dialog({
    title: 'Add Schedule',
    sections: [
      {
        title: 'Schedule',
        fields: [
          { kind: 'select', label: 'Schedule', value: id, options: list.map((s) => ({ value: s.id, label: s.title })), set: (v) => (id = v) },
          { kind: 'checkbox', label: 'Sum similar rows (one row per identical item, with a quantity)', value: sum, set: (v) => (sum = v) },
          noteField('Long schedules wrap into side-by-side tables and continue on the next page. Double-click a placed schedule for its specification.'),
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: 'Add', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r === 'ok') A.placeSchedule(app, id, sum);
}

// ---------------------------------------------------------------------------
// Page information, revisions, title block

export async function titleBlockDialog(app: App): Promise<void> {
  const tb = getLayout(app).titleBlock;
  const set = (k: keyof TitleBlock) => (v: string) => editLayout(app, (l) => (l.titleBlock[k] = v.trim()));
  const d = getLayout(app).defaults;
  await app.ui.dialog({
    title: 'Title Block',
    width: '520px',
    body: (el) => {
      const p = document.createElement('p');
      p.className = 'muted';
      p.textContent = 'Shown in the title strip of every page. Text can use macros such as %project%, %client%, %date%, %page% and %numpages%.';
      el.append(p);
    },
    sections: [
      {
        title: 'Project',
        fields: [
          { kind: 'text', label: 'Project name', value: tb.project, set: set('project') },
          { kind: 'text', label: 'Address', value: tb.address, multiline: true, set: set('address') },
          { kind: 'text', label: 'Client', value: tb.client, set: set('client') },
        ],
      },
      {
        title: 'Designer',
        fields: [
          { kind: 'text', label: 'Company', value: tb.company, set: set('company') },
          { kind: 'text', label: 'Designer', value: tb.designer, set: set('designer') },
          { kind: 'text', label: 'Phone / email', value: tb.phone, set: set('phone') },
        ],
      },
      {
        title: 'Issue',
        fields: [
          { kind: 'text', label: 'Date', value: tb.date, set: set('date') },
          noteField("Leave the date empty to print today's date."),
          { kind: 'text', label: 'Revision', value: tb.revision, set: set('revision') },
          { kind: 'text', label: 'Notes', value: tb.notes, multiline: true, set: set('notes') },
        ],
      },
      {
        title: 'Sheet Border',
        collapsed: true,
        fields: [
          { kind: 'select', label: 'Title strip', value: d.strip, options: stripOptions, set: (v) => editLayout(app, (l) => (l.defaults.strip = v as StripPos)) },
          paperLengthField('Border margin', d.margin, (v) => editLayout(app, (l) => (l.defaults.margin = Math.max(0.1, Math.min(2, v)))), 0.1),
        ],
      },
    ],
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

function todayText(): string {
  return new Date().toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

/** Tools > Layout > Add Layout Revision [M p.1421]: label, date, by, description and the pages it applies to. */
export async function revisionDialog(app: App, existing?: Revision): Promise<void> {
  const l = getLayout(app);
  const cur = currentSheet(app);
  const rev: Revision = existing
    ? { ...existing }
    : { id: layoutId('rv'), number: String((l.revisions ?? []).length + 1), date: todayText(), description: '', by: l.titleBlock.designer || l.titleBlock.company || '', ...(cur && cur.id !== MASTER_ID ? { sheetId: cur.id } : {}) };
  const r = await app.ui.dialog({
    title: existing ? 'Revision Specification' : 'Add Layout Revision',
    width: '460px',
    sections: [
      {
        title: 'Revised Pages',
        fields: [
          {
            kind: 'select',
            label: 'Page',
            value: rev.sheetId ?? '',
            options: [{ value: '', label: 'All pages' }, ...l.sheets.map((s) => ({ value: s.id, label: `${s.number}  ${s.name}` }))],
            set: (v) => (v ? (rev.sheetId = v) : delete rev.sheetId),
          },
        ],
      },
      {
        title: 'Revision Information',
        fields: [
          { kind: 'text', label: 'Label', value: rev.number, set: (v) => (rev.number = v.trim()) },
          { kind: 'text', label: 'Date', value: rev.date, set: (v) => (rev.date = v.trim()) },
          { kind: 'text', label: 'Revised by', value: rev.by, set: (v) => (rev.by = v.trim()) },
          { kind: 'text', label: 'Description', value: rev.description, multiline: true, set: (v) => (rev.description = v.trim()) },
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      ...(existing ? [{ id: 'delete', label: 'Delete', danger: true }] : []),
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r === 'delete' && existing) editLayout(app, (x) => (x.revisions = (x.revisions ?? []).filter((q) => q.id !== existing.id)));
  if (r !== 'ok') return;
  editLayout(app, (x) => {
    x.revisions ??= [];
    const i = x.revisions.findIndex((q) => q.id === rev.id);
    if (i >= 0) x.revisions[i] = rev;
    else x.revisions.push(rev);
  });
}

/** Edit Page Information [M p.1420]: the page's number, title, description, table and template options, and its revisions. */
export async function pageInfoDialog(app: App, sheetId?: string): Promise<void> {
  const s = sheetById(getLayout(app), sheetId ?? currentSheet(app)?.id);
  if (!s || s.id === MASTER_ID) {
    await titleBlockDialog(app);
    return;
  }
  const edit = (fn: (x: Sheet) => void): void => editLayout(app, (l) => {
    const x = l.sheets.find((q) => q.id === s.id);
    if (x) fn(x);
  });
  const revs = (getLayout(app).revisions ?? []).filter((r) => !r.sheetId || r.sheetId === s.id);
  const r = await app.ui.dialog({
    title: 'Layout Page Information',
    width: '500px',
    sections: [
      {
        title: 'Page Information',
        fields: [
          {
            kind: 'text',
            label: 'Label (page number)',
            value: s.number,
            set: (v) =>
              edit((x) => {
                const t = v.trim();
                if (!t) {
                  delete x.customNumber;
                  return;
                }
                x.number = t;
                x.customNumber = true;
              }),
          },
          noteField('Pages are numbered by their position (A-1, A-2…). Typing a label keeps it; clear it to number the page by position again.'),
          { kind: 'text', label: 'Title', value: s.name, set: (v) => edit((x) => (x.name = v.trim() || x.name)) },
          { kind: 'text', label: 'Description', value: s.description ?? '', multiline: true, set: (v) => edit((x) => (v.trim() ? (x.description = v.trim()) : delete x.description)) },
          { kind: 'checkbox', label: 'Include in Layout Page Table', value: s.inTable !== false, set: (v) => edit((x) => (v ? delete x.inTable : (x.inTable = false))) },
        ],
      },
      {
        title: 'Page Template Options',
        fields: [
          { kind: 'checkbox', label: 'Show the page template (page 0) on this page', value: !s.noMaster, set: (v) => edit((x) => (v ? delete x.noMaster : (x.noMaster = true))) },
        ],
      },
      {
        title: 'Page Revisions',
        fields: [
          ...revs.map((rv) => ({ kind: 'button', label: `${rv.number || '—'}  ${rv.date}  ${rv.description || '(no description)'}${rv.sheetId ? '' : '  (all pages)'}`, run: () => void revisionDialog(app, rv) }) as Field),
          ...(revs.length ? [] : [noteField('No revisions on this page.')]),
          { kind: 'button', label: 'New revision…', run: () => void revisionDialog(app) },
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: 'Close', primary: true },
      { id: 'tb', label: 'Title Block…' },
    ],
  });
  if (r === 'tb') await titleBlockDialog(app);
}

/** Tools > Layout > Change Layout Page: go to a page by its number or title. */
export async function changePageDialog(app: App): Promise<void> {
  const l = getLayout(app);
  let id = currentSheet(app)?.id ?? MASTER_ID;
  const r = await app.ui.dialog({
    title: 'Go To Layout Page',
    sections: [
      {
        title: 'Page',
        fields: [{ kind: 'select', label: 'Page', value: id, options: [{ value: MASTER_ID, label: '0  Page Template' }, ...l.sheets.map((s) => ({ value: s.id, label: `${s.number}  ${s.name}` }))], set: (v) => (id = v) }],
      },
    ],
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  setCurrentSheet(id);
  openLayout(app);
}

/** Layout Page Display Options: the layout's own layers, on or off. */
export async function displayOptionsDialog(app: App): Promise<void> {
  const hidden = new Set(getLayout(app).hidden ?? []);
  await app.ui.dialog({
    title: 'Layout Page Display Options',
    width: '420px',
    sections: [
      {
        title: 'Layers',
        fields: [
          ...LAYOUT_LAYERS.map(
            (ly) =>
              ({
                kind: 'checkbox',
                label: ly.name,
                value: !hidden.has(ly.id),
                set: (v: boolean) =>
                  editLayout(app, (l) => {
                    const h = new Set(l.hidden ?? []);
                    if (v) h.delete(ly.id);
                    else h.add(ly.id);
                    l.hidden = h.size ? [...h] : undefined;
                  }),
              }) as Field,
          ),
          noteField('Layers that are off are neither shown nor printed. Views sent from the plan keep their own layer sets.'),
        ],
      },
    ],
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

// ---------------------------------------------------------------------------
// Printing and PDF export

interface OutputPrefs {
  color: ColorMode;
  lineWeights: boolean;
}
let outputPrefs: OutputPrefs = { color: 'color', lineWeights: true };

/** A live print preview of one composed page (SVG), for dialogs. */
function previewBox(): { el: HTMLElement; show(app: App, sheet: Sheet | null, opts: { color: ColorMode; lineWeights: boolean; defaults?: Partial<LayoutDefaults> }, label: string): void } {
  const el = document.createElement('div');
  el.className = 'lay-preview';
  const pic = document.createElement('div');
  pic.className = 'lay-preview-page';
  const cap = document.createElement('div');
  cap.className = 'lay-preview-cap muted';
  el.append(pic, cap);
  return {
    el,
    show(app, sheet, opts, label) {
      cap.textContent = label;
      if (!sheet) {
        pic.replaceChildren();
        return;
      }
      const c = A.composeForOutput(app, [sheet], { color: opts.color, lineWeights: opts.lineWeights, defaults: opts.defaults })[0];
      pic.innerHTML = svgDocument(c.w, c.h, sheetElements(c), { idPrefix: 'pv' });
      const svg = pic.querySelector('svg');
      if (svg) {
        svg.removeAttribute('width');
        svg.removeAttribute('height');
        svg.style.aspectRatio = `${c.w} / ${c.h}`;
      }
    },
  };
}

/**
 * File > Print and File > Export > Export PDF in a layout [M p.1441]: Print
 * Range (all pages, the current page or a list like "1-3, 5"), Print in
 * Color / Grayscale / Black & White, Print Line Weights, and a preview.
 */
export async function layoutOutputDialog(app: App, mode: 'pdf' | 'print'): Promise<void> {
  const sheets = getLayout(app).sheets;
  if (!sheets.length) {
    await quickPlanDialog(app, mode);
    return;
  }
  const cur = currentSheet(app);
  const curIndex = Math.max(0, sheets.findIndex((s) => s.id === cur?.id));
  let range = 'all' as 'all' | 'current' | 'pages';
  let pagesText = `1-${sheets.length}`;
  const prefs = { ...outputPrefs };
  const pv = previewBox();
  const chosen = (): number[] => {
    if (range === 'current') return [curIndex];
    if (range === 'pages') return A.parsePageRange(pagesText, sheets.length) ?? [];
    return sheets.map((_, i) => i).filter((i) => sheets[i].items.length > 0);
  };
  const refresh = (): void => {
    const list = chosen();
    const first = list.length ? sheets[list[0]] : null;
    pv.show(app, first, prefs, list.length ? `${list.length} page${list.length === 1 ? '' : 's'}: ${list.map((i) => sheets[i].number).join(', ')} — preview of ${first?.number ?? ''}` : 'No pages in the range');
  };
  const r = await app.ui.dialog({
    title: mode === 'pdf' ? 'Export PDF' : 'Print Layout',
    width: '760px',
    body: (el) => {
      el.classList.add('lay-output');
      el.append(pv.el);
      setTimeout(refresh, 0);
    },
    sections: [
      {
        title: 'Print Range',
        fields: [
          {
            kind: 'select',
            label: 'Pages',
            value: range,
            options: [
              { value: 'all', label: `All (${sheets.filter((s) => s.items.length).length} pages with content)` },
              { value: 'current', label: `Current page (${sheets[curIndex]?.number ?? ''})` },
              { value: 'pages', label: 'Pages…' },
            ],
            set: (v) => {
              range = v as typeof range;
              refresh();
            },
          },
          {
            kind: 'text',
            label: 'Pages (e.g. 1-3, 5)',
            value: pagesText,
            set: (v) => {
              pagesText = v;
              range = 'pages';
              // Show the choice in the Pages list too.
              const sel = pv.el.closest('.cdlg, .modal')?.querySelector<HTMLSelectElement>('select');
              if (sel && [...sel.options].some((o) => o.value === 'pages')) sel.value = 'pages';
              refresh();
            },
          },
        ],
      },
      {
        title: 'Options',
        fields: [
          {
            kind: 'select',
            label: 'Print in',
            value: prefs.color,
            options: [
              { value: 'color', label: 'Color' },
              { value: 'gray', label: 'Grayscale' },
              { value: 'bw', label: 'Black & White' },
            ],
            set: (v) => {
              prefs.color = v as ColorMode;
              refresh();
            },
          },
          {
            kind: 'checkbox',
            label: 'Print line weights',
            value: prefs.lineWeights,
            set: (v) => {
              prefs.lineWeights = v;
              refresh();
            },
          },
          noteField('Views sent from the plan print at their drawing scale. Empty pages are skipped. Out-of-date views are updated first.'),
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: mode === 'pdf' ? 'Save PDF…' : 'Print…', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  outputPrefs = prefs;
  const list = chosen();
  if (!list.length) {
    app.ui.toast(range === 'pages' ? 'Type the pages to print, for example 1-3, 5.' : 'There are no pages with anything on them.', 'error');
    return;
  }
  const out = list.map((i) => sheets[i]);
  // Named after the plan like the other exports (a second plan's PDF doesn't overwrite this one's).
  const name = out.length === 1 ? `${planBaseName(app)} - ${out[0].number} ${out[0].name}` : getLayout(app).titleBlock.project.trim() || planBaseName(app);
  if (mode === 'pdf') await A.exportPdf(app, out, name, prefs);
  else await A.printSheets(app, out, name, prefs);
}

/** The plan's Drawing Sheet Setup [M p.1428]: paper, orientation and drawing scale for printing the plan. */
export interface PlanSheetSetup {
  paper: PaperId;
  orientation: Orientation;
  scale: string;
  titleBlock: boolean;
}

declare module '../../core/model' {
  interface PlanData {
    /** Drawing Sheet Setup of the plan view (features/layout). */
    drawingSheet?: Partial<PlanSheetSetup>;
  }
}

export function planSheetSetup(app: App): PlanSheetSetup {
  const d = app.store.data.drawingSheet ?? {};
  return {
    paper: (PAPERS.some((p) => p.id === d.paper) ? d.paper : isMetric() ? 'a3' : 'tabloid') as PaperId,
    orientation: d.orientation === 'portrait' ? 'portrait' : 'landscape',
    scale: d.scale && SCALES.some((s) => s.id === d.scale) ? d.scale : isMetric() ? '1:50' : '1/4',
    titleBlock: d.titleBlock !== false,
  };
}

/** The plan's drawing scale (Drawing Sheet Setup), the default for Send to Layout and printing. */
export function drawingScale(app: App): string {
  return planSheetSetup(app).scale;
}

/** File > Print > Drawing Sheet Setup. */
export async function drawingSheetSetupDialog(app: App): Promise<void> {
  if (app.layout === 'layout') {
    const d = getLayout(app).defaults;
    const sheet = currentSheet(app);
    await app.ui.dialog({
      title: 'Drawing Sheet Setup',
      width: '460px',
      sections: [
        {
          title: 'Layout Pages',
          fields: [
            { kind: 'select', label: 'Paper size', value: sheet?.paper ?? d.paper, options: paperOptions, set: (v) => A.setSheetPaper(app, sheet?.id ?? '', v as PaperId, undefined, true) },
            { kind: 'select', label: 'Orientation', value: sheet?.orientation ?? d.orientation, options: orientationOptions, set: (v) => A.setSheetPaper(app, sheet?.id ?? '', undefined, v as Orientation, true) },
            { kind: 'select', label: 'Title strip', value: d.strip, options: stripOptions, set: (v) => editLayout(app, (l) => (l.defaults.strip = v as StripPos)) },
            paperLengthField('Border margin', d.margin, (v) => editLayout(app, (l) => (l.defaults.margin = Math.max(0.1, Math.min(2, v)))), 0.1),
            noteField('These settings apply to every page of the layout.'),
          ],
        },
      ],
      buttons: [{ id: 'ok', label: 'Close', primary: true }],
    });
    return;
  }
  const cur = planSheetSetup(app);
  const set = (patch: Partial<PlanSheetSetup>): void => app.store.commit((d) => (d.drawingSheet = { ...planSheetSetup(app), ...(d.drawingSheet ?? {}), ...patch }));
  await app.ui.dialog({
    title: 'Drawing Sheet Setup',
    width: '460px',
    sections: [
      {
        title: 'Drawing Sheet',
        fields: [
          { kind: 'select', label: 'Paper size', value: cur.paper, options: paperOptions, set: (v) => set({ paper: v as PaperId }) },
          { kind: 'select', label: 'Orientation', value: cur.orientation, options: orientationOptions, set: (v) => set({ orientation: v as Orientation }) },
          { kind: 'select', label: 'Drawing scale', value: cur.scale, options: scaleOptions(false), set: (v) => set({ scale: v }) },
          { kind: 'checkbox', label: 'Border and title block', value: cur.titleBlock, set: (v) => set({ titleBlock: v }) },
          noteField('The drawing scale is the default for Print, Export PDF and Send to Layout. View > Drawing Sheet shows the printable area on the plan.'),
        ],
      },
    ],
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

/** Sheets for printing plan floors on their own (no layout): one page per floor. */
function quickSheets(app: App, levelIds: string[], setup: PlanSheetSetup, scale: string, layerSet: string): { sheets: Sheet[]; defaults: Partial<LayoutDefaults> } {
  const d = getLayout(app).defaults;
  const defaults: Partial<LayoutDefaults> = setup.titleBlock ? {} : { strip: 'none', border: false };
  const scratch = A.scratchLayout(app);
  const sheets = levelIds.map((lid) => {
    const s = newSheet(scratch, sheetNameFor(app.store.level(lid)?.name ?? 'Floor'));
    s.paper = setup.paper;
    s.orientation = setup.orientation;
    const f = sheetFrame(setup.paper, setup.orientation, { ...d, ...defaults });
    s.items.push(A.fitPlanItem(app, lid, f.drawable, scale, layerSet));
    scratch.sheets.push(s);
    return s;
  });
  return { sheets, defaults };
}

/** The drawing scale when the floor fits the paper at it, else 'auto' (the largest scale that fits). */
function printScale(app: App, levelId: string, setup: PlanSheetSetup, layerSet: string): string {
  const d = getLayout(app).defaults;
  const f = sheetFrame(setup.paper, setup.orientation, setup.titleBlock ? d : { ...d, strip: 'none', border: false });
  const e = A.planExtent(app, levelId, layerSet);
  const r = scaleById(setup.scale).ratio;
  return (e.maxX - e.minX) * r <= f.drawable.w - 0.6 && (e.maxY - e.minY) * r <= f.drawable.h - A.LABEL_SPACE - 0.6 ? setup.scale : 'auto';
}

/** File > Export > Export PDF and File > Print from a plan view: floor(s), layer set, paper, scale, colour. */
export async function quickPlanDialog(app: App, mode: 'pdf' | 'print'): Promise<void> {
  const setup = planSheetSetup(app);
  let levelId = app.levelId;
  let scale = printScale(app, levelId, setup, app.store.data.activeLayerSet);
  let layerSet = app.store.data.activeLayerSet;
  const prefs = { ...outputPrefs };
  const pv = previewBox();
  const refresh = (): void => {
    const { sheets, defaults } = quickSheets(app, [levelId === '*' ? A.drawingLevels(app)[0] : levelId], setup, scale, layerSet);
    pv.show(app, sheets[0], { ...prefs, defaults }, `${PAPERS.find((p) => p.id === setup.paper)?.label ?? setup.paper}, ${setup.orientation}`);
  };
  const r = await app.ui.dialog({
    title: mode === 'pdf' ? 'Export PDF' : 'Print View',
    width: '760px',
    body: (el) => {
      el.classList.add('lay-output');
      el.append(pv.el);
      setTimeout(refresh, 0);
    },
    sections: [
      {
        title: 'Plan',
        fields: [
          {
            kind: 'select',
            label: 'Floor',
            value: levelId,
            options: [...levelOptions(app), { value: '*', label: 'All floors (one page each)' }],
            set: (v) => {
              levelId = v;
              refresh();
            },
          },
          {
            kind: 'select',
            label: 'Layer set',
            value: layerSet,
            options: layerSetOptions(app),
            set: (v) => {
              layerSet = v;
              refresh();
            },
          },
          {
            kind: 'select',
            label: 'Drawing scale',
            value: scale,
            options: scaleOptions(true),
            set: (v) => {
              scale = v;
              refresh();
            },
          },
        ],
      },
      {
        title: 'Paper',
        fields: [
          {
            kind: 'select',
            label: 'Size',
            value: setup.paper,
            options: paperOptions,
            set: (v) => {
              setup.paper = v as PaperId;
              refresh();
            },
          },
          {
            kind: 'select',
            label: 'Orientation',
            value: setup.orientation,
            options: orientationOptions,
            set: (v) => {
              setup.orientation = v as Orientation;
              refresh();
            },
          },
          {
            kind: 'checkbox',
            label: 'Border and title block',
            value: setup.titleBlock,
            set: (v) => {
              setup.titleBlock = v;
              refresh();
            },
          },
        ],
      },
      {
        title: 'Options',
        fields: [
          {
            kind: 'select',
            label: 'Print in',
            value: prefs.color,
            options: [
              { value: 'color', label: 'Color' },
              { value: 'gray', label: 'Grayscale' },
              { value: 'bw', label: 'Black & White' },
            ],
            set: (v) => {
              prefs.color = v as ColorMode;
              refresh();
            },
          },
          {
            kind: 'checkbox',
            label: 'Print line weights',
            value: prefs.lineWeights,
            set: (v) => {
              prefs.lineWeights = v;
              refresh();
            },
          },
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: mode === 'pdf' ? 'Save PDF…' : 'Print…', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  outputPrefs = prefs;
  const levelIds = levelId === '*' ? A.drawingLevels(app) : [levelId];
  const { sheets, defaults } = quickSheets(app, levelIds, setup, scale, layerSet);
  const name = getLayout(app).titleBlock.project.trim() || `${planBaseName(app)} - ${levelIds.length === 1 ? sheets[0].name : 'Floor Plans'}`;
  const opts = { ...prefs, defaults };
  if (mode === 'pdf') await A.exportPdf(app, sheets, name, opts);
  else await A.printSheets(app, sheets, name, opts);
}

/** File > Print > Print Preview: the printed page(s) on screen, with Print and Export PDF. */
export async function printPreviewDialog(app: App): Promise<void> {
  const inLayout = app.layout === 'layout';
  const layout = getLayout(app);
  let sheets: Sheet[];
  let defaults: Partial<LayoutDefaults> = {};
  if (inLayout && layout.sheets.length) sheets = A.printablePages(layout.sheets);
  else {
    const setup = planSheetSetup(app);
    const q = quickSheets(app, [app.levelId], setup, printScale(app, app.levelId, setup, app.store.data.activeLayerSet), app.store.data.activeLayerSet);
    sheets = q.sheets;
    defaults = q.defaults;
  }
  if (!sheets.length) {
    app.ui.toast('There is nothing to print yet.', 'error');
    return;
  }
  await A.updateForOutput(app, sheets.filter((s) => layout.sheets.includes(s)));
  let i = Math.max(0, inLayout ? sheets.findIndex((s) => s.id === currentSheet(app)?.id) : 0);
  const pv = previewBox();
  const r = await app.ui.dialog({
    title: 'Print Preview',
    width: '880px',
    body: (el) => {
      el.classList.add('lay-output', 'lay-output-wide');
      const nav = document.createElement('div');
      nav.className = 'lay-preview-nav';
      const prev = document.createElement('button');
      prev.type = 'button';
      prev.textContent = '◀ Previous page';
      const next = document.createElement('button');
      next.type = 'button';
      next.textContent = 'Next page ▶';
      const show = (): void => {
        pv.show(app, sheets[i], { ...outputPrefs, defaults }, `Page ${i + 1} of ${sheets.length} — ${sheets[i].number} ${sheets[i].name}`);
        prev.disabled = i <= 0;
        next.disabled = i >= sheets.length - 1;
      };
      prev.addEventListener('click', () => {
        i = Math.max(0, i - 1);
        show();
      });
      next.addEventListener('click', () => {
        i = Math.min(sheets.length - 1, i + 1);
        show();
      });
      nav.append(prev, next);
      el.append(nav, pv.el);
      setTimeout(show, 0);
    },
    buttons: [
      { id: 'print', label: 'Print…', primary: true },
      { id: 'pdf', label: 'Export PDF…' },
      { id: 'close', label: 'Close' },
    ],
  });
  if (r === 'print') await (inLayout ? layoutOutputDialog(app, 'print') : quickPlanDialog(app, 'print'));
  else if (r === 'pdf') await (inLayout ? layoutOutputDialog(app, 'pdf') : quickPlanDialog(app, 'pdf'));
}

// ---------------------------------------------------------------------------
// Sections shared with the property panel

export function titleBlockSection(app: App): PropSection {
  return { title: 'Title Block', order: 50, fields: [{ kind: 'button', label: 'Edit title block…', run: () => void titleBlockDialog(app) }] };
}
