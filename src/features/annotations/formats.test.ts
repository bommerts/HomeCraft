import { afterEach, describe, expect, it } from 'vitest';
import { setUnitSystem } from '../../core/units';
import { formatDimNumber, linearLayout, roundMarks, segmentText } from './dimgeom';
import { wrapText } from './draw';
import { findPattern, replaceInPlan } from './text-defaults';
import { emptyPlan } from '../../core/model';
import { noteNumbers, resolvedTextStyle, textStyleById } from './data';
import { DEFAULT_TEXT_STYLES, type Annotation } from './types';

afterEach(() => setUnitSystem('ft-in', 8));

describe('dimension number formats (PRIMARY / SECONDARY FORMAT)', () => {
  it('formats feet-inches with options', () => {
    setUnitSystem('ft-in', 8);
    expect(formatDimNumber(150.5)).toBe(`12'-6 1/2"`);
    expect(formatDimNumber(6)).toBe(`6"`);
    expect(formatDimNumber(6, { units: 'ft-in', leadingZeros: true })).toBe(`0'-6"`);
    expect(formatDimNumber(144, { units: 'ft-in', trailingZeros: false })).toBe(`12'`);
    expect(formatDimNumber(150.4, { units: 'ft-in', fraction: 16 })).toBe(`12'-6 3/8"`);
    expect(formatDimNumber(11, { units: 'ft-in', asInches: true, asInchesBelow: 12 })).toBe(`11"`);
    expect(formatDimNumber(150, { units: 'in' })).toBe(`150"`);
    expect(formatDimNumber(150, { units: 'ft', decimals: 2 })).toBe(`12.50'`);
  });

  it('formats metric units with decimals and indicators', () => {
    expect(formatDimNumber(100, { units: 'mm' })).toBe('2540 mm');
    expect(formatDimNumber(100, { units: 'm', decimals: 2 })).toBe('2.54 m');
    expect(formatDimNumber(100, { units: 'cm', decimals: 1, indicators: false })).toBe('254.0');
  });

  it('adds rounded value indicators and additional text', () => {
    expect(roundMarks(`6"`, 6, 6.04, true, false)).toBe(`6"+`);
    expect(roundMarks(`6"`, 6, 5.97, true, true)).toBe(`~6"-`);
    expect(roundMarks(`6"`, 6, 6, true, true)).toBe(`6"`);
    expect(segmentText(`12'-0"`, { lead: 'CLR', trail: 'TYP' })).toBe(`CLR 12'-0" TYP`);
    expect(segmentText(`12'-0"`, { lead: 'VERIFY', suppress: true })).toBe('VERIFY');
  });
});

describe('dimension label layout', () => {
  const style = { textSize: 6, arrow: 'tick' as const, extGap: 3, extOver: 3 };
  const pts = [
    { x: 0, y: 0 },
    { x: 100, y: 0 },
    { x: 103, y: 0 },
    { x: 106, y: 0 },
    { x: 200, y: 0 },
  ];

  it('lifts tight labels onto further tiers so they do not overlap', () => {
    const L = linearLayout(pts, { x: 1, y: 0 }, -30, style, (v) => `${v}"`, 0);
    const tight = L.texts.filter((t) => t.leader);
    expect(tight).toHaveLength(2);
    expect(tight[0].at.y).not.toBeCloseTo(tight[1].at.y);
  });

  it('places labels centered on, above or below the line', () => {
    const on = linearLayout([pts[0], pts[1]], { x: 1, y: 0 }, -30, style, String, 0, { textPos: 'centered' });
    expect(on.texts[0].at.y).toBeCloseTo(-30);
    expect(on.texts[0].baseline).toBe('middle');
    const below = linearLayout([pts[0], pts[1]], { x: 1, y: 0 }, -30, style, String, 0, { textPos: 'below' });
    expect(below.texts[0].at.y).toBeGreaterThan(-30);
  });

  it('adds a secondary label and moves, rotates or blanks segment labels', () => {
    const L = linearLayout([pts[0], pts[1]], { x: 1, y: 0 }, -30, style, String, 0, { label2: () => 'mm', seg: () => ({ dx: 5, dy: -10, angle: 0.5 }) });
    const prim = L.texts.find((t) => !t.secondary)!;
    expect(L.texts.some((t) => t.secondary)).toBe(true);
    expect(prim.angle).toBeCloseTo(0.5);
    expect(prim.center.x).toBeCloseTo(prim.home.x + 5);
    const blank = linearLayout([pts[0], pts[1]], { x: 1, y: 0 }, -30, style, String, 0, { seg: () => ({ blank: true }) });
    expect(blank.texts).toHaveLength(0);
  });

  it('gives running dimensions the distance from the origin at each extension', () => {
    const L = linearLayout([pts[0], pts[1], pts[4]], { x: 1, y: 0 }, -30, style, (v) => String(v), 0, { running: true });
    expect(L.texts.map((t) => t.text)).toEqual(['100', '200']);
    expect(L.origin).toBeTruthy();
  });

  it('marks centerline extensions and lets an extension set its own gap', () => {
    const L = linearLayout([{ x: 0, y: 0 }, { x: 100, y: 0 }], { x: 1, y: 0 }, -30, style, String, 0, { ext: (i) => (i === 1 ? { center: true, gap: 10 } : undefined) });
    expect(L.extCenter).toEqual([false, true]);
    expect(L.exts[1][0].y).toBeCloseTo(-10);
  });
});

