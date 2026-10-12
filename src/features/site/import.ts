// File > Import > Terrain Data [M p.1341]: survey points from CSV, TXT or
// XYZ files (x, y, z per line; P,N,E,Z,D point files; GPS-style columns)
// become elevation points, with column and unit mapping, an option to move
// the data to the house, and an option to fit the terrain perimeter around
// it. The parser is pure (tested); the dialog previews the count and range.

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import { registerCommand } from '../../core/registry';
import { formatArea, formatLength, isMetric } from '../../core/units';
import { ensureSiteLevel, formatElev } from './common';
import { houseBounds } from './field';
import { ensureTerrain, TERRAIN_REF } from './terrain';
import { bboxOf } from './terrain-math';

export interface ParsedTable {
  rows: number[][];
  header: string[] | null;
  columns: number;
  delimiter: string;
  skipped: number;
}

export type ImportUnit = 'ft' | 'usft' | 'in' | 'm' | 'mm';

export const UNIT_INCHES: Record<ImportUnit, number> = { ft: 12, usft: 12.0000240000480001, in: 1, m: 1 / 0.0254, mm: 1 / 25.4 };

const isNum = (s: string): boolean => /^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(s.trim());

/** Split a text table: comma, tab, semicolon or whitespace separated; a header row is kept by name. */
export function parseTable(text: string): ParsedTable {
  const lines = text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith('#') && !l.startsWith('//'));
  const sample = lines.slice(0, 20).join('\n');
  const delimiter = sample.includes('\t') ? '\t' : sample.includes(',') ? ',' : sample.includes(';') ? ';' : ' ';
  const split = (l: string): string[] => (delimiter === ' ' ? l.split(/\s+/) : l.split(delimiter)).map((c) => c.trim().replace(/^"(.*)"$/, '$1'));
  let header: string[] | null = null;
  const rows: number[][] = [];
  let skipped = 0;
  let columns = 0;
  for (const [i, line] of lines.entries()) {
    const cells = split(line);
    const nums = cells.map((c) => (isNum(c) ? Number(c) : NaN));
    const numeric = nums.filter((n) => Number.isFinite(n)).length;
    if (i === 0 && numeric < Math.min(3, cells.length)) {
      header = cells;
      columns = Math.max(columns, cells.length);
      continue;
    }
    if (numeric < 3) {
      skipped += 1;
      continue;
    }
    rows.push(nums);
    columns = Math.max(columns, cells.length);
  }
  return { rows, header, columns, delimiter, skipped };
}

/** Which columns hold x (easting), y (northing) and z (elevation). */
export function guessColumns(t: ParsedTable): { x: number; y: number; z: number } {
  const names = (t.header ?? []).map((h) => h.toLowerCase().replace(/[^a-z]/g, ''));
  const find = (...keys: string[]): number => names.findIndex((n) => keys.includes(n));
  const hx = find('x', 'easting', 'east', 'e', 'lon', 'longitude');
  const hy = find('y', 'northing', 'north', 'n', 'lat', 'latitude');
  const hz = find('z', 'elevation', 'elev', 'el', 'height', 'h', 'alt', 'altitude');
  if (hx >= 0 && hy >= 0 && hz >= 0) return { x: hx, y: hy, z: hz };
  // Numeric columns in the first rows.
  const numericCols: number[] = [];
  for (let c = 0; c < t.columns; c++) if (t.rows.slice(0, 20).every((r) => Number.isFinite(r[c]))) numericCols.push(c);
  // P,N,E,Z(,D): a whole-number point id first, then northing, easting, elevation.
  if (numericCols.length >= 4 && numericCols[0] === 0 && t.rows.slice(0, 20).every((r) => Number.isInteger(r[0]))) return { x: numericCols[2], y: numericCols[1], z: numericCols[3] };
  return { x: numericCols[0] ?? 0, y: numericCols[1] ?? 1, z: numericCols[2] ?? 2 };
}

