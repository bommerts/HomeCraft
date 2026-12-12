// Materials List file formats: comma- and tab-delimited text, Excel 2003 XML
// Spreadsheet (.xls — Chief Architect's "Spreadsheet (XML)", with live
// formulas for line totals, subtotals and the summary) and a printable HTML page; plus
// the price-list CSV (export and import). Pure string builders, no DOM.

import type { EstimateUnit } from '../../core/registry';
import { parseNumber } from './costing';
import { ESTIMATE_UNITS, type CostEntry } from './types';

export type CellValue = string | number | undefined;

export interface ExportColumn {
  key: string;
  label: string;
  type: 'text' | 'number' | 'money' | 'percent';
  /** Width in characters (spreadsheet column width hint). */
  width?: number;
}

export interface ExportGroup {
  title: string;
  rows: Record<string, CellValue>[];
  subtotal?: number;
}

export interface ExportDoc {
  title: string;
  /** Lines under the title (scope, date, plan name...). */
  subtitle?: string[];
  columns: ExportColumn[];
  groups: ExportGroup[];
  /** Summary lines after the table (Materials, Labor, Tax, Total...). */
  totals: { label: string; value: number; strong?: boolean; kind?: 'material' | 'markup' | 'labor' | 'equipment' | 'tax' | 'grand' }[];
  footnote?: string;
  /** Worksheet name for spreadsheets (default "Materials List"). */
  sheet?: string;
  /** Column that carries subtotal and total labels (default: the one before the first numeric column). */
  labelColumn?: string;
  /**
   * Column keys used to write the line-total formula in spreadsheets. Count,
   * Price and Total must be columns; Extra, Markup, Labor and Equipment count
   * as 0 when they are not (as in Chief).
   */
  formula?: { qty: string; extra?: string; unitCost: string; markup?: string; labor?: string; equipment?: string; total: string; taxRate?: number };
}

/** 0-based index of the column that carries subtotal/total labels. */
function labelIndex(doc: ExportDoc): number {
  const i = doc.labelColumn ? doc.columns.findIndex((c) => c.key === doc.labelColumn) : -1;
  return i >= 0 ? i : Math.max(0, doc.columns.findIndex((c) => c.type !== 'text') - 1);
}

const round = (n: number, digits = 4): number => {
  const f = 10 ** digits;
  const r = Math.round(n * f) / f;
  return Object.is(r, -0) ? 0 : r;
};

// ---------------------------------------------------------------------------
// Delimited text

/**
 * One field of a delimited file: quoted when it contains the separator, a
 * quote, a line break or edge spaces (quotes doubled). Text that a
 * spreadsheet would run as a formula (= + - @ at the start) gets a leading
 * apostrophe.
 */
