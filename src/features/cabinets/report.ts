// Cabinet schedule rows and materials-list (estimate) lines. Pure: callers
// pass the plan, the countertop runs and a material-name lookup.

import type { PlacedObject } from '../../core/model';
import type { EstimateLine } from '../../core/registry';
import { cabinetFaces } from './fronts';
import { displayLabel } from './labels';
import type { CounterRun } from './runs';
import { cooktopRect, sinkLayout } from './shapes';
import {
  DOOR_STYLES,
  doorStyleOf,
  HARDWARE,
  hasCountertop,
  kindOf,
  labelOfOption,
  materialOf,
  opt,
  propsOf,
  type Hardware,
  type PlanLike,
} from './spec';

export interface ScheduleRow {
  label: string;
  type: string;
  size: string;
  door: string;
  finish: string;
  qty: number;
}

/** Cabinet schedule: identical cabinets grouped with a quantity, sorted by label. */
export function scheduleRows(
  plan: PlanLike & { objects: PlacedObject[] },
  fmt: (inches: number) => string,
  materialName: (id: string) => string,
  labelOf: (o: PlacedObject) => string = (o) => displayLabel(o, plan),
): ScheduleRow[] {
  const rows = new Map<string, ScheduleRow>();
  for (const o of plan.objects) {
    const k = kindOf(o);
    if (!k) continue;
    const label = labelOf(o);
    const style = doorStyleOf(plan, o);
    const plain = k.type === 'filler' || k.family === 'shelf' || k.family === 'partition';
    const row: ScheduleRow = {
      label,
      type: k.typeLabel,
      size: `${fmt(o.width)} × ${fmt(o.depth)} × ${fmt(o.height)}`,
      door: k.type === 'fridge' ? 'Panels' : plain ? '—' : labelOfOption(DOOR_STYLES, style).replace(/ \(.*\)$/, ''),
      finish: materialName(materialOf(plan, o, plain && k.type !== 'filler' ? 'box' : 'door')),
      qty: 1,
    };
    const key = [row.label, row.type, row.size, row.door, row.finish].join('|');
    const hit = rows.get(key);
    if (hit) hit.qty += 1;
    else rows.set(key, row);
  }
  return [...rows.values()].sort((a, b) => a.label.localeCompare(b.label, undefined, { numeric: true }) || a.type.localeCompare(b.type));
}

/** A rough installed price for a cabinet (USD), by family and width. */
export function cabinetUnitCost(o: PlacedObject): number {
  const k = kindOf(o);
  if (!k) return 0;
  const w = o.width;
  switch (k.type) {
    case 'filler':
      return Math.round(25 + 4 * w + (k.family === 'tall' ? 30 : 0));
    case 'shelf':
      return Math.round(20 + 1.5 * w);
    case 'partition':
      return Math.round(40 + 2 * o.depth);
    case 'corner':
      return 520;
    case 'oven':
      return 1150;
    case 'fridge':
      return 780;
    case 'island':
      return Math.round(420 + 16 * w);
    case 'sink':
      return Math.round(140 + 11 * w);
    case 'drawer':
      return Math.round(160 + 15 * w);
  }
  switch (k.family) {
    case 'wall':
      return Math.round(70 + 9 * w + 2.5 * Math.max(0, o.height - 30));
    case 'tall':
      return Math.round(260 + 24 * w);
    case 'vanity':
      return Math.round(160 + 13 * w);
    default:
      return Math.round(110 + 12 * w);
  }
}

const COUNTER_COST: Record<string, number> = {
  'counter-quartz-white': 75,
  'counter-quartz-gray': 75,
  'counter-granite-black': 62,
  'counter-granite-brown': 58,
  'counter-marble': 95,
  'counter-butcher-block': 48,
  'counter-laminate': 28,
  'counter-concrete': 85,
  'counter-soapstone': 90,
};

const HARDWARE_COST: Record<Hardware, number> = { bar: 9, knob: 6, cup: 8, none: 0 };

/** Pulls and knobs on a cabinet. */
export function hardwareCount(plan: PlanLike | undefined, o: PlacedObject): number {
  const hw = opt(plan, o, 'hardware');
  if (hw === 'none') return 0;
  let n = 0;
  for (const f of cabinetFaces(plan, o)) {
    for (const it of f.items) {
      if (it.kind === 'door') n += 1;
      else if (it.kind === 'drawer') n += hw === 'knob' && it.x1 - it.x0 > 24 ? 2 : 1;
    }
  }
  return n;
}

