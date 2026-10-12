// The export dialogs: DXF/DWG (File > Export > DXF/DWG), 3D model, plan
// image and 3D image.

import type { App } from '../../core/app';
import type { Prim } from '../../core/drawing';
import { layers as layerRegistry } from '../../core/registry';
import { formatLength, isMetric } from '../../core/units';
import { DXF_VERSIONS, DxfWriter, type DxfVersion } from './dxf-writer';
import { DWG_VERSIONS, dwgAvailable, dxfToDwg, showDwgHelp } from './dwg';
import { DEFAULT_EXPORT_3D, export3D, exportSize, FORMATS_3D, OBJ_UNITS, type Export3DOptions, type Format3D, type ObjUnit } from './export3d';
import { busy, formDialog, note, planBaseName, sections } from './form';
import { IMAGE_FORMATS, planImageLayout, render3DImage, renderPlanImage, view3dSize, type ImageFormat } from './image-export';
import { CAD_UNITS, type CadUnit } from './units';

async function failed(app: App, title: string, err: unknown): Promise<void> {
  console.error(err);
  await app.ui.dialog({ title, body: err instanceof Error ? err.message : String(err) });
}

// ---------------------------------------------------------------------------
// DXF / DWG

/** Drawing scales for things sized on screen (text, symbols): px per plan inch at 96 dpi. */
const DRAWING_SCALES = [
  { id: '96', label: '1/8" = 1\'-0" (1:96)', zoom: 1 },
  { id: '64', label: '3/16" = 1\'-0" (1:64)', zoom: 1.5 },
  { id: '48', label: '1/4" = 1\'-0" (1:48)', zoom: 2 },
  { id: '24', label: '1/2" = 1\'-0" (1:24)', zoom: 4 },
  { id: '50', label: '1:50', zoom: 96 / 50 },
  { id: '100', label: '1:100', zoom: 0.96 },
  { id: '200', label: '1:200', zoom: 0.48 },
];

const dxfState = {
  floors: 'current' as 'current' | 'all',
  units: null as CadUnit | null,
  scale: '48',
  fills: true,
  patterns: true,
  format: 'dxf' as 'dxf' | 'dwg',
  dxfVersion: 'AC1015' as DxfVersion,
  dwgVersion: 'ACAD2018',
  /** Chief's "Export AutoCAD Index Colors" (else RGB true colours). */
  aci: true,
};

/** DXF layer name for a display-list primitive. */
function layerName(p: Prim): string {
  return (p as Prim & { dxfLayer?: string }).dxfLayer ?? layerRegistry.get(p.layer)?.name ?? p.layer;
}

/** Write the plan as DXF text. */
export function planToDxf(
  app: App,
  opts: { floors: 'current' | 'all'; layerSetId?: string; units: CadUnit; zoom: number; fills: boolean; patterns: boolean; version?: DxfVersion; trueColor?: boolean },
): { text: string; count: number } {
  const w = new DxfWriter({ units: opts.units, zoom: opts.zoom, fills: opts.fills, patterns: opts.patterns, version: opts.version, trueColor: opts.trueColor });
  const levels = opts.floors === 'all' ? app.store.data.levels : [app.level()];
  for (const lv of levels) {
    const prims = app.editor.buildDisplayList(lv.id, { print: true, layerSetId: opts.layerSetId, zoom: opts.zoom });
    w.addPrims(prims, (p) => (opts.floors === 'all' ? `${lv.name} - ${layerName(p)}` : layerName(p)));
  }
  return { text: w.toString(), count: w.count };
}

/**
 * File > Export > Export Drawing: `floors` presets the Floors choice
 * (Current View… exports the current floor, All Floors… every floor).
 */
