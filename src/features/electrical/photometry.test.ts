import { describe, expect, it } from 'vitest';
import { kelvinToHex, kelvinToRgb, lightColor, lumensToCandela, poolSizes, SCENE_UNITS_PER_LUX, sceneIntensity, topN } from './photometry';

describe('Kelvin to RGB', () => {
  it('matches the black-body table at reference temperatures', () => {
    const near = (a: number[], b: number[], tol = 3): void => a.forEach((v, i) => expect(Math.abs(v - b[i])).toBeLessThanOrEqual(tol));
    near(kelvinToRgb(1000), [255, 68, 0]);
    near(kelvinToRgb(2700), [255, 167, 87]);
    near(kelvinToRgb(4000), [255, 206, 166]);
    near(kelvinToRgb(6600), [255, 255, 255], 2);
    near(kelvinToRgb(10000), [202, 218, 255]);
  });

  it('gets bluer and less red as the temperature rises', () => {
    let prev = kelvinToRgb(1500);
    for (let k = 2000; k <= 12000; k += 500) {
      const c = kelvinToRgb(k);
      expect(c[2]).toBeGreaterThanOrEqual(prev[2]);
      expect(c[0]).toBeLessThanOrEqual(prev[0]);
      prev = c;
    }
  });

  it('clamps out-of-range input and formats hex', () => {
    expect(kelvinToRgb(100)).toEqual(kelvinToRgb(1000));
    expect(kelvinToHex(6600)).toMatch(/^#f[c-f]f[c-f]f[c-f]$/);
  });

  it('gives warm light a warm, unit-luminance linear colour', () => {
    const [r, g, b] = lightColor(2700);
    expect(r).toBeGreaterThan(g);
    expect(g).toBeGreaterThan(b);
    expect(0.2126 * r + 0.7152 * g + 0.0722 * b).toBeCloseTo(1, 6);
  });
});

describe('photometry', () => {
  it('spreads lumens over the sphere or the spot cone', () => {
    expect(lumensToCandela(4 * Math.PI * 100, 'point')).toBeCloseTo(100, 6);
    // A 60 degree half-angle cone is pi steradians.
    expect(lumensToCandela(Math.PI * 100, 'spot', 60)).toBeCloseTo(100, 6);
    expect(lumensToCandela(800, 'spot', 30)).toBeGreaterThan(lumensToCandela(800, 'point'));
  });

  it('keeps illuminance right in a scene modelled in inches', () => {
    // 100 cd at 1 m (39.37") gives 100 lux; at 2 m a quarter of that.
    const at = (meters: number): number => sceneIntensity(100) / (meters * 39.37) ** 2;
    expect(at(2) / at(1)).toBeCloseTo(0.25, 9);
    expect(at(1)).toBeCloseTo(100 * SCENE_UNITS_PER_LUX, 6);
  });

  it('splits the light budget between point and spot lights', () => {
    expect(poolSizes(3, 2, 12)).toEqual({ point: 3, spot: 2 });
    const s = poolSizes(20, 20, 12);
    expect(s.point + s.spot).toBe(12);
    expect(s.point).toBe(6);
    expect(poolSizes(2, 30, 12)).toEqual({ point: 2, spot: 10 });
    expect(poolSizes(30, 1, 12)).toEqual({ point: 11, spot: 1 });
    expect(poolSizes(5, 5, 0)).toEqual({ point: 0, spot: 0 });
  });

  it('picks the highest-scoring items', () => {
    expect(topN([1, 5, 3, 0, 4], 2, (x) => x)).toEqual([5, 4]);
    expect(topN([1, 2], 5, (x) => x)).toEqual([2, 1]);
    expect(topN([1, 2], 0, (x) => x)).toEqual([]);
  });
});
