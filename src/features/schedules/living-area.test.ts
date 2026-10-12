import { describe, expect, it } from 'vitest';
import { pointInPolygon } from '../../core/geometry';
import { autoSpot } from './living-area';

describe('Living Area label placement', () => {
  const house = [
    { x: 0, y: 0 },
    { x: 600, y: 0 },
    { x: 600, y: 400 },
    { x: 0, y: 400 },
  ];

  it('uses the middle of the building when no room label is near', () => {
    expect(autoSpot(house, [{ x: 50, y: 50 }])).toEqual({ x: 300, y: 200 });
  });

  it('moves clear of a room label in the middle, staying inside the building', () => {
    const p = autoSpot(house, [{ x: 300, y: 200 }]);
    expect(p).not.toEqual({ x: 300, y: 200 });
    expect(pointInPolygon(p, house)).toBe(true);
    expect(Math.hypot((p.x - 300) / 2, p.y - 200)).toBeGreaterThanOrEqual(30);
  });
});
