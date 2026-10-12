// Property lines: survey boundaries drawn by clicking corners or entered as
// legs of bearings and distances ("N 89°48'30\" W 120.50'"). Each leg is
// labelled with its bearing (outside) and distance (inside); closed parcels
// show their area and an optional setback line (Site > Property).

import type { App } from '../../core/app';
import { dist, pointInPolygon, type Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import { registerCommand, registerDrawer, registerProps, registerTool, type Field } from '../../core/registry';
import { formatArea, formatLength, isMetric, parseLength } from '../../core/units';
import {
  formatBearing,
  formatSurveyDistance,
  legsToPoints,
  parseBearing,
  parseSurveyDistance,
  pointsToLegs,
  vectorToAzimuth,
  type Leg,
} from './bearings';
import { COLORS, ICONS, editItem, ensureSiteLevel, isSiteLevel, polyTool, registerPolyEntity } from './common';
import { houseBounds } from './field';
import { centroidOf, insetPolygon, polylineLength, readableAngle, signedArea } from './geom';
import { FT, type PropertyLine } from './model';

const list = (d: { propertyLines?: PropertyLine[] }): PropertyLine[] | undefined => d.propertyLines;

function acres(sqIn: number): string {
  if (isMetric()) return `${(sqIn * 0.0254 * 0.0254 / 10000).toFixed(3)} ha`;
  return `${(sqIn / 144 / 43560).toFixed(3)} ac`;
}

registerPolyEntity<PropertyLine>({
  type: 'property-line',
  prefix: 'pl',
  list,
  ensureList: (d) => (d.propertyLines ??= []),
  title: (_app, p) => p.label || 'Property Line',
  closed: (p) => p.closed,
});

// ---------------------------------------------------------------------------
// Plan

registerDrawer({
  id: 'property-lines',
  order: 70,
  draw(app, d, level, opts) {
    if (opts.ghost || !isSiteLevel(app, level.id)) return;
    const north = app.store.data.settings.northAngle ?? 0;
    const metric = isMetric();
    const pxs = 1 / Math.max(opts.zoom, 0.02);
    const size = Math.max(7, 9 * pxs);
    for (const pl of app.store.data.propertyLines ?? []) {
      if (pl.pts.length < 2) continue;
      d.with({ layer: 'site', ref: { type: 'property-line', id: pl.id }, pick: 2 }, () => {
        const ring = pl.closed ? [...pl.pts, pl.pts[0]] : pl.pts;
        // Phantom line: long dash, two short dashes.
        d.poly(ring, { stroke: { color: COLORS.property, width: 1.5, dash: [18, 4, 4, 4, 4, 4] } });
        // Corner pins.
        for (const p of pl.pts) d.circle(p, 3.2 * pxs, { fill: '#ffffff', stroke: { color: COLORS.property, width: 1 } });
        const area = signedArea(pl.pts);
        if (pl.showBearings !== false) {
          const n = pl.closed ? pl.pts.length : pl.pts.length - 1;
          for (let i = 0; i < n; i++) {
            const a = pl.pts[i];
            const b = pl.pts[(i + 1) % pl.pts.length];
            const L = dist(a, b);
            if (L < 1) continue;
            const u = { x: (b.x - a.x) / L, y: (b.y - a.y) / L };
            // Outside of the parcel: the right of the edge when the interior is on its left.
            let nrm = { x: -u.y, y: u.x };
            if (pl.closed && area > 0) nrm = { x: -nrm.x, y: -nrm.y };
            const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
            const ang = readableAngle(u);
            const off = size * 0.95;
            const bearing = formatBearing(vectorToAzimuth(u, north));
            const distance = formatSurveyDistance(L, metric);
            if (L * opts.zoom < bearing.length * 4) continue;
            d.text({ x: mid.x + nrm.x * off, y: mid.y + nrm.y * off }, bearing, { size, color: COLORS.label, angle: ang });
            d.text({ x: mid.x - nrm.x * off, y: mid.y - nrm.y * off }, distance, { size, color: COLORS.label, angle: ang });
          }
        }
        // Point of beginning.
        const pob = pl.pts[0];
        d.text({ x: pob.x + 6 * pxs, y: pob.y - 6 * pxs }, 'P.O.B.', { size: size * 0.8, color: COLORS.property, bold: true, align: 'left', baseline: 'bottom' });
        if (pl.closed && pl.pts.length >= 3) {
          const c = parcelLabelSpot(pl.pts, app.store.footprints(level.id), size);
          const A = Math.abs(area);
          d.text(c, `${(pl.label || 'Parcel').toUpperCase()}\n${formatArea(A)}\n${acres(A)}`, { size: size * 1.1, color: COLORS.property, bold: true });
          if ((pl.setback ?? 0) > 0) {
            const inset = insetPolygon(pl.pts, pl.setback!);
            if (inset.length >= 3 && Math.abs(signedArea(inset)) > 1) {
              d.poly([...inset, inset[0]], { stroke: { color: COLORS.setback, width: 0.75, dash: [8, 5] } });
              // Label the longest setback edge.
              let best = 0;
              let bi = 0;
              for (let i = 0; i < inset.length; i++) {
                const L = dist(inset[i], inset[(i + 1) % inset.length]);
                if (L > best) {
                  best = L;
                  bi = i;
                }
              }
              const a = inset[bi];
              const b = inset[(bi + 1) % inset.length];
              const u = { x: (b.x - a.x) / best, y: (b.y - a.y) / best };
              const towardIn = area > 0 ? { x: -u.y, y: u.x } : { x: u.y, y: -u.x };
              d.text(
                { x: (a.x + b.x) / 2 + towardIn.x * size * 0.8, y: (a.y + b.y) / 2 + towardIn.y * size * 0.8 },
                `${formatLength(pl.setback!)} SETBACK`,
                { size: size * 0.85, color: COLORS.setback, angle: readableAngle(u), italic: true },
              );
            }
          }
        }
      });
    }
  },
});

function distToRing(p: Vec2, ring: Vec2[]): number {
  let best = Infinity;
  for (let i = 0; i < ring.length; i++) {
    const a = ring[i];
    const b = ring[(i + 1) % ring.length];
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const l2 = dx * dx + dy * dy;
    const t = l2 > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
    best = Math.min(best, Math.hypot(p.x - a.x - dx * t, p.y - a.y - dy * t));
  }
  return best;
}

/**
 * Where to put a parcel's area label: its centroid when that is clear of
 * buildings, else the point inside the parcel farthest from both its lines
 * and the buildings (searched on a grid).
 */
function parcelLabelSpot(pts: Vec2[], buildings: Vec2[][], size: number): Vec2 {
  const score = (p: Vec2): number => {
    if (!pointInPolygon(p, pts)) return -Infinity;
    let s = distToRing(p, pts);
    for (const b of buildings) s = Math.min(s, pointInPolygon(p, b) ? -1 : distToRing(p, b));
    return s;
  };
  const c = centroidOf(pts);
  if (score(c) > size * 4) return c;
  let best = c;
  let bestScore = score(c);
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of pts) {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  const N = 14;
  for (let i = 1; i < N; i++) {
    for (let j = 1; j < N; j++) {
      const p = { x: minX + ((maxX - minX) * i) / N, y: minY + ((maxY - minY) * j) / N };
      const s = score(p);
      if (s > bestScore + 1e-6) {
        bestScore = s;
        best = p;
      }
    }
  }
  return best;
}

// ---------------------------------------------------------------------------
// Tools and commands

registerTool(
  polyTool({
    id: 'site-property-line',
    label: 'Property Line',
    menu: 'Site/Property',
    order: 20,
    icon: ICONS.property,
    close: 'optional',
    noun: 'property line',
    finish(app, pts, closed) {
      const id = newId('pl');
      app.store.commit((d) => {
        (d.propertyLines ??= []).push({ id, pts: pts.map((p) => ({ ...p })), closed, showBearings: true });
      });
    },
    idleProps: (app) => [
      {
        title: 'Property lines',
        fields: [
          { kind: 'info', label: 'Draw', value: 'Click each corner; click the first corner to close the parcel.' },
          { kind: 'button', label: 'Enter bearings and distances…', primary: true, run: () => void legsDialog(app, null) },
        ],
      },
    ],
  }),
);

registerCommand({
  id: 'site.propertyBearings',
  label: 'Property Line by Bearings…',
  menu: 'Site/Property',
  order: 21,
  run: (app) => legsDialog(app, null),
});

// ---------------------------------------------------------------------------
// Legs dialog

interface Row {
  bearing: string;
  distance: string;
}

interface LegsForm {
  startX: number;
  startY: number;
  rows: Row[];
  closed: boolean;
}

function defaultForm(app: App): LegsForm {
  const north = app.store.data.settings.northAngle ?? 0;
  const metric = isMetric();
  const hb = houseBounds(app.store);
  let x0 = 0;
  let y0 = 0;
  let w = 100 * FT;
  let h = 150 * FT;
  if (hb) {
    // A lot with 10' side yards, a 25' front (plan bottom) and a 30' rear yard.
    w = Math.ceil((hb.maxX - hb.minX + 20 * FT) / (5 * FT)) * 5 * FT;
    h = Math.ceil((hb.maxY - hb.minY + 55 * FT) / (5 * FT)) * 5 * FT;
    x0 = Math.round((hb.minX - 10 * FT) / FT) * FT;
    y0 = Math.round((hb.maxY + 25 * FT) / FT) * FT;
  }
  const corners = [
    { x: x0, y: y0 },
    { x: x0, y: y0 - h },
    { x: x0 + w, y: y0 - h },
    { x: x0 + w, y: y0 },
  ];
  return {
    startX: x0,
    startY: y0,
    closed: true,
    rows: pointsToLegs(corners, true, north).map((l) => ({ bearing: formatBearing(l.azimuth), distance: formatSurveyDistance(l.distance, metric) })),
  };
}

function formFrom(app: App, pl: PropertyLine): LegsForm {
  const north = app.store.data.settings.northAngle ?? 0;
  const metric = isMetric();
  return {
    startX: pl.pts[0].x,
    startY: pl.pts[0].y,
    closed: pl.closed,
    rows: pointsToLegs(pl.pts, pl.closed, north).map((l) => ({ bearing: formatBearing(l.azimuth), distance: formatSurveyDistance(l.distance, metric) })),
  };
}

interface Parsed {
  legs: Leg[];
  errors: string[];
  pts: Vec2[];
  closure: number;
}

function parseForm(form: LegsForm, north: number): Parsed {
  const metric = isMetric();
  const legs: Leg[] = [];
  const errors: string[] = [];
  form.rows.forEach((r, i) => {
    if (!r.bearing.trim() && !r.distance.trim()) return;
    const az = parseBearing(r.bearing);
    const dd = parseSurveyDistance(r.distance, metric);
    if (az === null) errors.push(`Leg ${i + 1}: "${r.bearing}" is not a bearing.`);
    if (dd === null || dd <= 0) errors.push(`Leg ${i + 1}: "${r.distance}" is not a distance.`);
    if (az !== null && dd !== null && dd > 0) legs.push({ azimuth: az, distance: dd });
  });
  let pts = legsToPoints({ x: form.startX, y: form.startY }, legs, north);
  let closure = 0;
  if (form.closed && pts.length >= 3) {
    closure = dist(pts[pts.length - 1], pts[0]);
    if (closure < 0.5) pts = pts.slice(0, -1);
  }
  return { legs, errors, pts, closure };
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function textInput(value: string, onInput: (v: string) => void, placeholder = ''): HTMLInputElement {
  const i = el('input', 'fld-input');
  i.value = value;
  i.placeholder = placeholder;
  i.spellcheck = false;
  i.addEventListener('input', () => onInput(i.value));
  i.addEventListener('keydown', (e) => e.stopPropagation());
  return i;
}

/** The "Property Line by Bearings" dialog: create a new property line or re-enter an existing one's legs. */
export async function legsDialog(app: App, id: string | null): Promise<void> {
  ensureSiteLevel(app);
  const existing = id ? app.store.data.propertyLines?.find((p) => p.id === id) : undefined;
  const form = existing ? formFrom(app, existing) : defaultForm(app);
  const north = app.store.data.settings.northAngle ?? 0;
  const metric = isMetric();
  for (;;) {
    const r = await app.ui.dialog({
      title: existing ? 'Property Line Legs' : 'Property Line by Bearings',
      width: '620px',
      body: (host) => buildLegsBody(host, form, north, metric),
      buttons: [
        { id: 'cancel', label: 'Cancel' },
        { id: 'ok', label: existing ? 'Apply' : 'Create', primary: true },
      ],
    });
    if (r !== 'ok') return;
    const parsed = parseForm(form, north);
    if (parsed.errors.length || parsed.legs.length === 0 || parsed.pts.length < 2) {
      app.ui.toast(parsed.errors[0] ?? 'Enter at least one leg (a bearing and a distance).', 'error');
      continue;
    }
    if (form.closed && parsed.pts.length < 3) {
      app.ui.toast('A closed parcel needs at least two legs.', 'error');
      continue;
    }
    const pts = parsed.pts.map((p) => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 }));
    if (existing) {
      editItem(app, list, existing.id, (pl) => {
        pl.pts = pts;
        pl.closed = form.closed;
      });
      app.select({ type: 'property-line', id: existing.id });
    } else {
      const nid = newId('pl');
      app.store.commit((d) => {
        (d.propertyLines ??= []).push({ id: nid, pts, closed: form.closed, showBearings: true });
      });
      app.setTool('select');
      app.select({ type: 'property-line', id: nid });
    }
    if (parsed.closure >= 0.5) app.ui.toast(`Closure error ${formatSurveyDistance(parsed.closure, metric)}: the parcel was closed back to the point of beginning.`);
    return;
  }
}

