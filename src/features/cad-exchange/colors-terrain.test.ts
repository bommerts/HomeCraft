import { describe, expect, it } from 'vitest';
import { DrawingBuilder, type Prim } from '../../core/drawing';
import { drawImport } from './cad-entity';
import { CAD_DATA_VERSION, migrateCadColors, planLayerOf, toCadData, type CadData, type CadImport } from './cad-model';
import { chainRuns, convertTerrain, extentsPerimeter } from './cad-terrain';
import { ACI_TABLE, FOREGROUND, fillColor, monoFill, nearestAci, paperSafe } from './color';
import { parseDxf, type DxfShape } from './dxf-parser';
import { DxfWriter } from './dxf-writer';
import { byName, layerMapOf, mappingOf } from './layer-mapping';

/** Minimal DXF text from sections of [code, value] lines. */
function dxf(sections: { name: string; body: (string | number)[] }[]): string {
  const out: string[] = [];
  for (const s of sections) out.push('0', 'SECTION', '2', s.name, ...s.body.map(String), '0', 'ENDSEC');
  out.push('0', 'EOF');
  return out.join('\n');
}

const rect = (x: number, y: number, w: number, h: number): { x: number; y: number }[] => [
  { x, y },
  { x: x + w, y },
  { x: x + w, y: y + h },
  { x, y: y + h },
];

const place = (extra: Partial<CadImport> = {}): CadImport => ({ id: 'c1', levelId: 'L1', src: 'd1', name: 'x', x: 0, y: 0, rotation: 0, scale: 1, ...extra });

describe('fill colours', () => {
  it('maps white fills to ACI 255 and white lines to ACI 7', () => {
    expect(nearestAci(255, 255, 255, true)).toBe(255);
    expect(nearestAci(255, 255, 255)).toBe(7);
    expect(nearestAci(0, 0, 0, true)).toBe(7);
    // A light grey driveway stays a light grey (ACI 254 = 214,214,214).
    expect(nearestAci(0xe7, 0xe4, 0xdd, true)).toBe(254);
  });

  it("uses AutoCAD's colour table", () => {
    expect(ACI_TABLE[8]).toEqual([128, 128, 128]);
    expect(ACI_TABLE[9]).toEqual([192, 192, 192]);
    expect(ACI_TABLE[11]).toEqual([255, 127, 127]);
    expect(ACI_TABLE[13]).toEqual([204, 102, 102]);
    expect(ACI_TABLE[21]).toEqual([255, 159, 127]);
    expect(ACI_TABLE[19]).toEqual([76, 38, 38]);
    expect(ACI_TABLE[250]).toEqual([51, 51, 51]);
    expect(ACI_TABLE[254]).toEqual([214, 214, 214]);
  });

  it('keeps fills as defined but makes light lines readable on paper', () => {
    expect(fillColor('#ffffff')).toBe('#ffffff');
    expect(fillColor('#d9d9d9')).toBe('#d9d9d9');
    expect(paperSafe('#ffffff')).not.toBe('#ffffff');
    expect(monoFill('#ffffff')).toBe('#ffffff');
    expect(monoFill('#ff0000')).toBe('#4c4c4c');
  });

  it('round-trips white and light grey fills through DXF without turning them black', () => {
    const prims: Prim[] = [
      // A window: white fill (masks the wall), black outline.
      { k: 'poly', layer: 'windows', closed: true, fill: '#ffffff', stroke: { color: '#000000', width: 1 }, pts: rect(0, 0, 36, 6) },
      // A light grey driveway without an outline.
      { k: 'poly', layer: 'site', closed: true, fill: '#d6d6d6', pts: rect(0, 40, 120, 200) },
      // A black wall fill.
      { k: 'poly', layer: 'walls', closed: true, fill: '#1a1a1a', pts: rect(40, 0, 100, 6) },
    ];
    const w = new DxfWriter({ units: 'in' });
    w.addPrims(prims, (p) => p.layer);
    const text = w.toString();
    const doc = parseDxf(text);
    const fills = doc.shapes.filter((s): s is Extract<DxfShape, { kind: 'polyline' }> => s.kind === 'polyline' && !!s.fill);
    expect(fills).toHaveLength(3);
    const colorOf = (s: DxfShape): string => s.color ?? doc.layers.find((l) => l.name === s.layer)!.color;
    const byLayer = Object.fromEntries(fills.map((f) => [f.layer, colorOf(f)]));
    expect(byLayer.windows).toBe('#ffffff');
    expect(byLayer.walls).toBe(FOREGROUND);
    // The driveway is a light grey, not black.
    expect(parseInt(byLayer.site.slice(1, 3), 16)).toBeGreaterThan(150);

    // Imported back, the fills keep their colours on the plan.
    const { data } = toCadData(doc, 'd1', 'plan.dxf', { units: 'in' });
    const d = new DrawingBuilder('cad-import');
    drawImport(d, place(), data);
    const filled = d.prims.filter((p) => p.k === 'poly' && p.fill).map((p) => (p as Prim & { fill?: string }).fill);
    expect(filled).toContain('#ffffff');
    expect(filled.some((c) => c && parseInt(c.slice(1, 3), 16) > 150 && c !== '#ffffff')).toBe(true);
    expect(filled).toContain(FOREGROUND);
    // The window's black outline stays black.
    const outline = d.prims.find((p) => p.k === 'poly' && !p.fill && (p as Prim & { dxfLayer?: string }).dxfLayer === 'windows') as (Prim & { stroke?: { color: string } }) | undefined;
    expect(outline?.stroke?.color).toBe(FOREGROUND);
  });

  it('writes true colours in AutoCAD 2004 format when asked', () => {
    const w = new DxfWriter({ units: 'in', trueColor: true });
    w.addPrims([{ k: 'poly', layer: 'a', pts: [{ x: 0, y: 0 }, { x: 10, y: 0 }], stroke: { color: '#3478f6', width: 1 } }], () => 'A');
    const text = w.toString();
    expect(text).toContain('AC1018');
    expect(text).toContain(`420\r\n${0x3478f6}\r\n`);
    const doc = parseDxf(text);
    expect(doc.shapes[0].color).toBe('#3478f6');
  });

  it('brings linework saved with the old colour convention up to date', () => {
    const old: CadData = { id: 'd', name: 'x', units: 'in', w: 1, h: 1, layers: [{ name: '0', color: '#ffffff' }], shapes: [{ l: 0, t: 'pl', p: [0, 0, 1, 1], c: '#FFFFFF' }] };
    migrateCadColors(old);
    expect(old.layers[0].color).toBe(FOREGROUND);
    expect(old.shapes[0].c).toBe(FOREGROUND);
    expect(old.v).toBe(CAD_DATA_VERSION);
    // Current data is left alone.
    const now: CadData = { ...old, v: CAD_DATA_VERSION, layers: [{ name: '0', color: '#ffffff' }] };
    migrateCadColors(now);
    expect(now.layers[0].color).toBe('#ffffff');
  });
});

