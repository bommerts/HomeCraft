// IFC (BIM) exchange: File › Export › IFC… writes the plan as an IFC4 file
// (storeys, walls with material layers, doors and windows in openings,
// spaces, floor slabs, roofs, furnishings); File › Import › IFC… reads an
// IFC2x3/IFC4 file from Revit, ArchiCAD, Vectorworks, BricsCAD... into a new
// plan and reports what was imported and what was skipped.

import './ifc.css';
import './data';
import type { App } from '../../core/app';
import { materialDefs, registerCommand, registerMaterial, registerMigration, type MaterialDef } from '../../core/registry';
import { exportIfc, type IfcExportCounts } from './export';
import { randomUuid } from './guid';
import { importIfc, type IfcImportSummary } from './import';

const IFC_FILTERS = [{ name: 'IFC (BIM) model', extensions: ['ifc'] }];

/** Every plan gets a stable seed for its exported IFC GlobalIds. */
registerMigration((d) => {
  if (typeof d.ifcProjectId !== 'string' || !d.ifcProjectId) d.ifcProjectId = randomUuid();
});

// Simple stand-ins for materials imported wall layers use (the Materials feature supplies textured ones).
const FALLBACK_MATERIALS: Omit<MaterialDef, 'category'>[] = [
  { id: 'brick-red', name: 'Brick (Red)', color: '#9a4a36', roughness: 0.9 },
  { id: 'stone-ledgestone', name: 'Ledgestone', color: '#9b9183', roughness: 0.95 },
  { id: 'stucco-white', name: 'Stucco (White)', color: '#ece8df', roughness: 0.95 },
  { id: 'siding-lap-white', name: 'Lap Siding (White)', color: '#f1efe9', roughness: 0.8 },
  { id: 'drywall', name: 'Drywall', color: '#f2f0ea', roughness: 0.9 },
  { id: 'insulation', name: 'Insulation', color: '#e9c46a', roughness: 1 },
  { id: 'osb', name: 'OSB', color: '#c9a66b', roughness: 0.9 },
  { id: 'plywood', name: 'Plywood', color: '#d2b07a', roughness: 0.85 },
  { id: 'house-wrap', name: 'House Wrap', color: '#e8eef2', roughness: 0.7 },
  { id: 'lumber-spf', name: 'Lumber (SPF)', color: '#d9bc8c', roughness: 0.85 },
  { id: 'block-concrete', name: 'Concrete Block', color: '#a7a49d', roughness: 0.95 },
];
for (const mdef of FALLBACK_MATERIALS) if (!materialDefs.get(mdef.id)) registerMaterial({ category: 'Building', ...mdef });

interface IfcPrefs {
  author: string;
  organization: string;
  spaces: boolean;
  slabs: boolean;
  roofs: boolean;
  objects: boolean;
}

function ifcPrefs(app: App): IfcPrefs {
  const stored = (app.prefs.get('ifc') ?? {}) as Partial<IfcPrefs>;
  return { author: '', organization: '', spaces: true, slabs: true, roofs: true, objects: true, ...stored };
}

function planName(app: App): string {
  const fromPath = app.filePath?.split(/[\\/]/).pop()?.replace(/\.(house|json)$/i, '');
  if (fromPath) return fromPath;
  const fromTitle = document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim();
  return fromTitle && fromTitle !== 'Untitled' ? fromTitle : 'My House';
}

