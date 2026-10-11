import { describe, expect, it } from 'vitest';
import type { Prim } from '../../core/drawing';
import { DxfWriter } from './dxf-writer';
import { bulgePoints, bulgeToArc, decodeDxf, DxfError, parseDxf, stripMText, type DxfShape } from './dxf-parser';
import { toCadData } from './cad-model';
import { nearestAci, aciToHex } from './color';
import { detectUnits } from './units';

const close = (a: number, b: number, eps = 1e-6): boolean => Math.abs(a - b) <= eps;

/** Minimal DXF text from sections of [code, value] lines. */
function dxf(sections: { name: string; body: (string | number)[] }[]): string {
  const out: string[] = [];
  for (const s of sections) {
    out.push('0', 'SECTION', '2', s.name, ...s.body.map(String), '0', 'ENDSEC');
  }
  out.push('0', 'EOF');
  return out.join('\n');
}

const of = <K extends DxfShape['kind']>(shapes: DxfShape[], kind: K): Extract<DxfShape, { kind: K }>[] =>
  shapes.filter((s): s is Extract<DxfShape, { kind: K }> => s.kind === kind);

describe('DXF write -> parse round trip', () => {
  const prims: Prim[] = [
    { k: 'poly', layer: 'walls', pts: [{ x: 10, y: 20 }, { x: 110, y: 20 }], stroke: { color: '#000000', width: 1 } },
    {
      k: 'poly',
      layer: 'walls',
      closed: true,
      fill: '#3b3a36',
      pts: [
        { x: 0, y: 0 },
        { x: 240, y: 0 },
        { x: 240, y: 6 },
        { x: 0, y: 6 },
      ],
    },
    { k: 'poly', layer: 'rooms', closed: true, fill: 'rgba(214,196,160,0.28)', pts: [{ x: 6, y: 6 }, { x: 234, y: 6 }, { x: 234, y: 174 }] },
    { k: 'poly', layer: 'doors', pts: [{ x: 0, y: 0 }, { x: 5, y: 5 }, { x: 10, y: 0 }], stroke: { color: '#2f7de1', width: 1, dash: [6, 4] } },
    { k: 'arc', layer: 'doors', c: { x: 0, y: 0 }, r: 10, a0: 0, a1: Math.PI / 2, ccw: true, stroke: { color: '#ff0000' } },
    { k: 'arc', layer: 'doors', c: { x: 50, y: 50 }, r: 4, a0: 0, a1: Math.PI * 2, stroke: { color: '#000' } },
    { k: 'text', layer: 'room-labels', at: { x: 120, y: 90 }, text: 'Great Room', size: 9, angle: Math.PI / 2 },
    { k: 'text', layer: 'room-labels', at: { x: 120, y: 100 }, text: 'Line one\nLine two', size: 7 },
  ];

  it('writes an R2000 file that reads back with the same entities', () => {
    const w = new DxfWriter({ units: 'in' });
    w.addPrims(prims, (p) => p.layer);
    const text = w.toString();
    expect(text).toContain('AC1015');
    const doc = parseDxf(text);
    expect(doc.version).toBe('AC1015');
    expect(doc.insunits).toBe(1);
    expect(doc.stats.LINE).toBe(1);
    // filled wall: hatch + outline; dashed polyline
    expect(doc.stats.HATCH).toBe(1);
    expect(doc.stats.LWPOLYLINE).toBe(2);
    expect(doc.stats.ARC).toBe(1);
    expect(doc.stats.CIRCLE).toBe(1);
    expect(doc.stats.TEXT).toBe(1);
    expect(doc.stats.MTEXT).toBe(1);
    // Translucent room fills are not exported.
    expect(doc.layers.map((l) => l.name)).not.toContain('rooms');
    expect(doc.layers.map((l) => l.name)).toEqual(expect.arrayContaining(['0', 'walls', 'doors', 'room-labels']));

    // Plan y points down; DXF y points up.
    const line = of(doc.shapes, 'line')[0];
    expect(line.a).toEqual({ x: 10, y: -20 });
    expect(line.b).toEqual({ x: 110, y: -20 });

    const arc = of(doc.shapes, 'arc')[0];
    expect(close(arc.start, 270)).toBe(true);
    expect(close(arc.end, 0)).toBe(true);
    expect(arc.r).toBe(10);

    const texts = of(doc.shapes, 'text');
    const label = texts.find((t) => t.text === 'Great Room')!;
    expect(label.at).toEqual({ x: 120, y: -90 });
    expect(close(label.rotation, 270)).toBe(true);
    expect(texts.find((t) => t.text === 'Line one\nLine two')).toBeTruthy();

    // The wall fill is a solid hatch.
    const fill = of(doc.shapes, 'polyline').find((p) => p.fill)!;
    expect(fill.pts).toHaveLength(4);
    expect(fill.pts[2]).toEqual({ x: 240, y: -6 });

    // Dashed lines carry a linetype; the layer table has the colours.
    const dashed = of(doc.shapes, 'polyline').find((p) => p.ltype);
    expect(dashed?.ltype).toBe('DASHED');
    expect(doc.layers.find((l) => l.name === 'doors')?.aci).toBeGreaterThan(0);
  });

  it('converts coordinates to the chosen units', () => {
    const w = new DxfWriter({ units: 'mm' });
    w.addPrims([prims[0]], () => 'A-WALL');
    const doc = parseDxf(w.toString());
    expect(doc.insunits).toBe(4);
    expect(doc.measurement).toBe(1);
    const line = of(doc.shapes, 'line')[0];
    expect(close(line.a.x, 254)).toBe(true);
    expect(close(line.a.y, -508)).toBe(true);
    expect(line.layer).toBe('A-WALL');
  });

  it('round-trips imported linework back to plan inches', () => {
    const w = new DxfWriter({ units: 'ft' });
    w.addPrims(prims, (p) => p.layer);
    const doc = parseDxf(w.toString());
    const { data, origin } = toCadData(doc, 'c1', 'test.dxf', { units: 'ft' });
    // The drawing spans x 0..240 (the quarter arc at the origin does not reach x < 0).
    expect(close(origin.x, 0, 1e-3)).toBe(true);
    expect(close(data.w, 240, 1e-3)).toBe(true);
    const line = data.shapes.find((s) => s.t === 'pl' && s.p.length === 4 && !s.closed);
    expect(line).toBeTruthy();
    if (line?.t === 'pl') {
      // Back in plan coordinates (local origin at the drawing's top-left).
      expect(close(line.p[0] + origin.x, 10, 1e-3)).toBe(true);
      expect(close(line.p[1] + origin.y, 20, 1e-3)).toBe(true);
    }
  });
});