function buildLegsBody(host: HTMLElement, form: LegsForm, north: number, metric: boolean): void {
  host.classList.add('site-legs');
  const intro = el('p', 'muted', 'Enter each leg as a bearing and a distance, starting from the point of beginning. Bearings: N 89°48\'30" W, N89-48-30W, or azimuths (Az 270°11\'30"). Distances: 120.50\' (bare numbers are ' + (metric ? 'meters' : 'feet') + ').');
  const start = el('div', 'site-legs-start');
  const sx = textInput(formatLength(form.startX), () => update(), 'X');
  const sy = textInput(formatLength(form.startY), () => update(), 'Y');
  start.append(el('label', 'fld-label', 'Point of beginning  X'), sx, el('label', 'fld-label', 'Y'), sy);
  const table = el('table', 'site-legs-table');
  const tbody = el('tbody');
  const head = el('thead');
  const hr = el('tr');
  for (const t of ['#', 'Bearing', 'Distance', '']) hr.append(el('th', '', t));
  head.append(hr);
  table.append(head, tbody);
  const tools = el('div', 'site-legs-tools');
  const addBtn = el('button', '', '+ Add leg');
  addBtn.type = 'button';
  const closeLbl = el('label', 'fld-check');
  const closeCb = el('input');
  closeCb.type = 'checkbox';
  closeCb.checked = form.closed;
  closeCb.addEventListener('change', () => {
    form.closed = closeCb.checked;
    update();
  });
  closeLbl.append(closeCb, el('span', '', 'Closed parcel (last leg returns to the P.O.B.)'));
  tools.append(addBtn, closeLbl);
  const bottom = el('div', 'site-legs-bottom');
  const summary = el('div', 'site-legs-summary');
  const svgNS = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(svgNS, 'svg');
  svg.setAttribute('class', 'site-legs-preview');
  svg.setAttribute('width', '220');
  svg.setAttribute('height', '170');
  bottom.append(svg, summary);

  const renderRows = (): void => {
    tbody.replaceChildren();
    form.rows.forEach((row, i) => {
      const tr = el('tr');
      const b = textInput(row.bearing, (v) => {
        row.bearing = v;
        update();
      }, `N 0°00'00" E`);
      const dd = textInput(row.distance, (v) => {
        row.distance = v;
        update();
      }, metric ? '30.00 m' : "100.00'");
      const del = el('button', 'site-legs-del', '×');
      del.type = 'button';
      del.title = 'Remove this leg';
      del.addEventListener('click', () => {
        form.rows.splice(i, 1);
        renderRows();
        update();
      });
      const cb = el('td');
      cb.append(b);
      const cd = el('td');
      cd.append(dd);
      const cx = el('td');
      cx.append(del);
      tr.append(el('td', 'muted', String(i + 1)), cb, cd, cx);
      tbody.append(tr);
    });
  };
  addBtn.addEventListener('click', () => {
    form.rows.push({ bearing: '', distance: '' });
    renderRows();
    update();
    const inputs = tbody.querySelectorAll('input');
    (inputs[inputs.length - 2] as HTMLInputElement | undefined)?.focus();
  });

  function update(): void {
    const x = parseLengthLoose(sx.value);
    const y = parseLengthLoose(sy.value);
    if (x !== null) form.startX = x;
    if (y !== null) form.startY = y;
    sx.classList.toggle('invalid', x === null);
    sy.classList.toggle('invalid', y === null);
    const parsed = parseForm(form, north);
    // Row validity.
    tbody.querySelectorAll('tr').forEach((tr, i) => {
      const row = form.rows[i];
      const [bi, di] = Array.from(tr.querySelectorAll('input'));
      if (!row || !bi || !di) return;
      const empty = !row.bearing.trim() && !row.distance.trim();
      bi.classList.toggle('invalid', !empty && parseBearing(row.bearing) === null);
      const dv = parseSurveyDistance(row.distance, metric);
      di.classList.toggle('invalid', !empty && (dv === null || dv <= 0));
    });
    const pts = parsed.pts;
    const per = polylineLength(pts, form.closed);
    const lines = [`${parsed.legs.length} leg${parsed.legs.length === 1 ? '' : 's'} · ${formatSurveyDistance(per, metric)} total`];
    if (form.closed && pts.length >= 3) {
      const A = Math.abs(signedArea(pts));
      lines.push(`Area ${formatArea(A)} (${acres(A)})`);
      lines.push(parsed.closure < 0.5 ? 'Closes on the point of beginning.' : `Closure error ${formatSurveyDistance(parsed.closure, metric)}`);
    }
    if (parsed.errors.length) lines.push(parsed.errors[0]);
    summary.replaceChildren(...lines.map((t, i) => el('div', i === lines.length - 1 && parsed.errors.length ? 'site-legs-error' : '', t)));
    drawPreview(svg, pts, form.closed, north);
  }
  renderRows();
  host.append(intro, start, table, tools, bottom);
  update();
}

