// Schedules (plumbing fixtures, HVAC equipment and terminals), the
// materials-list estimator for pipes, ducts, fittings, registers and
// equipment, and a dialog that shows a schedule as a table.

import type { App } from '../../core/app';
import type { PlacedObject } from '../../core/model';
import { catalog, registerEstimator, registerSchedule, schedules, type EstimateLine, type ScheduleColumn } from '../../core/registry';
import { formatLength } from '../../core/units';
import { capacityText, isHvacCategory, isPlumbingCategory, MEP_ITEMS } from './catalog';
import {
  ductShape,
  findTees,
  isDuct,
  kindInfo,
  length3D,
  pipeMaterial,
  pipeSizeLabel,
  runElbows,
  runPath3D,
  sizeText,
  type MepRun,
} from './model';
import { fixtureProfile } from './routing';
import { allRuns, baseHeightOf } from './store';

// ---------------------------------------------------------------------------
// Schedules

interface Group {
  key: string;
  objs: PlacedObject[];
}

function levelIndex(app: App, id: string): number {
  return app.store.data.levels.findIndex((l) => l.id === id);
}

function groupObjects(app: App, objs: PlacedObject[]): Group[] {
  const groups = new Map<string, Group>();
  for (const o of objs) {
    const key = [o.catalogId, o.label ?? '', Math.round(o.width), Math.round(o.depth), Math.round(o.height), o.levelId, capacityText(o)].join('|');
    let g = groups.get(key);
    if (!g) groups.set(key, (g = { key, objs: [] }));
    g.objs.push(o);
  }
  return [...groups.values()].sort((a, b) => {
    const oa = a.objs[0];
    const ob = b.objs[0];
    const ia = catalog.get(oa.catalogId);
    const ib = catalog.get(ob.catalogId);
    return levelIndex(app, oa.levelId) - levelIndex(app, ob.levelId) || (ia?.category ?? '').localeCompare(ib?.category ?? '') || (ia?.name ?? '').localeCompare(ib?.name ?? '');
  });
}

const sizeOf = (o: PlacedObject): string => `${formatLength(o.width)} × ${formatLength(o.depth)} × ${formatLength(o.height)}`;

/** "HW 1/2", CW 1/2", DR 1-1/2"" for an item, or an em dash. */
export function connectionsText(itemId: string): string {
  const item = catalog.get(itemId);
  if (!item) return '—';
  const info = MEP_ITEMS.get(itemId);
  if (info?.role === 'water-heater') return 'CW in, HW out';
  if (info && info.role !== 'plumbing-fixture') return '—';
  const p = fixtureProfile(item);
  if (!p) return '—';
  const parts: string[] = [];
  if (p.hot) parts.push(`HW ${pipeSizeLabel(p.supplySize)}`);
  if (p.cold) parts.push(`CW ${pipeSizeLabel(p.supplySize)}`);
  if (p.drain) parts.push(`DR ${pipeSizeLabel(p.drainSize)}`);
  return parts.join(', ') || '—';
}

const PLUMBING_COLUMNS: ScheduleColumn[] = [
  { key: 'mark', label: 'Mark', align: 'center' },
  { key: 'qty', label: 'Qty', align: 'right' },
  { key: 'description', label: 'Description' },
  { key: 'category', label: 'Category' },
  { key: 'size', label: 'Size (W × D × H)' },
  { key: 'connections', label: 'Connections' },
  { key: 'rating', label: 'Rating' },
  { key: 'floor', label: 'Floor' },
];

registerSchedule({
  id: 'plumbing-fixture-schedule',
  title: 'Plumbing Fixture Schedule',
  order: 60,
  columns: PLUMBING_COLUMNS,
  rows(app) {
    const objs = app.store.data.objects.filter((o) => {
      const item = catalog.get(o.catalogId);
      return !!item && isPlumbingCategory(item.category);
    });
    return groupObjects(app, objs).map((g, i) => {
      const o = g.objs[0];
      const item = catalog.get(o.catalogId)!;
      return {
        mark: `P${i + 1}`,
        qty: g.objs.length,
        description: o.label || item.name,
        category: item.category,
        size: sizeOf(o),
        connections: connectionsText(item.id),
        rating: capacityText(o) || '—',
        floor: app.store.level(o.levelId)?.name ?? '',
      };
    });
  },
});

