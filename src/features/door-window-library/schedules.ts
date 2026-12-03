// Door and window schedules (with Chief Architect's "Sum similar rows") and
// the materials-list estimator: units by style and size, hardware sets,
// interior/exterior casing, stools, aprons, sills and thresholds.

import type { App } from '../../core/app';
import { add, pointInPolygon, scale } from '../../core/geometry';
import type { Opening, PlanSettings } from '../../core/model';
import { openingStyles, registerDefaultsSection, registerEstimator, registerSchedule, roomKind, type EstimateLine } from '../../core/registry';
import { formatLength } from '../../core/units';
import { roomName } from '../rooms/index';
import { bayComponents, componentOpenings, hasComponents } from './bays';
import { mullComponents } from './mulled';
import { resolve, sideInfo, specFor, type Resolved, type SideInfo } from './resolve';
import { archCurve, sizeCode } from './shapes';
import { traits, type StyleSpec } from './styles';

export const SUM_SIMILAR_PREF = 'doorWindowLibrary.sumSimilar';

export interface OpeningInfo {
  o: Opening;
  spec: StyleSpec;
  r: Resolved;
  side: SideInfo;
  level: string;
  levelIndex: number;
  rooms: string[];
  /** Kinds of the rooms on either side, for hardware choice. */
  roomTypes: string[];
  /** A component window of this unit (bays, boxes and bows showing component labels). */
  partOf?: string;
}

/**
 * Schedule entries: Chief counts a bay, box or bow window as one object when
 * it shows a single label, and its component windows otherwise [M p.614].
 */
export function scheduleInfos(app: App): OpeningInfo[] {
  return collectOpenings(app).flatMap((info) => {
    const fam = info.spec.family;
    if (!hasComponents(fam) || info.r.bayLabel === 'single') return [info];
    const unit = openingStyles.get(info.o.style ?? '')?.label ?? info.spec.label;
    return componentOpenings(info.o, bayComponents(fam, info.o.width, 0, info.r), { lites: info.r.lites, glass: info.r.glass }).map((o) => {
      const spec = specFor(o);
      return { ...info, o, spec, r: resolve(o, spec), partOf: unit };
    });
  });
}

/** Every opening with its resolved options, level and adjoining rooms, in level order. */
export function collectOpenings(app: App): OpeningInfo[] {
  const out: OpeningInfo[] = [];
  app.store.data.levels.forEach((level, levelIndex) => {
    for (const o of app.store.openingsOn(level.id)) {
      const w = app.store.wall(o.wallId);
      if (!w) continue;
      const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y) || 1;
      const u = { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L };
      const n = { x: -u.y, y: u.x };
      const spec = specFor(o);
      const c = add(w.a, scale(u, o.offset));
      const rooms: string[] = [];
      const types: string[] = [];
      for (const s of [1, -1]) {
        const p = add(c, scale(n, s * (w.thickness / 2 + 6)));
        const room = app.store.rooms(level.id).find((rm) => pointInPolygon(p, rm.center));
        if (room) {
          rooms.push(roomName(room));
          types.push(room.tag?.type ?? '');
          if (roomKind(room) === 'garage') types.push('garage');
        }
      }
      out.push({ o, spec, r: resolve(o, spec), side: sideInfo(app, o, w, u, n), level: level.name, levelIndex, rooms, roomTypes: types });
    }
  });
  return out;
}

function styleLabel(info: OpeningInfo): string {
  if (info.spec.family === 'mulled') {
    const parts = mullComponents(info.o).map((c) => openingStyles.get(c.style ?? '')?.label ?? specFor(c).label);
    return `Mulled Unit (${parts.join(' + ')})`;
  }
  const s = openingStyles.get(info.o.style ?? '') ?? openingStyles.get(info.spec.id);
  let label = s?.label ?? info.spec.label;
  if (info.partOf) return `${label} (${info.partOf} component)`;
  if (info.r.pair && info.spec.family === 'hinged') label = `Double ${label}`;
  if (info.r.pair && info.spec.family === 'pocket') label = 'Double Pocket Door';
  if (info.spec.family === 'bifold' && info.r.bifoldPanels === 4 && !/double/i.test(label)) label = `Double ${label}`;
  if (info.r.arch !== 'none' && !/arch|round|eyebrow/i.test(label)) label += ` (${info.r.arch} top)`;
  return label;
}

