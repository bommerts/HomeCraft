// File > Import > Import Drawing (DWG/DXF): read the file (DWG through the
// ODA File Converter on the desktop), then the Import Drawing dialog: units,
// target floor, placement, content, Layer Mapping and, per layer, import and
// Convert To (Terrain Perimeter, Elevation Data). The drawing is stored once
// in plan.cadData and placed as an undoable 'cad-import' entity; converted
// layers become terrain data in the same undo step.

import type { App } from '../../core/app';
import { primBounds } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { formatLength } from '../../core/units';
import { newTerrain, siteLevelId } from '../site/model';
import { includedShapes, shapeExtents, toCadData, type CadData, type CadImport } from './cad-model';
import { convertTerrain, extentsPerimeter, type ConvertTo, type TerrainImport } from './cad-terrain';
import { fillColor } from './color';
import { decodeDxf, DxfError, parseDxf, type DxfDocument, type DxfShape } from './dxf-parser';
import { dwgAvailable, dwgToDxf, showDwgHelp } from './dwg';
import { busy, el, formDialog, note, sections } from './form';
import { defaultMapping, layerMapOf, mappingCell, mappingFields } from './layer-mapping';
import { CAD_UNITS, detectUnits, inchesPer, unitLabel, type CadUnit } from './units';

const VERSIONS: Record<string, string> = {
  AC1006: 'R10',
  AC1009: 'R11/R12',
  AC1012: 'R13',
  AC1014: 'R14',
  AC1015: 'AutoCAD 2000',
  AC1018: 'AutoCAD 2004',
  AC1021: 'AutoCAD 2007',
  AC1024: 'AutoCAD 2010',
  AC1027: 'AutoCAD 2013',
  AC1032: 'AutoCAD 2018',
};

const FILTERS = [
  { name: 'AutoCAD drawings (DXF, DWG)', extensions: ['dxf', 'dwg'] },
  { name: 'DXF', extensions: ['dxf'] },
  { name: 'DWG', extensions: ['dwg'] },
];

/** DWG files start with their version string (AC1015, AC1032...). */
function looksLikeDwg(bytes: Uint8Array): boolean {
  return bytes.length > 6 && bytes[0] === 65 && bytes[1] === 67 && bytes[2] === 49 && bytes[3] >= 48 && bytes[3] <= 57 && bytes[6] !== 13 && bytes[6] !== 10;
}

async function failed(app: App, err: unknown): Promise<void> {
  await app.ui.dialog({
    title: "Couldn't import that drawing",
    body: err instanceof DxfError || err instanceof Error ? err.message : String(err),
  });
}

/** File > Import > Import Drawing (DWG/DXF)… */
export async function importCad(app: App): Promise<void> {
  const f = await app.files.open(FILTERS, true);
  if (!f?.data) return;
  await importCadFile(app, f.name, new Uint8Array(f.data));
}

/** Is this a drawing file Import Drawing reads (by name)? */
export function isCadFileName(name: string): boolean {
  return /\.(dxf|dwg)$/i.test(name);
}

/**
 * Import a drawing file's bytes (from the file dialog, or a .dxf/.dwg file
 * dropped on the window, as in Chief): read it, then the Import Drawing dialog.
 */
export async function importCadFile(app: App, name: string, data: Uint8Array): Promise<void> {
  const f = { name };
  let bytes: Uint8Array = data;
  const isDwg = /\.dwg$/i.test(f.name) || looksLikeDwg(bytes);
  if (isDwg) {
    if (!(await dwgAvailable(app))) {
      await showDwgHelp(app, 'import');
      return;
    }
    try {
      bytes = await busy(app, `Converting ${f.name} with the ODA File Converter…`, () => dwgToDxf(app, bytes));
    } catch (err) {
      await failed(app, err);
      return;
    }
  }
  let doc: DxfDocument;
  try {
    doc = await busy(app, `Reading ${f.name}…`, () => parseDxf(decodeDxf(bytes)));
  } catch (err) {
    await failed(app, err);
    return;
  }
  if (!doc.shapes.length) {
    await failed(app, new Error('The drawing has nothing that can be imported in model space (2D lines, arcs, text, hatches or blocks).'));
    return;
  }
  await importDialog(app, doc, f.name);
}

type PlacementMode = 'beside' | 'origin' | 'keep';

const count = (n: number, one: string, many: string): string => `${n.toLocaleString()} ${n === 1 ? one : many}`;

/** Bounds of what is already drawn on a level (null when empty). */
function levelBounds(app: App, levelId: string): ReturnType<typeof primBounds> {
  return primBounds(app.editor.buildDisplayList(levelId, { print: true }).filter((p) => p.k !== 'text'));
}

