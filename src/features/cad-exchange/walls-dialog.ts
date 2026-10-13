// Convert CAD to Walls dialog: pick an imported drawing and the DXF layers
// holding wall lines, choose double-line pairing or centre lines, see the
// walls previewed on the plan, and create them in one undo step.

import type { App } from '../../core/app';
import { closestOnSegment } from '../../core/geometry';
import { addWallPieces, type Wall } from '../../core/model';
import { registerOverlay } from '../../core/registry';
import { formatLength } from '../../core/units';
import { cadToWalls, DEFAULT_CAD_TO_WALLS, type WallLine } from './cad-to-walls';
import { dataOf, findImport, importsOf } from './cad-entity';
import { segmentsOf, type CadImport } from './cad-model';
import { fillColor } from './color';
import { el, formDialog, note, sections } from './form';

/** Walls previewed on the plan while the dialog is open. */
let preview: { levelId: string; walls: WallLine[] } | null = null;

registerOverlay({
  id: 'cad-to-walls-preview',
  order: 50,
  draw(app, d) {
    if (!preview || preview.levelId !== app.levelId) return;
    for (const w of preview.walls) {
      const dx = w.b.x - w.a.x;
      const dy = w.b.y - w.a.y;
      const L = Math.hypot(dx, dy);
      if (L < 1e-6) continue;
      const n = { x: (-dy / L) * (w.thickness / 2), y: (dx / L) * (w.thickness / 2) };
      d.polygon(
        [
          { x: w.a.x + n.x, y: w.a.y + n.y },
          { x: w.b.x + n.x, y: w.b.y + n.y },
          { x: w.b.x - n.x, y: w.b.y - n.y },
          { x: w.a.x - n.x, y: w.a.y - n.y },
        ],
        { fill: 'rgba(47,125,225,0.45)', stroke: { color: '#2f7de1', width: 1 } },
      );
    }
  },
});

const remembered = {
  mode: DEFAULT_CAD_TO_WALLS.mode as 'pairs' | 'centerlines',
  minThickness: DEFAULT_CAD_TO_WALLS.minThickness,
  maxThickness: DEFAULT_CAD_TO_WALLS.maxThickness,
  bridge: 0,
  hide: false,
};

/** Layers that look like wall layers (A-WALL, WALLS, Mur...), else every visible layer. */
function defaultLayers(imp: CadImport, names: string[]): Set<string> {
  const hidden = new Set(imp.hidden ?? []);
  const visible = names.filter((n) => !hidden.has(n));
  const walls = visible.filter((n) => /wall|mur|wand|muro/i.test(n));
  return new Set(walls.length ? walls : visible);
}