export async function exportDxfDialog(app: App, floors?: 'current' | 'all'): Promise<void> {
  const st = dxfState;
  if (floors) st.floors = floors;
  st.units ??= isMetric() ? 'mm' : 'in';
  const plan = app.store.data;
  let layerSet = plan.activeLayerSet;
  const desktopDwg = await dwgAvailable(app);
  const r = await formDialog(app, {
    title: st.floors === 'all' ? 'Export Drawing – All Floors' : 'Export Drawing – Current View',
    width: '470px',
    build(host, refresh) {
      sections(host, [
        {
          title: 'Drawing',
          fields: [
            {
              kind: 'select',
              label: 'Floors',
              value: st.floors,
              options: [
                { value: 'current', label: `Current floor (${app.level().name})` },
                { value: 'all', label: 'All floors (layers named per floor)' },
              ],
              set: (v) => {
                st.floors = v as 'current' | 'all';
                refresh();
              },
            },
            {
              kind: 'select',
              label: 'Layer set',
              value: layerSet,
              options: plan.layerSets.map((s) => ({ value: s.id, label: s.name })),
              set: (v) => (layerSet = v),
            },
            {
              kind: 'select',
              label: 'Units',
              value: st.units!,
              options: CAD_UNITS.filter((u) => u.id !== 'yd').map((u) => ({ value: u.id, label: u.label })),
              set: (v) => (st.units = v as CadUnit),
            },
            {
              kind: 'select',
              label: 'Text scale',
              value: st.scale,
              options: DRAWING_SCALES.map((s) => ({ value: s.id, label: s.label })),
              set: (v) => (st.scale = v),
            },
            { kind: 'checkbox', label: 'Export Filled Areas (solid hatches)', value: st.fills, set: (v) => (st.fills = v) },
            { kind: 'checkbox', label: 'Export Pattern Lines', value: st.patterns, set: (v) => (st.patterns = v) },
            {
              kind: 'checkbox',
              label: 'Export AutoCAD Index Colors',
              value: st.aci,
              set: (v) => {
                st.aci = v;
                refresh();
              },
            },
          ],
        },
        {
          title: 'File',
          fields: [
            {
              kind: 'select',
              label: 'Format',
              value: st.format,
              options: [
                { value: 'dxf', label: 'DXF (ASCII)' },
                { value: 'dwg', label: desktopDwg ? 'DWG (via ODA File Converter)' : 'DWG (needs the ODA File Converter)' },
              ],
              set: (v) => {
                st.format = v as 'dxf' | 'dwg';
                refresh();
              },
            },
            st.format === 'dwg'
              ? {
                  kind: 'select' as const,
                  label: 'AutoCAD version',
                  value: st.dwgVersion,
                  options: DWG_VERSIONS.map((v) => ({ value: v.id, label: v.label })),
                  set: (v: string) => (st.dwgVersion = v),
                }
              : {
                  kind: 'select' as const,
                  label: 'AutoCAD version',
                  value: st.aci ? st.dxfVersion : 'AC1018',
                  options: DXF_VERSIONS.filter((v) => st.aci || v.id === 'AC1018').map((v) => ({ value: v.id, label: v.label })),
                  set: (v: string) => (st.dxfVersion = v as DxfVersion),
                },
          ],
        },
      ]);
      host.append(note('Text and symbols sized on screen are written at the chosen drawing scale; walls, rooms and objects are always full size. Plan y runs up in the file, as in AutoCAD.'));
      if (!st.aci) host.append(note('Colours are written as RGB true colours (AutoCAD 2004 or later); black and white lines stay AutoCAD colour 7.'));
      if (st.format === 'dwg' && !desktopDwg) host.append(note('DWG export needs the desktop app with the free ODA File Converter installed. DXF opens in AutoCAD and every other CAD program.', 'warn'));
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'export', label: 'Export', primary: true },
    ],
  });
  if (r !== 'export') return;
  if (st.format === 'dwg' && !desktopDwg) {
    await showDwgHelp(app, 'export');
    return;
  }
  const zoom = DRAWING_SCALES.find((s) => s.id === st.scale)?.zoom ?? 2;
  const { text, count } = planToDxf(app, {
    floors: st.floors,
    layerSetId: layerSet,
    units: st.units!,
    zoom,
    fills: st.fills,
    patterns: st.patterns,
    // DWG goes through an AutoCAD 2004 DXF; the converter writes the chosen version.
    version: st.format === 'dwg' ? 'AC1018' : st.dxfVersion,
    trueColor: !st.aci,
  });
  if (!count) {
    app.ui.toast('Nothing to export: the floor is empty in this layer set.', 'error');
    return;
  }
  const base = `${planBaseName(app)}${st.floors === 'all' ? '' : ` - ${app.level().name}`}`;
  try {
    if (st.format === 'dwg') {
      const bytes = await busy(app, 'Converting to DWG with the ODA File Converter…', () => dxfToDwg(app, text, st.dwgVersion));
      const saved = await app.files.save(`${base}.dwg`, bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer, [{ name: 'AutoCAD drawing', extensions: ['dwg'] }]);
      if (saved) app.ui.toast(`Exported ${count.toLocaleString()} entities to DWG`, 'success');
    } else {
      const saved = await app.files.save(`${base}.dxf`, text, [{ name: 'AutoCAD DXF', extensions: ['dxf'] }]);
      if (saved) app.ui.toast(`Exported ${count.toLocaleString()} entities to DXF`, 'success');
    }
  } catch (err) {
    await failed(app, "Couldn't export the drawing", err);
  }
}