describe('layer mapping', () => {
  it('draws mapped DXF layers on their plan layers and keeps the DXF layer name', () => {
    const doc = parseDxf(
      dxf([
        {
          name: 'ENTITIES',
          body: ['0', 'LINE', '8', 'A-WALL', '10', 0, '20', 0, '11', 10, '21', 0, '0', 'LINE', '8', 'A-DOOR', '10', 0, '20', 5, '11', 10, '21', 5],
        },
      ]),
    );
    const { data } = toCadData(doc, 'd1', 'x.dxf', { units: 'in' });
    const d = new DrawingBuilder('cad-import');
    drawImport(d, place({ layerMap: { 'A-WALL': 'cad:A-WALL' } }), data);
    const wall = d.prims.find((p) => (p as Prim & { dxfLayer?: string }).dxfLayer === 'A-WALL');
    const door = d.prims.find((p) => (p as Prim & { dxfLayer?: string }).dxfLayer === 'A-DOOR');
    expect(wall?.layer).toBe('cad:A-WALL');
    expect(door?.layer).toBe('cad-import');
    // Layers hidden on the plan are skipped.
    const d2 = new DrawingBuilder('cad-import');
    drawImport(d2, place({ layerMap: { 'A-WALL': 'cad:A-WALL' } }), data, { layerHidden: (l) => l === 'cad:A-WALL' });
    expect(d2.prims.some((p) => (p as Prim & { dxfLayer?: string }).dxfLayer === 'A-WALL')).toBe(false);
  });

  it('builds layer maps for each mapping choice and reads them back', () => {
    const names = ['A-WALL', 'Walls', '0'];
    expect(layerMapOf({ mode: 'single', single: 'cad-import', custom: new Map() }, names)).toBeUndefined();
    expect(layerMapOf({ mode: 'single', single: 'cad', custom: new Map() }, names)).toEqual({ 'A-WALL': 'cad', Walls: 'cad', '0': 'cad' });
    const byNames = layerMapOf({ mode: 'name', single: 'cad-import', custom: new Map() }, names)!;
    expect(byNames['A-WALL']).toBe('cad:A-WALL');
    expect(byNames['0']).toBe('cad:0');
    expect(byNames.Walls).toBe(byName('Walls'));
    expect(mappingOf(byNames, names).mode).toBe('name');
    expect(mappingOf({ 'A-WALL': 'cad', Walls: 'cad', '0': 'cad' }, names)).toMatchObject({ mode: 'single', single: 'cad' });
    const adv = mappingOf({ 'A-WALL': 'cad', Walls: 'walls', '0': 'cad:0' }, names);
    expect(adv.mode).toBe('advanced');
    expect(layerMapOf(adv, names)).toEqual({ 'A-WALL': 'cad', Walls: 'walls', '0': 'cad:0' });
    expect(planLayerOf({}, 'X')).toBe('cad-import');
  });
});