function placementPoint(app: App, mode: PlacementMode, levelId: string, origin: Vec2): Vec2 {
  if (mode === 'keep') return origin;
  if (mode === 'beside') {
    const b = levelBounds(app, levelId);
    if (b) return { x: Math.round(b.maxX + 120), y: Math.round(b.minY) };
  }
  return { x: 0, y: 0 };
}

const CONVERT_LABELS: Record<'' | ConvertTo, string> = { '': 'CAD objects', perimeter: 'Terrain Perimeter', elevation: 'Elevation Data' };

/**
 * The Import Drawing dialog (Chief's Import Drawing Assistant on one page):
 * drawing units, floor and position, content (text, hatches, points,
 * joining lines into polylines), Layer Mapping, and per layer whether it is
 * imported and whether it converts to a Terrain Perimeter or Elevation Data.
 */
export async function importDialog(app: App, doc: DxfDocument, fileName: string): Promise<boolean> {
  const counts = new Map<string, number>();
  const withZ = new Map<string, number>();
  for (const s of doc.shapes) {
    counts.set(s.layer, (counts.get(s.layer) ?? 0) + 1);
    if ((s as { z?: number[] }).z) withZ.set(s.layer, (withZ.get(s.layer) ?? 0) + 1);
  }
  const layers = doc.layers.filter((l) => counts.get(l.name));
  const ext = doc.extents;
  const detected = detectUnits(doc.insunits, doc.measurement, ext ? Math.max(ext.maxX - ext.minX, ext.maxY - ext.minY) : 0);
  const levelHasContent = !!levelBounds(app, app.levelId);
  const st = {
    units: 'auto' as 'auto' | CadUnit,
    levelId: app.levelId,
    placement: (levelHasContent ? 'beside' : 'origin') as PlacementMode,
    text: true,
    fills: true,
    points: false,
    join: true,
    layers: new Set(layers.filter((l) => l.on && !l.frozen).map((l) => l.name)),
    convert: new Map<string, ConvertTo>(),
    mapping: defaultMapping(),
  };
  if (!st.layers.size) for (const l of layers) st.layers.add(l.name);
  const units = (): CadUnit => (st.units === 'auto' ? detected : st.units);
  const version = VERSIONS[doc.version] ?? (doc.version || 'DXF');
  const total = doc.shapes.length;
  const skipped = Object.entries(doc.skipped)
    .sort((a, b) => b[1] - a[1])
    .map(([t, n]) => `${t} ×${n}`)
    .join(', ');

  const result = await formDialog(app, {
    title: 'Import Drawing',
    width: '640px',
    build(host, refresh) {
      const head = el('div', 'cadx-summary');
      head.append(el('strong', '', fileName));
      head.append(el('span', 'muted', ` · ${version} · ${count(total, 'entity', 'entities')} · ${count(layers.length, 'layer', 'layers')}`));
      host.append(head);
      if (skipped) host.append(note(`Not imported: ${skipped}.`));
      if (doc.truncated) host.append(note('This drawing is very large; only the first 400,000 entities were read.', 'warn'));

      const shapes = includedShapes(doc, { units: units(), layers: st.layers, text: st.text, fills: st.fills, points: st.points });
      const e = shapeExtents(shapes);
      const u = inchesPer(units());
      const size = e ? `${formatLength((e.maxX - e.minX) * u)} × ${formatLength((e.maxY - e.minY) * u)}` : '—';
      const far = e && st.placement === 'keep' && Math.max(Math.abs(e.minX), Math.abs(e.maxY)) * u > 12 * 5000;
      sections(host, [
        {
          title: 'Drawing',
          fields: [
            {
              kind: 'select',
              label: 'Drawing units',
              value: st.units,
              options: [{ value: 'auto', label: `Automatic (${unitLabel(detected)})` }, ...CAD_UNITS.map((x) => ({ value: x.id, label: x.label }))],
              set: (v) => {
                st.units = v as 'auto' | CadUnit;
                refresh();
              },
            },
            { kind: 'info', label: 'Size', value: `${size} (${count(shapes.length, 'entity', 'entities')})` },
          ],
        },
        {
          title: 'Placement',
          fields: [
            {
              kind: 'select',
              label: 'Floor',
              value: st.levelId,
              options: app.store.data.levels.map((l) => ({ value: l.id, label: l.name })),
              set: (v) => {
                st.levelId = v;
                refresh();
              },
            },
            {
              kind: 'select',
              label: 'Position',
              value: st.placement,
              options: [
                { value: 'beside', label: 'Next to the house' },
                { value: 'origin', label: 'Top-left corner at the plan origin' },
                { value: 'keep', label: 'Keep the drawing’s coordinates' },
              ],
              set: (v) => {
                st.placement = v as PlacementMode;
                refresh();
              },
            },
          ],
        },
        {
          title: 'Content',
          fields: [
            { kind: 'checkbox', label: 'Text and dimensions text', value: st.text, set: (v) => ((st.text = v), refresh()) },
            { kind: 'checkbox', label: 'Hatches and solid fills', value: st.fills, set: (v) => ((st.fills = v), refresh()) },
            { kind: 'checkbox', label: 'Points', value: st.points, set: (v) => ((st.points = v), refresh()) },
            { kind: 'checkbox', label: 'Join lines with shared end points into polylines', value: st.join, set: (v) => (st.join = v) },
          ],
        },
        { title: 'Layer Mapping', fields: mappingFields(st.mapping, refresh) },
      ]);
      if (far) host.append(note('The drawing is far from the plan origin; consider placing it next to the house.', 'warn'));

      // Layers: import, plan layer, Convert To.
      const box = el('div', 'cadx-layers-box');
      const bar = el('div', 'cadx-layers-bar');
      bar.append(el('span', 'cadx-layers-title', `Layers (${st.layers.size} of ${layers.length} imported)`));
      const all = el('button', 'cadx-link', 'Select All');
      all.type = 'button';
      all.addEventListener('click', () => {
        for (const l of layers) st.layers.add(l.name);
        refresh();
      });
      const none = el('button', 'cadx-link', 'Clear All');
      none.type = 'button';
      none.addEventListener('click', () => {
        st.layers.clear();
        refresh();
      });
      bar.append(all, none);
      box.append(bar);
      const list = el('div', 'cadx-layer-list cadx-scroll cadx-import-list');
      const headRow = el('div', 'cadx-import-row cadx-import-head');
      headRow.append(el('span', ''), el('span', ''), el('span', '', 'Layer'), el('span', 'cadx-layer-count', 'Entities'), el('span', '', 'Plan layer'), el('span', '', 'Convert To'));
      list.append(headRow);
      for (const l of layers) {
        const row = el('div', 'cadx-import-row');
        const cb = el('input');
        cb.type = 'checkbox';
        cb.checked = st.layers.has(l.name);
        cb.title = 'Import this layer';
        cb.addEventListener('keydown', (ev) => ev.stopPropagation());
        cb.addEventListener('change', () => {
          if (cb.checked) st.layers.add(l.name);
          else st.layers.delete(l.name);
          refresh();
        });
        const sw = el('span', 'cadx-swatch');
        sw.style.background = fillColor(l.color); // the layer's own colour, as in AutoCAD's layer list
        const name = el('label', 'cadx-layer-name', l.name);
        name.title = l.name;
        name.addEventListener('click', () => cb.click());
        const tags = [!l.on ? 'off' : '', l.frozen ? 'frozen' : '', withZ.get(l.name) ? 'elevations' : ''].filter(Boolean).join(', ');
        if (tags) name.append(el('span', 'muted', ` (${tags})`));
        const conv = st.convert.get(l.name) ?? '';
        const target = conv ? el('span', 'cadx-map-target muted', 'Terrain') : mappingCell(st.mapping, l.name, refresh);
        const sel = el('select', 'cadx-map-select');
        for (const [v, label] of Object.entries(CONVERT_LABELS)) {
          const o = el('option', '', label);
          o.value = v;
          if (v === conv) o.selected = true;
          sel.append(o);
        }
        sel.title = 'Convert the layer’s lines and points into terrain data';
        sel.addEventListener('keydown', (ev) => ev.stopPropagation());
        sel.addEventListener('change', () => {
          if (sel.value) {
            st.convert.set(l.name, sel.value as ConvertTo);
            st.layers.add(l.name);
          } else st.convert.delete(l.name);
          refresh();
        });
        if (!st.layers.has(l.name)) row.classList.add('cadx-off');
        row.append(cb, sw, name, el('span', 'cadx-layer-count', (counts.get(l.name) ?? 0).toLocaleString()), target, sel);
        list.append(row);
      }
      box.append(list);
      host.append(box);
      const converting = [...st.convert].filter(([n]) => st.layers.has(n));
      if (converting.length) {
        const flat = converting.filter(([n, c]) => c === 'elevation' && !withZ.get(n)).map(([n]) => n);
        host.append(
          note(
            flat.length
              ? `${flat.join(', ')} ${flat.length === 1 ? 'has' : 'have'} no elevations: ${flat.length === 1 ? 'its' : 'their'} lines and points would all be at 0.`
              : 'Converted layers become the plan’s terrain on the first floor (Terrain Perimeter, Elevation Points and Lines); their text and other entities import as CAD.',
            flat.length ? 'warn' : 'muted',
          ),
        );
      }
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'import', label: 'Import', primary: true },
    ],
  });
  if (result !== 'import') return false;
  if (!st.layers.size) {
    app.ui.toast('No layers were selected, so nothing was imported.', 'error');
    return false;
  }
  const opts = { units: units(), layers: st.layers, text: st.text, fills: st.fills, points: st.points, join: st.join };
  const u = inchesPer(opts.units);
  const included = includedShapes(doc, opts);
  // Layers converted to terrain data (Convert To).
  const convert = new Map([...st.convert].filter(([n]) => st.layers.has(n)));
  const identity = convert.size ? convertTerrain(doc, { convert, unit: u, toPlan: (x, y) => ({ x, y }) }, st.layers) : null;
  // The drawing and its terrain data are placed together: extents cover both.
  const ex = shapeExtents(identity ? [...included, ...identity.used] : included) ?? { minX: 0, minY: 0, maxX: 0, maxY: 0 };
  const at = placementPoint(app, st.placement, st.levelId, { x: ex.minX * u, y: -ex.maxY * u });
  let terrain: TerrainImport | null = null;
  let used = new Set<DxfShape>();
  if (identity) {
    const res = convertTerrain(doc, { convert, unit: u, toPlan: (x, y) => ({ x: at.x + (x - ex.minX) * u, y: at.y + (ex.maxY - y) * u }) }, st.layers);
    terrain = res.data;
    used = res.used;
  }
  const cad = toCadData(doc, newId('cadd'), fileName, { ...opts, skip: used, extents: ex }).data;
  const name = fileName.replace(/\.(dxf|dwg)$/i, '');
  const layerMap = layerMapOf(
    st.mapping,
    cad.layers.map((l) => l.name),
  );
  const hasTerrain = !!terrain && (!!terrain.perimeter || terrain.points.length > 0 || terrain.lines.length > 0);
  if (!cad.shapes.length && !hasTerrain) {
    app.ui.toast('Nothing to import with these options.', 'error');
    return false;
  }
  placeCadData(app, cad.shapes.length ? cad : null, st.levelId, at, name, {
    layerMap,
    edit: hasTerrain ? (d) => applyTerrain(d, terrain!) : undefined,
  });
  const parts: string[] = [];
  if (cad.shapes.length) parts.push(`${(cad.count ?? cad.shapes.length).toLocaleString()} entities`);
  if (terrain?.perimeter) parts.push('a terrain perimeter');
  if (terrain?.points.length) parts.push(`${terrain.points.length.toLocaleString()} elevation points`);
  if (terrain?.lines.length) parts.push(`${terrain.lines.length.toLocaleString()} elevation lines`);
  app.ui.toast(`Imported ${parts.join(', ')} from ${fileName}`, 'success');
  return true;
}