const safeFileName = (s: string): string => s.replace(/[\\/:*?"<>|]+/g, '-').trim() || 'House';

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

function describeCounts(c: IfcExportCounts): string {
  const parts = [plural(c.walls, 'wall'), plural(c.doors, 'door'), plural(c.windows, 'window')];
  if (c.spaces) parts.push(plural(c.spaces, 'space'));
  if (c.roofs) parts.push(plural(c.roofs, 'roof plane'));
  if (c.objects) parts.push(plural(c.objects, 'object'));
  return parts.join(', ');
}

async function exportCommand(app: App): Promise<void> {
  const p = ifcPrefs(app);
  const form = { project: planName(app), ...p };
  const d = app.store.data;
  const walls = d.walls.length;
  const roofs = (d.roofPlanes ?? []).length;
  const r = await app.ui.dialog({
    title: 'Export IFC',
    width: '460px',
    body: (el) => {
      const intro = document.createElement('p');
      intro.className = 'muted';
      intro.textContent = `Writes an IFC4 building model in metres: ${plural(d.levels.length, 'floor')}, ${plural(walls, 'wall')} with their material layers, doors and windows${roofs ? ', roofs' : ''}, and optionally rooms, floor slabs and furniture. Opens in Revit, ArchiCAD, BIM viewers and energy tools.`;
      el.append(intro);
    },
    sections: [
      {
        title: 'Project',
        fields: [
          { kind: 'text', label: 'Project name', value: form.project, set: (v) => (form.project = v) },
          { kind: 'text', label: 'Author', value: form.author, set: (v) => (form.author = v) },
          { kind: 'text', label: 'Organization', value: form.organization, set: (v) => (form.organization = v) },
        ],
      },
      {
        title: 'Include',
        fields: [
          { kind: 'checkbox', label: 'Rooms as spaces (names, areas)', value: form.spaces, set: (v) => (form.spaces = v) },
          { kind: 'checkbox', label: 'Floor slabs under rooms', value: form.slabs, set: (v) => (form.slabs = v) },
          ...(roofs ? [{ kind: 'checkbox' as const, label: 'Roofs', value: form.roofs, set: (v: boolean) => (form.roofs = v) }] : []),
          { kind: 'checkbox', label: 'Furniture and fixtures (as boxes)', value: form.objects, set: (v) => (form.objects = v) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Export', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const { project, ...prefs } = form;
  app.prefs.set('ifc', prefs);
  const name = safeFileName(project || 'House');
  const { text, counts } = exportIfc(app.store, {
    projectName: project || 'House',
    author: form.author,
    organization: form.organization,
    spaces: form.spaces,
    slabs: form.slabs,
    roofs: form.roofs,
    objects: form.objects,
    fileName: `${name}.ifc`,
  });
  const saved = await app.files.save(`${name}.ifc`, text, IFC_FILTERS);
  if (saved) app.ui.toast(`IFC exported: ${describeCounts(counts)}`, 'success');
}

async function importCommand(app: App): Promise<void> {
  const file = await app.files.open(IFC_FILTERS);
  if (!file) return;
  let text = file.text;
  if (text === undefined && file.data) text = new TextDecoder().decode(file.data);
  if (!text) return;
  let result: ReturnType<typeof importIfc>;
  try {
    result = importIfc(text);
  } catch (err) {
    console.error(err);
    await app.ui.dialog({ title: "Couldn't import that IFC file", body: err instanceof Error ? err.message : String(err) });
    return;
  }
  if (!result.summary.walls && !result.summary.rooms && !result.summary.objects) {
    await showSummary(app, file.name, result.summary, true);
    return;
  }
  const base = file.name.replace(/\.ifc$/i, '');
  const loaded = await app.loadPlan(result.plan, { name: base });
  if (!loaded) return;
  await showSummary(app, file.name, result.summary, false);
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

async function showSummary(app: App, fileName: string, s: IfcImportSummary, nothing: boolean): Promise<void> {
  await app.ui.dialog({
    title: nothing ? 'Nothing to import' : 'IFC Import Summary',
    width: '520px',
    body: (body) => {
      const box = el('div', 'ifc-summary');
      const meta = el('p', 'muted ifc-meta');
      meta.textContent = [fileName, s.schema, s.application, s.units].filter(Boolean).join(' · ');
      box.append(meta);
      if (nothing) box.append(el('p', '', 'No walls, rooms or furniture were found that could be imported. The current plan was left unchanged.'));
      else {
        const rows: [string, string][] = [
          ['Floors', String(s.levels)],
          ['Walls', s.wallTypes ? `${s.walls} (${plural(s.wallTypes, 'wall type')})` : String(s.walls)],
          ['Doors', String(s.doors)],
          ['Windows', String(s.windows)],
        ];
        if (s.openings) rows.push(['Cased openings', String(s.openings)]);
        rows.push(['Named rooms', String(s.rooms)]);
        if (s.objects) rows.push(['Furniture', String(s.objects)]);
        const h = el('h3', '', 'Imported');
        const t = el('table', 'ifc-table ifc-counts');
        for (const [k, v] of rows) {
          const tr = el('tr');
          tr.append(el('td', '', k), el('td', 'num', v));
          t.append(tr);
        }
        box.append(h, t);
      }
      if (s.skipped.length) {
        box.append(el('h3', '', 'Not imported'));
        const t = el('table', 'ifc-table');
        for (const k of s.skipped) {
          const tr = el('tr');
          tr.append(el('td', '', k.type), el('td', 'num', String(k.count)), el('td', 'muted', k.reason));
          t.append(tr);
        }
        box.append(t);
      }
      if (s.warnings.length) {
        const ul = el('ul', 'ifc-warnings');
        for (const w of s.warnings) ul.append(el('li', '', w));
        box.append(ul);
      }
      if (!nothing) box.append(el('p', 'muted ifc-note', 'Floors and ceilings are rebuilt from the rooms. Use Build › Roof to add a roof.'));
      body.append(box);
    },
    buttons: [{ id: 'ok', label: 'OK', primary: true }],
  });
}

registerCommand({ id: 'ifc.import', label: 'IFC (BIM)…', menu: 'File/Import', order: 60, run: (app) => importCommand(app) });
registerCommand({ id: 'ifc.export', label: 'IFC (BIM)…', menu: 'File/Export', order: 60, run: (app) => exportCommand(app) });
