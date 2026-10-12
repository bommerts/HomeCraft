import { describe, expect, it } from 'vitest';
import {
  buildRows,
  categoryRank,
  ceilCount,
  displayUnit,
  formatMoney,
  formatQty,
  groupRows,
  lineTotal,
  manualRowToRow,
  parseNumber,
  reportRowToRow,
  rowToReportRow,
  searchRows,
  sortRows,
  summarize,
  type RowOptions,
} from './costing';
import { DEFAULT_SETTINGS, settingsOf, type TakeoffLine } from './types';

const levels = ['L1', 'L2'];
const opts = (patch: Partial<RowOptions> = {}): RowOptions => ({
  sumSimilar: true,
  costs: {},
  settings: { ...DEFAULT_SETTINGS },
  levelName: (id) => (id === 'L1' ? 'Floor 1' : id === 'L2' ? 'Floor 2' : '—'),
  levelOrder: (id) => (id ? levels.indexOf(id) : 999),
  formatArea: (sqin) => `${Math.round(sqin / 144)} sq ft`,
  ...patch,
});

const floor = (room: string, levelId: string, sf: number): TakeoffLine => ({
  category: 'Flooring',
  item: 'Oak Plank Flooring',
  code: 'flooring/floor-oak',
  qty: sf,
  extra: sf * 0.1,
  unit: 'sf',
  levelId,
  roomId: room,
  label: room,
  refs: [{ type: 'room', id: room }],
});

describe('total formula', () => {
  it("is Chief Architect's (Count + Extra) × Price × (1 + Markup) + (Count + Extra) × Labor", () => {
    expect(lineTotal(10, 2, 5, 0, 0)).toBe(60);
    expect(lineTotal(10, 2, 5, 20, 0)).toBeCloseTo(72);
    expect(lineTotal(10, 2, 5, 20, 3)).toBeCloseTo(72 + 36);
    expect(lineTotal(0, 0, 5, 20, 3)).toBe(0);
    expect(lineTotal(4, 0, 100, -10, 0)).toBeCloseTo(360);
    // Equipment is per unit, like labor.
    expect(lineTotal(10, 2, 5, 20, 3, 1)).toBeCloseTo(72 + 36 + 12);
  });
});