/** A plan coordinate typed like the properties panel (12'6", -3.2m, 150"). */
function parseLengthLoose(text: string): number | null {
  const v = parseLength(text);
  return v !== null && Number.isFinite(v) ? v : null;
}

function drawPreview(svg: SVGSVGElement, pts: Vec2[], closed: boolean, north: number): void {
  const NS = 'http://www.w3.org/2000/svg';
  svg.replaceChildren();
  const W = 220;
  const H = 170;
  // North arrow.
  const arrow = document.createElementNS(NS, 'g');
  const a = ((north - 0) * Math.PI) / 180;
  const ax = W - 18;
  const ay = 22;
  const tip = { x: ax + Math.sin(a) * 13, y: ay - Math.cos(a) * 13 };
  const tail = { x: ax - Math.sin(a) * 9, y: ay + Math.cos(a) * 9 };
  const line = document.createElementNS(NS, 'line');
  line.setAttribute('x1', String(tail.x));
  line.setAttribute('y1', String(tail.y));
  line.setAttribute('x2', String(tip.x));
  line.setAttribute('y2', String(tip.y));
  line.setAttribute('stroke', '#6f6c63');
  line.setAttribute('stroke-width', '1.5');
  const n = document.createElementNS(NS, 'text');
  n.setAttribute('x', String(tip.x + Math.sin(a) * 7));
  n.setAttribute('y', String(tip.y - Math.cos(a) * 7 + 3));
  n.setAttribute('text-anchor', 'middle');
  n.setAttribute('font-size', '9');
  n.setAttribute('fill', '#6f6c63');
  n.textContent = 'N';
  arrow.append(line, n);
  svg.append(arrow);
  if (pts.length < 2) return;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of pts) {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  const pad = 16;
  const s = Math.min((W - pad * 2) / Math.max(maxX - minX, 1), (H - pad * 2) / Math.max(maxY - minY, 1));
  const ox = (W - (maxX - minX) * s) / 2;
  const oy = (H - (maxY - minY) * s) / 2;
  const P = (p: Vec2): string => `${(ox + (p.x - minX) * s).toFixed(1)},${(oy + (p.y - minY) * s).toFixed(1)}`;
  const poly = document.createElementNS(NS, closed ? 'polygon' : 'polyline');
  poly.setAttribute('points', pts.map(P).join(' '));
  poly.setAttribute('fill', closed ? 'rgba(140,59,42,0.08)' : 'none');
  poly.setAttribute('stroke', COLORS.property);
  poly.setAttribute('stroke-width', '1.5');
  poly.setAttribute('stroke-dasharray', '9 2 2 2');
  svg.append(poly);
  const c = document.createElementNS(NS, 'circle');
  const [cx, cy] = P(pts[0]).split(',');
  c.setAttribute('cx', cx);
  c.setAttribute('cy', cy);
  c.setAttribute('r', '3.5');
  c.setAttribute('fill', COLORS.property);
  svg.append(c);
}