registerSchedule({
  id: 'hvac-schedule',
  title: 'HVAC Schedule',
  order: 61,
  columns: [
    { key: 'mark', label: 'Mark', align: 'center' },
    { key: 'qty', label: 'Qty', align: 'right' },
    { key: 'description', label: 'Description' },
    { key: 'type', label: 'Type' },
    { key: 'size', label: 'Size (W × D × H)' },
    { key: 'rating', label: 'Rating' },
    { key: 'mounting', label: 'Mounting' },
    { key: 'floor', label: 'Floor' },
  ],
  rows(app) {
    const objs = app.store.data.objects.filter((o) => {
      const item = catalog.get(o.catalogId);
      return !!item && isHvacCategory(item.category);
    });
    const typeOf = (id: string): string => {
      const role = MEP_ITEMS.get(id)?.role;
      return role === 'supply-register' ? 'Supply' : role === 'return-grille' ? 'Return' : role === 'terminal' ? 'Heating terminal' : 'Equipment';
    };
    const counters = new Map<string, number>();
    return groupObjects(app, objs).map((g) => {
      const o = g.objs[0];
      const item = catalog.get(o.catalogId)!;
      const role = MEP_ITEMS.get(item.id)?.role;
      const prefix = role === 'supply-register' || role === 'return-grille' ? 'G' : 'M';
      const n = (counters.get(prefix) ?? 0) + 1;
      counters.set(prefix, n);
      const mount = item.mount === 'ceiling' ? 'Ceiling' : item.mount === 'wall' ? `Wall, ${formatLength(o.elevation)} AFF` : o.elevation > 0 ? `${formatLength(o.elevation)} AFF` : 'Floor';
      return {
        mark: `${prefix}${n}`,
        qty: g.objs.length,
        description: o.label || item.name,
        type: typeOf(item.id),
        size: sizeOf(o),
        rating: capacityText(o) || '—',
        mounting: mount,
        floor: app.store.level(o.levelId)?.name ?? '',
      };
    });
  },
});

// ---------------------------------------------------------------------------
// Estimator

const ft = (inches: number): number => Math.ceil((inches / 12) * 10) / 10;

/** Lengths, fittings and equipment for the materials list. */
export function estimateLines(app: App, runs: MepRun[], objects: PlacedObject[]): EstimateLine[] {
  const lines: EstimateLine[] = [];
  const pipe = new Map<string, { run: MepRun; len: number; elbows: number }>();
  for (const r of runs) {
    const path = runPath3D(r, baseHeightOf(app, r), app.store.elevation(r.levelId));
    const key = isDuct(r) ? `duct|${r.kind}|${sizeText(r)}` : `pipe|${r.kind}|${pipeMaterial(r).id}|${r.size}`;
    let e = pipe.get(key);
    if (!e) pipe.set(key, (e = { run: r, len: 0, elbows: 0 }));
    e.len += length3D(path);
    e.elbows += runElbows(r);
  }
  for (const [key, e] of [...pipe].sort(([a], [b]) => a.localeCompare(b))) {
    const r = e.run;
    const info = kindInfo(r.kind);
    const mat = pipeMaterial(r);
    if (!isDuct(r)) {
      const k = Math.pow(r.size / 0.5, 0.85);
      const name = `${pipeSizeLabel(r.size)} ${mat.label}`;
      lines.push({ category: 'Plumbing', item: `${name} pipe — ${info.label}`, code: `pipe-${r.kind}-${mat.id}-${r.size}`, qty: ft(e.len), unit: 'lf', unitCost: Math.round(mat.costPerFt * k * 100) / 100 });
      if (e.elbows) lines.push({ category: 'Plumbing', item: `${name} 90° elbow — ${info.label}`, code: `elbow-${mat.id}-${r.size}`, qty: e.elbows, unit: 'ea', unitCost: Math.round(1.6 * Math.pow(r.size / 0.5, 1.1) * 100) / 100 });
    } else {
      const round = ductShape(r) === 'round';
      const k = round ? r.size / 6 : ((r.ductWidth ?? 12) + (r.ductHeight ?? 8)) / 14;
      const code = key.replace(/[^a-z0-9]+/gi, '-').toLowerCase();
      lines.push({ category: 'HVAC', item: `${sizeText(r)} ${info.title.toLowerCase()} (${mat.label})`, code, qty: ft(e.len), unit: 'lf', unitCost: Math.round(mat.costPerFt * k * 100) / 100 });
      if (e.elbows) lines.push({ category: 'HVAC', item: `${sizeText(r)} duct elbow`, code: `${code}-elbow`, qty: e.elbows, unit: 'ea', unitCost: Math.round((round ? 9 : 22) * k * 100) / 100 });
    }
  }
  // Tees where branches join mains, by the main's size.
  const tees = new Map<string, { run: MepRun; n: number }>();
  const byId = new Map(runs.map((r) => [r.id, r]));
  for (const t of findTees(runs)) {
    const host = byId.get(t.hostId);
    if (!host) continue;
    const key = isDuct(host) ? `duct|${sizeText(host)}` : `pipe|${pipeMaterial(host).id}|${host.size}`;
    const e = tees.get(key) ?? { run: host, n: 0 };
    e.n += 1;
    tees.set(key, e);
  }
  for (const [, e] of tees) {
    const r = e.run;
    if (isDuct(r)) lines.push({ category: 'HVAC', item: `${sizeText(r)} duct takeoff / tee`, code: `duct-tee-${sizeText(r)}`.replace(/[^a-z0-9]+/gi, '-'), qty: e.n, unit: 'ea', unitCost: 14 });
    else {
      const mat = pipeMaterial(r);
      lines.push({ category: 'Plumbing', item: `${pipeSizeLabel(r.size)} ${mat.label} tee`, code: `tee-${mat.id}-${r.size}`, qty: e.n, unit: 'ea', unitCost: Math.round(2.4 * Math.pow(r.size / 0.5, 1.1) * 100) / 100 });
    }
  }
  // Equipment, registers and the feature's own fixtures.
  const items = new Map<string, { name: string; cat: 'Plumbing' | 'HVAC'; n: number; cost: number }>();
  for (const o of objects) {
    const info = MEP_ITEMS.get(o.catalogId);
    const item = catalog.get(o.catalogId);
    if (!info || !item) continue;
    const cap = capacityText(o);
    const key = `${o.catalogId}|${cap}`;
    // Rating parts already in the name ("50 gal") aren't repeated.
    const extra = cap.split(', ').filter((part) => part && !item.name.toLowerCase().includes(part.toLowerCase())).join(', ');
    const e = items.get(key) ?? { name: extra ? `${item.name} (${extra})` : item.name, cat: isHvacCategory(item.category) ? 'HVAC' : 'Plumbing', n: 0, cost: info.cost };
    e.n += 1;
    items.set(key, e);
  }
  for (const [key, e] of [...items].sort(([a], [b]) => a.localeCompare(b))) {
    lines.push({ category: e.cat, item: e.name, code: key.replace(/[^a-z0-9]+/gi, '-').toLowerCase(), qty: e.n, unit: 'ea', unitCost: e.cost });
  }
  return lines;
}

