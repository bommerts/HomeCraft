import { describe, expect, it } from 'vitest';
import type { LayerSet } from '../../core/model';
import { buildTable, type ScheduleTable } from '../schedules/table';
import { BLACK } from './color';
import { composeSchedule, composeSheet, dimRatio, inchText, layoutTable, printStyle, scheduleMetrics, wrapRows, type ComposeContext } from './compose';
import { cloudSegs, composeCallout, composeDim, composeLine } from './compose-cad';
import type { El, PathEl, TextEl } from './elements';
import { hiddenLines, mergeSegments } from './hlr';
import { addPrintLayerSets, existingSet, FLOOR_PLAN_SET, PRINT_LAYER_SETS } from './layersets';
import { autoNumberSheets, defaultLayoutDefaults, emptyTitleBlock, parsePageRange, type DimItem, type Sheet, type SheetItem } from './model';
import { flowSchedules } from './schedule-flow';

function flat(els: El[]): El[] {
  return els.flatMap((e) => (e.t === 'group' ? flat(e.children) : [e]));
}

function bigTable(n: number, totals = false): ScheduleTable {
  const rows = Array.from({ length: n }, (_, i) => ({ mark: `D${i + 1}`, size: '3068', note: 'Interior door', area: 100 }));
  return buildTable(
    'Door Schedule',
    [
      { key: 'mark', label: 'Mark' },
      { key: 'size', label: 'Size' },
      { key: 'note', label: 'Description' },
      { key: 'area', label: 'Area', format: 'number', total: totals },
    ],
    rows,
  );
}

describe('layer sets for printing', () => {
  it('adds the printing sets once, with roofs off the floor plan', () => {
    const sets: LayerSet[] = [{ id: 'working', name: 'Working Plan', overrides: {} }];
    expect(addPrintLayerSets(sets)).toBe(true);
    expect(addPrintLayerSets(sets)).toBe(false);
    expect(sets.map((s) => s.id)).toEqual(['working', ...PRINT_LAYER_SETS.map((s) => s.id)]);
    const fp = sets.find((s) => s.id === FLOOR_PLAN_SET)!;
    expect(fp.overrides.roof).toBe(false);
    expect(fp.overrides['roof-trim']).toBe(false);
    const roof = sets.find((s) => s.id === 'roof-plan')!;
    expect(roof.overrides.roof).toBe(true);
  });

  it('falls back to the active set for a missing one', () => {
    const sets = [
      { id: 'working', name: 'W', overrides: {} },
      { id: 'floor-plan', name: 'F', overrides: {} },
    ];
    expect(existingSet(sets, 'working', 'floor-plan')).toBe('floor-plan');
    expect(existingSet(sets, 'working', 'gone')).toBe('working');
    expect(existingSet(sets, 'gone', undefined)).toBe('working');
  });
});

describe('page numbering', () => {
  const sheet = (id: string, number: string, custom = false): Sheet => ({ id, number, name: id, paper: 'arch-d', orientation: 'landscape', items: [], ...(custom ? { customNumber: true } : {}) });

  it('numbers pages by position, keeping typed numbers and letter prefixes', () => {
    const s = [sheet('a', 'A-1'), sheet('b', 'A-3'), sheet('c', 'A-2'), sheet('d', 'E1', true), sheet('e', 'S-9')];
    autoNumberSheets(s);
    expect(s.map((x) => x.number)).toEqual(['A-1', 'A-2', 'A-3', 'E1', 'S-5']);
  });

  it('parses page ranges', () => {
    expect(parsePageRange('1-3, 5', 6)).toEqual([0, 1, 2, 4]);
    expect(parsePageRange('5, 2', 6)).toEqual([4, 1]);
    expect(parsePageRange('3-1', 6)).toEqual([0, 1, 2]);
    expect(parsePageRange('9', 6)).toBeNull();
    expect(parsePageRange('abc', 6)).toBeNull();
  });
});

