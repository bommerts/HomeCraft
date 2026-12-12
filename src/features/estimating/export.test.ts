import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { manualRowToRow } from './costing';
import { applyHiddenColumns, exportDoc } from './estimate';
import { settingsOf, type ColumnId, type ListSpec } from './types';
import {
  csvField,
  delimitedRow,
  htmlEscape,
  parseDelimited,
  parsePriceListCSV,
  parseUnit,
  priceListToCSV,
  sheetName,
  toDelimited,
  toExcelXml,
  toHtml,
  xmlEscape,
  type ExportDoc,
} from './export';

const doc = (): ExportDoc => ({
  title: 'Materials List — Smith "Lake" House',
  subtitle: ['All floors · 3 line items'],
  columns: [
    { key: 'category', label: 'Category', type: 'text' },
    { key: 'item', label: 'Item', type: 'text' },
    { key: 'qty', label: 'Qty', type: 'number' },
    { key: 'extra', label: 'Extra', type: 'number' },
    { key: 'unit', label: 'Unit', type: 'text' },
    { key: 'unitCost', label: 'Unit Cost', type: 'money' },
    { key: 'markup', label: 'Markup %', type: 'percent' },
    { key: 'labor', label: 'Labor/Unit', type: 'money' },
    { key: 'total', label: 'Total', type: 'money' },
    { key: 'notes', label: 'Notes', type: 'text' },
  ],
  groups: [
    {
      title: 'Flooring',
      rows: [{ category: 'Flooring', item: 'Oak, 3/4" <select>', qty: 100, extra: 10, unit: 'sf', unitCost: 6.75, markup: 0, labor: 4.75, total: 1265, notes: 'Kitchen, Den' }],
      subtotal: 1265,
    },
    {
      title: 'Doors & Windows',
      rows: [
        { category: 'Doors & Windows', item: '=HYPERLINK("x")', qty: 2, extra: 0, unit: 'ea', unitCost: 300, markup: 10, labor: 150, total: 960, notes: 'line1\nline2' },
        { category: 'Doors & Windows', item: 'Window', qty: 1, extra: 0, unit: 'ea', unitCost: 650, markup: 0, labor: 275, total: 925 },
      ],
      subtotal: 1885,
    },
  ],
  totals: [
    { label: 'Materials', value: 1925 },
    { label: 'Grand total', value: 3150, strong: true },
  ],
  footnote: 'Check quantities & prices.',
  labelColumn: 'item',
  formula: { qty: 'qty', extra: 'extra', unitCost: 'unitCost', markup: 'markup', labor: 'labor', total: 'total' },
});

describe('CSV escaping', () => {
  it('quotes separators, quotes, line breaks and edge spaces', () => {
    expect(csvField('plain')).toBe('plain');
    expect(csvField('a,b')).toBe('"a,b"');
    expect(csvField('3/4" oak')).toBe('"3/4"" oak"');
    expect(csvField('two\nlines')).toBe('"two\nlines"');
    expect(csvField(' padded')).toBe('" padded"');
    expect(csvField('a\tb', '\t')).toBe('"a\tb"');
    expect(csvField('a\tb', ',')).toBe('a\tb');
    expect(csvField(undefined)).toBe('');
  });

  it('defuses text a spreadsheet would run as a formula', () => {
    expect(csvField('=SUM(A1)')).toBe("'=SUM(A1)");
    expect(csvField('+1')).toBe("'+1");
    expect(csvField('-x')).toBe("'-x");
    expect(csvField('@cmd')).toBe("'@cmd");
    expect(csvField('=1,2')).toBe(`"'=1,2"`);
    // Numbers are numbers, even negative ones.
    expect(csvField(-5)).toBe('-5');
  });

  it('writes clean numbers', () => {
    expect(csvField(0.1 + 0.2)).toBe('0.3');
    expect(csvField(Number.NaN)).toBe('');
    expect(csvField(1234.56789)).toBe('1234.5679');
  });

  it('round-trips through the parser', () => {
    const rows = [
      ['code', 'description', 'notes'],
      ['a,1', 'He said "hi"', 'x\ny'],
      ['b', '', 'z'],
    ];
    const text = rows.map((r) => delimitedRow(r)).join('\r\n');
    expect(parseDelimited(text)).toEqual(rows);
    expect(parseDelimited('﻿a;b\n1;2\n')).toEqual([
      ['a', 'b'],
      ['1', '2'],
    ]);
    expect(parseDelimited('a\tb\r\n1,5\t2\r\n\r\n')).toEqual([
      ['a', 'b'],
      ['1,5', '2'],
    ]);
  });
});

