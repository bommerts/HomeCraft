// Appliances, plumbing fixtures and fireplaces.
//
// Library items with detailed procedural 3D models and drafting-style plan
// symbols: kitchen appliances (refrigerators, ranges, cooktops, wall ovens,
// microwave, dishwasher, range hoods, wine/beverage coolers), laundry
// (washers, dryers, stacked pair, laundry sink), plumbing (toilets, bidet,
// bathtubs, showers, bathroom and kitchen sinks, utility tub) and
// fireplaces (masonry with a chimney through the floors and roof,
// zero-clearance, linear gas, corner, wood stove with stovepipe).
//
// Everything is a core library object ('object' entity); this feature adds
// a "Type" selector that swaps an item for another of its family in place,
// item options in the properties panel, chimneys/stovepipes (3D, plan on the
// floors above, floor holes, walk-through blockers), hoods and fireplaces
// that follow the ceiling, menu entries, a fixture schedule and estimate lines.

import type { App } from '../../core/app';
import { startPlacing } from '../../core/catalog';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject, PlanData } from '../../core/model';
import {
  registerBuilder3D,
  registerCommand,
  registerDrawer,
  registerEstimator,
  registerFloorHoles,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerSchedule,
  type EstimateLine,
  type Field,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import './kitchen';
import './laundry';
import './sinks';
import './bath';
import './fireplaces';
import { bool, defOf, familyOf, fixtureDefs, registerFixtureMaterials, setFieldsHook, FIREPLACES_LAYER, FIXTURES_LAYER, type FixtureDef } from './defs';
import { allStacks, buildStacks, passesFloor, showsOn, stackOf } from './stacks';
import { INK2 } from './symbols';
import { COUNTER } from './sinks';

registerLayer({ id: FIXTURES_LAYER, name: 'Fixtures & Appliances', group: 'Interior', order: 52, has3d: true });
registerLayer({ id: FIREPLACES_LAYER, name: 'Fireplaces & Chimneys', group: 'Interior', order: 53, has3d: true });
registerFixtureMaterials();

const findObj = (d: PlanData, id: string): PlacedObject | undefined => d.objects.find((o) => o.id === id);

// ---------------------------------------------------------------------------
// Swapping an item for another of its family ("Type")

/**
 * Replace a fixture with another catalog item in place: the back edge stays
 * where it is (fixtures stand against walls), shared options are kept and a
 * default elevation follows the new item.
 */
export function replaceFixture(d: PlanData, id: string, next: FixtureDef): void {
  const o = findObj(d, id);
  if (!o || o.catalogId === next.id) return;
  const cur = defOf(o);
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  const uy = { x: -s, y: c };
  const back = { x: o.x - (uy.x * o.depth) / 2, y: o.y - (uy.y * o.depth) / 2 };
  const keepElevation = cur ? Math.abs(o.elevation - (cur.elevation ?? 0)) > 1e-6 : true;
  o.catalogId = next.id;
  o.width = next.width;
  o.depth = next.depth;
  o.height = next.height;
  if (!keepElevation) o.elevation = next.elevation ?? 0;
  const defaults = next.defaultProps ?? {};
  const kept: Record<string, unknown> = {};
  for (const k of Object.keys(defaults)) if (o.props && k in o.props) kept[k] = o.props[k];
  o.props = Object.keys(defaults).length ? { ...JSON.parse(JSON.stringify(defaults)), ...kept } : undefined;
  if (!o.props) delete o.props;
  o.x = Math.round((back.x + (uy.x * next.depth) / 2) * 1000) / 1000;
  o.y = Math.round((back.y + (uy.y * next.depth) / 2) * 1000) / 1000;
}

// ---------------------------------------------------------------------------
// Properties

/** Top of the highest object (cabinet, counter...) under a fixture's center, below the fixture's own top. */
export function counterTopBelow(app: Pick<App, 'store'>, o: PlacedObject): number | null {
  let best: number | null = null;
  for (const c of app.store.objectsOn(o.levelId)) {
    if (c.id === o.id || defOf(c)?.fx.counter) continue;
    const cos = Math.cos(c.rotation);
    const sin = Math.sin(c.rotation);
    const dx = o.x - c.x;
    const dy = o.y - c.y;
    const lx = dx * cos + dy * sin;
    const ly = -dx * sin + dy * cos;
    if (Math.abs(lx) > c.width / 2 || Math.abs(ly) > c.depth / 2) continue;
    const top = c.elevation + c.height;
    if (top > o.elevation + o.height + 12) continue;
    if (best === null || top > best) best = top;
  }
  return best;
}

setFieldsHook((def, app, o) => {
  const edit = (fn: (x: PlacedObject) => void): void =>
    app.store.commit((d) => {
      const x = findObj(d, o.id);
      if (x) fn(x);
    });
  const fields: Field[] = [];
  const family = familyOf(def.fx.family);
  if (family.length > 1)
    fields.push({
      kind: 'select',
      label: 'Type',
      value: def.id,
      options: family.map((f) => ({ value: f.id, label: f.fx.variant })),
      set: (v) => {
        const next = fixtureDefs.get(v);
        if (next) app.store.commit((d) => replaceFixture(d, o.id, next));
      },
    });
  if (def.fx.spec) fields.push({ kind: 'info', label: 'Specification', value: def.fx.spec });
  if (def.fx.counter) {
    const inset = def.fx.counter === 'in' ? COUNTER : 0;
    fields.push({ kind: 'info', label: def.fx.counter === 'in' ? 'Rim on counter at' : 'Stands on counter at', value: formatLength(o.elevation + inset) });
    fields.push({
      kind: 'button',
      label: 'Set onto the counter below',
      run: () => {
        const top = counterTopBelow(app, o);
        if (top === null) {
          app.ui.toast('There is no cabinet or counter under this fixture.');
          return;
        }
        edit((x) => (x.elevation = Math.round((top - inset) * 1000) / 1000));
      },
    });
  }
  if (def.fx.toCeiling && !def.fields) {
    fields.push({
      kind: 'checkbox',
      label: 'Extend to ceiling',
      value: bool(o, 'toCeiling', true),
      set: (v) => edit((x) => (x.props = { ...x.props, toCeiling: v })),
    });
  }
  try {
    if (def.fields) fields.push(...def.fields(app, o, edit));
  } catch (err) {
    console.error(`Fields for ${def.id} failed`, err);
  }
  if (def.fx.chimney) {
    const s = stackOf(app.store, o);
    if (s && !s.toCeilingOnly)
      fields.push({
        kind: 'info',
        label: 'Chimney top',
        value: `${formatLength(s.top)}${s.roof !== null ? ` (${formatLength(s.top - s.roof)} above the roof)` : ' (no roof: above the walls)'}`,
      });
  }
  return fields;
});

// ---------------------------------------------------------------------------
// Data: defaults on load, and tops that follow the ceiling

registerMigration((d) => {
  for (const o of d.objects) {
    const def = defOf(o);
    if (!def?.defaultProps) continue;
    o.props = { ...JSON.parse(JSON.stringify(def.defaultProps)), ...(o.props ?? {}) };
  }
});

registerNormalizer((d) => {
  for (const o of d.objects) {
    const def = defOf(o);
    if (!def?.fx.toCeiling || !bool(o, 'toCeiling', true)) continue;
    const level = d.levels.find((l) => l.id === o.levelId);
    if (!level) continue;
    const h = Math.round((level.height - o.elevation) * 1000) / 1000;
    if (h >= 6 && Math.abs(o.height - h) > 1e-6) o.height = h;
  }
});

// ---------------------------------------------------------------------------
// Chimneys: 3D, floor holes and plan outlines on the floors above

registerBuilder3D({ id: 'fixtures-chimneys', order: 55, build: (ctx) => buildStacks(ctx) });

registerFloorHoles({
  id: 'fixtures-chimneys',
  holes(app, level) {
    return allStacks(app.store)
      .filter((s) => passesFloor(app.store, s, level.id))
      .map((s) => s.poly);
  },
});

registerDrawer({
  id: 'fixtures-chimneys',
  order: 51,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const stacks = allStacks(app.store).filter((s) => showsOn(app.store, s, level.id));
    if (!stacks.length) return;
    d.with({ layer: FIREPLACES_LAYER, ref: null }, () => {
      for (const s of stacks) {
        if (s.kind === 'pipe') {
          d.circle(s.center, s.r + (s.toCeilingOnly ? 0 : 1), { stroke: { color: INK2, width: 0.9 }, fill: '#ffffff' });
          d.circle(s.center, s.r, { stroke: { color: INK2, width: 0.6 } });
          continue;
        }
        d.polygon(s.poly, { fill: '#ffffff', hatch: { spacing: 4, angle: 45, color: '#b9aa98' }, stroke: { color: '#2b2925', width: 1.1 } });
        // The flue opening, turned with the stack.
        const c = s.center;
        const flue: Vec2[] = s.poly.map((p) => ({ x: c.x + (p.x - c.x) * 0.38, y: c.y + (p.y - c.y) * 0.38 }));
        d.polygon(flue, { fill: '#f3efe8', stroke: { color: INK2, width: 0.7 } });
      }
    });
  },
});