describe('bulges', () => {
  it('turns a bulge into the right arc', () => {
    // bulge 1 = a counter-clockwise half circle; it passes below the chord.
    const a = bulgeToArc({ x: 0, y: 0 }, { x: 10, y: 0 }, 1);
    expect(close(a.c.x, 5)).toBe(true);
    expect(close(a.c.y, 0)).toBe(true);
    expect(close(a.r, 5)).toBe(true);
    const n2pi = (x: number): number => ((x % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
    expect(close(n2pi(a.start), Math.PI)).toBe(true);
    expect(close(Math.cos(a.end), 1)).toBe(true);
    const pts = bulgePoints({ x: 0, y: 0 }, { x: 10, y: 0 }, 1);
    const mid = pts[Math.floor(pts.length / 2) - 1 + (pts.length % 2)];
    expect(Math.min(...pts.map((p) => p.y))).toBeCloseTo(-5, 1);
    expect(Math.hypot(mid.x - 5, mid.y)).toBeCloseTo(5, 6);
    // A quarter circle (bulge tan(22.5°)) the other way round.
    const q = bulgeToArc({ x: 1, y: 0 }, { x: 0, y: 1 }, Math.tan(Math.PI / 8));
    expect(close(q.c.x, 0)).toBe(true);
    expect(close(q.c.y, 0)).toBe(true);
    expect(close(q.r, 1)).toBe(true);
  });

  it('imports LWPOLYLINE bulges as arcs', () => {
    const text = dxf([
      {
        name: 'ENTITIES',
        body: ['0', 'LWPOLYLINE', '8', 'A-WALL', '90', 3, '70', 0, '10', 0, '20', 0, '10', 100, '20', 0, '42', 1, '10', 100, '20', 50],
      },
    ]);
    const doc = parseDxf(text);
    const poly = of(doc.shapes, 'polyline')[0];
    expect(poly.bulges).toEqual([0, 1, 0]);
    const { data } = toCadData(doc, 'c', 'x.dxf', { units: 'in' });
    expect(data.shapes.filter((s) => s.t === 'pl')).toHaveLength(1);
    const arc = data.shapes.find((s) => s.t === 'ar');
    expect(arc?.t).toBe('ar');
    if (arc?.t === 'ar') {
      expect(close(arc.r, 25, 1e-3)).toBe(true);
      expect(close(arc.a1 - arc.a0, Math.PI, 1e-4)).toBe(true);
    }
  });
});

describe('blocks', () => {
  const blocks = {
    name: 'BLOCKS',
    body: [
      '0', 'BLOCK', '8', '0', '2', 'CHAIR', '70', 0, '10', 0, '20', 0,
      '0', 'LINE', '8', '0', '62', 0, '10', 0, '20', 0, '11', 10, '21', 0,
      '0', 'CIRCLE', '8', 'FURN', '10', 5, '20', 0, '40', 1,
      '0', 'ENDBLK',
      '0', 'BLOCK', '8', '0', '2', 'SET', '70', 0, '10', 0, '20', 0,
      '0', 'INSERT', '8', '0', '2', 'CHAIR', '10', 10, '20', 0,
      '0', 'ENDBLK',
    ],
  };

  it('expands INSERT with scale, rotation and layer/colour inheritance', () => {
    const doc = parseDxf(
      dxf([
        { name: 'TABLES', body: ['0', 'TABLE', '2', 'LAYER', '0', 'LAYER', '2', 'A-FURN', '62', 1, '0', 'ENDTAB'] },
        blocks,
        { name: 'ENTITIES', body: ['0', 'INSERT', '8', 'A-FURN', '62', 3, '2', 'CHAIR', '10', 100, '20', 50, '41', 2, '42', 2, '50', 90] },
      ]),
    );
    expect(doc.stats.INSERT).toBe(1);
    const line = of(doc.shapes, 'line')[0];
    expect(close(line.a.x, 100) && close(line.a.y, 50)).toBe(true);
    expect(close(line.b.x, 100) && close(line.b.y, 70)).toBe(true);
    // Layer 0 inside a block takes the insert's layer; ByBlock takes its colour (ACI 3 green).
    expect(line.layer).toBe('A-FURN');
    expect(line.color).toBe('#00ff00');
    const circle = of(doc.shapes, 'circle')[0];
    expect(close(circle.c.x, 100) && close(circle.c.y, 60)).toBe(true);
    expect(close(circle.r, 2)).toBe(true);
    expect(circle.layer).toBe('FURN');
  });

  it('expands nested blocks and arrays', () => {
    const doc = parseDxf(
      dxf([
        blocks,
        { name: 'ENTITIES', body: ['0', 'INSERT', '8', 'X', '2', 'SET', '10', 0, '20', 0, '70', 3, '44', 100] },
      ]),
    );
    const lines = of(doc.shapes, 'line').sort((a, b) => a.a.x - b.a.x);
    expect(lines).toHaveLength(3);
    expect(lines.map((l) => [l.a.x, l.b.x])).toEqual([
      [10, 20],
      [110, 120],
      [210, 220],
    ]);
  });

  it('mirrors through a negative extrusion (OCS)', () => {
    const doc = parseDxf(dxf([{ name: 'ENTITIES', body: ['0', 'ARC', '8', '0', '10', 10, '20', 0, '40', 5, '50', 0, '51', 90, '210', 0, '220', 0, '230', -1] }]));
    const arc = of(doc.shapes, 'arc')[0];
    expect(close(arc.c.x, -10)).toBe(true);
    // OCS 0..90 mirrored in x becomes 90..180 in WCS.
    expect(close(arc.start, 90)).toBe(true);
    expect(close(arc.end, 180)).toBe(true);
  });
});

describe('other entities', () => {
  it('reads POLYLINE/VERTEX, SPLINE, ELLIPSE, SOLID, HATCH, TEXT, MTEXT and POINT', () => {
    const doc = parseDxf(
      dxf([
        { name: 'HEADER', body: ['9', '$INSUNITS', '70', 2] },
        {
          name: 'ENTITIES',
          body: [
            '0', 'POLYLINE', '8', 'P', '66', 1, '70', 1,
            '0', 'VERTEX', '8', 'P', '10', 0, '20', 0,
            '0', 'VERTEX', '8', 'P', '10', 10, '20', 0,
            '0', 'VERTEX', '8', 'P', '10', 10, '20', 10,
            '0', 'SEQEND',
            '0', 'SPLINE', '8', 'S', '70', 8, '71', 3, '72', 8, '73', 4, '40', 0, '40', 0, '40', 0, '40', 0, '40', 1, '40', 1, '40', 1, '40', 1,
            '10', 0, '20', 0, '10', 1, '20', 2, '10', 3, '20', 2, '10', 4, '20', 0,
            '0', 'ELLIPSE', '8', 'E', '10', 0, '20', 0, '11', 10, '21', 0, '40', 0.5, '41', 0, '42', 6.283185307179586,
            '0', 'SOLID', '8', 'F', '10', 0, '20', 0, '11', 1, '21', 0, '12', 0, '22', 1, '13', 1, '23', 1,
            '0', 'HATCH', '8', 'H', '2', 'SOLID', '70', 1, '71', 0, '91', 1, '92', 2, '72', 0, '73', 1, '93', 3, '10', 0, '20', 0, '10', 5, '20', 0, '10', 5, '20', 5, '97', 0, '75', 0, '76', 1, '98', 0,
            '0', 'TEXT', '8', 'T', '10', 1, '20', 2, '40', 0.5, '1', '45%%d ANGLE',
            '0', 'MTEXT', '8', 'T', '10', 5, '20', 5, '40', 0.25, '71', 1, '1', '{\\fArial|b1;KITCHEN}\\PISLAND \\S1/2;',
            '0', 'POINT', '8', 'P', '10', 3, '20', 4,
            '0', 'VIEWPORT', '8', '0',
          ],
        },
      ]),
    );
    expect(doc.insunits).toBe(2);
    const polys = of(doc.shapes, 'polyline');
    expect(polys.find((p) => p.layer === 'P')?.closed).toBe(true);
    const spline = polys.find((p) => p.layer === 'S')!;
    expect(spline.pts[0]).toEqual({ x: 0, y: 0 });
    expect(close(spline.pts[spline.pts.length - 1].x, 4, 1e-6)).toBe(true);
    const ellipse = polys.find((p) => p.layer === 'E')!;
    expect(ellipse.closed).toBe(true);
    expect(Math.max(...ellipse.pts.map((p) => p.y))).toBeCloseTo(5, 1);
    // SOLID's third and fourth corners are swapped in the file.
    expect(polys.find((p) => p.layer === 'F')?.pts).toEqual([
      { x: 0, y: 0 },
      { x: 1, y: 0 },
      { x: 1, y: 1 },
      { x: 0, y: 1 },
    ]);
    expect(polys.find((p) => p.layer === 'H')?.fill).toBe(true);
    const texts = of(doc.shapes, 'text');
    expect(texts.map((t) => t.text)).toEqual(['45° ANGLE', 'KITCHEN\nISLAND 1/2']);
    expect(of(doc.shapes, 'point')).toHaveLength(1);
    expect(doc.skipped.VIEWPORT).toBe(1);
  });

  it('strips MTEXT formatting', () => {
    expect(stripMText('\\A1;{\\C1;Red} \\Lunder\\l line\\Ptwo')).toBe('Red under line\ntwo');
    expect(stripMText('a\\\\b \\{c\\}')).toBe('a\\b {c}');
  });

  it('rejects binary DXF and non-DXF files', () => {
    const bytes = new TextEncoder().encode('AutoCAD Binary DXF\r\n\u001a\u0000xxxx');
    expect(() => decodeDxf(bytes)).toThrow(DxfError);
    expect(() => parseDxf('hello world\nthis is not dxf')).toThrow(DxfError);
  });
});

describe('colours and units', () => {
  it('maps colours to ACI like AutoCAD', () => {
    expect(nearestAci(255, 0, 0)).toBe(1);
    expect(nearestAci(0, 0, 255)).toBe(5);
    expect(nearestAci(0, 0, 0)).toBe(7);
    expect(nearestAci(255, 255, 255)).toBe(7);
    expect(aciToHex(3)).toBe('#00ff00');
  });

  it('guesses drawing units', () => {
    expect(detectUnits(4, 0, 100)).toBe('mm');
    expect(detectUnits(0, 0, 600)).toBe('in');
    expect(detectUnits(0, 0, 50)).toBe('ft');
    expect(detectUnits(0, 1, 13000)).toBe('mm');
  });
});