export interface ImportOptions {
  x: number;
  y: number;
  z: number;
  unit: ImportUnit;
  /** y values are northings (north is up in the plan, i.e. negative plan y). */
  northUp: boolean;
  /** Move the data so its centre sits on this plan point (null = keep the coordinates). */
  centerOn: Vec2 | null;
}

/** Elevation points in plan inches. */
export function tableToPoints(t: ParsedTable, o: ImportOptions): { p: Vec2; z: number }[] {
  const k = UNIT_INCHES[o.unit];
  const raw = t.rows
    .filter((r) => Number.isFinite(r[o.x]) && Number.isFinite(r[o.y]) && Number.isFinite(r[o.z]))
    .map((r) => ({ p: { x: r[o.x] * k, y: (o.northUp ? -r[o.y] : r[o.y]) * k }, z: r[o.z] * k }));
  if (!raw.length || !o.centerOn) return raw;
  const b = bboxOf(raw.map((r) => r.p));
  const dx = o.centerOn.x - (b.minX + b.maxX) / 2;
  const dy = o.centerOn.y - (b.minY + b.maxY) / 2;
  return raw.map((r) => ({ p: { x: Math.round((r.p.x + dx) * 100) / 100, y: Math.round((r.p.y + dy) * 100) / 100 }, z: Math.round(r.z * 100) / 100 }));
}

// ---------------------------------------------------------------------------
// Dialog

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

