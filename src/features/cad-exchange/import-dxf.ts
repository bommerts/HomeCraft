// File > Import > DXF or DWG: read the file (DWG through the ODA File
// Converter on the desktop), then the Import Drawing dialog: units, target
// floor, placement, content and layers. The drawing is stored once in
// plan.cadData and placed as an undoable 'cad-import' entity.

import type { App } from '../../core/app';
import { primBounds } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import { formatLength } from '../../core/units';
import { includedShapes, shapeExtents, toCadData, type CadData } from './cad-model';
import { paperSafe } from './color';
import { decodeDxf, DxfError, parseDxf, type DxfDocument } from './dxf-parser';
import { dwgAvailable, dwgToDxf, showDwgHelp } from './dwg';
import { busy, el, formDialog, note, sections } from './form';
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

/** File > Import > DXF or DWG… */
export async function importCad(app: App): Promise<void> {
  const f = await app.files.open(FILTERS, true);
  if (!f?.data) return;
  let bytes: Uint8Array = new Uint8Array(f.data);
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

export async function importDialog(app: App, doc: DxfDocument, fileName: string): Promise<boolean> {
  const counts = new Map<string, number>();
  for (const s of doc.shapes) counts.set(s.layer, (counts.get(s.layer) ?? 0) + 1);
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
    layers: new Set(layers.filter((l) => l.on && !l.frozen).map((l) => l.name)),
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
    width: '520px',
    build(host, refresh) {
      const head = el('div', 'cadx-summary');
      head.append(el('strong', '', fileName));
      head.append(el('span', 'muted', ` · ${version} · ${total.toLocaleString()} entities · ${layers.length} layers`));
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
            { kind: 'info', label: 'Size', value: `${size} (${shapes.length.toLocaleString()} entities)` },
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
          ],
        },
      ]);
      if (far) host.append(note('The drawing is far from the plan origin; consider placing it next to the house.', 'warn'));

      // Layers
      const box = el('div', 'cadx-layers-box');
      const bar = el('div', 'cadx-layers-bar');
      bar.append(el('span', 'cadx-layers-title', `Layers (${st.layers.size} of ${layers.length})`));
      const all = el('button', 'cadx-link', 'All');
      all.type = 'button';
      all.addEventListener('click', () => {
        for (const l of layers) st.layers.add(l.name);
        refresh();
      });
      const none = el('button', 'cadx-link', 'None');
      none.type = 'button';
      none.addEventListener('click', () => {
        st.layers.clear();
        refresh();
      });
      bar.append(all, none);
      box.append(bar);
      const list = el('div', 'cadx-layer-list cadx-scroll');
      for (const l of layers) {
        const row = el('label', 'cadx-layer-row');
        const cb = el('input');
        cb.type = 'checkbox';
        cb.checked = st.layers.has(l.name);
        cb.addEventListener('keydown', (ev) => ev.stopPropagation());
        cb.addEventListener('change', () => {
          if (cb.checked) st.layers.add(l.name);
          else st.layers.delete(l.name);
          refresh();
        });
        const sw = el('span', 'cadx-swatch');
        sw.style.background = paperSafe(l.color);
        const name = el('span', 'cadx-layer-name', l.name);
        name.title = l.name;
        const tags = [!l.on ? 'off' : '', l.frozen ? 'frozen' : ''].filter(Boolean).join(', ');
        if (tags) name.append(el('span', 'muted', ` (${tags})`));
        row.append(cb, sw, name, el('span', 'cadx-layer-count', (counts.get(l.name) ?? 0).toLocaleString()));
        list.append(row);
      }
      box.append(list);
      host.append(box);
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
  const dataId = newId('cadd');
  const { data, origin } = toCadData(doc, dataId, fileName, { units: units(), layers: st.layers, text: st.text, fills: st.fills, points: st.points });
  if (!data.shapes.length) {
    app.ui.toast('Nothing to import with these options.', 'error');
    return false;
  }
  placeCadData(app, data, st.levelId, placementPoint(app, st.placement, st.levelId, origin), fileName.replace(/\.(dxf|dwg)$/i, ''));
  app.ui.toast(`Imported ${(data.count ?? data.shapes.length).toLocaleString()} entities from ${fileName}`, 'success');
  return true;
}

/** Store linework and place it on a level (one undo step for the placement); selects it. */
export function placeCadData(app: App, data: CadData, levelId: string, at: Vec2, name: string): string {
  app.store.mutateWithoutHistory((d) => {
    d.cadData = { ...(d.cadData ?? {}), [data.id]: data };
  });
  const id = newId('cad');
  app.store.commit((d) => {
    d.cadImports = [...(d.cadImports ?? []), { id, levelId, src: data.id, name, x: at.x, y: at.y, rotation: 0, scale: 1 }];
  });
  app.setLevel(levelId);
  app.setTool('select');
  app.select({ type: 'cad-import', id });
  app.editor.fitToPlan();
  return id;
}