// ---------------------------------------------------------------------------
// 3D model

const opts3d: Export3DOptions = { ...DEFAULT_EXPORT_3D };

const FORMAT_NOTES: Record<Format3D, string> = {
  glb: 'Metres, Y up, with textures. Opens in Blender, three.js, Windows 3D Viewer, Unreal and Unity.',
  gltf: 'Metres, Y up, a single JSON file with embedded textures.',
  dae: 'Inches, with materials and textures. SketchUp imports it natively (File › Import › COLLADA); unzip the archive first.',
  obj: 'Materials in an MTL file, textures in the archive. Widely supported; choose the units your program expects.',
  '3ds': '3D Studio mesh, Z up, with material colours. Opens in 3ds Max, Blender, Revit and older programs.',
  dxf: 'Every triangle as a 3DFACE, Z up, one layer per floor and layer, coloured by material. Opens in AutoCAD and other CAD programs.',
  stl: 'Binary STL in millimetres, Z up, sitting on the print bed. Geometry only (no colours).',
  usdz: 'Metres, for AR Quick Look on iPhone and iPad (open the file from Files or Messages).',
};

/** 3D DXF can be saved as DWG through the ODA File Converter (Chief: 3D DWG/DXF). */
const dxf3dFile = { as: 'dxf' as 'dxf' | 'dwg', version: 'ACAD2018' };

