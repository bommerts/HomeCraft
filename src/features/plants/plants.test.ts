import { describe, expect, it } from 'vitest';
import { clampAge, growthFraction, plantSize } from './growth';
import { generatePlant, hashString } from './model3d';
import { bloomTimes, fallMaterial, flowerColors, leafColor, SPECIES, speciesById, speciesOfCatalog, traitsOf } from './species';

describe('plant growth', () => {
  it('grows from planting size to mature size, fast at first', () => {
    expect(growthFraction(0, 20)).toBe(0);
    expect(growthFraction(20, 20)).toBeCloseTo(1, 12);
    expect(growthFraction(35, 20)).toBe(1);
    // Concave: more than half the growth in the first half of the years.
    expect(growthFraction(10, 20)).toBeGreaterThan(0.6);
    let prev = -1;
    for (let a = 0; a <= 20; a += 0.5) {
      const f = growthFraction(a, 12);
      expect(f).toBeGreaterThanOrEqual(prev);
      expect(f).toBeLessThanOrEqual(1);
      prev = f;
    }
  });

  it('sizes a species at an age', () => {
    const oak = speciesById('red-oak')!;
    expect(plantSize(oak, 0)).toEqual({ height: oak.start.height, spread: oak.start.spread });
    expect(plantSize(oak, oak.years).height).toBeCloseTo(oak.height, 6);
    const s10 = plantSize(oak, 10);
    expect(s10.height).toBeGreaterThan(oak.start.height);
    expect(s10.height).toBeLessThan(oak.height);
    expect(clampAge(25)).toBe(20);
    expect(clampAge(-2)).toBe(0);
    expect(clampAge(3.6)).toBe(4);
  });
});

describe('plant library', () => {
  it('has the requested categories with sane data', () => {
    const cats = new Set(SPECIES.map((s) => s.category));
    for (const c of ['Plants/Trees/Deciduous', 'Plants/Trees/Evergreen', 'Plants/Trees/Palms', 'Plants/Shrubs', 'Plants/Perennials & Grasses', 'Plants/Groundcover']) expect(cats.has(c)).toBe(true);
    for (const s of SPECIES) {
      expect(s.start.height).toBeLessThanOrEqual(s.height);
      expect(s.start.spread).toBeLessThanOrEqual(s.spread);
      expect(s.zones[0]).toBeLessThanOrEqual(s.zones[1]);
      expect(speciesOfCatalog(`plant-${s.id}`)).toBe(s);
    }
    expect(new Set(SPECIES.map((s) => s.id)).size).toBe(SPECIES.length);
  });

  it('builds every form fitted to its box with a modest triangle count', () => {
    for (const s of SPECIES) {
      const size = plantSize(s, 8);
      const g = generatePlant(s, size.spread, size.spread * 0.9, size.height, hashString(`obj-${s.id}`));
      expect(g.foliage).not.toBeNull();
      expect(g.triangles).toBeLessThan(9000);
      let maxY = -Infinity;
      let ex = 0;
      for (const part of [g.trunk, g.foliage, g.flowers]) {
        if (!part) continue;
        for (let i = 0; i < part.position.length; i += 3) {
          maxY = Math.max(maxY, part.position[i + 1]);
          ex = Math.max(ex, Math.abs(part.position[i]));
          expect(Number.isFinite(part.normal[i])).toBe(true);
        }
      }
      expect(maxY).toBeCloseTo(size.height, 3);
      // Centred on the trunk: the widest point reaches half the spread.
      expect(ex).toBeCloseTo(size.spread / 2, 3);
    }
  });

  it('centres tree crowns over their trunks', () => {
    for (const id of ['red-oak', 'sugar-maple', 'white-oak', 'kousa-dogwood']) {
      const sp = speciesById(id)!;
      for (let seed = 1; seed <= 6; seed++) {
        const g = generatePlant(sp, 400, 400, 500, seed);
        let x0 = Infinity;
        let x1 = -Infinity;
        let z0 = Infinity;
        let z1 = -Infinity;
        const f = g.foliage!.position;
        for (let i = 0; i < f.length; i += 3) {
          x0 = Math.min(x0, f[i]);
          x1 = Math.max(x1, f[i]);
          z0 = Math.min(z0, f[i + 2]);
          z1 = Math.max(z1, f[i + 2]);
        }
        expect(Math.abs((x0 + x1) / 2)).toBeLessThan(400 * 0.02);
        expect(Math.abs((z0 + z1) / 2)).toBeLessThan(400 * 0.02);
        // The trunk still stands on the origin.
        const t = g.trunk!.position;
        let low = { y: Infinity, x: 0, z: 0 };
        for (let i = 0; i < t.length; i += 3) if (t[i + 1] < low.y) low = { y: t[i + 1], x: t[i], z: t[i + 2] };
        expect(Math.hypot(low.x, low.z)).toBeLessThan(20);
      }
    }
  });

  it('drops the leaves of deciduous plants in winter, not of evergreens', () => {
    const oak = speciesById('red-oak')!;
    const bare = generatePlant(oak, 400, 400, 500, 3, { bare: true });
    expect(bare.foliage).toBeNull();
    expect(bare.trunk!.position.length).toBeGreaterThan(0);
    const spruce = generatePlant(speciesById('blue-spruce')!, 200, 200, 400, 3, { bare: true });
    expect(spruce.foliage).not.toBeNull();
    const dogwood = generatePlant(speciesById('dogwood')!, 300, 300, 300, 3, { noFlowers: true });
    expect(dogwood.flowers).toBeNull();
  });

  it('derives Plant Chooser attributes', () => {
    expect(bloomTimes(speciesById('knock-out-rose')!)).toEqual(['Spring', 'Summer', 'Fall']);
    expect(bloomTimes(speciesById('azalea')!)).toEqual(['Spring', 'Fall']);
    expect(flowerColors(speciesById('crape-myrtle')!)).toContain('Red');
    expect(leafColor(speciesById('japanese-maple')!)).toBe('Red/purple');
    expect(traitsOf(speciesById('lavender')!)).toContain('drought tolerant');
    expect(fallMaterial(speciesById('sugar-maple')!)).toBe('foliage-orange');
    expect(fallMaterial(speciesById('red-maple')!)).toBe('foliage-scarlet');
    expect(SPECIES.length).toBeGreaterThanOrEqual(80);
  });

  it('varies trees by seed but is repeatable', () => {
    const oak = speciesById('red-oak')!;
    const a = generatePlant(oak, 400, 400, 500, 1);
    const b = generatePlant(oak, 400, 400, 500, 1);
    const c = generatePlant(oak, 400, 400, 500, 2);
    expect(Array.from(a.foliage!.position.slice(0, 30))).toEqual(Array.from(b.foliage!.position.slice(0, 30)));
    expect(Array.from(a.foliage!.position.slice(0, 30))).not.toEqual(Array.from(c.foliage!.position.slice(0, 30)));
  });
});
