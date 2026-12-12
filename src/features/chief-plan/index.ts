// Chief Architect .plan import: File > Import > Import Chief Architect Plan (.plan)...
// and File > Open Plan... (plus drag-and-drop). Reads walls (with wall types and thicknesses),
// floors, doors, windows, mulled units, rooms, cabinets, fixtures, appliances, furniture,
// and electrical items into a new Open Architect plan.

import type { App } from '../../core/app';
import { registerCommand, registerFeature } from '../../core/registry';
import { importChiefPlan, type ChiefImportSummary } from './import';

const CHIEF_FILTERS = [{ name: 'Chief Architect plan', extensions: ['plan'] }];

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

async function showSummary(app: App, fileName: string, s: ChiefImportSummary, nothing: boolean): Promise<void> {
  await app.ui.dialog({
    title: nothing ? 'Nothing to import' : 'Chief Architect Import Summary',
    width: '520px',
    body: (body) => {
      // Reuse the existing .ifc-summary / .ifc-table classes for consistent import summary styling.
      const box = el('div', 'ifc-summary');
      const meta = el('p', 'muted ifc-meta');
      meta.textContent = [fileName, s.product, s.build ? `Build ${s.build}` : ''].filter(Boolean).join(' · ');
      box.append(meta);
      if (nothing) {
        box.append(el('p', '', 'No supported items were found. The current plan was left unchanged.'));
      } else {
        const rows: [string, string][] = [
          ['Floors', String(s.levels)],
          ['Walls', s.wallTypes ? `${s.walls} (${plural(s.wallTypes, 'custom wall type')})` : String(s.walls)],
          ['Doors', String(s.doors)],
          ['Windows', String(s.windows)],
        ];
        if (s.openings) rows.push(['Cased openings', String(s.openings)]);
        if (s.roofPlanes) rows.push(['Roof planes', String(s.roofPlanes)]);
        if (s.stairFlights) rows.push(['Stair flights', String(s.stairFlights)]);
        if (s.landings) rows.push(['Stair landings', String(s.landings)]);
        rows.push(['Named rooms', String(s.rooms)]);
        if (s.cabinets) rows.push(['Cabinets', String(s.cabinets)]);
        if (s.fixtures) rows.push(['Fixtures & furniture', String(s.fixtures)]);
        if (s.electrical) rows.push(['Electrical', String(s.electrical)]);
        if (s.dimensions) rows.push(['Dimension strings', String(s.dimensions)]);
        if (s.lines) rows.push(['CAD shapes', String(s.lines)]);
        if (s.notes) rows.push(['Text notes', String(s.notes)]);
        const h = el('h3', '', 'Imported');
        const t = el('table', 'ifc-table ifc-counts');
        for (const [k, v] of rows) {
          const tr = el('tr');
          tr.append(el('td', '', k), el('td', 'num', v));
          t.append(tr);
        }
        box.append(h, t);
        if (s.rebuiltRoofPlanes || s.rebuiltStairs) {
          const estimates = [];
          if (s.rebuiltRoofPlanes) estimates.push(plural(s.rebuiltRoofPlanes, 'roof plane'));
          if (s.rebuiltStairs) estimates.push(plural(s.rebuiltStairs, 'stair flight'));
          if (s.stairOpenings) estimates.push(plural(s.stairOpenings, 'stair landing opening'));
          box.append(el('h3', '', 'Reconstructed from the drawing'), el('p', '', estimates.join(', ')));
        }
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
      if (!nothing) {
        box.append(
          el(
            'p',
            'muted ifc-note',
            'Your original .plan file stays untouched. Use File > Save to keep this drawing as a .house file.',
          ),
        );
      }
      body.append(box);
    },
    buttons: [{ id: 'ok', label: 'OK', primary: true }],
  });
}

/** Import raw Chief Architect .plan bytes into the active app, confirming discard if needed. */
export async function importChiefPlanBytes(app: App, data: ArrayBuffer | Uint8Array, fileName: string, confirm = true): Promise<boolean> {
  let result: ReturnType<typeof importChiefPlan>;
  try {
    result = importChiefPlan(data);
  } catch (err) {
    console.error(err);
    await app.ui.dialog({
      title: "Couldn't import that Chief Architect file",
      body: err instanceof Error ? err.message : String(err),
    });
    return false;
  }

  const s = result.summary;
  const totalItems = s.walls + s.rooms + s.cabinets + s.fixtures + s.electrical + s.dimensions + s.notes + s.lines +
    s.roofPlanes + s.stairFlights + s.landings;
  if (!totalItems) {
    await showSummary(app, fileName, result.summary, true);
    return false;
  }

  const base = fileName.replace(/\.plan$/i, '');
  const loaded = await app.loadPlan(result.plan, { name: base, confirm, unsaved: true });
  if (!loaded) return false;
  await showSummary(app, fileName, result.summary, false);
  return true;
}

async function importCommand(app: App): Promise<void> {
  const file = await app.files.open(CHIEF_FILTERS, true);
  if (!file || !file.data) return;
  await importChiefPlanBytes(app, file.data, file.name, true);
}

registerCommand({
  id: 'chiefPlan.import',
  label: 'Chief Architect Plan (.plan)…',
  menu: 'File/Import',
  order: 61,
  run: (app) => importCommand(app),
});

registerFeature({
  id: 'chief-plan',
  init() {
    // Command and open/drop integration are registered statically above and wired in main.ts.
  },
});
