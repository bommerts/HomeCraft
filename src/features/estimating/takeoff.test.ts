import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import '../../core/materials';
import { PlanStore, samplePlan, type PlanData } from '../../core/model';
import { registerCatalogItem, registerEstimator, registerMaterial } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import '../openings/index';
import { wallHooks } from '../walls/index';
import { collectLines } from './collect';
import { ceilingLines, coverageText, faceArea, flooringLines, humanize, isNonFlooring, isPaint, objectLines, OWN_ESTIMATORS, paintLines, wallFaces } from './takeoff';

registerMaterial({ id: 'paint-sage', name: 'Sage Green', category: 'Paint', color: '#9caf88' });
registerMaterial({ id: 'tile-white-12', name: 'White Tile 12"', category: 'Tile', color: '#f4f4f4' });
registerMaterial({ id: 'siding-lap-white', name: 'White Lap Siding', category: 'Siding', color: '#f4f4f4' });
registerMaterial({ id: 'wood-pine', name: 'Pine', category: 'Wood', color: '#c9a36b' });

const noop = (): void => {};
for (const [id, name, category] of [
  ['test-sofa', 'Sofa', 'Furniture/Living Room'],
  ['test-fridge', 'Refrigerator', 'Appliances/Kitchen'],
  ['test-base-cab', 'Base Cabinet', 'Cabinets/Base'],
  ['test-toilet', 'Toilet', 'Plumbing/Bath'],
] as const) {
  registerCatalogItem({ id, name, category, width: 30, depth: 30, height: 30, symbol: noop, model: () => ({}) as never });
}

for (const [id, fn] of [
  [OWN_ESTIMATORS.flooring, flooringLines],
  [OWN_ESTIMATORS.paint, paintLines],
  [OWN_ESTIMATORS.ceilings, ceilingLines],
  [OWN_ESTIMATORS.objects, objectLines],
] as const) {
  registerEstimator({ id, estimate: fn });
}

function fakeApp(data: PlanData = samplePlan()): App {
  const store = new PlanStore();
  store.load(data);
  return { store, levelId: store.data.levels[0].id, selection: [] } as unknown as App;
}

const SF = 144;

describe('helpers', () => {
  it('measure paintable wall faces', () => {
    expect(faceArea(120, 96, [])).toBe(120 * 96);
    expect(faceArea(120, 96, [{ width: 36, height: 80, sill: 0 }])).toBe(120 * 96 - 36 * 80);
    // Openings are clipped to the face height.
    expect(faceArea(120, 96, [{ width: 36, height: 80, sill: 40 }])).toBe(120 * 96 - 36 * 56);
    expect(faceArea(10, 10, [{ width: 36, height: 80, sill: 0 }])).toBe(0);
  });

  it('classify materials', () => {
    expect(isPaint('paint-white')).toBe(true);
    expect(isPaint('paint-sage')).toBe(true);
    expect(isPaint('siding-lap-white')).toBe(false);
    expect(isPaint('paint-unregistered')).toBe(true);
    expect(isNonFlooring('concrete')).toBe(true);
    expect(isNonFlooring('ground-grass')).toBe(true);
    expect(isNonFlooring('floor-oak')).toBe(false);
    expect(isNonFlooring('tile-white-12')).toBe(false);
    expect(humanize('floor-gray-wash')).toBe('Floor Gray Wash');
    expect(coverageText(350, 2)).toBe('@ 350 sf/gal × 2 coats');
    expect(coverageText(300, 1)).toBe('@ 300 sf/gal, 1 coat');
  });
});

describe('flooring', () => {
  it('lists every room by its floor material with 10% waste', () => {
    const app = fakeApp();
    const rooms = app.store.rooms(app.levelId);
    const lines = flooringLines(app);
    expect(lines).toHaveLength(rooms.length);
    const total = lines.reduce((s, l) => s + l.qty, 0);
    expect(total).toBeCloseTo(rooms.reduce((s, r) => s + r.area, 0) / SF);
    for (const l of lines) {
      expect(l.code).toBe('flooring/floor-oak');
      expect(l.extra).toBeCloseTo(l.qty * 0.1);
      expect(l.levelId).toBe(app.levelId);
      expect(l.refs?.[0].type).toBe('room');
    }
  });

  it('follows painted floor materials, the waste setting and skips slabs and open-below rooms', () => {
    const app = fakeApp();
    const rooms = app.store.rooms(app.levelId);
    const bath = rooms.find((r) => r.tag?.name === 'Bath')!;
    const garage = rooms.find((r) => r.tag?.name === 'Hall')!;
    app.store.commit((d) => {
      d.materials[`${bath.id}:floor`] = 'tile-white-12';
      d.materials[`${garage.id}:floor`] = 'concrete';
      d.estimateSettings = { flooringWaste: 15 };
    });
    const lines = flooringLines(app);
    const tile = lines.find((l) => l.code === 'flooring/tile-white-12')!;
    expect(tile.item).toBe('White Tile 12"');
    expect(tile.qty).toBeCloseTo(bath.area / SF);
    expect(tile.extra).toBeCloseTo((bath.area / SF) * 0.15);
    expect(lines.some((l) => l.roomId === garage.id)).toBe(false);
  });
});