describe('delimited export', () => {
  it('has a header, one row per line item and the totals', () => {
    const lines = toDelimited(doc()).trimEnd().split('\r\n');
    expect(lines[0]).toBe('Category,Item,Qty,Extra,Unit,Unit Cost,Markup %,Labor/Unit,Total,Notes');
    expect(lines[1]).toBe('Flooring,"Oak, 3/4"" <select>",100,10,sf,6.75,0,4.75,1265,"Kitchen, Den"');
    expect(lines[2].startsWith(`Doors & Windows,"'=HYPERLINK(""x"")",2,`)).toBe(true);
    expect(lines.at(-1)).toBe(',Grand total,,,,,,,3150,');
    expect(parseDelimited(toDelimited(doc())).length).toBe(1 + 3 + 2);
  });

  it('can be tab-delimited', () => {
    const text = toDelimited(doc(), '\t');
    // Commas need no quotes in tab-delimited text; quotes still do.
    expect(text.split('\r\n')[1].split('\t')[1]).toBe('"Oak, 3/4"" <select>"');
    expect(parseDelimited(text, '\t')[1][1]).toBe('Oak, 3/4" <select>');
    expect(parseDelimited(text)[1][9]).toBe('Kitchen, Den');
  });
});

describe('Excel XML', () => {
  function estimate(columns: ColumnId[], taxRate: number, price: number): ExportDoc {
    const settings = settingsOf({ taxRate });
    const app = { store: { data: { estimateSettings: settings } } } as App;
    const spec = {
      columns: (['item', 'qty', 'extra', 'unitCost', 'markup', 'labor', 'equipment', 'total'] as ColumnId[]).map((id) => ({ id, visible: columns.includes(id) })),
    } as ListSpec;
    const row = manualRowToRow(
      { id: '1', category: 'Flooring', description: 'Oak', unit: 'sf', qty: 100, extra: 10, unitCost: price, markup: 10, labor: 4.75, equipment: 0 },
      { settings, levelName: () => '' },
    );
    const view = { groups: [], exportRows: applyHiddenColumns([row], spec) };
    return exportDoc(app, 'All floors', view, 'House', spec);
  }

  it('links the summary to the detail columns and taxes only materials, including initially zero amounts', () => {
    const d = estimate(['item', 'qty', 'extra', 'unitCost', 'markup', 'labor', 'equipment', 'total'], 6.25, 0);
    const xml = toExcelXml(d);
    expect(xml).toContain('ss:Formula="=SUMPRODUCT(R5C3:R7C3,R5C5:R7C5)+SUMPRODUCT(R5C4:R7C4,R5C5:R7C5)"');
    expect(xml).toContain('ss:Formula="=(SUMPRODUCT(R5C3:R7C3,R5C5:R7C5,R5C6:R7C6)+SUMPRODUCT(R5C4:R7C4,R5C5:R7C5,R5C6:R7C6))/100"');
    for (const c of [7, 8]) {
      expect(xml).toContain(`ss:Formula="=SUMPRODUCT(R5C3:R7C3,R5C${c}:R7C${c})+SUMPRODUCT(R5C4:R7C4,R5C${c}:R7C${c})"`);
    }
    expect(xml).toContain('ss:Formula="=R[-4]C*6.25/100"');
    expect(xml).toContain('ss:Formula="=SUM(R[-5]C:R[-1]C)"><Data ss:Type="Number">522.5</Data>');
  });

  it('skips hidden costs and excludes the subtotal column across groups', () => {
    const d = estimate(['item', 'qty', 'unitCost', 'total'], 0, 7.125);
    expect(d.totals.at(-1)?.value).toBe(712.5);
    d.groups.push({ ...d.groups[0], title: 'Another group' });
    const xml = toExcelXml(d);
    expect(xml).toContain('ss:Formula="=SUMPRODUCT(R5C3:R10C3,R5C4:R10C4)"');
    expect(xml.match(/ss:Formula="=0"/g)).toHaveLength(2);
    expect(xml).toContain('ss:Formula="=SUM(R[-3]C:R[-1]C)"');
    expect(xml).not.toContain('Sales tax');
  });

  it('keeps omitted price data out of the workbook and never references a nonexistent column', () => {
    const xml = toExcelXml(estimate(['item', 'qty', 'total'], 6, 7.125));
    expect(xml).not.toContain('>7.125<');
    expect(xml).not.toContain('C0');
    expect(xml).toContain('ss:Formula="=R[-3]C*6/100"');
    expect(xml).toContain('ss:Formula="=SUM(R[-4]C:R[-1]C)"');
  });

  it('escapes markup and drops characters XML cannot carry', () => {
    expect(xmlEscape(`a & b < c > "d" 'e'`)).toBe('a &amp; b &lt; c &gt; &quot;d&quot; &apos;e&apos;');
    expect(xmlEscape('x\u0001y\u000Bz')).toBe('xyz');
    expect(xmlEscape('one\r\ntwo\nthree')).toBe('one&#10;two&#10;three');
  });

  it('makes valid sheet names', () => {
    expect(sheetName('Materials: [All] Floors/Rooms?')).toBe('Materials All Floors Rooms');
    expect(sheetName('x'.repeat(40))).toHaveLength(31);
    expect(sheetName('***')).toBe('Sheet1');
  });

  it('writes a workbook with typed cells, line-total formulas and subtotals', () => {
    const xml = toExcelXml(doc(), new Date('2026-10-11T12:00:00Z'));
    expect(xml.startsWith('<?xml version="1.0" encoding="UTF-8"?>\n<?mso-application progid="Excel.Sheet"?>')).toBe(true);
    expect(xml).toContain('<Workbook xmlns="urn:schemas-microsoft-com:office:spreadsheet"');
    expect(xml).toContain('<Created>2026-10-11T12:00:00Z</Created>');
    expect(xml).toContain('<Worksheet ss:Name="Materials List">');
    expect(xml).toContain('<Data ss:Type="String">Materials List — Smith &quot;Lake&quot; House</Data>');
    expect(xml).toContain('<Data ss:Type="String">Oak, 3/4&quot; &lt;select&gt;</Data>');
    expect(xml).toContain('<Data ss:Type="String">=HYPERLINK(&quot;x&quot;)</Data>');
    expect(xml).toContain('<Data ss:Type="String">line1&#10;line2</Data>');
    expect(xml).toContain('<Data ss:Type="Number">6.75</Data>');
    // Total = (Qty + Extra) × Unit Cost × (1 + Markup/100) + (Qty + Extra) × Labor, in R1C1 form.
    expect(xml).toContain('ss:Formula="=(RC3+RC4)*RC6*(1+RC7/100)+(RC3+RC4)*RC8"');
    expect(xml.match(/=\(RC3\+RC4\)/g)).toHaveLength(3);
    expect(xml).toContain('ss:Formula="=SUM(R[-1]C:R[-1]C)"');
    expect(xml).toContain('ss:Formula="=SUM(R[-2]C:R[-1]C)"');
    expect(xml).toContain('<Data ss:Type="String">Flooring subtotal</Data>');
    expect(xml).toContain('<Data ss:Type="String">Grand total</Data>');
    expect(xml.trimEnd().endsWith('</Workbook>')).toBe(true);
    // Every element that opens (without self-closing) closes: a light well-formedness check.
    for (const tag of ['Workbook', 'Worksheet', 'Table', 'Styles', 'Style', 'WorksheetOptions', 'Row', 'Cell', 'Data']) {
      const opens = (xml.match(new RegExp(`<${tag}(?:[ \\n][^>]*)?>`, 'g')) ?? []).filter((m) => !m.endsWith('/>')).length;
      const closes = (xml.match(new RegExp(`</${tag}>`, 'g')) ?? []).length;
      expect(opens, tag).toBe(closes);
      expect(opens, tag).toBeGreaterThan(0);
    }
  });
});