export async function export3DDialog(app: App): Promise<void> {
  const o = opts3d;
  app.view3d.ensureBuilt();
  const desktopDwg = await dwgAvailable(app);
  const r = await formDialog(app, {
    title: 'Export 3D Model',
    width: '470px',
    build(host, refresh) {
      // The size of exactly what the Include options export.
      const size = exportSize(app, o);
      const fields = [];
      if (o.format === 'stl') {
        fields.push({
          kind: 'select' as const,
          label: 'Model scale',
          value: String(o.stlScale),
          options: [1, 24, 48, 50, 96, 100, 200].map((n) => ({ value: String(n), label: n === 1 ? 'Full size (1:1)' : `1:${n}` })),
          set: (v: string) => {
            o.stlScale = Number(v);
            refresh();
          },
        });
        if (size) {
          const mm = (inches: number): string => `${Math.round((inches * 25.4) / o.stlScale)} mm`;
          fields.push({ kind: 'info' as const, label: 'Print size', value: `${mm(size.x)} × ${mm(size.z)} × ${mm(size.y)} high` });
        }
      }
      if (o.format === 'obj' || o.format === 'dxf' || o.format === '3ds') {
        fields.push({
          kind: 'select' as const,
          label: 'Units',
          value: o.objUnits,
          options: OBJ_UNITS.map((u) => ({ value: u.id, label: u.label })),
          set: (v: string) => (o.objUnits = v as ObjUnit),
        });
      }
      if (o.format === 'dxf') {
        fields.push({
          kind: 'select' as const,
          label: 'Save as',
          value: dxf3dFile.as,
          options: [
            { value: 'dxf', label: 'DXF (ASCII)' },
            { value: 'dwg', label: desktopDwg ? 'DWG (via ODA File Converter)' : 'DWG (needs the ODA File Converter)' },
          ],
          set: (v: string) => {
            dxf3dFile.as = v as 'dxf' | 'dwg';
            refresh();
          },
        });
        if (dxf3dFile.as === 'dwg')
          fields.push({
            kind: 'select' as const,
            label: 'AutoCAD version',
            value: dxf3dFile.version,
            options: DWG_VERSIONS.map((v) => ({ value: v.id, label: v.label })),
            set: (v: string) => (dxf3dFile.version = v),
          });
      }
      if (o.format === 'obj' || o.format === 'dae') {
        const model = o.format === 'obj' ? '.obj and .mtl' : '.dae';
        fields.push({
          kind: 'select' as const,
          label: 'Save as',
          value: o.objZip ? 'zip' : 'files',
          options: [
            { value: 'zip', label: `One .zip with the ${model} and textures` },
            { value: 'files', label: o.format === 'obj' ? 'Separate .obj and .mtl files (colours only)' : 'The .dae file alone (colours only)' },
          ],
          set: (v: string) => (o.objZip = v === 'zip'),
        });
      }
      sections(host, [
        {
          title: 'Format',
          fields: [
            {
              kind: 'select',
              label: 'Format',
              value: o.format,
              options: FORMATS_3D.map((f) => ({ value: f.id, label: f.label })),
              set: (v) => {
                o.format = v as Format3D;
                refresh();
              },
            },
            ...fields,
          ],
        },
        {
          title: 'Include',
          fields: [
            { kind: 'checkbox', label: 'Terrain, site and plants', value: o.terrain, set: (v) => ((o.terrain = v), refresh()) },
            { kind: 'checkbox', label: 'Furniture, fixtures and cabinets', value: o.furniture, set: (v) => ((o.furniture = v), refresh()) },
            { kind: 'checkbox', label: 'Roof', value: o.roof, set: (v) => ((o.roof = v), refresh()) },
            { kind: 'checkbox', label: 'Visible 3D layers only', value: o.visibleOnly, set: (v) => ((o.visibleOnly = v), refresh()) },
            { kind: 'checkbox', label: `Current floor only (${app.level().name})`, value: o.currentFloorOnly, set: (v) => ((o.currentFloorOnly = v), refresh()) },
          ],
        },
      ]);
      host.append(note(FORMAT_NOTES[o.format]));
      if (o.format === 'dxf' && dxf3dFile.as === 'dwg' && !desktopDwg) host.append(note('DWG export needs the desktop app with the free ODA File Converter installed.', 'warn'));
      host.append(size ? note(`Model size: ${formatLength(size.x)} × ${formatLength(size.z)} × ${formatLength(size.y)} high.`) : note('Nothing to export with these options.', 'warn'));
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'export', label: 'Export', primary: true },
    ],
  });
  if (r !== 'export') return;
  const toDwg = o.format === 'dxf' && dxf3dFile.as === 'dwg';
  if (toDwg && !desktopDwg) {
    await showDwgHelp(app, 'export');
    return;
  }
  const base = planBaseName(app);
  try {
    const result = await busy(app, 'Preparing the 3D model…', () => export3D(app, { ...o }, base));
    if (toDwg) {
      const dxf = result.files[0];
      const bytes = await busy(app, 'Converting to DWG with the ODA File Converter…', () => dxfToDwg(app, String(dxf.data), dxf3dFile.version));
      result.files = [{ ext: 'dwg', data: bytes, filter: { name: 'AutoCAD drawing', extensions: ['dwg'] } }];
    }
    let saved = 0;
    for (const f of result.files) {
      const data = f.data instanceof Uint8Array ? (f.data.buffer.slice(f.data.byteOffset, f.data.byteOffset + f.data.byteLength) as ArrayBuffer) : f.data;
      if (await app.files.save(`${base}.${f.ext}`, data, [f.filter])) saved++;
      else break;
    }
    if (saved) app.ui.toast(`Exported ${result.triangles.toLocaleString()} triangles (${FORMATS_3D.find((f) => f.id === o.format)?.label})`, 'success');
  } catch (err) {
    await failed(app, "Couldn't export the 3D model", err);
  }
}

// ---------------------------------------------------------------------------
// Images

const planImg = { format: 'png' as ImageFormat, scale: 2, area: 'floor' as 'floor' | 'view' };