/** Materials-list lines: cabinets by label, countertops and backsplashes by material, hardware, sinks and built-in appliances. */
export function estimateLines(
  plan: PlanLike & { objects: PlacedObject[] },
  runs: CounterRun[],
  materialName: (id: string) => string,
  labelOf: (o: PlacedObject) => string = (o) => displayLabel(o, plan),
): EstimateLine[] {
  const out: EstimateLine[] = [];
  const add = (map: Map<string, EstimateLine>, key: string, make: () => EstimateLine, qty: number): void => {
    const hit = map.get(key);
    if (hit) hit.qty += qty;
    else map.set(key, { ...make(), qty });
  };
  const cabinets = new Map<string, EstimateLine>();
  const hardware = new Map<string, EstimateLine>();
  const fixtures = new Map<string, EstimateLine>();
  for (const o of plan.objects) {
    const k = kindOf(o);
    if (!k) continue;
    const label = labelOf(o);
    add(
      cabinets,
      `${label}|${k.typeLabel}`,
      () => ({
        category: 'Cabinets',
        item: `${label} — ${k.typeLabel}, ${labelOfOption(DOOR_STYLES, doorStyleOf(plan, o)).replace(/ \(.*\)$/, '')}, ${materialName(materialOf(plan, o, 'door'))}`,
        code: `cabinet-${label.toLowerCase()}`,
        qty: 0,
        unit: 'ea',
        unitCost: cabinetUnitCost(o),
      }),
      1,
    );
    const hw = opt(plan, o, 'hardware');
    const count = hardwareCount(plan, o);
    if (count > 0) {
      const fin = materialOf(plan, o, 'hardware');
      add(
        hardware,
        `${hw}|${fin}`,
        () => ({
          category: 'Hardware',
          item: `Cabinet ${labelOfOption(HARDWARE, hw).toLowerCase()}, ${materialName(fin)}`,
          code: `cabinet-hw-${hw}-${fin}`,
          qty: 0,
          unit: 'ea',
          unitCost: HARDWARE_COST[hw],
        }),
        count,
      );
    }
    if (hasCountertop(plan, o)) {
      const s = sinkLayout(o);
      if (s?.bowls.length) {
        const kind =
          s.kind === 'kitchen'
            ? s.type === 'double'
              ? 'Double bowl kitchen sink'
              : s.type === 'farmhouse'
                ? 'Farmhouse (apron) sink'
                : s.type === 'undermount'
                  ? 'Undermount kitchen sink'
                  : 'Drop-in kitchen sink'
            : s.type === 'vessel'
              ? 'Vessel lavatory sink'
              : s.type === 'integrated'
                ? 'Integrated vanity top bowl'
                : 'Undermount lavatory sink';
        const count = s.kind === 'kitchen' ? 1 : s.bowls.length;
        const cost = s.kind === 'kitchen' ? (s.type === 'farmhouse' ? 650 : 320) : 140;
        add(fixtures, `sink|${kind}`, () => ({ category: 'Fixtures', item: kind, code: `sink-${s.kind}-${s.type}`, qty: 0, unit: 'ea', unitCost: cost }), count);
        if (s.faucets.length) {
          const fk = s.kind === 'kitchen' ? 'Kitchen faucet' : 'Lavatory faucet';
          add(fixtures, `faucet|${fk}`, () => ({ category: 'Fixtures', item: fk, code: `faucet-${s.kind}`, qty: 0, unit: 'ea', unitCost: s.kind === 'kitchen' ? 260 : 160 }), s.faucets.length);
        }
      }
      if (cooktopRect(o)) add(fixtures, 'cooktop', () => ({ category: 'Appliance', item: 'Cooktop (built into island)', code: 'cooktop-30', qty: 0, unit: 'ea', unitCost: 1100 }), 1);
    }
    if (k.type === 'oven') add(fixtures, 'oven', () => ({ category: 'Appliance', item: 'Double wall oven', code: 'wall-oven-double', qty: 0, unit: 'ea', unitCost: 2800 }), 1);
    if (k.type === 'wall-microwave' && propsOf(o).microwave !== false)
      add(fixtures, 'otr', () => ({ category: 'Appliance', item: 'Over-the-range microwave', code: 'microwave-otr', qty: 0, unit: 'ea', unitCost: 420 }), 1);
  }
  const counters = new Map<string, EstimateLine>();
  const splashes = new Map<string, EstimateLine>();
  for (const r of runs) {
    if (r.area > 0)
      add(
        counters,
        r.material,
        () => ({
          category: 'Countertops',
          item: `Countertop, ${materialName(r.material)}`,
          code: `countertop-${r.material}`,
          qty: 0,
          unit: 'sf',
          unitCost: COUNTER_COST[r.material] ?? 60,
        }),
        r.area / 144,
      );
    if (r.splashArea > 0)
      add(
        splashes,
        r.splashMaterial,
        () => ({
          category: 'Countertops',
          item: `Backsplash, ${materialName(r.splashMaterial)}`,
          code: `backsplash-${r.splashMaterial}`,
          qty: 0,
          unit: 'sf',
          unitCost: r.splashMaterial.startsWith('counter-') ? COUNTER_COST[r.splashMaterial] ?? 60 : 22,
        }),
        r.splashArea / 144,
      );
  }
  const round = (l: EstimateLine): EstimateLine => ({ ...l, qty: l.unit === 'sf' ? Math.round(l.qty * 10) / 10 : l.qty });
  out.push(...[...cabinets.values()].sort((a, b) => a.item.localeCompare(b.item, undefined, { numeric: true })));
  out.push(...[...counters.values(), ...splashes.values()].map(round));
  out.push(...hardware.values(), ...fixtures.values());
  return out;
}
