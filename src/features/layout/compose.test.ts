import { describe, expect, it } from 'vitest';
import { DrawingBuilder } from '../../core/drawing';
import { buildTable } from '../schedules/table';
import { BLACK, parseColor } from './color';
import { composeSchedule, composeSheet, expandMacros, primsToElements, sheetElements, sheetFrame, type ComposeContext } from './compose';
import { arcSegs, arcSweep, hatchSegments, type El, type PathEl, type TextEl } from './elements';
import { textWidth, toWinAnsi, wrapText } from './fonts';
import { defaultLayoutDefaults, emptyTitleBlock, migrateLayout, planTitleFor, type Sheet } from './model';
import { fitScale, PX_IN, scaleById, sheetSize, zoomForScale } from './paper';
import { svgDocument, svgFragment } from './svg';

function flat(els: El[]): El[] {
  return els.flatMap((e) => (e.t === 'group' ? flat(e.children) : [e]));
}

describe('paper and scales', () => {
  it('sizes sheets by orientation', () => {
    expect(sheetSize('arch-d', 'landscape')).toEqual({ w: 36, h: 24 });
    expect(sheetSize('letter', 'portrait')).toEqual({ w: 8.5, h: 11 });
  });

  it('picks the largest standard scale that fits', () => {
    // A 44' x 32' house in a 30" x 20" frame: 1/2" would be 22" x 16" -> fits.
    expect(fitScale(528, 384, 30, 20).id).toBe('1/2');
    // Capped at 1/4" = 1'.
    expect(fitScale(528, 384, 30, 20, { max: '1/4' }).id).toBe('1/4');
    // On letter paper only 3/16" fits (1/4" would be 11" wide).
    expect(fitScale(528, 384, 9.5, 7).id).toBe('3/16');
    // Metric: 13.4 m x 9.75 m on A3 landscape drawable ~ 380 x 260 mm -> 1:50.
    expect(fitScale(528, 384, 15, 10.2, { metric: true }).id).toBe('1:50');
    // Nothing fits: the smallest scale.
    expect(fitScale(100000, 100000, 1, 1).id).toBe('1/16');
  });

  it('converts scales to paper and display zoom', () => {
    expect(scaleById('1/4').ratio).toBeCloseTo(1 / 48);
    expect(scaleById('1:100').ratio).toBeCloseTo(0.01);
    expect(scaleById('1/4').label).toBe('1/4" = 1\'-0"');
    // 1 display px = 0.25 mm on paper.
    expect(zoomForScale(1 / 48) * PX_IN * 48).toBeCloseTo(1);
  });
});

describe('geometry helpers', () => {
  it('sweeps arcs like canvas', () => {
    expect(arcSweep(0, Math.PI * 2, false)).toBeCloseTo(-Math.PI * 2);
    expect(arcSweep(0, Math.PI / 2, true)).toBeCloseTo(Math.PI / 2);
    expect(arcSweep(0, Math.PI / 2, false)).toBeCloseTo(-1.5 * Math.PI);
  });

  it('approximates a quarter circle with one cubic', () => {
    const s = arcSegs(0, 0, 10, 0, Math.PI / 2);
    expect(s).toHaveLength(2);
    const c = s[1] as { x: number; y: number; x1: number; y1: number };
    expect(c.x).toBeCloseTo(0);
    expect(c.y).toBeCloseTo(10);
    expect(c.x1).toBeCloseTo(10);
    expect(c.y1).toBeCloseTo(5.523, 2);
  });

  it('clips hatch lines to a polygon', () => {
    const sq = [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
      { x: 0, y: 10 },
    ];
    const lines = hatchSegments(sq, 2, 0);
    // Horizontal lines at y = 0, 2, 4, 6, 8, 10 within the square (edges included where they cross).
    expect(lines.length).toBeGreaterThanOrEqual(4);
    for (const [a, b] of lines) {
      expect(Math.abs(a.y - b.y)).toBeLessThan(1e-9);
      expect(Math.min(a.x, b.x)).toBeCloseTo(0);
      expect(Math.max(a.x, b.x)).toBeCloseTo(10);
    }
    // A notch: an L-shape gives two pieces on lines through both arms? (even-odd pairing)
    const u = [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
      { x: 7, y: 10 },
      { x: 7, y: 3 },
      { x: 3, y: 3 },
      { x: 3, y: 10 },
      { x: 0, y: 10 },
    ];
    const at5 = hatchSegments(u, 5, 0).filter(([a]) => Math.abs(a.y - 5) < 1e-9);
    expect(at5).toHaveLength(2);
  });
});

