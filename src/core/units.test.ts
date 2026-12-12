import { afterEach, describe, expect, it } from 'vitest';
import { formatAngle, formatArea, formatLength, parseAngle, parseLength, setUnitSystem } from './units';

afterEach(() => setUnitSystem('ft-in', 8));

describe('formatLength', () => {
  it('formats feet and inches with fractions', () => {
    setUnitSystem('ft-in', 8);
    expect(formatLength(150.5)).toBe(`12' 6 1/2"`);
    expect(formatLength(144)).toBe(`12' 0"`);
    expect(formatLength(6)).toBe('6"');
    expect(formatLength(0.5)).toBe('1/2"');
    expect(formatLength(-18)).toBe(`-1' 6"`);
  });
  it(`keeps the zero inch between feet and a fraction (Chief: 46'-0 5/8")`, () => {
    setUnitSystem('ft-in', 8);
    expect(formatLength(552.625)).toBe(`46' 0 5/8"`);
    expect(formatLength(1788.75)).toBe(`149' 0 3/4"`);
    expect(formatLength(144.5)).toBe(`12' 0 1/2"`);
    expect(formatLength(-144.5)).toBe(`-12' 0 1/2"`);
    // Inches-only and under a foot keep the bare fraction.
    expect(formatLength(0.625)).toBe('5/8"');
    setUnitSystem('in', 8);
    expect(formatLength(144.5)).toBe('144 1/2"');
    // What is shown can be typed back.
    setUnitSystem('ft-in', 8);
    for (const x of [552.625, 144.5, 12.125, 0.5]) expect(parseLength(formatLength(x))).toBe(x);
    expect(parseLength(`12'-0 1/2"`)).toBe(144.5);
  });
  it('respects fraction precision', () => {
    setUnitSystem('ft-in', 16);
    expect(formatLength(10 + 1 / 16)).toBe('10 1/16"');
    setUnitSystem('ft-in', 2);
    expect(formatLength(10.3)).toBe('10 1/2"');
  });
  it('formats inches only', () => {
    setUnitSystem('in', 8);
    expect(formatLength(150.5)).toBe('150 1/2"');
  });
  it('formats metric', () => {
    setUnitSystem('mm');
    expect(formatLength(100)).toBe('2540 mm');
    setUnitSystem('cm');
    expect(formatLength(100)).toBe('254 cm');
    expect(formatLength(1)).toBe('2.5 cm');
    setUnitSystem('m');
    expect(formatLength(100)).toBe('2.54 m');
  });
});

describe('formatArea / formatAngle', () => {
  it('uses square feet or square metres', () => {
    expect(formatArea(144 * 120)).toBe('120 sq ft');
    setUnitSystem('m');
    expect(formatArea(144 * 120)).toBe('11.1 m²');
  });
  it('formats degrees', () => {
    expect(formatAngle(45)).toBe('45°');
    expect(formatAngle(12.3456)).toBe('12.35°');
    expect(parseAngle('30°')).toBe(30);
    expect(parseAngle('x')).toBeNull();
  });
});

describe('parseLength', () => {
  it('keeps multi-digit numerators together in fractions and mixed lengths', () => {
    expect(parseLength('11/16"')).toBe(11 / 16);
    expect(parseLength('-13/16')).toBe(-13 / 16);
    expect(parseLength("12' 15/16")).toBe(144 + 15 / 16);
    expect(parseLength('6 11/16')).toBe(6 + 11 / 16);
    for (const steps of [16, 32]) {
      setUnitSystem('ft-in', steps);
      for (let n = 1; n < steps; n++) expect(parseLength(formatLength(n / steps))).toBe(n / steps);
    }
  });
  it('parses imperial input', () => {
    expect(parseLength("12'6")).toBe(150);
    expect(parseLength(`12' 6 1/2"`)).toBe(150.5);
    expect(parseLength("12'-6")).toBe(150);
    expect(parseLength("12.5'")).toBe(150);
    expect(parseLength('150')).toBe(150);
    expect(parseLength('150"')).toBe(150);
    expect(parseLength('6 1/2')).toBe(6.5);
    expect(parseLength('1/2')).toBe(0.5);
    expect(parseLength('-6')).toBe(-6);
    expect(parseLength('10 ft')).toBe(120);
  });
  it('parses metric suffixes in any system', () => {
    expect(parseLength('3200mm')).toBeCloseTo(3200 / 25.4);
    expect(parseLength('320 cm')).toBeCloseTo(320 / 2.54);
    expect(parseLength('3.2m')).toBeCloseTo(3.2 / 0.0254);
  });
  it('reads bare numbers in the current unit', () => {
    setUnitSystem('mm');
    expect(parseLength('254')).toBeCloseTo(10);
    expect(parseLength("12'6")).toBe(150);
    setUnitSystem('cm');
    expect(parseLength('2.54')).toBeCloseTo(1);
    setUnitSystem('m');
    expect(parseLength('1')).toBeCloseTo(39.3701, 3);
    expect(parseLength('6"')).toBe(6);
  });
  it('rejects junk', () => {
    expect(parseLength('')).toBeNull();
    expect(parseLength('abc')).toBeNull();
    expect(parseLength("'")).toBeNull();
    expect(parseLength('1/0')).toBeNull();
  });
});
