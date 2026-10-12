import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { emptyPlan, PlanStore } from '../../core/model';
import type { Row } from './costing';
import { masterKeyOf, resetRows } from './estimate';
import { lineTotalFormula } from './export';
import { defaultSpec, masterList, MASTER_PREF, replaceMaster, sanitizeCosts, sanitizeManualRow, sanitizeSavedList, sanitizeSpec, supplierMatches, updateMaster } from './master';
import { NO_SUPPLIER } from './types';

/** An app with in-memory preferences only. */
function prefsApp(): App {
  const data: Record<string, unknown> = {};
  return {
    prefs: {
      data,
      get: (k: string) => data[k],
      set: (k: string, v: unknown) => {
        data[k] = v;
      },
      onChange: () => undefined,
    },
  } as unknown as App;
}

describe('the Master List', () => {
  it('is kept in the preferences, shared by every plan', () => {
    const app = prefsApp();
    expect(masterList(app)).toEqual({});
    updateMaster(app, { 'object/sofa': { unitCost: 1800, supplier: 'Furniture Barn', description: 'Sofa', unit: 'ea' } });
    expect(masterList(app)['object/sofa']).toEqual({ unitCost: 1800, supplier: 'Furniture Barn', description: 'Sofa', unit: 'ea' });
    // A patch merges; undefined clears a field; null removes the entry.
    updateMaster(app, { 'object/sofa': { supplier: undefined, labor: 60 } });
    expect(masterList(app)['object/sofa']).toEqual({ unitCost: 1800, labor: 60, description: 'Sofa', unit: 'ea' });
    updateMaster(app, { 'object/sofa': null });
    expect(masterList(app)).toEqual({});
    replaceMaster(app, { a: { unitCost: 1 }, b: { description: 'only text' } as never });
    expect(Object.keys(app.prefs.get(MASTER_PREF) as object)).toEqual(['a']);
  });

  it('drops malformed entries when read', () => {
    expect(sanitizeCosts({ ok: { unitCost: 5, unit: 'sf', junk: 1 }, bad: 'x', nan: { unitCost: Number.NaN }, '': { unitCost: 1 } })).toEqual({ ok: { unitCost: 5, unit: 'sf' } });
    expect(sanitizeCosts(null)).toEqual({});
  });

  it('matches line items typed without a code by description', () => {
    expect(masterKeyOf({ code: 'paving-concrete', item: 'Concrete paving' })).toBe('paving-concrete');
    expect(masterKeyOf({ code: '', item: '  Dumpster Rental ' })).toBe('desc:dumpster rental');
    expect(masterKeyOf({ code: '', item: ' ' })).toBe('');
  });
});

describe('resetting rows to the defaults', () => {
  it('clears the plan’s values for the rows’ codes and the code-prefix prices that price them', () => {
    const store = new PlanStore();
    store.load(emptyPlan());
    store.commit((d) => {
      d.costs = { 'flooring/tile-': { unitCost: 9 }, 'flooring/tile-white': { labor: 3 }, other: { unitCost: 1 } };
    });
    const app = { store } as unknown as App;
    const row = (code: string, overrideKey?: string) => ({ kind: 'live', code, overrideKey }) as unknown as Row;
    expect(resetRows(app, [row('flooring/tile-gray', 'flooring/tile-'), row('flooring/tile-white', 'flooring/tile-white')])).toBe(2);
    expect(store.data.costs).toEqual({ other: { unitCost: 1 } });
    expect(resetRows(app, [row('nothing')])).toBe(0);
    store.undo();
    expect(Object.keys(store.data.costs ?? {}).sort()).toEqual(['flooring/tile-', 'flooring/tile-white', 'other']);
  });
});

describe('saved lists and specifications', () => {
  it('fill in a complete specification', () => {
    const d = defaultSpec();
    expect(d.columns.find((c) => c.id === 'equipment')?.visible).toBe(false);
    expect(d.columns.find((c) => c.id === 'unitCost')?.visible).toBe(true);
    const s = sanitizeSpec({ hiddenCategories: ['Framing', 'Nope', 'Framing'], columns: [{ id: 'total' }, { id: 'item', visible: false }, { id: 'bogus' }], grid: { vertical: true }, fontSize: 'huge' });
    expect(s.hiddenCategories).toEqual(['Framing']);
    expect(s.columns.slice(0, 2)).toEqual([
      { id: 'total', visible: true },
      { id: 'item', visible: false },
    ]);
    expect(s.columns).toHaveLength(d.columns.length);
    expect(s.columns.slice(2).every((c) => !c.visible)).toBe(true);
    expect(s.grid).toEqual({ horizontal: true, vertical: true, solid: true });
    expect(s.fontSize).toBe('normal');
  });

  it('read saved lists, Reports and typed rows defensively', () => {
    expect(sanitizeSavedList({ id: 'x', name: ' ', kind: 'report', scope: { kind: 'level', levelId: 'L2' }, rows: [{ id: 'r1', qty: 2, unit: 'zz' }, 7] })).toMatchObject({
      name: 'Materials List',
      kind: 'report',
      scope: { kind: 'level', levelId: 'L2' },
      rows: [{ id: 'r1', qty: 2, unit: 'ea', category: 'General', extra: 0 }],
    });
    expect(sanitizeSavedList({ name: 'no id' })).toBeNull();
    expect(sanitizeManualRow({ id: 'm', description: 'Permit', qty: 1, unitCost: 900, unit: 'ea', notes: '' })).toEqual({ id: 'm', category: 'General', description: 'Permit', qty: 1, unit: 'ea', unitCost: 900 });
    expect(sanitizeManualRow({ description: 'no id' })).toBeNull();
  });

  it('restrict to a supplier', () => {
    expect(supplierMatches({ supplier: '' }, 'Any')).toBe(true);
    expect(supplierMatches({ supplier: NO_SUPPLIER }, '')).toBe(true);
    expect(supplierMatches({ supplier: NO_SUPPLIER }, 'ABC')).toBe(false);
    expect(supplierMatches({ supplier: 'abc supply' }, 'ABC Supply')).toBe(true);
  });
});

describe('spreadsheet total formula', () => {
  const idx = (cols: string[]) => (k: string) => cols.indexOf(k) + 1;
  it('uses only the columns present (hidden ones count as 0)', () => {
    const f = { qty: 'qty', extra: 'extra', unitCost: 'unitCost', markup: 'markup', labor: 'labor', equipment: 'equipment', total: 'total' };
    expect(lineTotalFormula(f, idx(['qty', 'extra', 'unitCost', 'markup', 'labor', 'equipment', 'total']))).toBe('=(RC1+RC2)*RC3*(1+RC4/100)+(RC1+RC2)*(RC5+RC6)');
    expect(lineTotalFormula(f, idx(['qty', 'unitCost', 'total']))).toBe('=RC1*RC2');
    expect(lineTotalFormula(f, idx(['qty', 'total']))).toBeUndefined();
  });
});