describe('wrapped schedules', () => {
  it('splits rows into tables no taller than the wrap height, repeating the heading row', () => {
    const t = bigTable(60);
    const plain = composeSchedule(t, { w: 4, fontSize: 9, showTitle: true });
    expect(plain.tables).toBe(1);
    const wrapped = composeSchedule(t, { w: 4, fontSize: 9, showTitle: true, wrap: plain.height / 3 });
    expect(wrapped.tables).toBeGreaterThanOrEqual(3);
    expect(wrapped.height).toBeLessThanOrEqual(plain.height / 3 + 1e-9);
    // Each table repeats the MARK heading.
    const heads = flat(wrapped.elements).filter((e): e is TextEl => e.t === 'text' && e.text === 'MARK');
    expect(heads).toHaveLength(wrapped.tables);
    // The title shows once.
    expect(flat(wrapped.elements).filter((e) => e.t === 'text' && (e as TextEl).text === 'DOOR SCHEDULE')).toHaveLength(1);
  });

  it('keeps the totals row under the last table', () => {
    const m = { rowH: 1, titleH: 1, headH: 1 };
    expect(wrapRows(6, m, 5, false)).toEqual([
      [0, 3],
      [3, 6],
    ]);
    expect(wrapRows(6, m, 5, true)).toEqual([
      [0, 3],
      [3, 5],
      [5, 6],
    ]);
  });

  it('shows a continued title and only the rows asked for', () => {
    const t = bigTable(10);
    const r = composeSchedule(t, { w: 4, fontSize: 9, showTitle: true, rowFrom: 4, rowTo: 6 });
    const texts = flat(r.elements).filter((e): e is TextEl => e.t === 'text').map((e) => e.text);
    expect(texts).toContain('DOOR SCHEDULE (CONTINUED)');
    expect(texts).toContain('D5');
    expect(texts).toContain('D6');
    expect(texts).not.toContain('D7');
    expect(texts).not.toContain('D4');
  });
});

describe('flowing schedules onto pages', () => {
  const area = { x: 1, y: 1, w: 30, h: 20 };

  it('stacks short tables in a column and starts a new column when one does not fit', () => {
    const t = bigTable(5);
    const h = composeSchedule(t, { w: 4, fontSize: 9, showTitle: true }).height;
    const n = Math.floor(20 / (h + 0.45)) + 1;
    const pieces = flowSchedules(
      Array.from({ length: n }, (_, i) => ({ key: `s${i}`, table: t, fontSize: 9 })),
      area,
    );
    expect(pieces).toHaveLength(n);
    expect(new Set(pieces.slice(0, n - 1).map((p) => p.x)).size).toBe(1);
    expect(pieces[n - 1].x).toBeGreaterThan(pieces[0].x);
    expect(pieces[n - 1].y).toBe(area.y);
  });

  it('wraps a schedule taller than the page and never leaves the drawable area', () => {
    const t = bigTable(400, true);
    const pieces = flowSchedules([{ key: 'big', table: t, fontSize: 9 }], area);
    expect(pieces.length).toBeGreaterThanOrEqual(1);
    for (const p of pieces) {
      expect(p.y + p.height).toBeLessThanOrEqual(area.y + area.h + 1e-6);
      expect(p.x + p.width).toBeLessThanOrEqual(area.x + area.w + 1e-6);
      expect(p.wrap).toBe(area.h);
    }
    // Rows are covered exactly once, in order.
    let next = 0;
    for (const p of pieces) {
      expect(p.rowFrom ?? 0).toBe(next);
      next = p.rowTo ?? 400;
    }
    expect(next).toBe(400);
    // Continued pieces go to later pages.
    expect(pieces.map((p) => p.page)).toEqual(pieces.map((_, i) => i));
  });

  it('measures natural widths for flowing', () => {
    const m = scheduleMetrics(bigTable(3), 10, 9);
    expect(m.naturalWidth).toBeGreaterThan(1);
    expect(m.tableW).toBeCloseTo(10);
  });
});