export async function convertCadToWalls(app: App, importId?: string): Promise<void> {
  const plan = app.store.data;
  const candidates = importsOf(plan).filter((i) => i.levelId === app.levelId && dataOf(plan, i));
  let imp = (importId && findImport(plan, importId)) || candidates.find((c) => app.selection.some((r) => r.type === 'cad-import' && r.id === c.id)) || candidates[0];
  if (!imp) {
    await app.ui.dialog({
      title: 'Convert CAD to Walls',
      body: 'There is no imported CAD drawing on this floor. Import one first with File › Import › DXF or DWG, then convert its wall lines.',
    });
    return;
  }
  if (imp.levelId !== app.levelId) app.setLevel(imp.levelId);
  const levelId = imp.levelId;
  const level = app.store.level(levelId)!;
  const s = app.store.data.settings;
  const st = {
    importId: imp.id,
    layers: defaultLayers(imp, dataOf(plan, imp)!.layers.map((l) => l.name)),
    mode: remembered.mode,
    thickness: s.exteriorWallThickness,
    minThickness: remembered.minThickness,
    maxThickness: remembered.maxThickness,
    bridge: remembered.bridge,
    hide: remembered.hide,
  };
  let walls: WallLine[] = [];
  const compute = (): void => {
    const cur = findImport(app.store.data, st.importId);
    const data = cur && dataOf(app.store.data, cur);
    walls =
      cur && data && st.layers.size
        ? cadToWalls(segmentsOf(cur, data, st.layers), {
            mode: st.mode,
            thickness: st.thickness,
            minThickness: Math.min(st.minThickness, st.maxThickness),
            maxThickness: Math.max(st.minThickness, st.maxThickness),
            bridgeGaps: st.bridge,
          })
        : [];
    preview = { levelId, walls };
    app.editor.requestDraw();
    app.editor.drawNow();
  };

  const r = await formDialog(app, {
    title: 'Convert CAD to Walls',
    width: '480px',
    build(host, refresh) {
      compute();
      imp = findImport(app.store.data, st.importId) ?? imp;
      const data = dataOf(app.store.data, imp!)!;
      const counts = new Map<number, number>();
      for (const sh of data.shapes) if (sh.t === 'pl') counts.set(sh.l, (counts.get(sh.l) ?? 0) + 1);
      const update = (fn: () => void): void => {
        fn();
        refresh();
      };
      sections(host, [
        {
          title: 'Source',
          fields: [
            ...(candidates.length > 1
              ? [
                  {
                    kind: 'select' as const,
                    label: 'Drawing',
                    value: st.importId,
                    options: candidates.map((c) => ({ value: c.id, label: c.name })),
                    set: (v: string) =>
                      update(() => {
                        st.importId = v;
                        const ci = findImport(app.store.data, v)!;
                        st.layers = defaultLayers(ci, dataOf(app.store.data, ci)!.layers.map((l) => l.name));
                      }),
                  },
                ]
              : []),
            {
              kind: 'select',
              label: 'Lines are',
              value: st.mode,
              options: [
                { value: 'pairs', label: 'Wall faces (double lines)' },
                { value: 'centerlines', label: 'Wall centre lines (single lines)' },
              ],
              set: (v) => update(() => (st.mode = v as 'pairs' | 'centerlines')),
            },
            ...(st.mode === 'centerlines'
              ? [{ kind: 'length' as const, label: 'Wall thickness', value: st.thickness, min: 0.5, max: 48, set: (v: number) => update(() => (st.thickness = v)) }]
              : [
                  { kind: 'length' as const, label: 'Thinnest wall', value: st.minThickness, min: 0.5, max: 48, set: (v: number) => update(() => (st.minThickness = v)) },
                  { kind: 'length' as const, label: 'Thickest wall', value: st.maxThickness, min: 1, max: 60, set: (v: number) => update(() => (st.maxThickness = v)) },
                ]),
            {
              kind: 'select',
              label: 'Door/window gaps',
              value: String(st.bridge),
              options: [
                { value: '0', label: 'Leave open' },
                ...[36, 48, 72, 96, 120].map((n) => ({ value: String(n), label: `Close gaps up to ${formatLength(n)}` })),
              ],
              set: (v) => update(() => (st.bridge = Number(v))),
            },
            { kind: 'checkbox', label: 'Hide the converted CAD layers afterwards', value: st.hide, set: (v) => (st.hide = v) },
          ],
        },
      ]);
      // Layer picker
      const box = el('div', 'cadx-layers-box');
      const bar = el('div', 'cadx-layers-bar');
      bar.append(el('span', 'cadx-layers-title', 'Layers with wall lines'));
      box.append(bar);
      const list = el('div', 'cadx-layer-list cadx-scroll');
      data.layers.forEach((l, i) => {
        const n = counts.get(i) ?? 0;
        if (!n) return;
        const row = el('label', 'cadx-layer-row');
        const cb = el('input');
        cb.type = 'checkbox';
        cb.checked = st.layers.has(l.name);
        cb.addEventListener('keydown', (e) => e.stopPropagation());
        cb.addEventListener('change', () =>
          update(() => {
            if (cb.checked) st.layers.add(l.name);
            else st.layers.delete(l.name);
          }),
        );
        const sw = el('span', 'cadx-swatch');
        sw.style.background = fillColor(l.color);
        const name = el('span', 'cadx-layer-name', l.name);
        name.title = l.name;
        row.append(cb, sw, name, el('span', 'cadx-layer-count', n.toLocaleString()));
        list.append(row);
      });
      box.append(list);
      host.append(box);
      const total = walls.reduce((sum, w) => sum + Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y), 0);
      host.append(
        walls.length
          ? note(`${walls.length} wall${walls.length === 1 ? '' : 's'} (${formatLength(total)} in all) will be created on ${level.name}, shown in blue on the plan.`, 'ok')
          : note(
              st.mode === 'pairs'
                ? 'No parallel line pairs at wall spacing were found on these layers. Check the layers and wall thickness range, or treat the lines as centre lines.'
                : 'No lines long enough for walls were found on these layers.',
              'warn',
            ),
      );
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'convert', label: 'Convert', primary: true },
    ],
  });
  preview = null;
  app.editor.requestDraw();
  remembered.mode = st.mode;
  remembered.minThickness = st.minThickness;
  remembered.maxThickness = st.maxThickness;
  remembered.bridge = st.bridge;
  remembered.hide = st.hide;
  if (r !== 'convert') return;
  if (!walls.length) {
    app.ui.toast('No walls to create.', 'error');
    return;
  }
  const height = level.height;
  const id = st.importId;
  const layersUsed = [...st.layers];
  const before = app.store.wallsOn(levelId).map((w) => ({ id: w.id, a: { ...w.a }, b: { ...w.b } }));
  app.store.commit((d) => {
    for (const w of walls) addWallPieces(d, levelId, w.a, w.b, w.thickness, height);
    if (st.hide) {
      const cur = d.cadImports?.find((i) => i.id === id);
      if (cur) cur.hidden = [...new Set([...(cur.hidden ?? []), ...layersUsed])];
    }
  });
  app.select(null);
  // The walls the plan has now, not the lines: lines meet at T's as drawn walls do, and walls already there are not doubled.
  const n = newWalls(before, app.store.wallsOn(levelId)).length;
  app.ui.toast(`Created ${n} wall${n === 1 ? '' : 's'} from CAD lines`, 'success');
}

/** The walls in `after` that `before` did not have: a piece cut off a wall that was there is not new. */
export function newWalls<W extends Pick<Wall, 'id' | 'a' | 'b'>>(before: Pick<Wall, 'id' | 'a' | 'b'>[], after: W[]): W[] {
  const ids = new Set(before.map((w) => w.id));
  const along = (w: Pick<Wall, 'a' | 'b'>, o: Pick<Wall, 'a' | 'b'>): boolean => closestOnSegment(w.a, o.a, o.b).d < 0.5 && closestOnSegment(w.b, o.a, o.b).d < 0.5;
  return after.filter((w) => !ids.has(w.id) && !before.some((o) => along(w, o)));
}
