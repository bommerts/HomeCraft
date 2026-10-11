import { describe, expect, it } from 'vitest';
import {
  DARK_PLAN_COLORS,
  DEFAULT_EDIT_PREFS,
  DEFAULT_VIEW_COLORS,
  formatColor,
  grayscale,
  handlePixels,
  isDarkColor,
  luminance,
  parseColor,
  planInk,
  resolveEditPrefs,
  resolveViewColors,
  withAlpha,
} from './view-colors';

describe('view colours (Preferences > Colors)', () => {
  it('defaults to Chief values', () => {
    expect(DEFAULT_VIEW_COLORS.planBackground).toBe('#ffffff');
    expect(DEFAULT_VIEW_COLORS.selectionLine).toBe('#0a64ff');
    expect(DEFAULT_VIEW_COLORS.selectionFillOpacity).toBeCloseTo(0.12);
    expect(DEFAULT_VIEW_COLORS.snap).toBe('#ff00ff');
    expect(DEFAULT_EDIT_PREFS.handleSize).toBe(4);
  });

  it('fills in missing or invalid stored values', () => {
    const c = resolveViewColors({ planBackground: '#1E1E1E', selectionLine: 'blue', selectionFillOpacity: 7, snap: 42 });
    expect(c.planBackground).toBe('#1e1e1e');
    expect(c.selectionLine).toBe(DEFAULT_VIEW_COLORS.selectionLine);
    expect(c.selectionFillOpacity).toBe(1);
    expect(c.snap).toBe(DEFAULT_VIEW_COLORS.snap);
    expect(resolveViewColors(null)).toEqual(DEFAULT_VIEW_COLORS);
    expect(resolveViewColors({ ...DEFAULT_VIEW_COLORS, ...DARK_PLAN_COLORS }).planBackground).toBe('#1e1e1e');
  });

  it('reads edit display preferences', () => {
    expect(resolveEditPrefs(undefined)).toEqual(DEFAULT_EDIT_PREFS);
    expect(resolveEditPrefs({ handleSize: 40, crosshairs: false, wallFill: 'solid', color: false })).toMatchObject({
      handleSize: 12,
      crosshairs: false,
      wallFill: 'solid',
      color: false,
    });
    expect(resolveEditPrefs({ handleSize: 'x', wallFill: 'weird' })).toMatchObject({ handleSize: 4, wallFill: 'none' });
  });

  it('sizes handles 2n + 1 pixels', () => {
    expect(handlePixels(4)).toBe(9);
    expect(handlePixels(1)).toBe(3);
    expect(handlePixels(0)).toBe(3);
  });
});

describe('colour helpers', () => {
  it('parses and formats CSS colours', () => {
    expect(parseColor('#fff')).toEqual({ r: 255, g: 255, b: 255, a: 1 });
    expect(parseColor('#0a64ff')).toEqual({ r: 10, g: 100, b: 255, a: 1 });
    expect(parseColor('rgba(214, 196, 160, 0.28)')).toEqual({ r: 214, g: 196, b: 160, a: 0.28 });
    expect(parseColor('rgb(1 2 3 / 50%)')).toEqual({ r: 1, g: 2, b: 3, a: 0.5 });
    expect(parseColor('transparent')?.a).toBe(0);
    expect(parseColor('hsl(0 0% 0%)')).toBeNull();
    expect(formatColor({ r: 10, g: 100, b: 255, a: 1 })).toBe('#0a64ff');
    expect(withAlpha('#0a64ff', 0.5)).toBe('rgba(10, 100, 255, 0.5)');
    expect(grayscale('#ff0000')).toBe('#4c4c4c');
  });

  it('tells dark from light backgrounds', () => {
    expect(isDarkColor('#1e1e1e')).toBe(true);
    expect(isDarkColor('#ffffff')).toBe(false);
    expect(luminance({ r: 0, g: 0, b: 0, a: 1 })).toBe(0);
  });

  it('keeps colours on a light plan background', () => {
    expect(planInk('#000000', '#ffffff')).toBe('#000000');
    expect(planInk('#0a64ff', '#ffffff')).toBe('#0a64ff');
  });

  it('draws black lines light and white paper as the background on a dark plan', () => {
    const bg = '#1e1e1e';
    expect(luminance(parseColor(planInk('#000000', bg))!)).toBeGreaterThan(0.8);
    expect(planInk('#ffffff', bg)).toBe('#1e1e1e');
    expect(planInk('rgba(255, 255, 255, 0.9)', bg)).toBe('rgba(30, 30, 30, 0.9)');
    // Saturated colours stay recognisably the same hue but readable.
    const blue = parseColor(planInk('#0a64ff', bg))!;
    expect(blue.b).toBeGreaterThan(blue.r);
    expect(luminance(blue)).toBeGreaterThan(0.15);
    expect(planInk('not a colour', bg)).toBe('not a colour');
  });
});