describe('layout CAD objects', () => {
  it('draws arrowheads at the asked ends', () => {
    const r = composeLine({ id: 'l', kind: 'line', x: 0, y: 0, w: 2, h: 0, weight: 0.35, color: '#000', arrowEnd: true });
    const filled = r.elements.filter((e): e is PathEl => e.t === 'path' && !!e.fill);
    expect(filled).toHaveLength(1);
    const tip = filled[0].segs[0] as { x: number; y: number };
    expect(tip.x).toBeCloseTo(2);
  });

  it('dimensions in paper inches on the page and at the scale over a view', () => {
    const d: DimItem = { id: 'd', kind: 'dim', x: 1, y: 1, w: 3, h: 0, offset: 0.375, fontSize: 9 };
    const onPage = composeDim(d, 1, inchText);
    expect(flat(onPage.elements).find((e): e is TextEl => e.t === 'text')?.text).toBe('3"');
    const view: SheetItem = { id: 'v', kind: 'plan', levelId: 'L', scale: '1/4', cx: 0, cy: 0, x: 0, y: 0, w: 10, h: 10, title: '', showTitle: false };
    const ratio = dimRatio({ ...d, measure: 'auto' }, [view]);
    expect(ratio).toBeCloseTo(1 / 48);
    const scaled = composeDim(d, ratio, (v) => `${Math.round(v / 12)}'`);
    expect(flat(scaled.elements).find((e): e is TextEl => e.t === 'text')?.text).toBe("12'");
    // The dimension line sits above a left-to-right dimension.
    expect(onPage.extent.y).toBeLessThan(0);
    expect(dimRatio({ ...d, measure: 'page' }, [view])).toBe(1);
    expect(dimRatio({ ...d, measure: '1/8' }, [])).toBeCloseTo(1 / 96);
  });

  it('formats paper inches with sixteenths', () => {
    expect(inchText(10.1875)).toBe('10 3/16"');
    expect(inchText(0.5)).toBe('1/2"');
    expect(inchText(4)).toBe('4"');
  });

  it('scallops a revision cloud outward around its frame', () => {
    const segs = cloudSegs({ x: 0, y: 0, w: 4, h: 2 }, 0.5);
    const curves = segs.filter((s) => s.k === 'C') as { y1: number; x: number; y: number }[];
    expect(curves.length).toBe(8 + 4 + 8 + 4);
    // The first edge runs along the top: its bumps go up (y < 0).
    expect(curves[0].y1).toBeLessThan(0);
  });

  it('writes both lines of a split callout', () => {
    const r = composeCallout({ id: 'c', kind: 'callout', shape: 'split', x: 0, y: 0, w: 0.6, h: 0.6, text: '3', sub: 'A-4', fontSize: 10, weight: 0.35 });
    const texts = flat(r.elements).filter((e): e is TextEl => e.t === 'text').map((e) => e.text);
    expect(texts).toEqual(['3', 'A-4']);
  });
});