/** Door handing as seen from the side the door swings away from. */
export function handing(info: OpeningInfo): string {
  const { spec, r, o } = info;
  switch (spec.family) {
    case 'hinged':
    case 'entry':
    case 'shower':
      if (r.pair) return 'Pair';
      return doorHand(o);
    case 'double':
      return 'Pair';
    case 'sliding':
      return spec.panels === 3 ? 'OXO' : o.hingeAtB ? 'OX' : 'XO';
    case 'bypass':
      return 'Bypass';
    case 'pocket':
      return r.pair ? 'Pair' : o.hingeAtB ? 'Pocket right' : 'Pocket left';
    case 'bifold':
      return r.bifoldPanels === 4 ? 'Pair' : o.hingeAtB ? 'RH' : 'LH';
    case 'barn':
      return o.hingeAtB ? 'Slides right' : 'Slides left';
    case 'garage':
      return 'Overhead';
    case 'casement':
      return (spec.panels ?? 1) === 1 ? (o.hingeAtB ? 'RH' : 'LH') : (spec.panels ?? 1) === 2 ? 'LH/RH' : 'LH/F/RH';
    case 'win-sliding':
      return spec.panels === 3 ? 'XOX' : 'XO';
    case 'awning':
      return 'Top hinged';
    case 'hopper':
      return 'Bottom hinged';
    case 'single-hung':
    case 'double-hung':
      return 'Hung';
    default:
      return '—';
  }
}

/**
 * Left/right hand: stand on the side the door swings away from, facing it.
 * Hinges on your left = LH, on your right = RH.
 */
export function doorHand(o: Pick<Opening, 'hingeAtB' | 'swingRight'>): 'LH' | 'RH' {
  // In the wall's frame (u along a->b, n its left normal), the viewer stands on
  // the non-swing side looking toward the swing side (direction s*n). Their left
  // is +u when looking along +n, and -u when looking along -n.
  const s = o.swingRight ? -1 : 1;
  const hinge = o.hingeAtB ? 1 : -1;
  return hinge * s < 0 ? 'RH' : 'LH';
}

function glassLabel(info: OpeningInfo): string {
  if (!traits.glazed(info.spec.family, info.spec.design) && !(info.spec.family === 'garage' && info.r.garageWindows)) return '—';
  const g = info.r.glass === 'clear' ? 'Clear' : info.r.glass === 'frosted' ? 'Frosted' : 'Tinted';
  return info.r.lites === 'none' ? g : `${g}, ${info.r.lites} lites`;
}

interface Row {
  key: string;
  info: OpeningInfo;
  qty: number;
  levels: Set<string>;
  rooms: Set<string>;
  /** Openings listed on this row. */
  ids: string[];
}

// ---------------------------------------------------------------------------
// Schedule labels: Chief's Schedule Specification > Labels [M p.726-728]

export type LabelFormat = 'label' | 'callout' | 'both';

export interface ScheduleLabels {
  /** Use Label (size code only), Use Callout (schedule number only) or Use Both. */
  format: LabelFormat;
  /** Schedule Number Prefix ("D", "W"). */
  prefix: string;
  /** Schedule Start Number. */
  start: number;
}

declare module '../../core/model' {
  interface PlanSettings {
    /** Door and window schedule label settings (callouts with schedule numbers on the plan). */
    scheduleLabels?: { door?: Partial<ScheduleLabels>; window?: Partial<ScheduleLabels> };
  }
}

const LABEL_DEFAULTS: Record<'door' | 'window', ScheduleLabels> = {
  door: { format: 'both', prefix: 'D', start: 1 },
  window: { format: 'both', prefix: 'W', start: 1 },
};

export function scheduleLabels(settings: PlanSettings, kind: 'door' | 'window'): ScheduleLabels {
  const s = settings.scheduleLabels?.[kind] ?? {};
  const d = LABEL_DEFAULTS[kind];
  const format = s.format === 'label' || s.format === 'callout' || s.format === 'both' ? s.format : d.format;
  const start = Number.isFinite(Number(s.start)) ? Math.max(0, Math.round(Number(s.start))) : d.start;
  return { format, prefix: typeof s.prefix === 'string' ? s.prefix.slice(0, 6) : d.prefix, start };
}