export function csvField(v: CellValue, sep = ','): string {
  if (v === undefined || v === null) return '';
  if (typeof v === 'number') return Number.isFinite(v) ? String(round(v)) : '';
  let s = String(v);
  if (/^[=+\-@\t\r]/.test(s)) s = `'${s}`;
  if (s.includes(sep) || /["\r\n]/.test(s) || /^\s|\s$/.test(s)) s = `"${s.replace(/"/g, '""')}"`;
  return s;
}

export function delimitedRow(cells: CellValue[], sep = ','): string {
  return cells.map((c) => csvField(c, sep)).join(sep);
}

/** The list as CSV (sep ',') or tab-delimited text (sep '\t'): a header row, one row per line item, then the totals. */
export function toDelimited(doc: ExportDoc, sep = ','): string {
  const rows: string[] = [];
  rows.push(delimitedRow(doc.columns.map((c) => c.label), sep));
  for (const g of doc.groups) for (const r of g.rows) rows.push(delimitedRow(doc.columns.map((c) => r[c.key]), sep));
  if (doc.totals.length) {
    const labelCol = labelIndex(doc);
    const valueCol = doc.formula ? doc.columns.findIndex((c) => c.key === doc.formula!.total) : doc.columns.length - 1;
    rows.push('');
    for (const t of doc.totals) {
      const cells: CellValue[] = doc.columns.map(() => undefined);
      cells[labelCol] = t.label;
      cells[valueCol >= 0 ? valueCol : doc.columns.length - 1] = round(t.value, 2);
      rows.push(delimitedRow(cells, sep));
    }
  }
  return rows.join('\r\n') + '\r\n';
}

/** Parse delimited text (auto-detects comma, semicolon or tab). Handles quotes, doubled quotes, CR/LF and a BOM. */
export function parseDelimited(text: string, sep?: string): string[][] {
  const t = text.replace(/^﻿/, '');
  if (!sep) {
    const first = t.split(/\r?\n/, 1)[0] ?? '';
    const count = (ch: string): number => first.split(ch).length - 1;
    sep = count('\t') > count(',') && count('\t') >= count(';') ? '\t' : count(';') > count(',') ? ';' : ',';
  }
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let quoted = false;
  let i = 0;
  while (i < t.length) {
    const ch = t[i];
    if (quoted) {
      if (ch === '"') {
        if (t[i + 1] === '"') {
          field += '"';
          i += 2;
          continue;
        }
        quoted = false;
        i += 1;
        continue;
      }
      field += ch;
      i += 1;
      continue;
    }
    if (ch === '"' && field === '') {
      quoted = true;
      i += 1;
    } else if (ch === sep) {
      row.push(field);
      field = '';
      i += 1;
    } else if (ch === '\r' || ch === '\n') {
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
      i += ch === '\r' && t[i + 1] === '\n' ? 2 : 1;
    } else {
      field += ch;
      i += 1;
    }
  }
  if (field !== '' || row.length) {
    row.push(field);
    rows.push(row);
  }
  return rows.filter((r) => r.some((c) => c.trim() !== ''));
}

// ---------------------------------------------------------------------------
// Excel 2003 XML Spreadsheet

/** Escape text for XML content or attributes; drops characters XML cannot carry. */
export function xmlEscape(s: string): string {
  return s
    .replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F￾￿]/g, '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;')
    .replace(/\r\n|\r|\n/g, '&#10;');
}

/** A worksheet name Excel accepts (no []:*?/\, at most 31 characters). */
export function sheetName(s: string): string {
  const clean = s.replace(/[[\]:*?/\\]/g, ' ').replace(/\s+/g, ' ').trim();
  return (clean || 'Sheet1').slice(0, 31);
}

const XL_FORMATS: Record<ExportColumn['type'], string> = {
  text: '',
  number: '#,##0.00',
  money: '&quot;$&quot;#,##0.00',
  percent: '0.0',
};

function xlCell(v: CellValue, col: ExportColumn | null, style?: string, formula?: string, mergeAcross?: number): string {
  const attrs: string[] = [];
  const st = style ?? (col && col.type !== 'text' ? col.type : undefined);
  if (st) attrs.push(`ss:StyleID="${st}"`);
  if (mergeAcross) attrs.push(`ss:MergeAcross="${mergeAcross}"`);
  if (formula) attrs.push(`ss:Formula="${xmlEscape(formula)}"`);
  const a = attrs.length ? ` ${attrs.join(' ')}` : '';
  if (v === undefined || v === null || v === '') return `<Cell${a}/>`;
  if (typeof v === 'number') return Number.isFinite(v) ? `<Cell${a}><Data ss:Type="Number">${v}</Data></Cell>` : `<Cell${a}/>`;
  return `<Cell${a}><Data ss:Type="String">${xmlEscape(String(v))}</Data></Cell>`;
}

/** The R1C1 line-total formula: (Count + Extra) × Price × (1 + Markup/100) + (Count + Extra) × (Labor + Equipment). */
export function lineTotalFormula(f: NonNullable<ExportDoc['formula']>, idx: (key: string) => number): string | undefined {
  const col = (k: string | undefined): number => (k ? idx(k) : 0);
  const qty = col(f.qty);
  const price = col(f.unitCost);
  if (!qty || !price || !col(f.total)) return undefined;
  const n = col(f.extra) ? `(RC${qty}+RC${col(f.extra)})` : `RC${qty}`;
  let out = `=${n}*RC${price}`;
  if (col(f.markup)) out += `*(1+RC${col(f.markup)}/100)`;
  const per = [f.labor, f.equipment].map(col).filter((c) => c > 0).map((c) => `RC${c}`);
  if (per.length) out += `+${n}*${per.length > 1 ? `(${per.join('+')})` : per[0]}`;
  return out;
}

/** Summary amounts use the input columns only. SUMPRODUCT ignores the text
 * group headings and blank inputs on subtotal rows, even on very long lists. */
function summaryFormula(doc: ExportDoc, idx: (key: string) => number, first: number, last: number, i: number): string | undefined {
  const f = doc.formula;
  const kind = doc.totals[i].kind;
  if (!f || !kind) return undefined;
  if (kind === 'grand') return i ? `=SUM(R[-${i}]C:R[-1]C)` : undefined;
  if (kind === 'tax') {
    const material = doc.totals.findIndex((t) => t.kind === 'material');
    return material >= 0 && Number.isFinite(f.taxRate) ? `=R[${material - i}]C*${f.taxRate}/100` : undefined;
  }
  if (last < first) return '=0';
  const range = (key?: string): string => {
    const c = key && idx(key);
    return c ? `R${first}C${c}:R${last}C${c}` : '';
  };
  const qty = range(f.qty);
  const price = range(f.unitCost);
  // Preserve the original amount when an essential input has been omitted.
  // Hidden prices must stay out of the workbook.
  if (!qty || (!price && (kind === 'material' || kind === 'markup'))) return undefined;
  const rate = kind === 'material' ? price : range(f[kind]);
  if (!rate) return '=0';
  const factors = kind === 'markup' ? `${price},${rate}` : rate;
  const products = [qty, range(f.extra)].filter(Boolean).map((n) => `SUMPRODUCT(${n},${factors})`);
  return kind === 'markup' ? `=(${products.join('+')})/100` : `=${products.join('+')}`;
}

/** The list as an Excel 2003 XML Spreadsheet. */
export function toExcelXml(doc: ExportDoc, created = new Date()): string {
  const cols = doc.columns;
  const idx = (key: string): number => cols.findIndex((c) => c.key === key) + 1;
  const f = doc.formula;
  const totalCol = f ? idx(f.total) : 0;
  const lineFormula = f ? lineTotalFormula(f, idx) : undefined;
  const labelCol = labelIndex(doc);
  const out: string[] = [];
  out.push('<?xml version="1.0" encoding="UTF-8"?>');
  out.push('<?mso-application progid="Excel.Sheet"?>');
  out.push(
    '<Workbook xmlns="urn:schemas-microsoft-com:office:spreadsheet" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel" xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet" xmlns:html="http://www.w3.org/TR/REC-html40">',
  );
  out.push(
    ` <DocumentProperties xmlns="urn:schemas-microsoft-com:office:office"><Title>${xmlEscape(doc.title)}</Title><Created>${created.toISOString().replace(/\.\d+Z$/, 'Z')}</Created></DocumentProperties>`,
  );
  out.push(' <Styles>');
  out.push('  <Style ss:ID="Default" ss:Name="Normal"><Alignment ss:Vertical="Top"/><Font ss:FontName="Calibri" ss:Size="11"/></Style>');
  out.push('  <Style ss:ID="title"><Font ss:FontName="Calibri" ss:Size="15" ss:Bold="1"/></Style>');
  out.push('  <Style ss:ID="sub"><Font ss:FontName="Calibri" ss:Size="10" ss:Color="#6F6C63"/></Style>');
  out.push(
    '  <Style ss:ID="head"><Alignment ss:Vertical="Center" ss:WrapText="1"/><Borders><Border ss:Position="Bottom" ss:LineStyle="Continuous" ss:Weight="1"/></Borders><Font ss:FontName="Calibri" ss:Size="11" ss:Bold="1" ss:Color="#FFFFFF"/><Interior ss:Color="#3B3A36" ss:Pattern="Solid"/></Style>',
  );
  out.push('  <Style ss:ID="cat"><Font ss:FontName="Calibri" ss:Size="11" ss:Bold="1"/><Interior ss:Color="#EFEDE6" ss:Pattern="Solid"/></Style>');
  for (const t of ['number', 'money', 'percent'] as const) out.push(`  <Style ss:ID="${t}"><NumberFormat ss:Format="${XL_FORMATS[t]}"/></Style>`);
  out.push(
    `  <Style ss:ID="subtotal"><Borders><Border ss:Position="Top" ss:LineStyle="Continuous" ss:Weight="1"/></Borders><Font ss:FontName="Calibri" ss:Size="11" ss:Bold="1"/><NumberFormat ss:Format="${XL_FORMATS.money}"/></Style>`,
  );
  out.push('  <Style ss:ID="subtotalLabel"><Borders><Border ss:Position="Top" ss:LineStyle="Continuous" ss:Weight="1"/></Borders><Font ss:FontName="Calibri" ss:Size="11" ss:Bold="1"/></Style>');
  out.push(`  <Style ss:ID="sum"><NumberFormat ss:Format="${XL_FORMATS.money}"/></Style>`);
  out.push(`  <Style ss:ID="grand"><Font ss:FontName="Calibri" ss:Size="12" ss:Bold="1"/><NumberFormat ss:Format="${XL_FORMATS.money}"/></Style>`);
  out.push('  <Style ss:ID="grandLabel"><Font ss:FontName="Calibri" ss:Size="12" ss:Bold="1"/></Style>');
  out.push(' </Styles>');
  out.push(` <Worksheet ss:Name="${xmlEscape(sheetName(doc.sheet ?? 'Materials List'))}">`);
  out.push('  <Table>');
  for (const c of cols) out.push(`   <Column ss:Width="${Math.round((c.width ?? (c.type === 'text' ? 18 : 11)) * 5.6)}"/>`);
  let rowNo = 0;
  const row = (cells: string[], height?: number): void => {
    rowNo += 1;
    out.push(`   <Row${height ? ` ss:Height="${height}"` : ''}>${cells.join('')}</Row>`);
  };
  row([xlCell(doc.title, null, 'title')], 21);
  for (const s of doc.subtitle ?? []) row([xlCell(s, null, 'sub')]);
  row([]);
  row(cols.map((c) => xlCell(c.label, null, 'head')), 18);
  const headerRow = rowNo;
  for (const g of doc.groups) {
    row([xlCell(g.title, null, 'cat', undefined, cols.length - 1)]);
    const first = rowNo + 1;
    for (const r of g.rows) {
      row(cols.map((c) => xlCell(r[c.key], c, undefined, lineFormula && cols[totalCol - 1] === c ? lineFormula : undefined)));
    }
    const n = rowNo - first + 1;
    if (totalCol > 0 && n > 0) {
      const cells = cols.map((c, i) => {
        if (i + 1 === totalCol) return xlCell(g.subtotal ?? 0, c, 'subtotal', `=SUM(R[-${n}]C:R[-1]C)`);
        if (i === labelCol) return xlCell(`${g.title} subtotal`, null, 'subtotalLabel');
        return xlCell(undefined, null, 'subtotalLabel');
      });
      row(cells);
    }
  }
  if (doc.totals.length) {
    const last = rowNo;
    const valueCol = totalCol || Math.max(2, cols.length);
    const label = labelCol + 1 === valueCol ? 0 : labelCol;
    row([]);
    for (const [index, t] of doc.totals.entries()) {
      const formula = summaryFormula(doc, idx, headerRow + 1, last, index);
      const cells = Array.from({ length: Math.max(valueCol, cols.length) }, (_, i) => {
        if (i + 1 === valueCol) return xlCell(t.value, null, t.strong ? 'grand' : 'sum', formula);
        if (i === label) return xlCell(t.label, null, t.strong ? 'grandLabel' : undefined);
        return '<Cell/>';
      });
      row(cells);
    }
  }
  if (doc.footnote) {
    row([]);
    row([xlCell(doc.footnote, null, 'sub')]);
  }
  out.push('  </Table>');
  out.push('  <WorksheetOptions xmlns="urn:schemas-microsoft-com:office:excel">');
  out.push('   <PageSetup><Layout x:Orientation="Landscape"/><Header x:Margin="0.3"/><Footer x:Margin="0.3"/></PageSetup>');
  out.push('   <FitToPage/><Print><FitWidth>1</FitWidth><FitHeight>0</FitHeight><ValidPrinterInfo/></Print>');
  out.push(`   <FreezePanes/><FrozenNoSplit/><SplitHorizontal>${headerRow}</SplitHorizontal><TopRowBottomPane>${headerRow}</TopRowBottomPane><ActivePane>2</ActivePane>`);
  out.push('  </WorksheetOptions>');
  out.push(' </Worksheet>');
  out.push('</Workbook>');
  return out.join('\n') + '\n';
}

// ---------------------------------------------------------------------------
// HTML

export function htmlEscape(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&#39;');
}

function fmtCell(v: CellValue, type: ExportColumn['type']): string {
  if (v === undefined || v === null || v === '') return '';
  if (typeof v !== 'number') return htmlEscape(String(v));
  if (!Number.isFinite(v)) return '';
  if (type === 'money') return v.toLocaleString('en-US', { style: 'currency', currency: 'USD' });
  if (type === 'percent') return `${round(v, 2)}%`;
  return v.toLocaleString('en-US', { maximumFractionDigits: 2 });
}

/** A standalone, print-ready HTML page of the list (landscape, header repeated on every page). */
export function toHtml(doc: ExportDoc): string {
  const cols = doc.columns;
  const num = (c: ExportColumn): boolean => c.type !== 'text';
  const totalIdx = doc.formula ? cols.findIndex((c) => c.key === doc.formula!.total) : cols.length - 1;
  const labelSpan = Math.max(1, cols.findIndex(num));
  const parts: string[] = [];
  parts.push('<!doctype html>');
  parts.push('<html lang="en"><head><meta charset="utf-8">');
  parts.push(`<title>${htmlEscape(doc.title)}</title>`);
  parts.push(`<style>
@page { size: landscape; margin: 12mm; }
* { box-sizing: border-box; }
body { font: 10.5px/1.35 "Segoe UI", system-ui, -apple-system, sans-serif; color: #2a2925; margin: 24px; }
h1 { font-size: 18px; margin: 0 0 2px; }
.sub { color: #6f6c63; margin: 0; }
table { width: 100%; border-collapse: collapse; margin-top: 14px; }
thead { display: table-header-group; }
th { text-align: left; font-weight: 600; background: #3b3a36; color: #fff; padding: 5px 6px; white-space: nowrap; }
td { padding: 3px 6px; border-bottom: 1px solid #ebe8e0; vertical-align: top; }
td.n, th.n { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
tr.cat td { background: #efede6; font-weight: 600; border-bottom: 1px solid #dedbd2; padding-top: 6px; }
tr.subtotal td { font-weight: 600; border-top: 1px solid #b9b5ab; border-bottom: 0; padding-bottom: 8px; }
tr { page-break-inside: avoid; }
.totals { margin: 16px 0 0 auto; border-collapse: collapse; width: auto; min-width: 280px; }
.totals td { border: 0; padding: 3px 6px; }
.totals tr.strong td { font-size: 13px; font-weight: 700; border-top: 2px solid #2a2925; padding-top: 6px; }
.foot { color: #6f6c63; margin-top: 18px; font-size: 9.5px; }
@media print { body { margin: 0; } }
</style></head><body>`);
  parts.push(`<h1>${htmlEscape(doc.title)}</h1>`);
  for (const s of doc.subtitle ?? []) parts.push(`<p class="sub">${htmlEscape(s)}</p>`);
  parts.push('<table><thead><tr>');
  for (const c of cols) parts.push(`<th${num(c) ? ' class="n"' : ''}>${htmlEscape(c.label)}</th>`);
  parts.push('</tr></thead><tbody>');
  for (const g of doc.groups) {
    parts.push(`<tr class="cat"><td colspan="${cols.length}">${htmlEscape(g.title)}</td></tr>`);
    for (const r of g.rows) {
      parts.push('<tr>');
      for (const c of cols) parts.push(`<td${num(c) ? ' class="n"' : ''}>${fmtCell(r[c.key], c.type)}</td>`);
      parts.push('</tr>');
    }
    if (g.subtotal !== undefined && totalIdx >= 0) {
      parts.push(`<tr class="subtotal"><td colspan="${labelSpan}">${htmlEscape(g.title)} subtotal</td>`);
      for (let i = labelSpan; i < cols.length; i++) parts.push(`<td class="n">${i === totalIdx ? fmtCell(g.subtotal, 'money') : ''}</td>`);
      parts.push('</tr>');
    }
  }
  parts.push('</tbody></table>');
  if (doc.totals.length) {
    parts.push('<table class="totals"><tbody>');
    for (const t of doc.totals) parts.push(`<tr${t.strong ? ' class="strong"' : ''}><td>${htmlEscape(t.label)}</td><td class="n">${fmtCell(t.value, 'money')}</td></tr>`);
    parts.push('</tbody></table>');
  }
  if (doc.footnote) parts.push(`<p class="foot">${htmlEscape(doc.footnote)}</p>`);
  parts.push('</body></html>');
  return parts.join('\n');
}

// ---------------------------------------------------------------------------
// Price list CSV

export interface PriceRow {
  code: string;
  description?: string;
  unit?: EstimateUnit;
  unitCost?: number;
  labor?: number;
  equipment?: number;
  markup?: number;
  waste?: number;
  supplier?: string;
  manufacturer?: string;
  notes?: string;
}

export const PRICE_HEADER = ['code', 'description', 'unit', 'unitCost', 'labor', 'equipment', 'markup', 'waste', 'supplier', 'manufacturer', 'notes'];

export function priceListToCSV(rows: PriceRow[]): string {
  const lines = [delimitedRow(PRICE_HEADER)];
  for (const r of rows) lines.push(delimitedRow([r.code, r.description, r.unit, r.unitCost, r.labor, r.equipment, r.markup, r.waste, r.supplier, r.manufacturer, r.notes]));
  return lines.join('\r\n') + '\r\n';
}

const UNIT_SYNONYMS: Record<string, EstimateUnit> = {
  each: 'ea',
  pc: 'ea',
  pcs: 'ea',
  piece: 'ea',
  'sq ft': 'sf',
  sqft: 'sf',
  'ft2': 'sf',
  'lin ft': 'lf',
  ft: 'lf',
  'sq yd': 'sy',
  'cu yd': 'cy',
  gallon: 'gal',
  gallons: 'gal',
  hour: 'hr',
  hours: 'hr',
  square: 'sq',
  squares: 'sq',
};

export function parseUnit(text: string): EstimateUnit | undefined {
  const t = text.trim().toLowerCase();
  if ((ESTIMATE_UNITS as string[]).includes(t)) return t as EstimateUnit;
  return UNIT_SYNONYMS[t];
}

const HEADER_KEYS: Record<string, keyof PriceRow> = {
  code: 'code',
  sku: 'code',
  'item code': 'code',
  description: 'description',
  desc: 'description',
  item: 'description',
  name: 'description',
  unit: 'unit',
  uom: 'unit',
  units: 'unit',
  unitcost: 'unitCost',
  'unit cost': 'unitCost',
  price: 'unitCost',
  'price/unit': 'unitCost',
  cost: 'unitCost',
  material: 'unitCost',
  labor: 'labor',
  labour: 'labor',
  'labor/unit': 'labor',
  'labor cost': 'labor',
  equipment: 'equipment',
  'equipment cost': 'equipment',
  supplier: 'supplier',
  vendor: 'supplier',
  manufacturer: 'manufacturer',
  brand: 'manufacturer',
  markup: 'markup',
  'markup %': 'markup',
  '% markup': 'markup',
  waste: 'waste',
  'waste %': 'waste',
  'extra %': 'waste',
  notes: 'notes',
  note: 'notes',
  comment: 'notes',
};

/**
 * Read a price list (code, description, unit, unitCost, labor[, markup,
 * waste, notes]). A header row is recognised by its names; without one the
 * columns are taken in that order. Returns plan.costs entries by code.
 */
const FORBIDDEN_KEYS = new Set(['__proto__', 'constructor', 'prototype']);

export function parsePriceListCSV(text: string): { entries: Record<string, CostEntry>; count: number; skipped: number } {
  const rows = parseDelimited(text);
  const entries: Record<string, CostEntry> = {};
  let count = 0;
  let skipped = 0;
  if (!rows.length) return { entries, count, skipped };
  // Without a header: the columns of the original price list (code, description, unit, unitCost, labor, markup, waste, notes).
  let map: (keyof PriceRow | undefined)[] = ['code', 'description', 'unit', 'unitCost', 'labor', 'markup', 'waste', 'notes'];
  const head = rows[0].map((c) => c.trim().toLowerCase().replace(/\s+/g, ' '));
  if (head.some((c) => HEADER_KEYS[c] === 'code')) {
    map = head.map((c) => HEADER_KEYS[c] ?? HEADER_KEYS[c.replace(/[^a-z %/]/g, '').trim()]);
    rows.shift();
  }
  for (const r of rows) {
    const e: CostEntry = {};
    let code = '';
    r.forEach((cell, i) => {
      const k = map[i];
      const v = cell.trim();
      if (!k || v === '') return;
      if (k === 'code') code = v.replace(/^'/, '');
      else if (k === 'description') e.description = v.replace(/^'/, '');
      else if (k === 'notes' || k === 'supplier' || k === 'manufacturer') e[k] = v.replace(/^'/, '');
      else if (k === 'unit') {
        const u = parseUnit(v);
        if (u) e.unit = u;
      } else {
        const n = parseNumber(v);
        if (n !== null) e[k] = n;
      }
    });
    if (!code || FORBIDDEN_KEYS.has(code) || (e.unitCost === undefined && e.labor === undefined && e.equipment === undefined && e.markup === undefined && e.waste === undefined && !e.notes && !e.supplier && !e.manufacturer)) {
      skipped += 1;
      continue;
    }
    entries[code] = e;
    count += 1;
  }
  return { entries, count, skipped };
}
