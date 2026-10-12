// Wall property sections: "Wall Type" (type, layers, reverse layers; the
// type is also on the General panel), "Pony Wall" (split wall with a lower
// type, Chief's alignments) and the Wall Cap panel's lower wall cap.

import type { App } from '../../core/app';
import type { PlanData, Wall } from '../../core/model';
import type { Field, PropSection } from '../../core/registry';
import type { WallType } from '../../core/shared';
import { formatLength } from '../../core/units';
import { fmtThk, layerSwatch, openWallTypesDialog } from './dialog';
import { ALIGN_LABELS, CAP_HEIGHT, CAP_OVERHANG, canHaveType, defaultType, faceOnSide, findType, isLayeredWall, newPony, PONY_ALIGNS, typeThickness, type PonyAlign, type TypeAuto } from './logic';

function editWall(app: App, id: string, fn: (w: Wall, d: PlanData) => void): void {
  app.store.commit((d) => {
    const w = d.walls.find((x) => x.id === id);
    if (w) fn(w, d);
  });
}

/** Give a wall a type by hand (its thickness follows in the same step, so it isn't taken as a thickness edit). */
export function setWallType(w: Wall, t: WallType): void {
  w.typeId = t.id;
  delete w.typeAuto;
  w.thickness = typeThickness(t);
}

/**
 * "Siding-6 (7 1/4")": the thickness in the active number style, as the
 * Wall Specification's Thickness shows it. Copies made by a thickness edit
 * already carry their thickness in the name.
 */
export const typeLabel = (t: WallType): string => (/\)\s*$/.test(t.name) ? t.name : `${t.name} (${formatLength(typeThickness(t))})`);

function typeOptions(d: PlanData): { value: string; label: string }[] {
  return (d.wallTypes ?? []).map((t) => ({ value: t.id, label: typeLabel(t) }));
}

/** A compact list of the layers, exterior first, with material swatches. */
function layerList(t: WallType): Field {
  return {
    kind: 'custom',
    render(el) {
      const box = document.createElement('div');
      box.className = 'wt-stack';
      const side = (text: string): void => {
        const s = document.createElement('div');
        s.className = 'wt-stack-side';
        s.textContent = text;
        box.append(s);
      };
      side('Exterior');
      t.layers.forEach((l, i) => {
        const row = document.createElement('div');
        row.className = `wt-stack-row${i === t.main ? ' main' : ''}`;
        const sw = document.createElement('span');
        sw.className = 'mat-swatch';
        sw.style.background = l.role === 'air' ? 'repeating-linear-gradient(45deg,#fff 0 3px,#eee 3px 6px)' : layerSwatch(l);
        const name = document.createElement('span');
        name.className = 'wt-stack-name';
        name.textContent = l.role === 'framing' && l.spacing ? `${l.name} @ ${l.spacing}" o.c.${l.insulation ? ', insulated' : ''}` : l.name;
        const thk = document.createElement('span');
        thk.className = 'wt-stack-thk';
        thk.textContent = fmtThk(l.thickness);
        row.append(sw, name, thk);
        row.title = i === t.main ? 'Main layer' : '';
        box.append(row);
      });
      side('Interior');
      el.append(box);
    },
  };
}

