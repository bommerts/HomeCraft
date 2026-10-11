import { describe, expect, it } from 'vitest';
import { DEFAULT_PRICES, lookupDefaultPrice, lookupOverride, objectPrice, prefixMatches, resolvePrice, tokens } from './prices';

describe('code prefixes', () => {
  it('match at separators only', () => {
    expect(prefixMatches('flooring/tile-white-12', 'flooring/tile-')).toBe(true);
    expect(prefixMatches('flooring/tile-white-12', 'flooring')).toBe(true);
    expect(prefixMatches('door-interior-30', 'door')).toBe(true);
    expect(prefixMatches('doorbell', 'door')).toBe(false);
    expect(prefixMatches('door', 'door')).toBe(true);
    expect(prefixMatches('DOOR-Exterior', 'door-exterior')).toBe(true);
    expect(prefixMatches('x', '')).toBe(false);
  });

  it('splits codes and descriptions into words', () => {
    expect([...tokens('stud-2x6-92 5/8"')]).toEqual(['stud', '2x6', '92', '5', '8']);
  });
});

describe('built-in price list', () => {
  it('has unique codes per unit and sane numbers', () => {
    const seen = new Set<string>();
    for (const p of DEFAULT_PRICES) {
      const k = `${p.code}|${p.unit}`;
      expect(seen.has(k), k).toBe(false);
      seen.add(k);
      expect(p.unitCost).toBeGreaterThanOrEqual(0);
      expect(p.labor).toBeGreaterThanOrEqual(0);
    }
  });

  it('finds exact codes, then the longest prefix', () => {
    expect(lookupDefaultPrice('flooring/floor-walnut', 'sf')?.code).toBe('flooring/floor-walnut');
    expect(lookupDefaultPrice('flooring/floor-teak', 'sf')?.code).toBe('flooring/floor-');
    expect(lookupDefaultPrice('flooring/tile-gray-24', 'sf')?.code).toBe('flooring/tile-');
    expect(lookupDefaultPrice('flooring/tile-marble', 'sf')?.code).toBe('flooring/tile-marble');
    expect(lookupDefaultPrice('flooring/bamboo', 'sf')?.code).toBe('flooring/');
    expect(lookupDefaultPrice('paint/interior/paint-sage', 'gal')?.code).toBe('paint/interior/');
  });

  it('only uses entries in the line unit', () => {
    expect(lookupDefaultPrice('drywall-walls', 'sf')?.unit).toBe('sf');
    expect(lookupDefaultPrice('drywall-walls', 'ea')?.code).toBe('drywall-sheet');
    expect(lookupDefaultPrice('flooring/floor-oak', 'gal')).toBeUndefined();
  });

  it('falls back to keywords in the code and description, most specific first', () => {
    expect(lookupDefaultPrice('framing-stud-2x6-92', 'ea')?.code).toBe('stud-2x6');
    expect(lookupDefaultPrice('cab-36', 'ea', 'Base cabinet 36"')?.code).toBe('cabinet-base');
    expect(lookupDefaultPrice('cab-36', 'lf', 'Base cabinets')?.code).toBe('cabinet-base-lf');
    expect(lookupDefaultPrice('x1', 'ea', 'Newel post')?.code).toBe('newel');
    expect(lookupDefaultPrice('ext-door-36', 'ea', 'Exterior door 36x80')?.code).toBe('door-exterior');
    expect(lookupDefaultPrice('asphalt-shingles', 'sq')?.code).toBe('shingle');
    expect(lookupDefaultPrice('mystery-item', 'ea', 'Something else')).toBeUndefined();
  });
});

describe('plan prices', () => {
  const costs = {
    'flooring/tile-': { unitCost: 9 },
    'flooring/tile-marble': { labor: 12 },
    'object/sofa': { unitCost: 2000, markup: 20, notes: 'Client choice' },
  };

  it('match exact codes first, then the longest prefix', () => {
    expect(lookupOverride(costs, 'flooring/tile-marble')?.key).toBe('flooring/tile-marble');
    expect(lookupOverride(costs, 'flooring/tile-gray-24')?.key).toBe('flooring/tile-');
    expect(lookupOverride(costs, 'flooring/floor-oak')).toBeUndefined();
    expect(lookupOverride(undefined, 'x')).toBeUndefined();
  });

  it('win over the item default, which wins over the built-in list', () => {
    const plan = resolvePrice({ code: 'object/sofa', unit: 'ea', unitCost: 1450, labor: 60 }, costs, 5);
    expect(plan).toMatchObject({ unitCost: 2000, markup: 20, labor: 60, source: 'plan', notes: 'Client choice' });
    const item = resolvePrice({ code: 'object/chair', unit: 'ea', unitCost: 220, labor: 10 }, costs, 5);
    expect(item).toMatchObject({ unitCost: 220, labor: 10, markup: 5, source: 'item' });
    const list = resolvePrice({ code: 'flooring/floor-oak', unit: 'sf' }, costs, 0);
    expect(list).toMatchObject({ unitCost: 6.75, labor: 4.75, source: 'list' });
    const none = resolvePrice({ code: 'mystery', unit: 'ea' }, costs, 0);
    expect(none).toMatchObject({ unitCost: 0, labor: 0, source: 'none' });
  });

  it('fall back field by field', () => {
    // Exact entry has labor only: unit cost comes from the built-in list.
    const r = resolvePrice({ code: 'flooring/tile-marble', unit: 'sf' }, costs, 0);
    expect(r.unitCost).toBe(15);
    expect(r.labor).toBe(12);
    expect(r.source).toBe('list');
    // A prefix entry prices every matching code.
    expect(resolvePrice({ code: 'flooring/tile-hex-white', unit: 'sf' }, costs, 0)).toMatchObject({ unitCost: 9, source: 'plan', overrideKey: 'flooring/tile-' });
  });

  it('carry the default waste of the list entry', () => {
    expect(resolvePrice({ code: 'drywall/ceiling', unit: 'sf' }, {}, 0).waste).toBe(10);
    expect(resolvePrice({ code: 'drywall/ceiling', unit: 'sf' }, { 'drywall/ceiling': { waste: 15 } }, 0).waste).toBe(15);
  });
});

describe('library object prices', () => {
  it('use the most specific rule of the category', () => {
    expect(objectPrice('Furniture', 'Sectional Sofa').unitCost).toBe(2400);
    expect(objectPrice('Furniture', 'Sofa').unitCost).toBe(1450);
    expect(objectPrice('Furniture', 'Sofa Table').unitCost).toBe(450);
    expect(objectPrice('Furniture', 'Queen Bed').unitCost).toBe(1400);
    expect(objectPrice('Appliances', 'Refrigerator, French Door')).toEqual({ unitCost: 2100, labor: 150 });
    expect(objectPrice('Plumbing', 'Toilet').labor).toBe(300);
    expect(objectPrice('Structure', 'Round Column').unitCost).toBe(450);
  });

  it('fall back to the category default, and to zero for unknown categories', () => {
    expect(objectPrice('Decor', 'Thing')).toEqual({ unitCost: 150, labor: 0 });
    expect(objectPrice('Cabinets', 'Base Cabinet')).toEqual({ unitCost: 0, labor: 0 });
  });
});