/** The label format of each schedule. */
export function scheduleLabelSettings(settings: PlanSettings): { door: LabelFormat; window: LabelFormat } {
  return { door: scheduleLabels(settings, 'door').format, window: scheduleLabels(settings, 'window').format };
}

/** Rows of a schedule (similar openings summed unless the preference is off), in schedule order. */
function scheduleGroups(app: App, kind: 'door' | 'window', allInfos?: OpeningInfo[]): Row[] {
  const sum = app.prefs.get(SUM_SIMILAR_PREF) !== false;
  const list = (allInfos ?? scheduleInfos(app)).filter((i) => (kind === 'door' ? i.o.kind !== 'window' : i.o.kind === 'window'));
  const rows: Row[] = [];
  const byKey = new Map<string, Row>();
  for (const info of list) {
    const key = [styleLabel(info), info.o.width, info.o.height, info.o.kind === 'door' ? '' : info.o.sill, handing(info), glassLabel(info), info.r.arch, isExterior(info) ? 'ext' : 'int', notes(info)].join('|');
    const existing = sum ? byKey.get(key) : undefined;
    if (existing) {
      existing.qty += 1;
      existing.levels.add(info.level);
      existing.ids.push(info.o.id);
      for (const r of info.rooms) existing.rooms.add(r);
      continue;
    }
    const row: Row = { key, info, qty: 1, levels: new Set([info.level]), rooms: new Set(info.rooms), ids: [info.o.id] };
    rows.push(row);
    byKey.set(key, row);
  }
  rows.sort((a, b) => a.info.levelIndex - b.info.levelIndex || (a.info.o.kind === b.info.o.kind ? 0 : a.info.o.kind === 'door' ? -1 : 1) || b.info.o.width - a.info.o.width);
  return rows;
}

function markOf(settings: PlanSettings, kind: 'door' | 'window', i: number): string {
  const l = scheduleLabels(settings, kind);
  return `${l.prefix}${l.start + i}`;
}

let marksCache: { store: unknown; key: string; map: Map<string, string> } | null = null;

/** Schedule number (callout text) of every door and window: "D1", "W3"... */
export function scheduleMarks(app: App): Map<string, string> {
  const settings = app.store.data.settings;
  const dl = scheduleLabels(settings, 'door');
  const wl = scheduleLabels(settings, 'window');
  const key = `${app.store.revision}|${app.prefs.get(SUM_SIMILAR_PREF) !== false ? 1 : 0}|${dl.prefix}:${dl.start}|${wl.prefix}:${wl.start}`;
  if (marksCache && marksCache.store === app.store && marksCache.key === key) return marksCache.map;
  const out = new Map<string, string>();
  const infos = scheduleInfos(app);
  for (const kind of ['door', 'window'] as const) {
    scheduleGroups(app, kind, infos).forEach((row, i) => {
      const mark = markOf(settings, kind, i);
      for (const id of row.ids) out.set(id, mark);
    });
  }
  marksCache = { store: app.store, key, map: out };
  return out;
}

/** Interior / exterior as placed (Chief), else from the rooms. */
function isExterior(info: OpeningInfo): boolean {
  return info.o.location ? info.o.location === 'exterior' : info.side.exterior;
}

/** Safety notes for the schedule (tempered, egress, fire door). */
function notes(info: OpeningInfo): string {
  const n: string[] = [];
  if (info.r.tempered && (traits.glazed(info.spec.family, info.spec.design) || info.o.kind === 'window')) n.push('Tempered');
  if (info.o.kind === 'window' && info.r.egress) n.push('Egress');
  if (info.o.kind === 'door' && info.r.fireDoor) n.push('Fire door');
  return n.join(', ');
}

