import { afterEach, describe, expect, it } from 'vitest';
import { setUnitSystem } from '../../core/units';
import { angularLayout, dimLabel, formatDim, linearLayout, measureAxis, readableAngle, roundedSegments, textUp } from './dimgeom';

const style = { textSize: 6, arrow: 'tick' as const, extGap: 3, extOver: 3 };

afterEach(() => setUnitSystem('ft-in', 8));

describe('dimension text', () => {
  it('formats feet-inches architecturally', () => {
    setUnitSystem('ft-in', 8);
    expect(formatDim(150)).toBe(`12'-6"`);
    expect(formatDim(144)).toBe(`12'-0"`);
    expect(formatDim(150.5)).toBe(`12'-6 1/2"`);
    expect(formatDim(6)).toBe(`6"`);
    expect(formatDim(366)).toBe(`30'-6"`);
  });

  it('follows the unit preference', () => {
    setUnitSystem('mm');
    expect(formatDim(100)).toBe('2540 mm');
    setUnitSystem('in', 16);
    expect(formatDim(150.5)).toBe(`150 1/2"`);
  });

  it('applies overrides with <> for the measured value', () => {
    setUnitSystem('ft-in', 8);
    expect(dimLabel(150, '<> CLR')).toBe(`12'-6" CLR`);
    expect(dimLabel(150, 'VERIFY')).toBe('VERIFY');
    expect(dimLabel(150, '   ')).toBe(`12'-6"`);
  });

  it('grid-rounds strings so the parts add up to the whole', () => {
    // 10.3 + 10.3 + 10.3 = 30.9: rounding each part to 1/8" would give 30.75 + ... ; grid rounding keeps the sum.
    const segs = roundedSegments([0, 10.3, 20.6, 30.9], 1 / 8);
    expect(segs.reduce((s, v) => s + v, 0)).toBeCloseTo(30.875, 6);
    for (const v of segs) expect((v * 8) % 1).toBeCloseTo(0, 6);
    expect(roundedSegments([0, 10], 0)).toEqual([10]);
  });
});

describe('dimension layout', () => {
  it('keeps text readable from the bottom or the right', () => {
    expect(readableAngle(0)).toBeCloseTo(0);
    expect(readableAngle(Math.PI)).toBeCloseTo(0);
    expect(readableAngle(Math.PI / 2)).toBeCloseTo(-Math.PI / 2);
    expect(readableAngle(-Math.PI / 2)).toBeCloseTo(-Math.PI / 2);
    // Vertical dimensions read bottom-to-top with their text to the left of the line.
    const up = textUp(-Math.PI / 2);
    expect(up.x).toBeCloseTo(-1);
    expect(up.y).toBeCloseTo(0);
  });

  it('lays out a horizontal string with extension lines, gaps and labels above', () => {
    const pts = [
      { x: 0, y: 0 },
      { x: 120, y: 0 },
      { x: 48, y: 10 },
    ];
    const L = linearLayout(pts, measureAxis('horizontal', pts[0], pts[1]), -36, style, (v) => formatDim(v), 1 / 8);
    expect(L.texts.map((t) => t.text)).toEqual([`4'-0"`, `6'-0"`]);
    expect(L.total).toBeCloseTo(120);
    // Dimension line 36" above the first point; text sits above it.
    expect(L.feet.every((f) => Math.abs(f.y + 36) < 1e-9)).toBe(true);
    expect(L.texts.every((t) => t.at.y < -36)).toBe(true);
    // Extension lines start a gap away from the object and run past the line.
    expect(L.exts).toHaveLength(3);
    const e0 = L.exts[0];
    expect(e0[0].y).toBeCloseTo(-3);
    expect(e0[1].y).toBeCloseTo(-39);
  });

  it('measures aligned dimensions along their points', () => {
    const a = { x: 0, y: 0 };
    const b = { x: 30, y: 40 };
    const L = linearLayout([a, b], measureAxis('aligned', a, b), 12, style, (v) => formatDim(v), 0);
    expect(L.total).toBeCloseTo(50);
    expect(L.texts[0].text).toBe(`4'-2"`);
  });

  it('measures the smaller angle for angular dimensions', () => {
    const c = { x: 0, y: 0 };
    const L = angularLayout(c, { x: 100, y: 0 }, { x: 0, y: -100 }, 40, style);
    expect(L.total).toBeCloseTo(90);
    expect(L.texts[0].text).toBe('90°');
    const L2 = angularLayout(c, { x: 100, y: 0 }, { x: -100, y: -100 }, 40, style);
    expect(L2.total).toBeCloseTo(135);
  });
});