/** Add converted terrain data to the plan's terrain (created with Chief's defaults when the plan has none). */
export function applyTerrain(d: PlanData, t: TerrainImport): void {
  const terrain = d.terrain ?? (d.terrain = newTerrain());
  if (t.perimeter) terrain.perimeter = t.perimeter;
  else if (!terrain.perimeter.length) {
    // Chief: a perimeter around the extents of the elevation data (with a little room).
    const rect = extentsPerimeter(t, 12);
    if (rect) terrain.perimeter = rect;
  }
  for (const p of t.points) terrain.points.push({ id: newId('tp'), p: p.p, z: p.z });
  for (const l of t.lines) terrain.lines.push({ id: newId('tl'), pts: l.pts, z: l.z, ...(l.closed ? { closed: true } : {}) });
}

/**
 * Store linework and place it on a level, in one undo step with `edit`
 * (terrain data); selects it. With no linework only `edit` is applied.
 */
export function placeCadData(
  app: App,
  data: CadData | null,
  levelId: string,
  at: Vec2,
  name: string,
  extra: { layerMap?: Record<string, string>; edit?: (d: PlanData) => void } = {},
): string | null {
  if (data) {
    app.store.mutateWithoutHistory((d) => {
      d.cadData = { ...(d.cadData ?? {}), [data.id]: data };
    });
  }
  const id = data ? newId('cad') : null;
  app.store.commit((d) => {
    if (data && id) {
      const imp: CadImport = { id, levelId, src: data.id, name, x: at.x, y: at.y, rotation: 0, scale: 1 };
      if (extra.layerMap) imp.layerMap = extra.layerMap;
      d.cadImports = [...(d.cadImports ?? []), imp];
    }
    extra.edit?.(d);
  });
  app.setLevel(data ? levelId : siteLevelId(app.store.data));
  app.setTool('select');
  if (id) app.select({ type: 'cad-import', id });
  app.editor.fitToPlan();
  return id;
}
