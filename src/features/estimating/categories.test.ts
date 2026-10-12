import { describe, expect, it } from 'vitest';
import { categoryRank, CHIEF_CATEGORIES, chiefCategory, isChiefCategory } from './categories';

describe('Chief’s Materials List categories', () => {
  it('keep Chief’s own categories as they are', () => {
    for (const c of CHIEF_CATEGORIES) expect(chiefCategory(c)).toEqual({ category: c });
    expect(chiefCategory('interior trim')).toEqual({ category: 'Interior Trim' });
    expect(isChiefCategory('wallboard')).toBe(true);
    expect(isChiefCategory('Drywall')).toBe(false);
  });

  it('map other estimators’ categories and keep theirs as the subcategory', () => {
    expect(chiefCategory('Drywall')).toEqual({ category: 'Wallboard', subcategory: 'Drywall' });
    expect(chiefCategory('Ceilings')).toEqual({ category: 'Wallboard', subcategory: 'Ceilings' });
    expect(chiefCategory('Paint')).toEqual({ category: 'Interior Trim', subcategory: 'Paint' });
    expect(chiefCategory('Paint', { code: 'paint/exterior/paint-white' })).toEqual({ category: 'Siding', subcategory: 'Paint' });
    expect(chiefCategory('Concrete')).toEqual({ category: 'Foundation', subcategory: 'Concrete' });
    expect(chiefCategory('Appliances')).toEqual({ category: 'Appliance', subcategory: 'Appliances' });
    expect(chiefCategory('Plumbing Fixtures').category).toBe('Fixtures');
    expect(chiefCategory('Stairs').category).toBe('Framing');
    expect(chiefCategory('Decks').category).toBe('Decks-Walks');
    expect(chiefCategory('Trim').category).toBe('Interior Trim');
    expect(chiefCategory('Something New')).toEqual({ category: 'General', subcategory: 'Something New' });
  });

  it('put all site work under Landscaping', () => {
    expect(chiefCategory('Concrete', { source: 'site' })).toEqual({ category: 'Landscaping', subcategory: 'Concrete' });
    expect(chiefCategory('Landscaping', { source: 'site' })).toEqual({ category: 'Landscaping' });
    expect(chiefCategory('Plants', { source: 'plants' }).category).toBe('Landscaping');
  });

  it('follow Chief’s automatic framing categories', () => {
    expect(chiefCategory('Framing', { item: "2x12 floor joist, 18'" })).toEqual({ category: 'Subfloor', subcategory: 'Framing' });
    expect(chiefCategory('Framing', { item: "2x6 ceiling joist, 12'" }).category).toBe('Subfloor');
    expect(chiefCategory('Framing', { item: "2x8 rafter, 14'" }).category).toBe('Roofing');
    expect(chiefCategory('Framing', { item: 'Common truss 24\'', code: 'truss-common-24' }).category).toBe('Roofing');
    expect(chiefCategory('Framing', { item: '2x6 stud, 92 5/8" precut' })).toEqual({ category: 'Framing' });
  });

  it('sort in Chief’s order with General last', () => {
    expect(categoryRank('Subfloor')).toBe(0);
    expect(categoryRank('Framing')).toBeLessThan(categoryRank('Roofing'));
    expect(categoryRank('Landscaping')).toBeLessThan(categoryRank('Unknown'));
    expect(categoryRank('Unknown')).toBeLessThan(categoryRank('General'));
  });
});