describe('HTML', () => {
  it('escapes text', () => {
    expect(htmlEscape(`<b>"Tom" & 'Jerry'</b>`)).toBe('&lt;b&gt;&quot;Tom&quot; &amp; &#39;Jerry&#39;&lt;/b&gt;');
  });

  it('writes a printable page with groups, subtotals and totals', () => {
    const html = toHtml(doc());
    expect(html.startsWith('<!doctype html>')).toBe(true);
    expect(html).toContain('<title>Materials List — Smith &quot;Lake&quot; House</title>');
    expect(html).toContain('@page { size: landscape;');
    expect(html).toContain('Oak, 3/4&quot; &lt;select&gt;');
    expect(html).not.toContain('<select>');
    expect(html).toContain('<tr class="cat"><td colspan="10">Doors &amp; Windows</td></tr>');
    expect(html).toContain('Doors &amp; Windows subtotal');
    expect(html).toContain('$1,885.00');
    expect(html).toContain('<tr class="strong"><td>Grand total</td><td class="n">$3,150.00</td></tr>');
    expect(html).toContain('Check quantities &amp; prices.');
  });
});

describe('price list CSV', () => {
  it('writes the documented columns', () => {
    const text = priceListToCSV([{ code: 'flooring/tile-', description: 'Tile, installed', unit: 'sf', unitCost: 5, labor: 8 }]);
    expect(text.split('\r\n')[0]).toBe('code,description,unit,unitCost,labor,equipment,markup,waste,supplier,manufacturer,notes');
    expect(text.split('\r\n')[1]).toBe('flooring/tile-,"Tile, installed",sf,5,8,,,,,,');
  });

  it('reads it back, with header names in any order and money formatting', () => {
    const text = 'Description,Code,Price,Labor,UOM,Markup %\r\n"Oak, select",flooring/floor-oak,"$7.25",$5.00,sq ft,12%\r\nNo code,,1,1,ea,\r\nNotes only,object/sofa,,,,\r\n';
    const r = parsePriceListCSV(text);
    expect(r.count).toBe(1);
    expect(r.skipped).toBe(2);
    expect(r.entries['flooring/floor-oak']).toEqual({ description: 'Oak, select', unitCost: 7.25, labor: 5, unit: 'sf', markup: 12 });
  });

  it('reads files without a header positionally and round-trips the export', () => {
    const r = parsePriceListCSV('door-interior,Interior door,ea,240,170\n');
    expect(r.entries['door-interior']).toEqual({ description: 'Interior door', unit: 'ea', unitCost: 240, labor: 170 });
    const rows = [{ code: '=evil', description: 'x', unit: 'gal' as const, unitCost: 40, labor: 190, equipment: 3, markup: 5, waste: 0, supplier: 'ABC Supply', notes: 'n, "q"' }];
    const back = parsePriceListCSV(priceListToCSV(rows));
    expect(back.entries['=evil']).toEqual({ description: 'x', unit: 'gal', unitCost: 40, labor: 190, equipment: 3, markup: 5, waste: 0, supplier: 'ABC Supply', notes: 'n, "q"' });
  });

  it('understands unit names', () => {
    expect(parseUnit('EA')).toBe('ea');
    expect(parseUnit('each')).toBe('ea');
    expect(parseUnit('sq ft')).toBe('sf');
    expect(parseUnit('gallons')).toBe('gal');
    expect(parseUnit('parsecs')).toBeUndefined();
  });
});