// ---------------------------------------------------------------------------
// Menus: Interior > Appliances / Plumbing Fixtures / Fireplaces

const MENU: [string, string, string][] = [
  ['Interior/Appliances', 'Refrigerator', 'fx-fridge-french-36'],
  ['Interior/Appliances', 'Range', 'fx-range-gas-30'],
  ['Interior/Appliances', 'Cooktop', 'fx-cooktop-gas-30'],
  ['Interior/Appliances', 'Wall Oven', 'fx-wall-oven-double-30'],
  ['Interior/Appliances', 'Microwave', 'fx-microwave-otr-30'],
  ['Interior/Appliances', 'Dishwasher', 'fx-dishwasher-24'],
  ['Interior/Appliances', 'Range Hood', 'fx-hood-wall-30'],
  ['Interior/Appliances', 'Washer', 'fx-washer-front-27'],
  ['Interior/Appliances', 'Dryer', 'fx-dryer-front-27'],
  ['Interior/Plumbing Fixtures', 'Toilet', 'fx-toilet-elongated'],
  ['Interior/Plumbing Fixtures', 'Bathtub', 'fx-tub-alcove-60x30'],
  ['Interior/Plumbing Fixtures', 'Shower', 'fx-shower-48x36'],
  ['Interior/Plumbing Fixtures', 'Bathroom Sink', 'fx-sink-pedestal'],
  ['Interior/Plumbing Fixtures', 'Kitchen Sink', 'fx-sink-kitchen-double-33'],
  ['Interior/Fireplaces', 'Masonry Fireplace', 'fx-fireplace-masonry'],
  ['Interior/Fireplaces', 'Corner Fireplace', 'fx-fireplace-corner'],
  ['Interior/Fireplaces', 'Zero-Clearance Fireplace', 'fx-fireplace-zero-clearance'],
  ['Interior/Fireplaces', 'Linear Gas Fireplace', 'fx-fireplace-linear-60'],
  ['Interior/Fireplaces', 'Wood Stove', 'fx-wood-stove'],
];