describe('elevation data and terrain conversion', () => {
  const survey = dxf([
    { name: 'HEADER', body: ['9', '$INSUNITS', '70', 2] },
    {
      name: 'ENTITIES',
      body: [
        // A contour at 102' (constant elevation), a 3D polyline with varying heights, spot points.
        '0', 'LWPOLYLINE', '8', 'C-TOPO', '90', 3, '70', 0, '38', 102, '10', 0, '20', 0, '10', 50, '20', 10, '10', 100, '20', 0,
        '0', 'POLYLINE', '8', 'C-TOPO', '66', 1, '70', 8,
        '0', 'VERTEX', '8', 'C-TOPO', '10', 0, '20', 20, '30', 100, '70', 32,
        '0', 'VERTEX', '8', 'C-TOPO', '10', 10, '20', 20, '30', 101, '70', 32,
        '0', 'SEQEND',
        '0', 'POINT', '8', 'C-SPOT', '10', 30, '20', 30, '30', 99.5,
        '0', 'TEXT', '8', 'C-SPOT', '10', 30, '20', 30, '40', 1, '1', '99.5',
        // The property boundary drawn as separate lines.
        '0', 'LINE', '8', 'C-PROP', '10', 0, '20', 0, '11', 120, '21', 0,
        '0', 'LINE', '8', 'C-PROP', '10', 120, '20', 0, '11', 120, '21', 80,
        '0', 'LINE', '8', 'C-PROP', '10', 120, '20', 80, '11', 0, '21', 80,
        '0', 'LINE', '8', 'C-PROP', '10', 0, '20', 80, '11', 0, '21', 0,
      ],
    },
  ]);

  it('reads elevations of model-space lines, polylines and points', () => {
    const doc = parseDxf(survey);
    const topo = doc.shapes.filter((s) => s.layer === 'C-TOPO') as { z?: number[] }[];
    expect(topo[0].z).toEqual([102]);
    expect(topo[1].z).toEqual([100, 101]);
    expect((doc.shapes.find((s) => s.kind === 'point') as { z?: number[] }).z).toEqual([99.5]);
    // Elevation 0 is not stored.
    expect((doc.shapes.find((s) => s.layer === 'C-PROP') as { z?: number[] }).z).toBeUndefined();
  });

  it('converts layers to a terrain perimeter and elevation points and lines', () => {
    const doc = parseDxf(survey);
    const convert = new Map([
      ['C-TOPO', 'elevation' as const],
      ['C-SPOT', 'elevation' as const],
      ['C-PROP', 'perimeter' as const],
    ]);
    // Feet; plan y runs down.
    const { data, used } = convertTerrain(doc, { convert, unit: 12, toPlan: (x, y) => ({ x: x * 12, y: -y * 12 }) });
    expect(data.lines).toHaveLength(1);
    expect(data.lines[0].z).toBe(102 * 12);
    expect(data.lines[0].pts[1]).toEqual({ x: 600, y: -120 });
    // The 3D polyline's heights differ: one point per vertex, plus the spot point.
    expect(data.points.map((p) => p.z).sort((a, b) => a - b)).toEqual([99.5 * 12, 100 * 12, 101 * 12]);
    // Four lines chained into the perimeter.
    expect(data.perimeter).toHaveLength(4);
    // Text on a converted layer stays CAD.
    expect([...used].some((s) => s.kind === 'text')).toBe(false);
    expect(used.size).toBe(7);
    // CAD keeps the text only.
    const { data: cad } = toCadData(doc, 'd', 'x', { units: 'ft', skip: used });
    expect(cad.shapes.map((s) => s.t)).toEqual(['tx']);
  });

  it('chains open pieces and closes loops', () => {
    const runs = chainRuns(
      [
        [{ x: 0, y: 0 }, { x: 10, y: 0 }],
        [{ x: 10, y: 10 }, { x: 10, y: 0 }],
        [{ x: 10, y: 10 }, { x: 0, y: 10 }, { x: 0, y: 0 }],
        [{ x: 50, y: 50 }, { x: 60, y: 50 }],
      ],
      0.5,
    );
    expect(runs).toHaveLength(2);
    const loop = runs.find((r) => r.closed)!;
    expect(loop.pts).toHaveLength(4);
    expect(runs.find((r) => !r.closed)!.pts).toHaveLength(2);
  });

  it('makes a perimeter around elevation data when none is given', () => {
    const r = extentsPerimeter({ perimeter: null, points: [{ p: { x: 0, y: 0 }, z: 1 }], lines: [{ pts: [{ x: 100, y: 50 }, { x: 20, y: 80 }], z: 2, closed: false }] }, 10);
    expect(r).toEqual([
      { x: -10, y: -10 },
      { x: 110, y: -10 },
      { x: 110, y: 90 },
      { x: -10, y: 90 },
    ]);
  });
});
