// The Electrical Schedule (legend symbol, description and count per floor)
// and the Electrical materials estimate: devices by type, boxes, cover
// plates, cable (drawn connections x 1.2 plus estimated receptacle runs and
// home runs to the panel) and breakers by circuit.

import { getApp, type App } from '../../core/app';
import type { PlacedObject } from '../../core/model';
import { catalog, registerEstimator, registerSchedule, type EstimateLine, type ScheduleColumn } from '../../core/registry';
import { chainOrder } from './circuits';
import { ceilingOf } from './collect';
import { ID } from './ids';
import { elecMeta, switchText, type DeviceKind, type ElecMeta } from './items';
import { anchorOf, wireLength, wiresOf } from './wiring';

const KIND_ORDER: Record<DeviceKind, number> = { outlet: 0, jack: 1, switch: 2, light: 3, fan: 4, device: 5 };

/** Schedule key of a device: switches are listed by their (automatic) type. */
function scheduleKey(o: PlacedObject, m: ElecMeta | undefined): { key: string; symbol: string; description: string; order: number } {
  const item = catalog.get(o.catalogId);
  if (m?.kind === 'switch') {
    const label = switchText(o);
    const way = label.startsWith('S3') ? '3-way switch' : label.startsWith('S4') ? '4-way switch' : 'Single-pole switch';
    const wp = m.id === ID.switchWp;
    const extra = m.mod === 'D' ? ', dimmer' : m.mod === 'T' ? ', timer' : wp ? ', weatherproof' : '';
    return { key: `switch:${label}${wp ? ':wp' : ''}`, symbol: wp ? `${label} WP` : label, description: `${way}${extra}`, order: KIND_ORDER.switch };
  }
  if (m) return { key: m.id, symbol: m.code, description: m.description, order: KIND_ORDER[m.kind] };
  return { key: o.catalogId, symbol: 'L', description: item?.name ?? o.catalogId, order: KIND_ORDER.light };
}

/** Electrical devices and every light-giving library object. */
function scheduled(o: PlacedObject): boolean {
  // Added Lights are light sources, not fixtures: Chief leaves them out of schedules.
  if (o.catalogId === ID.addedLight) return false;
  return !!elecMeta(o.catalogId) || !!catalog.get(o.catalogId)?.lights;
}

registerSchedule({
  id: 'electrical-schedule',
  title: 'Electrical Schedule',
  order: 60,
  get columns(): ScheduleColumn[] {
    const cols: ScheduleColumn[] = [
      { key: 'symbol', label: 'Symbol', align: 'center' },
      { key: 'description', label: 'Description' },
    ];
    try {
      // One count column per floor that has electrical devices or lights (no empty Foundation column).
      const data = getApp().store.data;
      const used = new Set(data.objects.filter(scheduled).map((o) => o.levelId));
      for (const l of data.levels) if (used.has(l.id)) cols.push({ key: `level:${l.id}`, label: l.name, align: 'right' });
    } catch {
      // No app (tests): totals only.
    }
    cols.push({ key: 'total', label: 'Total', align: 'right' });
    return cols;
  },
  rows(app) {
    const groups = new Map<string, Record<string, string | number> & { _order: number }>();
    for (const o of app.store.data.objects) {
      if (!scheduled(o)) continue;
      const k = scheduleKey(o, elecMeta(o.catalogId));
      let row = groups.get(k.key);
      if (!row) groups.set(k.key, (row = { symbol: k.symbol, description: k.description, total: 0, _order: k.order }));
      const lk = `level:${o.levelId}`;
      row[lk] = (Number(row[lk]) || 0) + 1;
      row.total = Number(row.total) + 1;
    }
    return [...groups.values()]
      .sort((a, b) => a._order - b._order || String(a.description).localeCompare(String(b.description)))
      .map(({ _order, ...r }) => {
        void _order;
        return r;
      });
  },
});

// ---------------------------------------------------------------------------
// Estimate

const CAT = 'Electrical';

interface Placed {
  o: PlacedObject;
  m: ElecMeta;
  /** Plan anchor and absolute height. */
  at: { x: number; y: number; z: number };
}

