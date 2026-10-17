import { describe, expect, it } from 'vitest';
import { categoryRank, ESTIMATE_CATEGORIES, estimateCategory, isEstimateCategory } from './categories';

describe('Chief’s Materials List categories', () => {
  it('keep Chief’s own categories as they are', () => {
    for (const c of ESTIMATE_CATEGORIES) expect(estimateCategory(c)).toEqual({ category: c });
    expect(estimateCategory('interior trim')).toEqual({ category: 'Interior Trim' });
    expect(isEstimateCategory('wallboard')).toBe(true);
    expect(isEstimateCategory('Drywall')).toBe(false);
  });

  it('map other estimators’ categories and keep theirs as the subcategory', () => {
    expect(estimateCategory('Drywall')).toEqual({ category: 'Wallboard', subcategory: 'Drywall' });
    expect(estimateCategory('Ceilings')).toEqual({ category: 'Wallboard', subcategory: 'Ceilings' });
    expect(estimateCategory('Paint')).toEqual({ category: 'Interior Trim', subcategory: 'Paint' });
    expect(estimateCategory('Paint', { code: 'paint/exterior/paint-white' })).toEqual({ category: 'Siding', subcategory: 'Paint' });
    expect(estimateCategory('Concrete')).toEqual({ category: 'Foundation', subcategory: 'Concrete' });
    expect(estimateCategory('Appliances')).toEqual({ category: 'Appliance', subcategory: 'Appliances' });
    expect(estimateCategory('Plumbing Fixtures').category).toBe('Fixtures');
    expect(estimateCategory('Stairs').category).toBe('Framing');
    expect(estimateCategory('Decks').category).toBe('Decks-Walks');
    expect(estimateCategory('Trim').category).toBe('Interior Trim');
    expect(estimateCategory('Something New')).toEqual({ category: 'General', subcategory: 'Something New' });
  });

  it('put all site work under Landscaping', () => {
    expect(estimateCategory('Concrete', { source: 'site' })).toEqual({ category: 'Landscaping', subcategory: 'Concrete' });
    expect(estimateCategory('Landscaping', { source: 'site' })).toEqual({ category: 'Landscaping' });
    expect(estimateCategory('Plants', { source: 'plants' }).category).toBe('Landscaping');
  });

  it('follow Chief’s automatic framing categories', () => {
    expect(estimateCategory('Framing', { item: "2x12 floor joist, 18'" })).toEqual({ category: 'Subfloor', subcategory: 'Framing' });
    expect(estimateCategory('Framing', { item: "2x6 ceiling joist, 12'" }).category).toBe('Subfloor');
    expect(estimateCategory('Framing', { item: "2x8 rafter, 14'" }).category).toBe('Roofing');
    expect(estimateCategory('Framing', { item: 'Common truss 24\'', code: 'truss-common-24' }).category).toBe('Roofing');
    expect(estimateCategory('Framing', { item: '2x6 stud, 92 5/8" precut' })).toEqual({ category: 'Framing' });
  });

  it('sort in Chief’s order with General last', () => {
    expect(categoryRank('Subfloor')).toBe(0);
    expect(categoryRank('Framing')).toBeLessThan(categoryRank('Roofing'));
    expect(categoryRank('Landscaping')).toBeLessThan(categoryRank('Unknown'));
    expect(categoryRank('Unknown')).toBeLessThan(categoryRank('General'));
  });
});