function scheduleRows(app: App, kind: 'door' | 'window'): Record<string, string | number>[] {
  return scheduleGroups(app, kind).map((row, i) => {
    const { info } = row;
    const base: Record<string, string | number> = {
      mark: markOf(app.store.data.settings, kind, i),
      qty: row.qty,
      size: info.o.labelText?.trim() || sizeCode(info.o.width, info.o.height),
      width: formatLength(info.o.width),
      height: formatLength(info.o.height),
      style: styleLabel(info),
      swing: handing(info),
      glass: glassLabel(info),
      level: [...row.levels].join(', '),
      room: [...row.rooms].join(' / ') || '—',
      notes: notes(info) || '—',
      ufactor: info.r.uFactor !== null ? info.r.uFactor.toFixed(2) : '—',
    };
    if (kind === 'window') {
      base.sill = formatLength(info.o.sill);
      base.top = formatLength(info.o.sill + info.o.height);
    } else base.location = isExterior(info) ? 'Exterior' : 'Interior';
    return base;
  });
}

/** Schedules > Door / Window Schedule defaults: label format, prefix and start number. */
for (const kind of ['door', 'window'] as const) {
  const name = kind === 'door' ? 'Door Schedule' : 'Window Schedule';
  registerDefaultsSection({
    id: `schedules.${kind}`,
    title: `${name} Defaults`,
    order: 90 + (kind === 'door' ? 0 : 0.01),
    path: ['Schedules', name],
    keywords: ['schedule', 'callout', 'label', 'number', kind],
    fields: (app) => {
      const l = scheduleLabels(app.store.data.settings, kind);
      const set = (patch: Partial<ScheduleLabels>): void =>
        app.store.commit((d) => {
          const all = (d.settings.scheduleLabels ??= {});
          all[kind] = { ...l, ...patch };
        });
      return [
        {
          kind: 'select',
          label: 'Label Format',
          value: l.format,
          options: [
            { value: 'both', label: 'Use Both Callout and Label' },
            { value: 'callout', label: 'Use Callout' },
            { value: 'label', label: 'Use Label' },
          ],
          set: (v) => set({ format: v as LabelFormat }),
        },
        { kind: 'text', label: 'Schedule Number Prefix', value: l.prefix, set: (v) => set({ prefix: v.trim().slice(0, 6) }) },
        { kind: 'number', label: 'Schedule Start Number', value: l.start, min: 0, max: 999, step: 1, set: (v) => set({ start: Math.round(v) }) },
        { kind: 'info', label: 'Callouts', value: `${kind === 'door' ? 'Circles' : 'Hexagons'} on the "${kind === 'door' ? 'Doors' : 'Windows'}, Labels" layer` },
      ];
    },
  });
}

registerSchedule({
  id: 'door-schedule',
  title: 'Door Schedule',
  order: 10,
  columns: [
    { key: 'mark', label: 'Mark', align: 'center' },
    { key: 'qty', label: 'Qty', align: 'right' },
    { key: 'size', label: 'Size', align: 'center' },
    { key: 'width', label: 'Width', align: 'right' },
    { key: 'height', label: 'Height', align: 'right' },
    { key: 'style', label: 'Description' },
    { key: 'swing', label: 'Swing / Handing', align: 'center' },
    { key: 'glass', label: 'Glass' },
    { key: 'location', label: 'Int/Ext', align: 'center' },
    { key: 'notes', label: 'Notes' },
    { key: 'level', label: 'Floor' },
    { key: 'room', label: 'Room' },
  ],
  rows: (app) => scheduleRows(app, 'door'),
});

registerSchedule({
  id: 'window-schedule',
  title: 'Window Schedule',
  order: 11,
  columns: [
    { key: 'mark', label: 'Mark', align: 'center' },
    { key: 'qty', label: 'Qty', align: 'right' },
    { key: 'size', label: 'Size', align: 'center' },
    { key: 'width', label: 'Width', align: 'right' },
    { key: 'height', label: 'Height', align: 'right' },
    { key: 'style', label: 'Description' },
    { key: 'swing', label: 'Operation', align: 'center' },
    { key: 'glass', label: 'Glass' },
    { key: 'sill', label: 'Sill Height', align: 'right' },
    { key: 'top', label: 'Top Height', align: 'right' },
    { key: 'ufactor', label: 'U-Factor', align: 'right' },
    { key: 'notes', label: 'Notes' },
    { key: 'level', label: 'Floor' },
    { key: 'room', label: 'Room' },
  ],
  rows: (app) => scheduleRows(app, 'window'),
});

// ---------------------------------------------------------------------------
// Estimator

const round1 = (x: number): number => Math.round(x * 10) / 10;