describe('fonts', () => {
  it('measures Helvetica', () => {
    expect(textWidth('A', 1000)).toBe(667);
    expect(textWidth('A', 1000, true)).toBe(722);
    expect(textWidth('Hello', 10)).toBeCloseTo((722 + 556 + 222 + 222 + 556) / 100);
  });
  it('encodes WinAnsi', () => {
    expect(toWinAnsi('m² ×–€')).toEqual([0x6d, 0xb2, 0x20, 0xd7, 0x96, 0x80]);
    expect(toWinAnsi('漢')).toEqual([0x3f]);
  });
  it('wraps words to a width', () => {
    const lines = wrapText('The quick brown fox jumps over the lazy dog', textWidth('The quick brown', 10), 10);
    expect(lines[0]).toBe('The quick brown');
    expect(lines.every((l) => textWidth(l, 10) <= textWidth('The quick brown', 10) + 1e-9)).toBe(true);
    expect(wrapText('a\n\nb', 100, 10)).toEqual(['a', '', 'b']);
  });
});

describe('plan prims to paper', () => {
  const d = new DrawingBuilder();
  d.with({ layer: 'walls' }, () => d.rect(0, 0, 96, 48, { fill: '#3b3a36', stroke: { color: '#000', width: 2 } }));
  d.with({ layer: 'doors' }, () => d.arc({ x: 48, y: 0 }, 36, 0, Math.PI / 2, { stroke: { color: 'rgba(0,0,0,0.5)', width: 1, dash: [4, 2] }, ccw: true }));
  d.with({ layer: 'labels' }, () => d.text({ x: 48, y: 24 }, 'Living', { size: 9, bold: true }));
  d.with({ layer: 'far' }, () => d.rect(100000, 100000, 10, 10, { fill: '#000' }));
  d.with({ layer: 'hatch' }, () => d.polygon([{ x: 0, y: 0 }, { x: 48, y: 0 }, { x: 48, y: 48 }, { x: 0, y: 48 }], { hatch: { spacing: 12, angle: 45, color: '#888' } }));
  const s = 1 / 48;
  const map = { s, map: (p: { x: number; y: number }) => ({ x: 1 + p.x * s, y: 1 + p.y * s }) };
  const els = primsToElements(d.prims, map, { x: 0, y: 0, w: 10, h: 10 });

  it('maps polygons to paper with pixel line widths at 0.25 mm', () => {
    const wall = els[0] as PathEl;
    expect(wall.t).toBe('path');
    expect(wall.segs[0]).toEqual({ k: 'M', x: 1, y: 1 });
    expect(wall.segs[2]).toMatchObject({ k: 'L', x: 3, y: 2 });
    expect(wall.segs[4]).toEqual({ k: 'Z' });
    expect(wall.fill).toEqual(parseColor('#3b3a36'));
    expect(wall.stroke!.width).toBeCloseTo((2 * 0.25) / 25.4);
  });

  it('turns arcs into Béziers with dashes and alpha', () => {
    const arc = els[1] as PathEl;
    expect(arc.segs.some((x) => x.k === 'C')).toBe(true);
    expect(arc.stroke!.color.a).toBeCloseTo(0.5);
    expect(arc.stroke!.dash![0]).toBeCloseTo((4 * 0.25) / 25.4);
  });

  it('scales plan-sized text and moves it to the baseline', () => {
    const t = els[2] as TextEl;
    expect(t.text).toBe('Living');
    expect(t.size).toBeCloseTo(9 * s);
    expect(t.x).toBeCloseTo(2);
    expect(t.y).toBeGreaterThan(1.5);
    expect(t.bold).toBe(true);
  });

  it('culls prims outside the frame and draws hatches as clipped lines', () => {
    expect(els).toHaveLength(4);
    const hatch = els[3] as PathEl;
    expect(hatch.stroke).toBeDefined();
    expect(hatch.fill).toBeUndefined();
    for (const seg of hatch.segs) if (seg.k !== 'Z' && seg.k !== 'C') expect(seg.x).toBeGreaterThanOrEqual(1 - 1e-9);
  });

  it('writes an SVG of the prims in points', () => {
    const svg = svgFragment(els);
    expect(svg).toContain('<path d="M72 72L216 72L216 144L72 144Z" fill="rgb(59,58,54)" stroke="rgb(0,0,0)" stroke-width="1.42"');
    expect(svg).toContain('stroke-opacity="0.5"');
    expect(svg).toContain('stroke-dasharray="2.83 1.42"');
    expect(svg).toContain('font-weight="bold"');
    expect(svg).toContain('text-anchor="middle"');
    expect(svg).toContain('>Living</text>');
    const doc = svgDocument(11, 8.5, [{ t: 'group', dx: 1, dy: 1, clip: { x: 0, y: 0, w: 2, h: 2 }, children: els }], { idPrefix: 'z' });
    expect(doc).toMatch(/^<svg xmlns="http:\/\/www.w3.org\/2000\/svg" width="11in" height="8.5in" viewBox="0 0 792 612"/);
    expect(doc).toContain('<g transform="translate(72 72)"><clipPath id="z0"><rect x="0" y="0" width="144" height="144"/></clipPath><g clip-path="url(#z0)">');
    expect(svgFragment([{ t: 'text', x: 0, y: 0, text: 'A<&>"', size: 0.1, color: BLACK, align: 'left' }])).toContain('A&lt;&amp;&gt;&quot;');
  });
});