registerEstimator({
  id: 'plumbing-hvac',
  estimate: (app) => estimateLines(app, allRuns(app), app.store.data.objects),
});

// ---------------------------------------------------------------------------
// Schedule dialog

function csvCell(v: string | number): string {
  const s = String(v);
  return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/** Show a registered schedule in a dialog (with Copy as CSV). */
export async function showSchedule(app: App, id: string): Promise<void> {
  const s = schedules.get(id);
  if (!s) return;
  const rows = s.rows(app);
  const r = await app.ui.dialog({
    title: s.title,
    width: '880px',
    body: (el) => {
      if (!rows.length) {
        const p = document.createElement('p');
        p.className = 'muted';
        p.textContent =
          id === 'hvac-schedule'
            ? 'No HVAC equipment or registers yet. Place them from the Library under Mechanical > HVAC.'
            : 'No plumbing fixtures yet. Place them from the Library under Plumbing, Appliances or Mechanical > Plumbing.';
        el.append(p);
        return;
      }
      const wrap = document.createElement('div');
      wrap.className = 'mep-table-wrap';
      const table = document.createElement('table');
      table.className = 'mep-table';
      const head = table.createTHead().insertRow();
      for (const c of s.columns) {
        const th = document.createElement('th');
        th.textContent = c.label;
        th.style.textAlign = c.align ?? 'left';
        head.append(th);
      }
      const body = table.createTBody();
      for (const row of rows) {
        const tr = body.insertRow();
        for (const c of s.columns) {
          const td = tr.insertCell();
          td.textContent = String(row[c.key] ?? '');
          td.style.textAlign = c.align ?? 'left';
        }
      }
      wrap.append(table);
      el.append(wrap);
    },
    buttons: rows.length
      ? [
          { id: 'csv', label: 'Copy as CSV' },
          { id: 'ok', label: 'Close', primary: true },
        ]
      : [{ id: 'ok', label: 'Close', primary: true }],
  });
  if (r === 'csv') {
    const csv = [s.columns.map((c) => csvCell(c.label)).join(','), ...rows.map((row) => s.columns.map((c) => csvCell(row[c.key] ?? '')).join(','))].join('\n');
    try {
      await navigator.clipboard.writeText(csv);
      app.ui.toast(`${s.title} copied as CSV.`, 'success');
    } catch {
      app.ui.toast('The clipboard is not available here.', 'error');
    }
  }
}