export function wallTypeSections(app: App, id: string): PropSection[] | null {
  const w = app.store.wall(id);
  const d = app.store.data;
  if (!w || !d.wallTypes?.length || !canHaveType(w)) return null;
  const t = findType(d, w.typeId);
  const layered = isLayeredWall(w);
  const ext = defaultType(d, 'exterior');
  const int = defaultType(d, 'interior');
  const options: { value: string; label: string }[] = [];
  if (layered) {
    options.push(
      { value: 'auto:position', label: w.typeAuto === 'position' && t ? `Automatic (${t.name})` : 'Automatic (by location)' },
      { value: 'auto:exterior', label: `Exterior default (${ext?.name ?? ''})` },
      { value: 'auto:interior', label: `Interior default (${int?.name ?? ''})` },
    );
  } else options.push({ value: '', label: 'None' });
  options.push(...typeOptions(d));
  const value = w.typeAuto ? `auto:${w.typeAuto}` : (w.typeId ?? '');
  const fields: Field[] = [
    {
      kind: 'select',
      label: 'Wall type',
      value,
      options,
      set: (v) =>
        editWall(app, id, (x, dd) => {
          if (v.startsWith('auto:')) {
            // The normalizer resolves it (and sets the thickness) in this same step.
            x.typeAuto = v.slice(5) as TypeAuto;
            delete x.typeId;
          } else if (!v) {
            delete x.typeId;
            delete x.typeAuto;
          } else {
            const nt = findType(dd, v);
            if (nt) setWallType(x, nt);
          }
        }),
    },
  ];
  if (t) {
    fields.push({ kind: 'info', label: 'Thickness', value: `${formatLength(typeThickness(t))} (${t.layers.length} layer${t.layers.length === 1 ? '' : 's'})` });
    fields.push(layerList(t));
    if (w.extSide) {
      const outward = faceOnSide(w, w.extSide) === 'exterior';
      fields.push({ kind: 'info', label: 'Exterior layer', value: outward ? 'Faces outside' : 'Faces the room (reversed)' });
    }
    fields.push({
      kind: 'button',
      label: 'Reverse Layers',
      run: () =>
        editWall(app, id, (x) => {
          if (x.reverseLayers) delete x.reverseLayers;
          else x.reverseLayers = true;
        }),
    });
  }
  fields.push({ kind: 'button', label: 'Edit Wall Types…', run: () => void openWallTypesDialog(app, w.typeId).then(() => app.ui.refreshPanels()) });
  const sections: PropSection[] = [
    // The type is also on the General panel: it is the setting people change most.
    { title: 'Wall Type', order: 0.5, panel: 'General', fields: [{ ...fields[0] }] },
    { title: 'Wall Type', order: 1, fields },
  ];
  if (layered && t) sections.push(ponySection(app, w, t));
  if (layered && t && w.pony) sections.push(capSection(app, w));
  return sections;
}

function ponySection(app: App, w: Wall, t: WallType): PropSection {
  const d = app.store.data;
  const id = w.id;
  const fields: Field[] = [
    {
      kind: 'checkbox',
      label: 'Pony wall (a different type below the split)',
      value: !!w.pony,
      set: (on) =>
        editWall(app, id, (x, dd) => {
          if (!on) {
            delete x.pony;
            return;
          }
          // Pony Wall Defaults: exterior walls get the default lower type (a stone base), interior ones their own type.
          x.pony = newPony(dd, x);
          if (!findType(dd, x.pony.lowerTypeId)) x.pony.lowerTypeId = t.id;
        }),
    },
  ];
  if (w.pony) {
    const p = w.pony;
    fields.push(
      {
        kind: 'select',
        label: 'Lower wall type',
        value: p.lowerTypeId,
        options: typeOptions(d),
        set: (v) =>
          editWall(app, id, (x) => {
            if (x.pony) x.pony.lowerTypeId = v;
          }),
      },
      {
        kind: 'length',
        label: 'Split height',
        value: p.height,
        min: 1,
        max: Math.max(1, w.height - 1),
        set: (v) =>
          editWall(app, id, (x) => {
            if (x.pony) x.pony.height = v;
          }),
      },
      {
        kind: 'select',
        label: 'Align pony walls at',
        value: p.align ?? 'interior',
        options: PONY_ALIGNS.map((a) => ({ value: a, label: ALIGN_LABELS[a] })),
        set: (v) =>
          editWall(app, id, (x) => {
            if (!x.pony) return;
            if (v === 'interior') delete x.pony.align;
            else x.pony.align = v as PonyAlign;
          }),
      },
    );
  }
  return { title: 'Pony Wall', order: 2, collapsed: !w.pony, fields };
}

/** Wall Cap panel: a cap (water table) over the top of the lower part of a pony wall. */
function capSection(app: App, w: Wall): PropSection {
  const id = w.id;
  return {
    title: 'Lower Wall Cap',
    order: 3,
    panel: 'Wall Cap',
    fields: [
      {
        kind: 'checkbox',
        label: 'Cap over the lower wall',
        value: !!w.pony?.cap,
        set: (on) =>
          editWall(app, id, (x) => {
            if (!x.pony) return;
            if (on) x.pony.cap = true;
            else delete x.pony.cap;
          }),
      },
      { kind: 'info', label: 'Cap', value: `${fmtThk(CAP_HEIGHT)} high, ${fmtThk(CAP_OVERHANG)} past the lower wall's exterior face` },
      {
        kind: 'material',
        label: 'Cap material',
        value: app.store.data.materials[`${id}:cap`] ?? null,
        set: (m) =>
          app.store.commit((d) => {
            if (m) d.materials[`${id}:cap`] = m;
            else delete d.materials[`${id}:cap`];
          }),
      },
    ],
  };
}