describe('sheets', () => {
  const table = buildTable(
    'Room Schedule',
    [
      { key: 'name', label: 'Room' },
      { key: 'area', label: 'Area', format: 'area', total: true, align: 'right' },
    ],
    [
      { name: 'Kitchen', area: 144 * 150 },
      { name: 'Bath', area: 144 * 50 },
    ],
  );
  const d = new DrawingBuilder();
  d.with({ layer: 'walls' }, () => d.rect(0, 0, 480, 360, { stroke: { color: '#000' } }));
  const ctx: ComposeContext = {
    planPrims: () => d.prims,
    levelName: (id) => (id === 'L1' ? 'Floor 1' : null),
    schedule: (id) => (id === 'room-schedule' ? table : null),
    image: () => undefined,
    titleBlock: { ...emptyTitleBlock(), project: 'Smith Residence', company: 'Acme Design' },
    defaults: defaultLayoutDefaults(),
    today: 'Oct 11, 2026',
  };
  const sheet: Sheet = {
    id: 's1',
    number: 'A-1',
    name: 'First Floor Plan',
    paper: 'arch-d',
    orientation: 'landscape',
    items: [
      { id: 'p', kind: 'plan', levelId: 'L1', scale: '1/4', cx: 240, cy: 180, x: 2, y: 2, w: 12, h: 9, title: 'FIRST FLOOR PLAN', showTitle: true },
      { id: 's', kind: 'schedule', scheduleId: 'room-schedule', sumSimilar: false, fontSize: 8, showTitle: true, x: 20, y: 2, w: 3, h: 1 },
      { id: 't', kind: 'text', text: 'Page %page% of %numpages% — %project%', fontSize: 10, x: 2, y: 20, w: 5, h: 0.3 },
    ],
  };
  const c = composeSheet(ctx, sheet, 2, 5);

  it('lays out a border and a right-hand title strip on large sheets', () => {
    expect(c.border).toEqual({ x: 0.5, y: 0.5, w: 35, h: 23 });
    expect(c.stripSide).toBe('right');
    expect(c.drawable.x + c.drawable.w).toBeLessThanOrEqual(c.strip!.x);
    const small = sheetFrame('letter', 'landscape', defaultLayoutDefaults());
    expect(small.stripSide).toBe('bottom');
  });

  it('fills the title block from the project and the sheet', () => {
    const texts = flat(c.groups[0].elements).filter((e): e is TextEl => e.t === 'text').map((e) => e.text);
    expect(texts).toContain('Smith Residence');
    expect(texts).toContain('A-1');
    expect(texts).toContain('2 OF 5');
    expect(texts).toContain('FIRST FLOOR PLAN');
    expect(texts).toContain('SCALE: 1/4" = 1\'-0"');
    expect(texts).toContain('Oct 11, 2026');
  });

  it('places the plan view clipped to its frame with a title and scale', () => {
    const g = c.groups.find((x) => x.id === 'p')!;
    expect(g.dx).toBe(2);
    expect(g.bounds).toEqual({ x: 2, y: 2, w: 12, h: 9 });
    expect(g.extent.h).toBeGreaterThan(9.3);
    const clip = g.elements[0];
    expect(clip.t === 'group' && clip.clip).toEqual({ x: 0, y: 0, w: 12, h: 9 });
    // The 40' x 30' rectangle at 1/4" = 10" x 7.5", centred in the frame.
    const rect = flat([clip])[0] as PathEl;
    expect(rect.segs[0]).toMatchObject({ x: 1, y: 0.75 });
    expect(rect.segs[2]).toMatchObject({ x: 11, y: 8.25 });
    const texts = flat(g.elements).filter((e): e is TextEl => e.t === 'text').map((e) => e.text);
    expect(texts).toEqual(['FIRST FLOOR PLAN', 'SCALE: 1/4" = 1\'-0"']);
  });

  it('draws schedules with a totals row and auto height', () => {
    const g = c.groups.find((x) => x.id === 's')!;
    const texts = flat(g.elements).filter((e): e is TextEl => e.t === 'text').map((e) => e.text);
    expect(texts).toEqual(expect.arrayContaining(['ROOM SCHEDULE', 'ROOM', 'AREA', 'Kitchen', '150 sq ft', 'TOTAL', '200 sq ft']));
    expect(g.bounds.h).toBeGreaterThan(0.5);
    const r = composeSchedule(table, { w: 0.5, fontSize: 8, showTitle: false });
    expect(r.naturalWidth).toBeGreaterThan(0.5);
  });

  it('expands text macros', () => {
    const g = c.groups.find((x) => x.id === 't')!;
    expect((flat(g.elements)[0] as TextEl).text).toBe('Page 2 of 5 — Smith Residence');
    expect(expandMacros('%unknown% %PAGE%', { page: '3' })).toBe('%unknown% 3');
  });

  it('emits all groups for the writers', () => {
    const els = sheetElements(c);
    expect(els).toHaveLength(4);
    expect(els[1]).toMatchObject({ t: 'group', dx: 2, dy: 2 });
  });
});