describe('page template and layout tables', () => {
  const ctx = (master: SheetItem[]): ComposeContext => ({
    planPrims: () => [],
    levelName: () => 'Floor 1',
    schedule: () => null,
    image: () => undefined,
    titleBlock: emptyTitleBlock(),
    defaults: defaultLayoutDefaults(),
    today: 'today',
    master,
    pages: [
      { id: 'a', number: 'A-1', name: 'Floor Plan' },
      { id: 'b', number: 'A-2', name: 'Elevations', inTable: false },
    ],
    revisions: [
      { id: 'r1', number: '1', date: 'd', description: 'Kitchen moved', by: 'JF', sheetId: 'a' },
      { id: 'r2', number: '2', date: 'd', description: 'Other page', by: 'JF', sheetId: 'b' },
    ],
  });

  it('draws page 0 under every page that shows it, not selectable there', () => {
    const logo: SheetItem = { id: 'm1', kind: 'rect', x: 1, y: 1, w: 1, h: 1, weight: 0.35, color: '#000' };
    const sheet: Sheet = { id: 'a', number: 'A-1', name: 'X', paper: 'arch-d', orientation: 'landscape', items: [] };
    const c = composeSheet(ctx([logo]), sheet, 1, 1);
    const g = c.groups.find((x) => x.id === 'm:m1');
    expect(g).toBeTruthy();
    expect(g!.item).toBeUndefined();
    const off = composeSheet(ctx([logo]), { ...sheet, noMaster: true }, 1, 1);
    expect(off.groups.some((x) => x.id === 'm:m1')).toBe(false);
  });

  it('lists the included pages and this page’s revisions', () => {
    const c = ctx([]);
    const pages = layoutTable(c, { id: 't', kind: 'table', table: 'pages', x: 0, y: 0, w: 4, h: 1, fontSize: 8, showTitle: true }, 'a');
    expect(pages.rows).toEqual([['A-1', 'Floor Plan', '']]);
    const revs = layoutTable(c, { id: 't', kind: 'table', table: 'revisions', x: 0, y: 0, w: 4, h: 1, fontSize: 8, showTitle: true }, 'a');
    expect(revs.rows.map((r) => r[2])).toEqual(['Kitchen moved']);
  });
});

describe('print styles', () => {
  const els: El[] = [
    { t: 'path', segs: [{ k: 'M', x: 0, y: 0 }], stroke: { color: { r: 200, g: 0, b: 0, a: 1 }, width: 0.02 }, fill: { r: 230, g: 220, b: 200, a: 1 } },
    { t: 'text', x: 0, y: 0, text: 'x', size: 0.1, color: { r: 0, g: 0, b: 200, a: 1 }, align: 'left' },
  ];

  it('prints black lines and grey fills in grayscale', () => {
    const [p, t] = printStyle(els, { color: 'gray' }) as [PathEl, TextEl];
    expect(p.stroke!.color).toMatchObject({ r: 0, g: 0, b: 0 });
    expect(p.fill!.r).toBe(p.fill!.g);
    expect(t.color).toMatchObject(BLACK);
  });

  it('prints fills black or white in black & white, and fine lines without line weights', () => {
    const [p] = printStyle(els, { color: 'bw', lineWeights: false }) as [PathEl];
    expect(p.fill).toMatchObject({ r: 255, g: 255, b: 255 });
    expect(p.stroke!.width).toBeLessThan(0.02);
    expect(printStyle(els, { color: 'color' })).toBe(els);
  });
});

describe('hidden lines', () => {
  it('hides an edge behind a nearer triangle and keeps it where it is uncovered', () => {
    // A big triangle in front (nearness 0 = depth 0 for ortho n = -depth) covering x 0..10, y 0..10.
    const tris = [0, 0, 0, 10, 0, 0, 0, 10, 0];
    // An edge behind it (depth 5 -> n = -5) from x = -5 to x = 2 at y = 1.
    const edges = [-5, 1, -5, 2, 1, -5];
    const r = hiddenLines(tris, edges, { window: [-6, -1, 11, 11], maxSide: 400 });
    expect(r.segs.length).toBe(4);
    expect(r.segs[0]).toBeCloseTo(-5, 0);
    expect(r.segs[2]).toBeLessThan(0.3);
  });

  it('merges duplicate and overlapping collinear segments', () => {
    const m = mergeSegments([0, 0, 2, 0, 1, 0, 3, 0, 3, 0, 0, 0]);
    expect(m.length).toBe(4);
    expect(Math.min(m[0], m[2])).toBeCloseTo(0);
    expect(Math.max(m[0], m[2])).toBeCloseTo(3);
  });
});