// ---------------------------------------------------------------------------
// Properties

registerProps({
  id: 'property-line',
  type: 'property-line',
  order: 0,
  sections(app, ref) {
    const pl = app.store.data.propertyLines?.find((p) => p.id === ref.id);
    if (!pl) return null;
    const edit = (fn: (x: PropertyLine) => void): void => editItem(app, list, ref.id, fn);
    const north = app.store.data.settings.northAngle ?? 0;
    const metric = isMetric();
    const fields: Field[] = [
      { kind: 'text', label: 'Label', value: pl.label ?? '', set: (v) => edit((x) => (x.label = v.trim() || undefined)) },
      { kind: 'checkbox', label: 'Closed parcel', value: pl.closed, set: (v) => edit((x) => (x.closed = v && x.pts.length >= 3)) },
      { kind: 'checkbox', label: 'Show bearings and distances', value: pl.showBearings !== false, set: (v) => edit((x) => (x.showBearings = v ? undefined : false)) },
    ];
    if (pl.closed) fields.push({ kind: 'length', label: 'Setback', value: pl.setback ?? 0, min: 0, max: 200 * FT, set: (v) => edit((x) => (x.setback = v > 0 ? v : undefined)) });
    fields.push({ kind: 'info', label: pl.closed ? 'Perimeter' : 'Length', value: formatSurveyDistance(polylineLength(pl.pts, pl.closed), metric) });
    if (pl.closed) {
      const A = Math.abs(signedArea(pl.pts));
      fields.push({ kind: 'info', label: 'Area', value: `${formatArea(A)} (${acres(A)})` });
    }
    const legs = pointsToLegs(pl.pts, pl.closed, north);
    fields.push({
      kind: 'custom',
      label: 'Legs',
      render(host) {
        const t = el('table', 'site-legs-list');
        legs.forEach((l, i) => {
          const tr = el('tr');
          tr.append(el('td', 'muted', String(i + 1)), el('td', '', formatBearing(l.azimuth)), el('td', 'num', formatSurveyDistance(l.distance, metric)));
          t.append(tr);
        });
        host.append(t);
      },
    });
    fields.push({ kind: 'button', label: 'Edit legs…', primary: true, run: () => void legsDialog(app, pl.id) });
    fields.push({ kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() });
    return { title: pl.label || 'Property Line', order: 0, fields };
  },
});