describe('paint', () => {
  it('paints interior faces per room and exterior faces with exterior paint', () => {
    const app = fakeApp();
    const faces = wallFaces(app);
    const interior = faces.filter((f) => !f.exterior);
    const exterior = faces.filter((f) => f.exterior);
    // The sample is 44' x 32' with 8' walls: 152' of exterior wall faces, less openings.
    const extArea = exterior.reduce((s, f) => s + f.area, 0) / SF;
    expect(extArea).toBeGreaterThan(152 * 8 - 160);
    expect(extArea).toBeLessThan(152 * 8);
    // Each room's interior faces add up to its perimeter × height less its openings.
    const great = app.store.rooms(app.levelId).find((r) => r.tag?.name === 'Great Room')!;
    const greatFaces = interior.filter((f) => f.room?.id === great.id);
    expect(greatFaces.length).toBeGreaterThanOrEqual(4);

    const lines = paintLines(app);
    const intGal = lines.filter((l) => l.code === 'paint/interior/paint-white').reduce((s, l) => s + l.qty, 0);
    const intArea = interior.reduce((s, f) => s + f.area, 0) / SF;
    expect(intGal).toBeCloseTo((intArea * 2) / 350);
    const primer = lines.filter((l) => l.code === 'primer/interior').reduce((s, l) => s + l.qty, 0);
    expect(primer).toBeCloseTo(intArea / 300);
    const extGal = lines.filter((l) => l.code === 'paint/exterior/paint-white').reduce((s, l) => s + l.qty, 0);
    expect(extGal).toBeCloseTo((extArea * 2) / 350);
    // Chief: wall coverings are Interior Trim, an exterior finish goes with the Siding; "Paint" is the subcategory.
    expect(lines.every((l) => l.unit === 'gal' && l.subcategory === 'Paint')).toBe(true);
    expect(lines.filter((l) => l.code.startsWith('paint/exterior')).every((l) => l.category === 'Siding')).toBe(true);
    expect(lines.filter((l) => !l.code.startsWith('paint/exterior')).every((l) => l.category === 'Interior Trim')).toBe(true);
  });

  it('follows painted faces, siding and the paint settings', () => {
    const app = fakeApp();
    const faces = wallFaces(app);
    const f = faces.find((x) => !x.exterior)!;
    const ext = faces.find((x) => x.exterior)!;
    const extArea = faces.filter((x) => x.exterior).reduce((s, x) => s + x.area, 0);
    app.store.commit((d) => {
      d.materials[`${f.wall.id}:${f.side}`] = 'paint-sage';
      d.materials[`${ext.wall.id}:${ext.side}`] = 'siding-lap-white';
      d.estimateSettings = { paintCoats: 3, paintCoverage: 400, primer: false };
    });
    const lines = paintLines(app);
    const sage = lines.find((l) => l.code === 'paint/interior/paint-sage')!;
    expect(sage.item).toBe('Sage Green — interior walls');
    expect(sage.qty).toBeCloseTo(((f.area / SF) * 3) / 400);
    expect(sage.detail).toBe('@ 400 sf/gal × 3 coats');
    expect(lines.some((l) => l.code === 'primer/interior')).toBe(false);
    const extGal = lines.filter((l) => l.code === 'paint/exterior/paint-white').reduce((s, l) => s + l.qty, 0);
    expect(extGal).toBeCloseTo((((extArea - ext.area) / SF) * 3) / 400);
  });

  it('leaves faces that another feature sides or tiles to that feature', () => {
    const app = fakeApp();
    const hook = (): string => 'siding-lap-white';
    wallHooks.faceMaterial.push(hook);
    try {
      expect(paintLines(app)).toHaveLength(0);
    } finally {
      wallHooks.faceMaterial.splice(wallHooks.faceMaterial.indexOf(hook), 1);
    }
    expect(paintLines(app).length).toBeGreaterThan(0);
  });
});

