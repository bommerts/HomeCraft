// Column and Soffit tools (toolbar group "Structure", Build > Structure):
// pick a style in the Properties panel, click to place it. Placement follows
// the library's rules (backs onto a nearby wall) and the new object is fitted
// to the ceiling and kept fitted (see fit.ts).

import type { App } from '../../core/app';
import { DrawingBuilder, frame } from '../../core/drawing';
import { drawObjectSymbol, placement } from '../../core/catalog';
import { newId, type PlacedObject } from '../../core/model';
import { catalog, registerTool, type CatalogItem } from '../../core/registry';
import { formatLength } from '../../core/units';
import { COLUMN_IDS, SOFFIT_IDS } from './columns';

interface PlaceState {
  itemId: string;
  rotation: number;
  preview: PlacedObject | null;
  ok: boolean;
}

function normAngle(a: number): number {
  const TAU = Math.PI * 2;
  let r = a % TAU;
  if (r > Math.PI) r -= TAU;
  if (r <= -Math.PI) r += TAU;
  return Math.abs(r) < 1e-9 ? 0 : r;
}

/** R / Shift+R rotate while placing only with the classic hotkey preset (Chief's keymap has no R). */
const classicKeys = (app: App): boolean => app.prefs?.get('hotkeyPreset') === 'classic';

function placeTool(opts: { id: string; label: string; order: number; icon: string; ids: string[]; noun: string }): void {
  const st: PlaceState = { itemId: opts.ids[0], rotation: 0, preview: null, ok: true };
  const item = (): CatalogItem | undefined => catalog.get(st.itemId) ?? catalog.get(opts.ids[0]);
  const update = (app: App, p: { x: number; y: number }): void => {
    const it = item();
    if (!it) return;
    const r = placement(app, it, p, st.rotation);
    st.preview = r.o;
    st.ok = r.ok;
  };
  registerTool({
    id: opts.id,
    label: opts.label,
    group: 'structure',
    menu: 'Build/Structure',
    order: opts.order,
    icon: opts.icon,
    cursor: 'copy',
    hint: (app) => `Click to place a ${item()?.name ?? opts.noun}. Near a wall it backs onto the wall.${classicKeys(app) ? ' R rotates 90°.' : ''} Esc ends.`,
    deactivate() {
      st.preview = null;
    },
    pointerMove(app, e) {
      update(app, e.snap({ walls: false }).point);
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        app.setTool('select');
        return;
      }
      const it = item();
      if (!it) return;
      const r = placement(app, it, e.snap({ walls: false }).point, st.rotation);
      if (!r.ok) {
        app.ui.toast(`${it.name} must be placed against a wall.`);
        return;
      }
      const o: PlacedObject = { ...r.o, id: newId('obj') };
      app.store.commit((d) => d.objects.push(o));
    },
    keyDown(app, e) {
      if (e.key === 'Escape') {
        app.setTool('select');
        return true;
      }
      if ((e.key === 'r' || e.key === 'R') && !e.ctrlKey && !e.metaKey && !e.altKey && classicKeys(app)) {
        st.rotation = normAngle(st.rotation + (e.shiftKey ? -Math.PI / 2 : Math.PI / 2));
        if (st.preview) update(app, { x: st.preview.x, y: st.preview.y });
        return true;
      }
      return false;
    },
    overlay(_app, d) {
      const o = st.preview;
      if (!o) return;
      const sub = new DrawingBuilder('overlay');
      try {
        drawObjectSymbol(sub, o, catalog.get(o.catalogId));
      } catch {
        drawObjectSymbol(sub, o, undefined);
      }
      for (const p of sub.prims) {
        p.layer = 'overlay';
        d.add(p);
      }
      const local = frame({ x: o.x, y: o.y }, o.rotation);
      const w = o.width / 2;
      const h = o.depth / 2;
      d.polygon([local({ x: -w, y: -h }), local({ x: w, y: -h }), local({ x: w, y: h }), local({ x: -w, y: h })], {
        fill: st.ok ? 'rgba(47,125,225,0.12)' : 'rgba(194,65,45,0.15)',
        stroke: { color: st.ok ? '#2f7de1' : '#c2412d', dash: [5, 3] },
      });
    },
    idleProps(app) {
      const it = item();
      const options = opts.ids.map((id) => catalog.get(id)).filter((x): x is CatalogItem => !!x);
      return [
        {
          title: `New ${opts.noun}s`,
          fields: [
            {
              kind: 'select',
              label: 'Style',
              value: st.itemId,
              options: options.map((x) => ({ value: x.id, label: x.name })),
              set: (v) => {
                st.itemId = v;
                st.preview = null;
                app.ui.refreshPanels();
              },
            },
            ...(it ? [{ kind: 'info' as const, label: 'Size', value: `${formatLength(it.width)} × ${formatLength(it.depth)}` }] : []),
            {
              kind: 'info',
              label: 'Height',
              value: opts.noun === 'column' ? 'Floor to ceiling' : `Bottom at ${formatLength(it?.elevation ?? 0)}, up to the ceiling`,
            },
            {
              kind: 'button',
              label: classicKeys(app) ? 'Rotate 90° (R)' : 'Rotate 90°',
              run: () => {
                st.rotation = normAngle(st.rotation + Math.PI / 2);
                if (st.preview) update(app, { x: st.preview.x, y: st.preview.y });
                app.editor.requestDraw();
              },
            },
            { kind: 'button', label: 'Done (Esc)', run: () => app.setTool('select') },
          ],
        },
      ];
    },
  });
}

placeTool({
  id: 'column',
  label: 'Column',
  order: 51,
  noun: 'column',
  ids: COLUMN_IDS,
  icon: '<svg viewBox="0 0 16 16"><rect x="4" y="4" width="8" height="8" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1"/></svg>',
});

placeTool({
  id: 'soffit',
  label: 'Soffit',
  order: 52,
  noun: 'soffit',
  ids: SOFFIT_IDS,
  icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="4.5" width="13" height="7" fill="none" stroke="currentColor" stroke-width="1.2" stroke-dasharray="2.4 1.4"/><path d="M1.5 4.5l13 7M14.5 4.5l-13 7" stroke="currentColor" stroke-width="0.8" stroke-dasharray="2 1.4"/></svg>',
});