/** Length of casing around one face of an opening, in inches. */
export function casingLength(o: Opening, r: Resolved, cw: number, bottom: boolean): number {
  const W = o.width;
  if (r.rise > 0) {
    const pts = archCurve(r.arch, W + 2 * cw, r.rise + cw, 32);
    let arc = 0;
    for (let i = 1; i < pts.length; i++) arc += Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
    return 2 * r.spring + arc + (bottom ? W + 2 * cw : 0);
  }
  return 2 * (o.height + cw) + (W + 2 * cw) + (bottom ? W + 2 * cw : 0);
}

const SILL_PRICE = 4.5;

export function estimateLines(app: App): EstimateLine[] {
  const units = new Map<string, EstimateLine>();
  const push = (line: EstimateLine): void => {
    const hit = units.get(line.code);
    if (hit) hit.qty = round1(hit.qty + line.qty);
    else units.set(line.code, { ...line, qty: round1(line.qty) });
  };
  // Mulled units are priced as their doors and windows.
  const infos = collectOpenings(app).flatMap((info) => (info.o.mulled ? mullComponents(info.o).map((sub) => ({ ...info, o: sub, spec: specFor(sub), r: resolve(sub) })) : [info]));
  for (const info of infos) {
    const { o, spec, r, side } = info;
    const fam = spec.family;
    const isDoor = traits.isDoor(fam);
    const size = sizeCode(o.width, o.height);
    const label = styleLabel(info);
    const category = isDoor ? 'Doors' : o.kind === 'window' && fam !== 'niche' ? 'Windows' : 'Interior Trim';
    const area = (o.width * o.height) / 144;
    const sizeFactor = Math.max(0.6, Math.min(2.5, area / ((spec.defaults.width * spec.defaults.height) / 144)));
    const unitCost = Math.round(spec.cost * (0.55 + 0.45 * sizeFactor) * (r.pair && fam === 'hinged' ? 1.9 : 1));
    if (fam !== 'cased' && fam !== 'wrapped' && fam !== 'pass-through') {
      push({ category, item: `${label} ${size}`, code: `dwl-${spec.id}-${Math.round(o.width)}x${Math.round(o.height)}${r.arch !== 'none' ? `-${r.arch}` : ''}`, qty: 1, unit: 'ea', unitCost, notes: `${formatLength(o.width)} × ${formatLength(o.height)}` });
    } else {
      push({ category: 'Interior Trim', item: `${label} jamb set ${size}`, code: `dwl-jamb-${fam}-${Math.round(o.width)}x${Math.round(o.height)}`, qty: 1, unit: 'ea', unitCost: Math.round(spec.cost) });
    }
    // Hardware sets.
    if (fam === 'hinged' || fam === 'double' || fam === 'entry') {
      const leaves = r.pair ? 2 : 1;
      if (side.exterior) push({ category: 'Doors', item: 'Entry handleset with deadbolt', code: 'dwl-hw-entry', qty: 1, unit: 'ea', unitCost: 185 });
      else {
        const privacy = info.roomTypes.some((t) => t === 'bath' || t === 'bedroom');
        if (privacy) push({ category: 'Doors', item: 'Privacy lever set', code: 'dwl-hw-privacy', qty: 1, unit: 'ea', unitCost: 38 });
        else push({ category: 'Doors', item: 'Passage lever set', code: 'dwl-hw-passage', qty: 1, unit: 'ea', unitCost: 32 });
      }
      if (leaves === 2) push({ category: 'Doors', item: 'Dummy lever + flush bolts (inactive leaf)', code: 'dwl-hw-dummy', qty: 1, unit: 'ea', unitCost: 45 });
      push({ category: 'Doors', item: 'Butt hinges 3-1/2" (pair = 3 per leaf)', code: 'dwl-hw-hinge', qty: 3 * leaves, unit: 'ea', unitCost: 6 });
    } else if (fam === 'pocket') push({ category: 'Doors', item: 'Pocket door frame kit and pulls', code: 'dwl-hw-pocket', qty: r.pair ? 2 : 1, unit: 'ea', unitCost: 120 });
    else if (fam === 'bifold') push({ category: 'Doors', item: 'Bifold track and pivot hardware', code: 'dwl-hw-bifold', qty: r.bifoldPanels === 4 ? 2 : 1, unit: 'ea', unitCost: 28 });
    else if (fam === 'barn') push({ category: 'Doors', item: 'Barn door track kit', code: 'dwl-hw-barn', qty: 1, unit: 'ea', unitCost: 165 });
    else if (fam === 'bypass') push({ category: 'Doors', item: 'Bypass track and pulls', code: 'dwl-hw-bypass', qty: 1, unit: 'ea', unitCost: 45 });
    else if (fam === 'sliding') push({ category: 'Doors', item: 'Patio door handle set', code: 'dwl-hw-patio', qty: 1, unit: 'ea', unitCost: 60 });
    else if (fam === 'garage') push({ category: 'Doors', item: 'Garage door opener', code: 'dwl-hw-opener', qty: 1, unit: 'ea', unitCost: 320 });
    else if (fam === 'shower') push({ category: 'Doors', item: 'Shower door hinges and pull', code: 'dwl-hw-shower', qty: 1, unit: 'ea', unitCost: 95 });
    // Casing.
    const c = r.casing;
    const isWindow = o.kind === 'window' && fam !== 'niche';
    const trim = r.sillTrim === 'auto' ? (isWindow ? (side.exterior ? 'both' : 'stool-apron') : isDoor && side.exterior ? 'exterior' : 'none') : r.sillTrim;
    const stool = isWindow && (trim === 'stool-apron' || trim === 'both');
    const intFaces = (side.exterior ? 1 : 2) * (c.interior && c.style !== 'none' ? 1 : 0);
    if (intFaces && fam !== 'shower') {
      const lf = (casingLength(o, r, c.width, isWindow && !stool) / 12) * intFaces;
      push({ category: 'Interior Trim', item: `Casing, ${c.style} ${formatLength(c.width)}`, code: `dwl-casing-int-${c.style}-${c.width}`, qty: lf, unit: 'lf', unitCost: c.style === 'craftsman' ? 4.2 : c.style === 'colonial' ? 2.6 : 2.1 });
    }
    if (side.exterior && c.exterior && c.extStyle !== 'none') {
      const lf = casingLength(o, r, c.extWidth, isWindow && !stool) / 12;
      push({ category: 'Exterior Trim', item: `Exterior casing, ${c.extStyle} ${formatLength(c.extWidth)}`, code: `dwl-casing-ext-${c.extStyle}-${c.extWidth}`, qty: lf, unit: 'lf', unitCost: c.extStyle === 'brickmould' ? 2.4 : 3.1 });
    }
    // Sills and thresholds.
    if (stool) {
      const cw = c.interior && c.style !== 'none' ? c.width : 0;
      push({ category: 'Interior Trim', item: 'Window stool', code: 'dwl-stool', qty: (o.width + 2 * cw + 1.5) / 12, unit: 'lf', unitCost: SILL_PRICE });
      push({ category: 'Interior Trim', item: 'Window apron', code: 'dwl-apron', qty: (o.width + 2 * cw) / 12, unit: 'lf', unitCost: 2.2 });
    }
    if (isWindow && side.exterior && (trim === 'exterior' || trim === 'both')) push({ category: 'Exterior Trim', item: 'Exterior window sill', code: 'dwl-ext-sill', qty: (o.width + 2 * c.extWidth + 2) / 12, unit: 'lf', unitCost: 6.5 });
    if (isDoor && trim === 'exterior' && fam !== 'garage') push({ category: 'Exterior Trim', item: `Threshold ${formatLength(o.width)}`, code: `dwl-threshold-${Math.round(o.width)}`, qty: 1, unit: 'ea', unitCost: 38 });
    if (fam === 'pass-through') push({ category: 'Interior Trim', item: 'Pass-through shelf', code: 'dwl-shelf', qty: (o.width + 2 * c.width + 3) / 12, unit: 'lf', unitCost: 9 });
    if (traits.projects(fam) && fam !== 'garden') push({ category: 'Interior Trim', item: 'Window seat board', code: 'dwl-seat', qty: (o.width + 3) / 12, unit: 'lf', unitCost: 14 });
  }
  return [...units.values()];
}

registerEstimator({ id: 'door-window-library', estimate: estimateLines });