describe('ceilings', () => {
  it('lists drywall, primer and ceiling paint per room, or another finish', () => {
    const app = fakeApp();
    const rooms = app.store.rooms(app.levelId);
    const area = rooms.reduce((s, r) => s + r.area, 0) / SF;
    let lines = ceilingLines(app);
    const sum = (code: string): number => lines.filter((l) => l.code === code).reduce((s, l) => s + l.qty, 0);
    expect(sum('drywall/ceiling')).toBeCloseTo(area);
    expect(sum('primer/interior')).toBeCloseTo(area / 300);
    expect(sum('paint/ceiling/paint-ceiling')).toBeCloseTo((area * 2) / 350);
    // Chief lists ceiling materials under Wallboard [M p.838].
    expect(lines.find((l) => l.code === 'drywall/ceiling')?.category).toBe('Wallboard');

    const bath = rooms.find((r) => r.tag?.name === 'Bath')!;
    app.store.commit((d) => (d.materials[`${bath.id}:ceiling`] = 'wood-pine'));
    lines = ceilingLines(app);
    const pine = lines.find((l) => l.roomId === bath.id)!;
    expect(lines.filter((l) => l.roomId === bath.id)).toHaveLength(1);
    expect(pine).toMatchObject({ category: 'Wallboard', subcategory: 'Ceiling', code: 'ceiling-finish/wood-pine', unit: 'sf' });
    expect(pine.qty).toBeCloseTo(bath.area / SF);
  });
});

describe('library objects', () => {
  it('counts the categories no other feature estimates, with typical prices and their room', () => {
    const app = fakeApp();
    const great = app.store.rooms(app.levelId).find((r) => r.tag?.name === 'Great Room')!;
    app.store.commit((d) => {
      const at = { x: 144, y: 96 };
      for (const catalogId of ['test-sofa', 'test-sofa', 'test-fridge', 'test-base-cab', 'test-toilet', 'unknown-item']) {
        d.objects.push({ id: `o${d.objects.length}`, levelId: d.levels[0].id, catalogId, ...at, rotation: 0, width: 30, depth: 30, height: 30, elevation: 0 });
      }
    });
    const lines = objectLines(app);
    // Chief's categories: furnishings are Furniture, appliances Appliance, plumbing fixtures Fixtures.
    expect(lines.map((l) => l.category).sort()).toEqual(['Appliance', 'Fixtures', 'Furniture', 'Furniture']);
    expect(lines.find((l) => l.item === 'Toilet')?.subcategory).toBe('Plumbing');
    const sofa = lines.find((l) => l.item === 'Sofa')!;
    expect(sofa).toMatchObject({ code: 'object/test-sofa', qty: 1, unit: 'ea', unitCost: 1450, labor: 60, roomId: great.id, label: 'Great Room' });
    expect(sofa.refs?.[0].type).toBe('object');
  });
});

describe('scoped collection of own lines', () => {
  it('filters by floor, room and selection', () => {
    const app = fakeApp();
    const bath = app.store.rooms(app.levelId).find((r) => r.tag?.name === 'Bath')!;
    const room = collectLines(app, { kind: 'room', roomId: bath.id }).lines;
    expect(new Set(room.map((l) => l.roomId))).toEqual(new Set([bath.id]));
    expect(room.some((l) => l.category === 'Flooring')).toBe(true);
    expect(room.some((l) => l.code === 'paint/interior/paint-white')).toBe(true);
    expect(room.some((l) => l.code.startsWith('paint/exterior'))).toBe(false);

    const all = collectLines(app, { kind: 'all' }).lines;
    const floor = collectLines(app, { kind: 'level', levelId: app.levelId }).lines;
    expect(floor.length).toBe(all.length);

    const wall = bath.wallIds[0];
    const sel = collectLines(app, { kind: 'selection', refs: [{ type: 'wall', id: wall }] }).lines;
    expect(sel.length).toBeGreaterThan(0);
    expect(sel.every((l) => l.refs?.some((r) => r.id === wall))).toBe(true);
    expect(sel.some((l) => l.category === 'Flooring')).toBe(false);
  });
});