export async function exportPlanImageDialog(app: App): Promise<void> {
  let levelId = app.levelId;
  let layerSet = app.store.data.activeLayerSet;
  const r = await formDialog(app, {
    title: 'Export Plan Image',
    width: '440px',
    build(host, refresh) {
      const L = planImageLayout(app, { levelId, layerSetId: layerSet, format: planImg.format, scale: planImg.scale, area: planImg.area });
      sections(host, [
        {
          title: 'Image',
          fields: [
            {
              kind: 'select',
              label: 'Floor',
              value: levelId,
              options: app.store.data.levels.map((l) => ({ value: l.id, label: l.name })),
              set: (v) => {
                levelId = v;
                refresh();
              },
            },
            {
              kind: 'select',
              label: 'Area',
              value: planImg.area,
              options: [
                { value: 'floor', label: 'Entire floor (1/4" = 1\'-0" at 1×)' },
                { value: 'view', label: 'Current plan view' },
              ],
              set: (v) => {
                planImg.area = v as 'floor' | 'view';
                refresh();
              },
            },
            {
              kind: 'select',
              label: 'Layer set',
              value: layerSet,
              options: app.store.data.layerSets.map((s) => ({ value: s.id, label: s.name })),
              set: (v) => {
                layerSet = v;
                refresh();
              },
            },
            {
              kind: 'select',
              label: 'Resolution',
              value: String(planImg.scale),
              options: [1, 2, 4].map((n) => ({ value: String(n), label: `${n}×` })),
              set: (v) => {
                planImg.scale = Number(v);
                refresh();
              },
            },
            {
              kind: 'select',
              label: 'Format',
              value: planImg.format,
              options: IMAGE_FORMATS.map((f) => ({ value: f.id, label: f.label })),
              set: (v) => (planImg.format = v as ImageFormat),
            },
            { kind: 'info', label: 'Size', value: L ? `${Math.round(L.width * L.scale)} × ${Math.round(L.height * L.scale)} px` : 'This floor is empty' },
          ],
        },
      ]);
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'export', label: 'Export', primary: true },
    ],
  });
  if (r !== 'export') return;
  try {
    const blob = await busy(app, 'Rendering the plan…', () => renderPlanImage(app, { levelId, layerSetId: layerSet, ...planImg }));
    const fmt = IMAGE_FORMATS.find((f) => f.id === planImg.format)!;
    const level = app.store.level(levelId)?.name ?? 'Plan';
    const saved = await app.files.save(`${planBaseName(app)} - ${level}.${fmt.ext}`, blob, [{ name: fmt.label, extensions: [fmt.ext] }]);
    if (saved) app.ui.toast('Plan image exported', 'success');
  } catch (err) {
    await failed(app, "Couldn't export the image", err);
  }
}

const img3d = { format: 'png' as ImageFormat, size: 'view2' };

export async function export3DImageDialog(app: App): Promise<void> {
  const v = view3dSize(app);
  const view = v.w > 0 && v.h > 0 ? v : { w: 1600, h: 1000 };
  const sizes = [
    { id: 'view1', label: `Current view (${view.w} × ${view.h})`, w: view.w, h: view.h },
    { id: 'view2', label: `Current view ×2 (${view.w * 2} × ${view.h * 2})`, w: view.w * 2, h: view.h * 2 },
    { id: 'view4', label: `Current view ×4 (${Math.min(8192, view.w * 4)} × ${Math.min(8192, view.h * 4)})`, w: view.w * 4, h: view.h * 4 },
    { id: 'hd', label: 'HD 1920 × 1080', w: 1920, h: 1080 },
    { id: '4k', label: '4K 3840 × 2160', w: 3840, h: 2160 },
    { id: 'square', label: 'Square 2048 × 2048', w: 2048, h: 2048 },
  ];
  const r = await formDialog(app, {
    title: 'Export 3D Image',
    width: '420px',
    build(host) {
      sections(host, [
        {
          title: 'Image',
          fields: [
            { kind: 'select', label: 'Size', value: img3d.size, options: sizes.map((s) => ({ value: s.id, label: s.label })), set: (x) => (img3d.size = x) },
            { kind: 'select', label: 'Format', value: img3d.format, options: IMAGE_FORMATS.map((f) => ({ value: f.id, label: f.label })), set: (x) => (img3d.format = x as ImageFormat) },
          ],
        },
      ]);
      host.append(note('The image shows the 3D view from its current camera; other sizes keep the camera and fit the new shape.'));
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'export', label: 'Export', primary: true },
    ],
  });
  if (r !== 'export') return;
  const s = sizes.find((x) => x.id === img3d.size) ?? sizes[0];
  try {
    const blob = await busy(app, 'Rendering the 3D view…', () => render3DImage(app, s.w, s.h, img3d.format));
    const fmt = IMAGE_FORMATS.find((f) => f.id === img3d.format)!;
    const saved = await app.files.save(`${planBaseName(app)} - 3D.${fmt.ext}`, blob, [{ name: fmt.label, extensions: [fmt.ext] }]);
    if (saved) app.ui.toast('3D image exported', 'success');
  } catch (err) {
    await failed(app, "Couldn't export the image", err);
  }
}