function devices(app: App): Placed[] {
  const out: Placed[] = [];
  for (const o of app.store.data.objects) {
    const m = elecMeta(o.catalogId);
    if (!m || o.catalogId === ID.addedLight) continue;
    const a = anchorOf(o);
    out.push({ o, m, at: { x: a.x, y: a.y, z: app.store.elevation(o.levelId) + o.elevation + o.height / 2 } });
  }
  return out;
}

/** Where home runs end: the panel if there is one, else a corner of the first floor. */
function panelPoint(app: App, list: Placed[]): { x: number; y: number; z: number } {
  const panel = list.find((p) => p.m.id === ID.panel);
  if (panel) return panel.at;
  const level = app.store.data.levels.find((l) => l.kind === 'floor') ?? app.store.data.levels[0];
  const walls = app.store.wallsOn(level.id);
  if (!walls.length) return { x: 0, y: 0, z: 0 };
  const xs = walls.flatMap((w) => [w.a.x, w.b.x]);
  const ys = walls.flatMap((w) => [w.a.y, w.b.y]);
  return { x: Math.min(...xs), y: Math.min(...ys), z: level.elevation + 48 };
}

/** Cable length of a run between two points: along the framing (Manhattan) plus 2' of slack. */
const run = (a: { x: number; y: number; z: number }, b: { x: number; y: number; z: number }): number => Math.abs(a.x - b.x) + Math.abs(a.y - b.y) + Math.abs(a.z - b.z) + 24;

/** Average home-run length from the panel to a group of devices, per circuit. */
function homeRun(panel: { x: number; y: number; z: number }, group: Placed[]): number {
  if (!group.length) return 0;
  const c = group.reduce((s, p) => ({ x: s.x + p.at.x / group.length, y: s.y + p.at.y / group.length, z: s.z + p.at.z / group.length }), { x: 0, y: 0, z: 0 });
  return run(panel, c);
}

const ft = (inches: number): number => Math.ceil(inches / 12);

