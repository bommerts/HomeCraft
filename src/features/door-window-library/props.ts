// Properties panel for doors, windows and openings: a live elevation
// preview, a style picker grouped by category, size presets, operation
// (swing angle, open %, hardware), glass and lites, arch, casing and sills,
// and the plan label.

import type { App } from '../../core/app';
import { clampOpening, type Opening, type PlanData } from '../../core/model';
import { openingStyles, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { freeOffset } from '../openings/index';
import { elevationSvg } from './elevation';
import { resolve, sideInfo, specFor } from './resolve';
import { defaultRise, sizeCode } from './shapes';
import { sizePresets, specs, traits, type StyleSpec } from './styles';
import {
  ARCH_OPTIONS,
  CASING_OPTIONS,
  DOOR_SILL_OPTIONS,
  GLASS_OPTIONS,
  HARDWARE_OPTIONS,
  LITE_OPTIONS,
  SILL_OPTIONS,
  type ArchType,
  type CasingSpec,
  type CasingStyle,
  type GlassKind,
  type HardwareFinish,
  type LiteStyle,
  type SillTrim,
} from './types';

const find = (d: PlanData, id: string): Opening | undefined => d.openings.find((o) => o.id === id);
const overlap = new Error('overlap');

/** Commit an edit to one opening, keeping it inside its wall and off its neighbours. */
export function editOpening(app: App, id: string, fn: (x: Opening, d: PlanData) => void): void {
  try {
    app.store.commit((d) => {
      const x = find(d, id);
      const w = x && d.walls.find((ww) => ww.id === x.wallId);
      if (!x || !w) return;
      fn(x, d);
      clampOpening(w, x);
      const at = freeOffset(w, d.openings, x.width, x.offset, x.id);
      if (at === null) throw overlap;
      x.offset = at;
    });
  } catch (err) {
    if (err !== overlap) throw err;
    app.ui.toast("There isn't room for that in this wall without overlapping another door or window.", 'error');
    app.ui.refreshPanels();
  }
}

/** Change an opening's style (and kind), adopting the new style's height and sill when the kind changes. */
export function applyStyle(x: Opening, styleId: string): void {
  const s = openingStyles.get(styleId);
  if (!s) return;
  const kindChanged = s.kind !== x.kind;
  x.style = styleId;
  x.kind = s.kind;
  if (kindChanged) {
    x.height = s.defaults.height;
    x.sill = s.defaults.sill;
  }
  if (s.kind === 'door') x.sill = 0;
}

/** Style options grouped by library category (the opening's kind group only). */
function styleGroups(kind: Opening['kind']): Map<string, { id: string; label: string }[]> {
  const kinds = kind === 'window' ? ['window'] : ['door', 'opening'];
  const groups = new Map<string, { id: string; label: string }[]>();
  const all = openingStyles
    .all()
    .filter((s) => kinds.includes(s.kind))
    .sort((a, b) => (a.category ?? '').localeCompare(b.category ?? '') || (a.order ?? 0) - (b.order ?? 0) || a.label.localeCompare(b.label));
  for (const s of all) {
    const cat = s.category ?? (s.kind === 'window' ? 'Windows' : 'Doors');
    const list = groups.get(cat) ?? [];
    list.push({ id: s.id, label: s.label });
    groups.set(cat, list);
  }
  return groups;
}

function groupedSelect(label: string, value: string, groups: Map<string, { id: string; label: string }[]>, set: (v: string) => void): Field {
  return {
    kind: 'custom',
    render(el) {
      const row = document.createElement('div');
      row.className = 'fld dwl-row';
      const lab = document.createElement('label');
      lab.className = 'fld-label';
      lab.textContent = label;
      const sel = document.createElement('select');
      sel.className = 'fld-input';
      for (const [cat, items] of groups) {
        const og = document.createElement('optgroup');
        og.label = cat.replace('/', ' › ');
        for (const it of items) {
          const opt = document.createElement('option');
          opt.value = it.id;
          opt.textContent = it.label;
          og.append(opt);
        }
        sel.append(og);
      }
      sel.value = value;
      sel.addEventListener('keydown', (e) => e.stopPropagation());
      sel.addEventListener('change', () => {
        set(sel.value);
        sel.blur();
      });
      row.append(lab, sel);
      el.append(row);
    },
  };
}

function preview(spec: StyleSpec, o: Opening): Field {
  return {
    kind: 'custom',
    render(el) {
      const box = document.createElement('div');
      box.className = 'dwl-preview';
      box.innerHTML = elevationSvg(spec, o, 220, 120, { floor: true });
      const cap = document.createElement('div');
      cap.className = 'dwl-preview-cap';
      cap.textContent = `${o.labelText?.trim() || sizeCode(o.width, o.height)} · ${formatLength(o.width)} × ${formatLength(o.height)}`;
      box.append(cap);
      el.append(box);
    },
  };
}

const opt = <T extends string>(list: { value: T; label: string }[]): { value: string; label: string }[] => list.map((x) => ({ value: x.value, label: x.label }));

/** The main section (replaces the core 'opening' provider). */
export function mainSection(app: App, o: Opening): PropSection {
  const spec = specFor(o);
  const style = openingStyles.get(o.style ?? '') ?? openingStyles.get(spec.id);
  const label = style?.label ?? spec.label;
  const edit = (fn: (x: Opening) => void): void => editOpening(app, o.id, fn);
  const fam = spec.family;
  const fields: Field[] = [preview(spec, o)];
  fields.push(groupedSelect('Style', style?.id ?? spec.id, styleGroups(o.kind), (id) => edit((x) => applyStyle(x, id))));
  const presets = sizePresets(spec);
  const cur = presets.find(([w, h]) => Math.abs(w - o.width) < 0.01 && Math.abs(h - o.height) < 0.01);
  fields.push({
    kind: 'select',
    label: 'Size preset',
    value: cur ? `${cur[0]}x${cur[1]}` : 'custom',
    options: [
      { value: 'custom', label: cur ? 'Custom…' : `Custom (${sizeCode(o.width, o.height)})` },
      ...presets.map(([w, h]) => ({ value: `${w}x${h}`, label: `${sizeCode(w, h)}  —  ${formatLength(w)} × ${formatLength(h)}` })),
    ],
    set: (v) => {
      if (v === 'custom') return;
      const [w, h] = v.split('x').map(Number);
      edit((x) => {
        x.width = w;
        x.height = h;
      });
    },
  });
  fields.push(
    { kind: 'length', label: 'Width', value: o.width, min: 6, set: (v) => edit((x) => (x.width = v)) },
    { kind: 'length', label: 'Height', value: o.height, min: 6, set: (v) => edit((x) => (x.height = v)) },
  );
  if (o.kind !== 'door') fields.push({ kind: 'length', label: 'Sill height', value: o.sill, min: 0, set: (v) => edit((x) => (x.sill = v)) });
  fields.push({ kind: 'info', label: 'Top of opening', value: formatLength(o.sill + o.height) });
  const flipHinge = (): void => edit((x) => (x.hingeAtB = !x.hingeAtB || undefined));
  const flipSwing = (): void => edit((x) => (x.swingRight = !x.swingRight || undefined));
  if (traits.swings(fam) || fam === 'pocket' || fam === 'barn' || fam === 'sliding') {
    const hingeLabel = fam === 'pocket' ? 'Flip pocket side' : fam === 'barn' ? 'Flip opening direction' : fam === 'sliding' ? 'Flip panels' : 'Change Opening/Hinge Side';
    const rr = resolve(o, spec);
    const symmetric = fam === 'double' || ((fam === 'hinged' || fam === 'pocket') && rr.pair) || (fam === 'bifold' && rr.bifoldPanels === 4) || (fam === 'sliding' && (spec.panels ?? 2) === 3);
    if (!symmetric) fields.push({ kind: 'button', label: hingeLabel, run: flipHinge });
    if (traits.swings(fam) || fam === 'barn') fields.push({ kind: 'button', label: fam === 'barn' ? 'Mount on other face' : 'Change Swing Side', run: flipSwing });
  } else if (fam === 'casement' && (spec.panels ?? 1) === 1) fields.push({ kind: 'button', label: 'Flip hinge side', run: flipHinge });
  fields.push({
    kind: 'button',
    label: 'Swap interior / exterior',
    run: () => edit((x) => (x.reverseSides = !x.reverseSides || undefined)),
  });
  fields.push({ kind: 'button', label: `Delete ${label.toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() });
  return { title: label, order: 0, fields };
}

/** The library's extra sections. */
export function extraSections(app: App, o: Opening): PropSection[] {
  const spec = specFor(o);
  const r = resolve(o, spec);
  const fam = spec.family;
  const edit = (fn: (x: Opening) => void): void => editOpening(app, o.id, fn);
  const out: PropSection[] = [];

  // Operation
  const op: Field[] = [];
  if (traits.swings(fam)) {
    op.push({ kind: 'angle', label: fam === 'bifold' ? 'Fold angle (3D)' : 'Open angle (3D)', value: r.openAngle, set: (v) => edit((x) => (x.openAngle = Math.max(0, Math.min(fam === 'bifold' ? 90 : 180, v)))) });
  }
  if (traits.slides(fam)) op.push({ kind: 'number', label: 'Open (3D)', value: r.openPct, min: 0, max: 100, step: 5, unit: '%', set: (v) => edit((x) => (x.openPct = v)) });
  if (traits.hasHardware(fam)) {
    op.push({ kind: 'select', label: 'Hardware', value: r.hardware, options: opt(HARDWARE_OPTIONS), set: (v) => edit((x) => (x.hardware = v as HardwareFinish)) });
  }
  if (traits.projects(fam)) {
    op.push({ kind: 'length', label: 'Projection', value: r.bayDepth, min: 4, max: 48, set: (v) => edit((x) => (x.bayDepth = v)) });
    if (fam === 'bow') op.push({ kind: 'number', label: 'Units', value: r.bowSections, min: 2, max: 12, step: 1, set: (v) => edit((x) => (x.bowSections = Math.round(v))) });
  }
  if (fam === 'garage') op.push({ kind: 'checkbox', label: 'Windows in the top section', value: r.garageWindows, set: (v) => edit((x) => (x.garageWindows = v || undefined)) });
  if (fam === 'niche') op.push({ kind: 'length', label: 'Niche depth', value: r.nicheDepth, min: 1, max: 24, set: (v) => edit((x) => (x.nicheDepth = v)) });
  const side = (() => {
    const w = app.store.wall(o.wallId);
    if (!w) return null;
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y) || 1;
    const u = { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L };
    return sideInfo(app, o, w, u, { x: -u.y, y: u.x });
  })();
  op.push({ kind: 'info', label: 'Location', value: side?.exterior ? 'Exterior wall' : 'Interior wall' });
  if (r.pair && fam === 'hinged') op.push({ kind: 'info', label: 'Type', value: 'Double door (4\' and wider)' });
  if (fam === 'pocket' && r.pair) op.push({ kind: 'info', label: 'Type', value: 'Double pocket door' });
  if (fam === 'bifold') op.push({ kind: 'info', label: 'Panels', value: String(r.bifoldPanels) });
  if (op.length) out.push({ title: traits.isDoor(fam) ? 'Door' : spec.kind === 'window' ? 'Window' : 'Opening', order: 2, fields: op });

  // Glass & lites
  if (traits.glazed(fam, spec.design) || fam === 'garage') {
    const g: Field[] = [];
    if (fam !== 'garage' || r.garageWindows) {
      g.push({ kind: 'select', label: 'Glass', value: r.glass, options: opt(GLASS_OPTIONS), set: (v) => edit((x) => (x.glass = v as GlassKind)) });
      g.push({ kind: 'select', label: 'Lites (muntins)', value: r.lites, options: opt(LITE_OPTIONS), set: (v) => edit((x) => (x.lites = v as LiteStyle)) });
    }
    if (g.length) out.push({ title: 'Glass & Lites', order: 3, fields: g });
  }

  // Arch
  if (traits.arches(fam)) {
    const type = o.arch?.type ?? spec.arch ?? 'none';
    const a: Field[] = [
      {
        kind: 'select',
        label: 'Arch',
        value: type,
        options: opt(ARCH_OPTIONS),
        set: (v) =>
          edit((x) => {
            const t = v as ArchType;
            const rise = x.arch?.type === t ? x.arch.rise : t === spec.arch && spec.archRise ? spec.archRise : defaultRise(t, x.width);
            x.arch = { type: t, rise };
            // Room for a round top: grow the opening rather than squash the arch.
            if (t === 'round' && x.height < x.width / 2 + 12) x.height = x.width / 2 + 12;
          }),
      },
    ];
    if (type === 'round') a.push({ kind: 'info', label: 'Rise', value: `${formatLength(r.rise)} (half the width)` });
    else if (type !== 'none')
      a.push({
        kind: 'length',
        label: 'Rise',
        value: r.rise,
        min: 1,
        set: (v) => edit((x) => (x.arch = { type: x.arch?.type ?? type, rise: v })),
      });
    if (type !== 'none') a.push({ kind: 'info', label: 'Spring line', value: `${formatLength(r.spring)} above the sill` });
    out.push({ title: 'Arch', order: 4, fields: a, collapsed: type === 'none' });
  }

  // Casing & sill
  if (fam !== 'shower') {
    const c = r.casing;
    const setCasing = (patch: Partial<CasingSpec>): void =>
      edit((x) => {
        const cur = resolve(x, spec).casing;
        x.casing = { style: cur.style, width: cur.width, interior: cur.interior, exterior: cur.exterior, extStyle: cur.extStyle, extWidth: cur.extWidth, ...patch };
      });
    const t: Field[] = [
      { kind: 'checkbox', label: 'Interior casing', value: c.interior, set: (v) => setCasing({ interior: v }) },
      { kind: 'select', label: 'Interior style', value: c.style, options: opt(CASING_OPTIONS), set: (v) => setCasing({ style: v as CasingStyle, width: v === 'brickmould' ? 2 : c.style === 'brickmould' ? 3.5 : c.width }) },
      { kind: 'length', label: 'Interior width', value: c.width, min: 0.5, max: 16, set: (v) => setCasing({ width: v }) },
      { kind: 'checkbox', label: 'Exterior casing (exterior walls)', value: c.exterior, set: (v) => setCasing({ exterior: v }) },
      { kind: 'select', label: 'Exterior style', value: c.extStyle, options: opt(CASING_OPTIONS), set: (v) => setCasing({ extStyle: v as CasingStyle, extWidth: v === 'brickmould' ? 2 : c.extStyle === 'brickmould' ? 3.5 : c.extWidth }) },
      { kind: 'length', label: 'Exterior width', value: c.extWidth, min: 0.5, max: 16, set: (v) => setCasing({ extWidth: v }) },
    ];
    if (!traits.projects(fam) && fam !== 'garage') {
      const list = o.kind === 'door' ? DOOR_SILL_OPTIONS : SILL_OPTIONS;
      t.push({
        kind: 'select',
        label: o.kind === 'door' ? 'Threshold' : 'Sill',
        value: o.sillTrim ?? 'auto',
        options: [{ value: 'auto', label: o.kind === 'door' ? 'Automatic (exterior doors)' : 'Automatic' }, ...opt(list)],
        set: (v) => edit((x) => (v === 'auto' ? delete x.sillTrim : (x.sillTrim = v as SillTrim))),
      });
    }
    t.push({ kind: 'button', label: 'Reset trim to style defaults', run: () => edit((x) => {
      delete x.casing;
      delete x.sillTrim;
    }) });
    out.push({ title: 'Casing & Sill', order: 5, fields: t, collapsed: true });
  }

  // Label
  out.push({
    title: 'Label',
    order: 6,
    collapsed: true,
    fields: [
      { kind: 'info', label: 'Size code', value: sizeCode(o.width, o.height) },
      { kind: 'text', label: 'Label text', value: o.labelText ?? '', set: (v) => edit((x) => (v.trim() ? (x.labelText = v.trim()) : delete x.labelText)) },
      { kind: 'info', label: 'Shown on', value: 'Layer "Door & Window Labels"' },
    ],
  });
  return out;
}

/** Style spec by id (for other modules). */
export function specById(id: string): StyleSpec | undefined {
  return specs.get(id);
}