describe('layout data', () => {
  it('migrates missing or broken layout data to valid defaults', () => {
    const d: { layout?: unknown; layoutImages?: unknown; levels: { id: string }[] } = {
      levels: [{ id: 'L1' }],
      layout: {
        sheets: [{ id: 'a', name: 'X', items: [{ kind: 'plan', scale: 'bogus' }, { kind: 'nope' }, { kind: 'view3d', imageId: 'img1' }] }],
        titleBlock: { project: 'P' },
      },
      layoutImages: { img1: 'data:image/jpeg;base64,AA==', stale: 'data:x' },
    };
    const legacy = migrateLayout(d);
    const l = d.layout as { sheets: Sheet[]; titleBlock: { project: string; client: string }; defaults: { paper: string } };
    expect(l.sheets[0].items).toHaveLength(2);
    const plan = l.sheets[0].items[0];
    expect(plan.kind === 'plan' && plan.scale).toBe('1/4');
    expect(plan.kind === 'plan' && plan.levelId).toBe('L1');
    expect(l.sheets[0].number).toBe('A-1');
    expect(l.titleBlock).toMatchObject({ project: 'P', client: '' });
    expect(l.defaults.paper).toBe('arch-d');
    // 3D view renders leave the plan file (linked views render when shown); they are handed back for display.
    expect(Object.keys(d.layoutImages as object)).toEqual([]);
    const view = l.sheets[0].items[1];
    expect(view.kind === 'view3d' && view.imageId).toBeFalsy();
    expect(legacy.get(view.id)).toBe('data:image/jpeg;base64,AA==');
  });

  it('keeps pictures, gives legacy plan views the active layer set and numbers pages by position', () => {
    const d: { layout?: unknown; layoutImages?: unknown; levels: { id: string }[]; activeLayerSet?: string } = {
      levels: [{ id: 'L1' }],
      activeLayerSet: 'electrical-plan',
      layout: {
        sheets: [
          { id: 'a', number: 'A-1', name: 'One', items: [{ kind: 'plan', levelId: 'L1' }, { kind: 'image', imageId: 'logo' }] },
          { id: 'b', number: 'A-3', name: 'Two', items: [] },
          { id: 'c', number: 'A-2', name: 'Three', items: [] },
          { id: 'd', number: 'E1', name: 'Typed', items: [] },
        ],
      },
      layoutImages: { logo: 'data:image/jpeg;base64,AA==' },
    };
    migrateLayout(d);
    const l = d.layout as { sheets: Sheet[] };
    expect(l.sheets.map((s) => s.number)).toEqual(['A-1', 'A-2', 'A-3', 'E1']);
    const plan = l.sheets[0].items[0];
    expect(plan.kind === 'plan' && plan.layerSetId).toBe('electrical-plan');
    expect(Object.keys(d.layoutImages as object)).toEqual(['logo']);
  });

  it('names plan views like a drawing set', () => {
    expect(planTitleFor('Floor 1')).toBe('FIRST FLOOR PLAN');
    expect(planTitleFor('Floor 2')).toBe('SECOND FLOOR PLAN');
    expect(planTitleFor('Basement')).toBe('BASEMENT PLAN');
  });
});