async function importTerrainData(app: App): Promise<void> {
  const file = await app.files.open([
    { name: 'Terrain data (CSV, TXT, XYZ)', extensions: ['csv', 'txt', 'xyz', 'pts', 'pnezd', 'tsv'] },
    { name: 'All files', extensions: ['*'] },
  ]);
  if (!file?.text) return;
  const table = parseTable(file.text);
  if (!table.rows.length) {
    app.ui.toast(`No x, y, z rows were found in ${file.name}.`, 'error');
    return;
  }
  const guess = guessColumns(table);
  const house = houseBounds(app.store);
  const houseCentre = house ? { x: (house.minX + house.maxX) / 2, y: (house.minY + house.maxY) / 2 } : { x: 0, y: 0 };
  const opts: ImportOptions & { fit: boolean; replace: boolean; linear: boolean; place: 'house' | 'keep' } = {
    ...guess,
    unit: isMetric() ? 'm' : 'ft',
    northUp: true,
    centerOn: null,
    fit: !app.store.data.terrain || app.store.data.terrain.perimeter.length < 3,
    replace: false,
    linear: table.rows.length > 300,
    place: 'house',
  };
  // Survey coordinates far from the plan origin are moved to the house by default.
  const far = table.rows.slice(0, 50).some((r) => Math.abs(r[guess.x]) > 20000 || Math.abs(r[guess.y]) > 20000);
  opts.place = far || !!house ? 'house' : 'keep';
  const r = await app.ui.dialog({
    title: 'Import Terrain Data',
    width: '560px',
    body(host) {
      host.classList.add('site-import');
      host.append(el('p', 'muted', `${file.name}: ${table.rows.length} rows${table.skipped ? `, ${table.skipped} skipped` : ''}, ${table.columns} columns.`));
      const grid = el('div', 'site-import-grid');
      const colName = (c: number): string => (table.header?.[c] ? `${c + 1}: ${table.header[c]}` : `Column ${c + 1}`);
      const select = (label: string, value: string, options: [string, string][], set: (v: string) => void): void => {
        const s = el('select', 'fld-input');
        for (const [v, l] of options) s.append(Object.assign(el('option'), { value: v, textContent: l }));
        s.value = value;
        s.addEventListener('change', () => {
          set(s.value);
          preview();
        });
        s.addEventListener('keydown', (e) => e.stopPropagation());
        grid.append(el('label', 'site-import-label', label), s);
      };
      const cols: [string, string][] = Array.from({ length: table.columns }, (_, c) => [String(c), colName(c)]);
      select('X (easting)', String(opts.x), cols, (v) => (opts.x = Number(v)));
      select('Y (northing)', String(opts.y), cols, (v) => (opts.y = Number(v)));
      select('Z (elevation)', String(opts.z), cols, (v) => (opts.z = Number(v)));
      select(
        'Units',
        opts.unit,
        [
          ['ft', 'Feet'],
          ['usft', 'US survey feet'],
          ['in', 'Inches'],
          ['m', 'Meters'],
          ['mm', 'Millimeters'],
        ],
        (v) => (opts.unit = v as ImportUnit),
      );
      select(
        'Place the points',
        opts.place,
        [
          ['house', house ? 'Centred on the house' : 'Centred on the plan origin'],
          ['keep', 'At their coordinates'],
        ],
        (v) => (opts.place = v as 'house' | 'keep'),
      );
      host.append(grid);
      const check = (label: string, key: 'northUp' | 'fit' | 'replace' | 'linear'): void => {
        const wrap = el('label', 'fld-check');
        const cb = Object.assign(el('input'), { type: 'checkbox', checked: opts[key] });
        cb.addEventListener('change', () => {
          opts[key] = cb.checked;
          preview();
        });
        wrap.append(cb, el('span', undefined, label));
        host.append(wrap);
      };
      check('Y values are northings (north is up in the plan)', 'northUp');
      check('Fit the terrain perimeter around the points', 'fit');
      check('Replace the existing elevation points', 'replace');
      check('Use Linear terrain smoothing (best for dense survey data)', 'linear');
      const info = el('div', 'site-import-preview');
      host.append(info);
      function preview(): void {
        const pts = tableToPoints(table, { ...opts, centerOn: opts.place === 'house' ? houseCentre : null });
        if (!pts.length) {
          info.textContent = 'No complete rows with these columns.';
          return;
        }
        const b = bboxOf(pts.map((q) => q.p));
        let lo = Infinity;
        let hi = -Infinity;
        for (const q of pts) {
          lo = Math.min(lo, q.z);
          hi = Math.max(hi, q.z);
        }
        info.replaceChildren(
          el('div', undefined, `${pts.length} elevation points`),
          el('div', undefined, `Extents: ${formatLength(b.maxX - b.minX)} × ${formatLength(b.maxY - b.minY)} (${formatArea((b.maxX - b.minX) * (b.maxY - b.minY))})`),
          el('div', undefined, `Elevations: ${formatElev(lo)} to ${formatElev(hi)}`),
        );
      }
      preview();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Import', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const pts = tableToPoints(table, { ...opts, centerOn: opts.place === 'house' ? houseCentre : null });
  if (!pts.length) return;
  ensureSiteLevel(app);
  app.store.commit((d) => {
    const t = ensureTerrain(d);
    t.cleared = undefined;
    if (opts.replace) t.points = [];
    for (const q of pts) t.points.push({ id: newId('ep'), p: q.p, z: q.z });
    if (opts.linear) t.smoothing = 'linear';
    if (opts.fit) {
      const b = bboxOf(pts.map((q) => q.p));
      t.perimeter = [
        { x: b.minX, y: b.minY },
        { x: b.maxX, y: b.minY },
        { x: b.maxX, y: b.maxY },
        { x: b.minX, y: b.maxY },
      ];
    }
  });
  app.select(TERRAIN_REF);
  app.editor.fitToPlan();
  app.ui.toast(`${pts.length} elevation points imported from ${file.name}.`, 'success');
}

registerCommand({
  id: 'site.importTerrainData',
  label: 'Terrain Data…',
  menu: 'File/Import',
  order: 60,
  description: 'Import survey points (CSV, TXT or XYZ: x, y, z per line) as elevation points.',
  run: (app) => importTerrainData(app),
});