describe('rows', () => {
  const lines: TakeoffLine[] = [floor('Kitchen', 'L1', 200), floor('Den', 'L1', 150), floor('Bed', 'L2', 100)];

  it('sum similar lines across rooms and floors', () => {
    const rows = buildRows(lines, opts());
    expect(rows).toHaveLength(1);
    const r = rows[0];
    expect(r.qty).toBeCloseTo(450);
    expect(r.extra).toBeCloseTo(45);
    expect(r.floor).toBe('Floor 1, Floor 2');
    expect(r.count).toBe(3);
    expect(r.refs).toHaveLength(3);
    expect(r.unitCost).toBe(6.75);
    expect(r.labor).toBe(4.75);
    expect(r.total).toBeCloseTo(495 * (6.75 + 4.75));
    expect(r.notes).toBe('Kitchen, Den, Bed');
    expect(r.source).toBe('list');
  });

  it('keep rooms and floors apart when not summing', () => {
    const rows = buildRows(lines, opts({ sumSimilar: false }));
    expect(rows).toHaveLength(3);
    expect(rows.map((r) => r.floor).sort()).toEqual(['Floor 1', 'Floor 1', 'Floor 2']);
    expect(rows.find((r) => r.notes === 'Kitchen')?.qty).toBeCloseTo(200);
  });

  it('list more than three rooms compactly and sum areas behind area-based quantities', () => {
    const paint = (label: string, area: number): TakeoffLine => ({
      category: 'Paint',
      item: 'White — interior walls',
      code: 'paint/interior/paint-white',
      qty: area / 144 / 175,
      unit: 'gal',
      label,
      area,
      detail: '@ 350 sf/gal × 2 coats',
    });
    const rows = buildRows([paint('A', 144 * 100), paint('B', 144 * 200), paint('C', 144 * 50), paint('D', 144 * 50)], opts());
    expect(rows[0].notes).toBe('A, B, C +1 more — 400 sq ft @ 350 sf/gal × 2 coats');
    expect(rows[0].qty).toBeCloseTo(400 / 175);
  });

  it('use the plan price, markup, labor and waste for the code', () => {
    const rows = buildRows(
      lines,
      opts({ costs: { 'flooring/floor-oak': { unitCost: 8, markup: 10, labor: 5, waste: 5, notes: 'Select grade' } } }),
    );
    const r = rows[0];
    expect(r.extra).toBeCloseTo(22.5);
    expect(r.total).toBeCloseTo(472.5 * 8 * 1.1 + 472.5 * 5);
    expect(r.source).toBe('plan');
    expect(r.userNotes).toBe('Select grade');
  });

  it('apply the default markup and the list waste when a line has no extra', () => {
    const rows = buildRows([{ category: 'Drywall', item: 'Ceiling drywall', code: 'drywall/ceiling', qty: 100, unit: 'sf' }], opts({ settings: settingsOf({ markup: 15 }) }));
    expect(rows[0].extra).toBeCloseTo(10);
    expect(rows[0].markup).toBe(15);
  });

  it('round piece counts up and drop empty rows', () => {
    const rows = buildRows(
      [
        { category: 'Drywall', item: 'Sheet', code: 'drywall-sheet', qty: 12.2, unit: 'ea' },
        { category: 'Drywall', item: 'Sheet', code: 'drywall-sheet', qty: 3.0000000001, unit: 'ea' },
        { category: 'X', item: 'Nothing', code: 'x', qty: 0, unit: 'ea' },
        { category: 'X', item: 'Bad', code: 'y', qty: Number.NaN, unit: 'ea' },
      ],
      opts(),
    );
    expect(rows).toHaveLength(1);
    expect(rows[0].qty).toBe(16);
    expect(ceilCount(3.0000001)).toBe(3);
    expect(ceilCount(-2)).toBe(0);
  });

  it('take the item default price over the built-in list', () => {
    const rows = buildRows([{ category: 'Furniture', item: 'Sofa', code: 'object/sofa', qty: 2, unit: 'ea', unitCost: 1450, labor: 60 } as TakeoffLine], opts());
    expect(rows[0]).toMatchObject({ unitCost: 1450, labor: 60, source: 'item', total: 2 * 1510 });
  });

  it('use the Master List below the plan’s own values', () => {
    const sofa = { category: 'Furniture', item: 'Sofa', code: 'object/sofa', qty: 1, unit: 'ea', unitCost: 1450, labor: 60 } as TakeoffLine;
    const master = { 'object/sofa': { unitCost: 1800, supplier: 'Furniture Barn', equipment: 5 } };
    const m = buildRows([sofa], opts({ master }))[0];
    expect(m).toMatchObject({ unitCost: 1800, labor: 60, equipment: 5, supplier: 'Furniture Barn', source: 'master', masterKey: 'object/sofa' });
    expect(m.total).toBe(1800 + 60 + 5);
    const p = buildRows([sofa], opts({ master, costs: { 'object/sofa': { unitCost: 2000, supplier: 'Local' } } }))[0];
    expect(p).toMatchObject({ unitCost: 2000, supplier: 'Local', source: 'plan' });
    expect(p.own.unitCost).toBe(true);
    expect(p.own.supplier).toBe(true);
  });

  it('show the user’s description, code, category and Extra for a code', () => {
    const r = buildRows(lines, opts({ costs: { 'flooring/floor-oak': { descriptionEdit: 'Select red oak, 3 1/4"', sku: 'RO-325', category: 'General', extra: 30 } } }))[0];
    expect(r).toMatchObject({ item: 'Select red oak, 3 1/4"', calcItem: 'Oak Plank Flooring', sku: 'RO-325', code: 'flooring/floor-oak', category: 'General', calcCategory: 'Flooring', extra: 30 });
    expect(r.own).toMatchObject({ item: true, code: true, category: true, extra: true });
    // Typed Extra is split between the code's rows when they are not summed.
    const split = buildRows(lines, opts({ sumSimilar: false, costs: { 'flooring/floor-oak': { extra: 45 } } }));
    expect(split.reduce((s, x) => s + x.extra, 0)).toBeCloseTo(45);
    expect(split.find((x) => x.notes === 'Kitchen')?.extra).toBeCloseTo(20);
  });

  it('price line items typed by hand and Report rows with the same formula', () => {
    const m = manualRowToRow(
      { id: 'm1', category: 'General', description: 'Dumpster', qty: 2, extra: 1, unit: 'ea', unitCost: 100, labor: 10, equipment: 5, supplier: 'Haul Co' },
      { levelName: () => 'Floor 1', settings: settingsOf({ markup: 10 }) },
    );
    expect(m).toMatchObject({ id: 'manual:m1', kind: 'manual', markup: 10, floor: '', supplier: 'Haul Co' });
    expect(m.total).toBeCloseTo(3 * 100 * 1.1 + 3 * 10 + 3 * 5);
    const rep = rowToReportRow(m, 'r1');
    expect(rep).toMatchObject({ id: 'r1', item: 'Dumpster', qty: 2, extra: 1, unitCost: 100, markup: 10, labor: 10, equipment: 5, supplier: 'Haul Co' });
    const back = reportRowToRow(rep);
    expect(back.kind).toBe('report');
    expect(back.total).toBeCloseTo(m.total);
  });
});