export function estimateElectrical(app: App): EstimateLine[] {
  const list = devices(app);
  const lightObjects = app.store.data.objects.filter((o) => !elecMeta(o.catalogId) && !!catalog.get(o.catalogId)?.lights);
  if (!list.length && !lightObjects.length) return [];
  const lines: EstimateLine[] = [];

  // Devices by type (switches by their actual type).
  const byType = new Map<string, EstimateLine>();
  const SWITCH_COST: Record<string, number> = { S: 3, S3: 6, S4: 14 };
  for (const { o, m } of list) {
    let code = `elec-${m.id}`;
    let item = m.description;
    let cost = m.cost;
    if (m.kind === 'switch' && !m.mod && m.id !== ID.switchWp) {
      const label = switchText(o);
      code = `elec-switch-${label.toLowerCase()}`;
      item = label === 'S3' ? '3-way switch, 15 A' : label === 'S4' ? '4-way switch, 15 A' : 'Single-pole switch, 15 A';
      cost = SWITCH_COST[label] ?? m.cost;
    }
    const line = byType.get(code) ?? { category: CAT, item, code, qty: 0, unit: 'ea' as const, unitCost: cost };
    line.qty += 1;
    byType.set(code, line);
  }
  lines.push(...[...byType.values()].sort((a, b) => a.item.localeCompare(b.item)));

  // Boxes and plates.
  const count = (pred: (p: Placed) => boolean): number => list.filter(pred).length;
  const boxes: [string, string, number, number][] = [
    ['Device box, 1-gang (new work)', 'elec-box-1g', count((p) => p.m.box === 'wall'), 1.2],
    ['Ceiling box, round', 'elec-box-ceiling', count((p) => p.m.box === 'ceiling') + lightObjects.filter((o) => catalog.get(o.catalogId)?.mount === 'ceiling').length, 3],
    ['Fan-rated ceiling box', 'elec-box-fan', count((p) => p.m.box === 'fan'), 12],
    ['Cover plate, 1-gang', 'elec-plate-1g', count((p) => p.m.plate), 1.5],
  ];
  for (const [item, code, qty, unitCost] of boxes) if (qty) lines.push({ category: CAT, item, code, qty, unit: 'ea', unitCost });

  // Circuits.
  const panel = panelPoint(app, list);
  const lights = list.filter((p) => p.m.kind === 'light' || p.m.kind === 'fan');
  const ranges = list.filter((p) => p.m.circuit === 'range');
  const dryers = list.filter((p) => p.m.circuit === 'dryer');
  const counter = list.filter((p) => p.m.kind === 'outlet' && !p.m.circuit && p.at.z - app.store.elevation(p.o.levelId) >= 36 && p.m.id === ID.outletGfci);
  const general = list.filter((p) => p.m.kind === 'outlet' && !p.m.circuit && !counter.includes(p));
  const lightingCircuits = lights.length || lightObjects.length ? Math.max(1, Math.ceil((lights.length + lightObjects.length) / 12)) : 0;
  const generalCircuits = general.length ? Math.max(1, Math.ceil(general.length / 8)) : 0;
  const counterCircuits = counter.length ? Math.max(2, Math.ceil(counter.length / 6)) : 0;

  // Cable: drawn connections (switch legs, travelers, chained fixtures) with their drops.
  let nm14 = 0;
  for (const w of wiresOf(app.store.data)) {
    const a = app.store.object(w.from);
    const b = app.store.object(w.to);
    if (!a || !b) continue;
    const drops = [a, b].reduce((s, o) => {
      const room = app.store.roomAt(o.levelId, { x: o.x, y: o.y });
      const ceiling = room ? ceilingOf(app.store, room) : app.store.level(o.levelId)?.height ?? 96;
      return s + Math.max(0, ceiling - (o.elevation + o.height / 2));
    }, 0);
    nm14 += (wireLength(app.store.data, w, a, b) + drops) * 1.2;
  }
  nm14 += lightingCircuits * homeRun(panel, lights);
  // Receptacle circuits: outlet to outlet along the walls, plus home runs.
  const chainLength = (group: Placed[]): number => {
    let total = 0;
    const byLevel = new Map<string, Placed[]>();
    for (const p of group) byLevel.set(p.o.levelId, [...(byLevel.get(p.o.levelId) ?? []), p]);
    for (const g of byLevel.values()) {
      const order = chainOrder({ x: panel.x, y: panel.y }, g.map((p) => ({ p, at: { x: p.at.x, y: p.at.y } })));
      for (let i = 1; i < order.length; i++) total += run(order[i - 1].p.at, order[i].p.at);
    }
    return total * 1.2;
  };
  const nm12 = chainLength(general) + chainLength(counter) + generalCircuits * homeRun(panel, general) + counterCircuits * homeRun(panel, counter);
  const nm6 = ranges.reduce((s, p) => s + run(panel, p.at) * 1.1, 0);
  const nm10 = dryers.reduce((s, p) => s + run(panel, p.at) * 1.1, 0);
  const cable: [string, string, number, number][] = [
    ['NM-B cable 14/2 with ground (lighting)', 'elec-nm-14-2', ft(nm14), 0.65],
    ['NM-B cable 12/2 with ground (receptacles)', 'elec-nm-12-2', ft(nm12), 0.95],
    ['NM-B cable 6/3 with ground (range)', 'elec-nm-6-3', ft(nm6), 4.6],
    ['NM-B cable 10/3 with ground (dryer)', 'elec-nm-10-3', ft(nm10), 1.9],
  ];
  for (const [item, code, qty, unitCost] of cable) if (qty > 0) lines.push({ category: CAT, item, code, qty, unit: 'lf', unitCost, notes: 'Drawn connections x 1.2 plus home runs to the panel' });

  // Breakers.
  const breakers: [string, string, number, number][] = [
    ['Breaker 15 A single-pole AFCI (lighting)', 'elec-brk-15', lightingCircuits, 45],
    ['Breaker 20 A single-pole AFCI/GFCI (receptacles)', 'elec-brk-20', generalCircuits + counterCircuits, 48],
    ['Breaker 50 A 2-pole (range)', 'elec-brk-50-2p', ranges.length, 22],
    ['Breaker 30 A 2-pole (dryer)', 'elec-brk-30-2p', dryers.length, 18],
  ];
  for (const [item, code, qty, unitCost] of breakers) if (qty) lines.push({ category: CAT, item, code, qty, unit: 'ea', unitCost });
  return lines;
}

registerEstimator({ id: 'electrical', estimate: (app) => estimateElectrical(app) });