describe('text', () => {
  it('wraps rich text inside its box', () => {
    const lines = wrapText('NOTE: VERIFY ALL DIMENSIONS IN THE FIELD', 6, 60);
    expect(lines.length).toBeGreaterThan(1);
    expect(lines.every((l) => l.length * 6 * 0.6 <= 60)).toBe(true);
    expect(wrapText('A\nB', 6, undefined)).toEqual(['A', 'B']);
  });

  it('takes formatting from its text style unless it has its own', () => {
    const s = { ...emptyPlan().settings, textStyles: [...DEFAULT_TEXT_STYLES, { id: 'red', name: 'Red', size: 8, bold: true, color: '#ff0000' }] };
    expect(textStyleById(s, 'red').size).toBe(8);
    const st = resolvedTextStyle(s, { style: 'red', size: 8, italic: true });
    expect(st).toMatchObject({ size: 8, bold: true, italic: true, color: '#ff0000' });
    expect(resolvedTextStyle(s, { style: 'red', size: 8, bold: false }).bold).toBe(false);
  });

  it('numbers notes in placing order, keeping fixed numbers', () => {
    const list = [
      { kind: 'note', id: 'a', levelId: 'L', at: { x: 0, y: 0 }, tip: { x: 0, y: 0 }, text: 'x', size: 6 },
      { kind: 'note', id: 'b', levelId: 'L', at: { x: 0, y: 0 }, tip: { x: 0, y: 0 }, text: 'y', size: 6, num: 1 },
      { kind: 'note', id: 'c', levelId: 'L', at: { x: 0, y: 0 }, tip: { x: 0, y: 0 }, text: 'z', size: 6 },
    ] as Annotation[];
    const n = noteNumbers(list);
    expect([n.get('a'), n.get('b'), n.get('c')]).toEqual([2, 1, 3]);
  });

  it('finds and replaces text in annotations and dimension labels', () => {
    const d = emptyPlan();
    d.annotations = [
      { kind: 'text', id: 't', levelId: 'L1', at: { x: 0, y: 0 }, text: 'Verify the verify', size: 6 },
      { kind: 'callout', id: 'c', levelId: 'L1', at: { x: 0, y: 0 }, tip: { x: 0, y: 0 }, text: 'A', lower: 'verify', size: 6, shape: 'circle' },
    ];
    d.dimensions = [{ id: 'd', levelId: 'L1', kind: 'horizontal', a: { x: 0, y: 0 }, b: { x: 10, y: 0 }, offset: 0, textOverride: '<> VERIFY' }];
    const n = replaceInPlan(d, findPattern('verify', false, true)!, 'CHECK', 'L1');
    expect(n).toBe(4);
    expect((d.annotations[0] as { text: string }).text).toBe('CHECK the CHECK');
    expect((d.annotations[1] as { lower?: string }).lower).toBe('CHECK');
    expect(d.dimensions[0].textOverride).toBe('<> CHECK');
    expect(replaceInPlan(d, findPattern('check', true, false)!, 'x', 'L1')).toBe(0);
  });
});