describe('ordering, search and totals', () => {
  const mk = (category: string, item: string, total: number, levelId = 'L1'): TakeoffLine => ({ category, item, code: item.toLowerCase(), qty: 1, unit: 'ea', unitCost: total, levelId });
  const rows = buildRows([mk('Paint', 'Primer', 30), mk('Framing', 'Stud', 5), mk('Zebra Things', 'Z', 1), mk('General', 'Permit', 500), mk('Paint', 'Ceiling', 60, 'L2')], opts());

  it('order categories in construction order, unknown ones before General', () => {
    expect(categoryRank('Framing')).toBeLessThan(categoryRank('Paint'));
    expect(categoryRank('paint')).toBe(categoryRank('Paint'));
    expect(categoryRank('Zebra Things')).toBeLessThan(categoryRank('General'));
    const sorted = sortRows(rows, null, opts().levelOrder);
    expect(sorted.map((r) => r.item)).toEqual(['Stud', 'Ceiling', 'Primer', 'Z', 'Permit']);
  });

  it('sort by a column both ways', () => {
    const asc = sortRows(rows, { key: 'total', dir: 1 }, opts().levelOrder).map((r) => r.total);
    expect(asc).toEqual([1, 5, 30, 60, 500]);
    const desc = sortRows(rows, { key: 'item', dir: -1 }, opts().levelOrder).map((r) => r.item);
    expect(desc).toEqual(['Z', 'Stud', 'Primer', 'Permit', 'Ceiling']);
  });

  it('group by category with subtotals', () => {
    const groups = groupRows(sortRows(rows, null, opts().levelOrder), null);
    expect(groups.map((g) => g.category)).toEqual(['Framing', 'Paint', 'Zebra Things', 'General']);
    expect(groups[1].total).toBe(90);
    const rev = groupRows(rows, { key: 'category', dir: -1 });
    expect(rev[0].category).toBe('General');
  });

  it('search every word across the columns', () => {
    expect(searchRows(rows, 'paint').map((r) => r.item).sort()).toEqual(['Ceiling', 'Primer']);
    expect(searchRows(rows, 'paint floor 2').map((r) => r.item)).toEqual(['Ceiling']);
    expect(searchRows(rows, '   ')).toHaveLength(5);
  });

  it('total materials, markup, labor and tax', () => {
    const s = summarize(
      buildRows([{ category: 'A', item: 'a', code: 'a', qty: 10, unit: 'ea', unitCost: 10 } as TakeoffLine], opts({ costs: { a: { markup: 10, labor: 2 } } })),
      8,
    );
    expect(s.material).toBe(100);
    expect(s.markup).toBeCloseTo(10);
    expect(s.labor).toBe(20);
    expect(s.subtotal).toBeCloseTo(130);
    expect(s.tax).toBeCloseTo(8);
    expect(s.total).toBeCloseTo(138);
  });
});

describe('display', () => {
  it('converts units for metric without changing totals', () => {
    const sf = displayUnit('sf', true);
    expect(sf.label).toBe('m²');
    const qty = 100;
    const price = 6.75;
    // Shown: qty × factor at price / factor -> same money.
    expect(qty * sf.factor * (price / sf.factor)).toBeCloseTo(qty * price);
    expect(displayUnit('gal', true)).toEqual({ label: 'L', factor: 3.785411784 });
    expect(displayUnit('ea', true)).toEqual({ label: 'ea', factor: 1 });
    expect(displayUnit('sf', false)).toEqual({ label: 'sf', factor: 1 });
  });

  it('formats quantities and money', () => {
    expect(formatQty(3, 'ea')).toBe('3');
    expect(formatQty(1234.567, 'sf')).toBe('1,235');
    expect(formatQty(12.345, 'gal')).toBe('12.3');
    expect(formatQty(1.2345, 'gal')).toBe('1.23');
    expect(formatMoney(1234.5)).toBe('$1,234.50');
    expect(formatMoney(1234.5, false)).toBe('$1,235');
    expect(formatMoney(-0)).toBe('$0.00');
  });

  it('parses typed money and percentages', () => {
    expect(parseNumber('$1,234.50')).toBe(1234.5);
    expect(parseNumber('15%')).toBe(15);
    expect(parseNumber(' 7 ')).toBe(7);
    expect(parseNumber('')).toBeNull();
    expect(parseNumber('abc')).toBeNull();
  });
});
