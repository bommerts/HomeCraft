import { describe, expect, it } from 'vitest';
import { chevron, courseUnit, gridUnit, hexagon, herringbone, newHex, newPlank, newUnit, randomCourses } from './patterns';
import { fbm, hex, newCell, S, toHex, vnoise, worley } from './tex';

describe('herringbone', () => {
  it('covers the tile with no gaps and repeats at the tile edge', () => {
    const p = newPlank();
    const q = newPlank();
    for (const [rows, ratio] of [
      [8, 4],
      [12, 3],
      [8, 2],
    ]) {
      // Off-grid samples (points exactly on a plank edge may go either way).
      for (let y = 0.81; y < S; y += 11.3) {
        for (let x = 0.37; x < S; x += 12.7) {
          herringbone(x, y, rows, ratio, p);
          expect(p.id).toBeGreaterThanOrEqual(0);
          expect(p.along).toBeGreaterThanOrEqual(0);
          expect(p.along).toBeLessThan(p.length + 1e-9);
          expect(p.across).toBeGreaterThanOrEqual(0);
          expect(p.across).toBeLessThan(p.width + 1e-9);
          // Same plank (and position in it) one tile over or down.
          herringbone(x + S, y, rows, ratio, q);
          expect(q.id).toBe(p.id);
          expect(q.along).toBeCloseTo(p.along, 6);
          herringbone(x, y + S, rows, ratio, q);
          expect(q.id).toBe(p.id);
        }
      }
    }
  });

  it('gives each plank a consistent id (planks are contiguous)', () => {
    const p = newPlank();
    const q = newPlank();
    // Points 1px apart along a plank stay on the same plank away from its ends.
    for (let y = 3; y < S; y += 31) {
      for (let x = 3; x < S; x += 29) {
        herringbone(x, y, 8, 4, p);
        if (p.along < 3 || p.along > p.length - 3 || p.across < 2 || p.across > p.width - 2) continue;
        const dir = p.flip ? { x: -Math.SQRT1_2, y: Math.SQRT1_2 } : { x: Math.SQRT1_2, y: Math.SQRT1_2 };
        herringbone(x + dir.x, y + dir.y, 8, 4, q);
        expect(q.id).toBe(p.id);
      }
    }
  });
});

describe('other layouts', () => {
  it('chevron and hexagons wrap at the tile edge', () => {
    const a = newPlank();
    const b = newPlank();
    const h1 = newHex();
    const h2 = newHex();
    for (let y = 1; y < S; y += 13) {
      for (let x = 1; x < S; x += 11) {
        chevron(x, y, 16, 2, a);
        chevron(x + S, y + S, 16, 2, b);
        expect(b.id).toBe(a.id);
        hexagon(x, y, 4, h1);
        hexagon(x + S, y, 4, h2);
        expect(h2.id).toBe(h1.id);
        expect(h1.norm).toBeLessThanOrEqual(h1.apothem + 1e-6);
      }
    }
  });

  it('running bond offsets every other row by half a unit', () => {
    const u = newUnit();
    gridUnit(10, 10, 4, 8, 0.5, u);
    expect(u.left).toBeCloseTo(10);
    gridUnit(10, 70, 4, 8, 0.5, u);
    expect(u.left).toBeCloseTo(10 + 64);
  });

  it('random courses fill the tile height and width', () => {
    const courses = randomCourses(5, 7, 0.4, 3, 0.5);
    expect(courses[0].y0).toBe(0);
    expect(courses[courses.length - 1].y1).toBe(S);
    const u = newUnit();
    for (const c of courses) {
      expect(c.cuts[0]).toBe(0);
      courseUnit(courses, 100, (c.y0 + c.y1) / 2, u);
      expect(u.left).toBeGreaterThanOrEqual(0);
      expect(u.right).toBeGreaterThan(0);
    }
  });
});

describe('noise and colours', () => {
  it('value noise and fbm are periodic over the tile', () => {
    for (const [x, y] of [
      [3, 7],
      [100.5, 250.25],
      [511, 0],
    ]) {
      expect(vnoise(x / 32, y / 32, 16, 16, 9)).toBeCloseTo(vnoise((x + S) / 32, y / 32, 16, 16, 9), 9);
      expect(fbm(x, y, 3, 5, 4, 2)).toBeCloseTo(fbm(x + S, y + S, 3, 5, 4, 2), 9);
    }
  });

  it('worley cells repeat and report a border distance', () => {
    const a = newCell();
    const b = newCell();
    worley(40, 300, 8, 8, 3, 0.8, a);
    worley(40 + S, 300 - S, 8, 8, 3, 0.8, b);
    expect(b.id).toBe(a.id);
    expect(b.edge).toBeCloseTo(a.edge, 6);
    expect(a.edge).toBeGreaterThanOrEqual(0);
  });

  it('round-trips hex colours', () => {
    expect(toHex(hex('#a1b2c3'))).toBe('#a1b2c3');
    expect(toHex(hex('#abc'))).toBe('#aabbcc');
    expect(hex('nonsense')).toEqual([0.5, 0.5, 0.5]);
  });
});