MENU.forEach(([menu, label, id], i) =>
  registerCommand({
    id: `fixtures.place.${id}`,
    label,
    menu,
    order: i,
    run: (app) => startPlacing(app, id),
  }),
);

for (const [menu, order] of [
  ['Interior/Appliances', 100],
  ['Interior/Plumbing Fixtures', 100],
  ['Interior/Fireplaces', 100],
] as const)
  registerCommand({
    id: `fixtures.library.${menu.split('/')[1].toLowerCase().replace(/\s+/g, '-')}`,
    label: 'More in the Library…',
    menu,
    order,
    separator: true,
    run: (app) => app.ui.showPanel('library'),
  });

// ---------------------------------------------------------------------------
// Fixture schedule and estimate

function roomName(app: App, o: PlacedObject): string {
  const r = app.store.roomAt(o.levelId, { x: o.x, y: o.y });
  return r?.tag?.name ?? '';
}

registerSchedule({
  id: 'fixtures',
  title: 'Fixture Schedule',
  order: 40,
  columns: [
    { key: 'no', label: '#', align: 'right' },
    { key: 'kind', label: 'Type' },
    { key: 'item', label: 'Description' },
    { key: 'size', label: 'W × D × H' },
    { key: 'level', label: 'Floor' },
    { key: 'room', label: 'Room' },
    { key: 'spec', label: 'Specification' },
  ],
  rows(app) {
    const order = { Appliance: 0, Plumbing: 1, Fireplace: 2 } as const;
    const items = app.store.data.objects
      .map((o) => ({ o, def: defOf(o) }))
      .filter((x): x is { o: PlacedObject; def: FixtureDef } => !!x.def)
      .sort((a, b) => order[a.def.fx.kind] - order[b.def.fx.kind] || a.def.name.localeCompare(b.def.name));
    return items.map(({ o, def }, i) => ({
      no: i + 1,
      kind: def.fx.kind,
      item: o.label || def.name,
      size: `${formatLength(o.width)} × ${formatLength(o.depth)} × ${formatLength(o.height)}`,
      level: app.store.level(o.levelId)?.name ?? '',
      room: roomName(app, o),
      spec: def.fx.spec ?? '',
    }));
  },
});

registerEstimator({
  id: 'fixtures',
  estimate(app) {
    const counts = new Map<string, number>();
    for (const o of app.store.data.objects) if (defOf(o)) counts.set(o.catalogId, (counts.get(o.catalogId) ?? 0) + 1);
    const lines: EstimateLine[] = [];
    const cat = { Appliance: 'Appliances', Plumbing: 'Plumbing Fixtures', Fireplace: 'Fireplaces' } as const;
    for (const [id, qty] of counts) {
      const def = fixtureDefs.get(id)!;
      lines.push({ category: cat[def.fx.kind], item: def.name, code: def.id, qty, unit: 'ea', unitCost: def.fx.cost, notes: def.fx.spec });
    }
    let brick = 0;
    let pipe = 0;
    for (const s of allStacks(app.store)) {
      if (s.kind === 'masonry') brick += (s.top - s.base) / 12;
      else pipe += (Math.min(s.top, s.ceiling) - s.base) / 12 + (s.toCeilingOnly ? 0 : (s.top - s.ceiling) / 12);
    }
    if (brick > 0) lines.push({ category: 'Fireplaces', item: 'Masonry chimney above the firebox, with crown and flue liner', code: 'chimney-masonry', qty: Math.round(brick * 10) / 10, unit: 'lf', unitCost: 260 });
    if (pipe > 0) lines.push({ category: 'Fireplaces', item: 'Stovepipe / class-A chimney', code: 'chimney-pipe', qty: Math.round(pipe * 10) / 10, unit: 'lf', unitCost: 85 });
    return lines;
  },
});
