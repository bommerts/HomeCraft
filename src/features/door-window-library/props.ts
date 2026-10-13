// Door and Window Specification panels [M p.585-599, p.618-633]: General
// (style, swing angle, size, Floor to Top / Bottom, interior / exterior),
// Options (door panels, plan display, show open in 2D / 3D, swing, safety),
// Hardware, Casing, Sill/Threshold, Lintel, Sash, Frame, Lites, Arch,
// Treatments, Shutters, Energy Values and Label. The same builders make the
// Door and Window Defaults dialogs, where they edit a type's defaults record
// instead of one opening.

import type { App } from '../../core/app';
import { clampOpening, clone, type Opening, type PlanData } from '../../core/model';
import { openingStyles, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { freeOffset, openingSpan } from '../openings/index';
import { atFloor, HEADER_SIZES, roughOpening } from '../openings/rough';
import { DYNAMIC_KEYS, placedDefaults, typeInfo, type DefaultsKey, type DynamicOptions, type TypeDefaults } from './defaults';
import { BAY_LABEL_OPTIONS, BAY_UNIT_OPTIONS, bayComponents, bayOperable, componentLabel, hasBayAngle, hasComponents, type BayLabel, type BayUnit } from './bays';
import { elevationSvg } from './elevation';
import { explodeMulled, mullComponents, relayout } from './mulled';
import { hasOwnTreatments, resolve, sideInfo, specFor, type Resolved } from './resolve';
import { defaultRise, sizeCode, windowLabel } from './shapes';
import { sizePresets, specs, traits, type StyleSpec } from './styles';
import {
  ARCH_OPTIONS,
  CASING_OPTIONS,
  DOOR_PANEL_OPTIONS,
  DOOR_SILL_OPTIONS,
  GLASS_OPTIONS,
  HARDWARE_OPTIONS,
  LITE_OPTIONS,
  OPAQUE_GLASS_OPTIONS,
  PAIR_SWING_OPTIONS,
  SHUTTER_OPTIONS,
  SILL_OPTIONS,
  TOP_EDGE_OPTIONS,
  TREATMENT_OPTIONS,
  type ArchType,
  type CasingSpec,
  type CasingStyle,
  type DoorPanels,
  type GlassKind,
  type HardwareFinish,
  type LintelSpec,
  type LiteStyle,
  type OpaqueGlass,
  type PairSwing,
  type ShutterSpec,
  type ShutterStyle,
  type SillTrim,
  type TopEdge,
  type TreatmentKind,
} from './types';

const find = (d: PlanData, id: string): Opening | undefined => d.openings.find((o) => o.id === id);
const overlap = new Error('overlap');

/** Commit an edit to one opening, keeping it inside its wall (between the T-junctions around it) and off its neighbours. */
export function editOpening(app: App, id: string, fn: (x: Opening, d: PlanData) => void): void {
  try {
    app.store.commit((d) => {
      const x = find(d, id);
      const w = x && d.walls.find((ww) => ww.id === x.wallId);
      if (!x || !w) return;
      const span = openingSpan(d.walls, w, x.offset);
      fn(x, d);
      clampOpening(w, x, span);
      const at = freeOffset(w, d.openings, x.width, x.offset, x.id, span);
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
    x.sill = s.kind === 'door' ? 0 : s.defaults.sill;
  }
}

// ---------------------------------------------------------------------------
// Targets: one opening, or a type's defaults

export interface Target {
  app: App;
  o: Opening;
  spec: StyleSpec;
  r: Resolved;
  /** The type whose defaults are edited (null: a real opening). */
  defaults: DefaultsKey | null;
  /** The opening is in a wall between inside and outside. */
  exterior: boolean;
  edit(fn: (x: Opening) => void): void;
}

/** A real opening. */
export function openingTarget(app: App, o: Opening): Target {
  const spec = specFor(o);
  let exterior = false;
  const w = app.store.wall(o.wallId);
  if (w) {
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y) || 1;
    const u = { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L };
    try {
      exterior = sideInfo(app, o, w, u, { x: -u.y, y: u.x }).exterior;
    } catch {
      exterior = false;
    }
  }
  return { app, o, spec, r: resolve(o, spec), defaults: null, exterior, edit: (fn) => editOpening(app, o.id, fn) };
}

/** The opening a type's defaults describe (style, size and the stored options). */
export function virtualOpening(key: DefaultsKey, rec: TypeDefaults, settings?: PlanData['settings']): Opening {
  const t = typeInfo.get(key)!;
  const p = placedDefaults(key, settings);
  const style = openingStyles.get(p.style) ?? openingStyles.get(t.style);
  const kind = style?.kind ?? t.kind;
  const o: Opening = { id: `defaults-${key}`, wallId: '', kind, style: style?.id ?? t.style, offset: 0, width: p.width, height: p.height, sill: kind === 'door' ? 0 : p.sill };
  if (key === 'door-exterior' || key === 'sliding-exterior') o.location = 'exterior';
  else if (key === 'door-interior' || key === 'sliding-interior') o.location = 'interior';
  for (const k of DYNAMIC_KEYS) {
    const v = rec[k];
    if (v !== undefined) (o as DynamicOptions)[k] = clone(v) as never;
  }
  return o;
}

/** Edit a type's defaults record through its virtual opening (one undo step). */
export function editDefaults(app: App, key: DefaultsKey, fn: (x: Opening) => void): void {
  app.store.commit((d) => {
    const all = (d.settings.openingDefaults ??= {});
    const rec: TypeDefaults = { ...(all[key] ?? {}) };
    const vo = virtualOpening(key, rec, d.settings);
    fn(vo);
    const t = typeInfo.get(key)!;
    const put = <K extends keyof TypeDefaults>(k: K, v: TypeDefaults[K], builtin: TypeDefaults[K]): void => {
      if (v === undefined || v === builtin) delete rec[k];
      else rec[k] = v;
    };
    put('style', vo.style, t.style);
    put('width', vo.width, t.width);
    put('height', vo.height, t.height);
    if (t.kind !== 'door') put('sill', vo.sill, t.sill);
    for (const k of DYNAMIC_KEYS) {
      const v = (vo as DynamicOptions)[k];
      if (v === undefined) delete rec[k];
      else (rec as DynamicOptions)[k] = v as never;
    }
    if (Object.keys(rec).length) all[key] = rec;
    else delete all[key];
  });
}

export function defaultsTarget(app: App, key: DefaultsKey): Target {
  const rec = app.store.data.settings.openingDefaults?.[key] ?? {};
  const o = virtualOpening(key, rec, app.store.data.settings);
  const spec = specFor(o);
  return { app, o, spec, r: resolve(o, spec), defaults: key, exterior: key.endsWith('exterior') || key === 'garage', edit: (fn) => editDefaults(app, key, fn) };
}

// ---------------------------------------------------------------------------
// Field helpers

/** Style options grouped by library category (the opening's kind group, or a type's families). */
function styleGroups(kind: Opening['kind'], families?: string[]): Map<string, { id: string; label: string }[]> {
  const kinds = kind === 'window' ? ['window'] : ['door', 'opening'];
  const groups = new Map<string, { id: string; label: string }[]>();
  const all = openingStyles
    .all()
    .filter((s) => (families ? families.includes(specs.get(s.id)?.family ?? '') : kinds.includes(s.kind)))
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

function preview(t: Target): Field {
  return {
    kind: 'custom',
    render(el) {
      const box = document.createElement('div');
      box.className = 'dwl-preview';
      box.innerHTML = elevationSvg(t.spec, t.o, 220, 120, { floor: true });
      const cap = document.createElement('div');
      cap.className = 'dwl-preview-cap';
      cap.textContent = `${t.o.labelText?.trim() || autoLabel(t.o, t.spec)} · ${formatLength(t.o.width)} × ${formatLength(t.o.height)}`;
      box.append(cap);
      el.append(box);
    },
  };
}

/** Chief's automatic label: size code, plus the type for windows ("3040 DH"); a mulled unit's overall size. */
export function autoLabel(o: Opening, spec: StyleSpec = specFor(o)): string {
  if (spec.family === 'mulled') {
    const fams = new Set(mullComponents(o).map((c) => specFor(c).family));
    const [only] = [...fams];
    return fams.size === 1 && o.kind === 'window' ? windowLabel(o.width, o.height, only) : sizeCode(o.width, o.height);
  }
  return spec.kind === 'window' ? windowLabel(o.width, o.height, spec.family) : sizeCode(o.width, o.height);
}

const opt = <T extends string>(list: { value: T; label: string }[]): { value: string; label: string }[] => list.map((x) => ({ value: x.value, label: x.label }));

/** A checkbox for a boolean option ("unset" falls back to the resolved default). */
function check(t: Target, label: string, value: boolean, k: 'showOpen2d' | 'showOpen3d' | 'swingBoth' | 'swingFromCenter' | 'tempered' | 'fireDoor' | 'egress' | 'topSashOnly' | 'garageWindows'): Field {
  return { kind: 'checkbox', label, value, set: (v) => t.edit((x) => ((x as DynamicOptions)[k] = v)) };
}

/** One group of fields in a panel. */
export interface SpecGroup {
  panel: string;
  title: string;
  fields: Field[];
}

/** Chief's panel order (shared with core/ui/spec-panels.ts). */
export const PANEL_ORDER = ['General', 'Options', 'Casing', 'Lintel', 'Sill/Threshold', 'Sash', 'Frame', 'Lites', 'Arch', 'Hardware', 'Treatments', 'Shutters', 'Rough Opening', 'Framing', 'Energy Values', 'Label'];

const SWINGS_IN_PLAN = (fam: string): boolean => traits.swings(fam as never);
const HUNG = (fam: string): boolean => fam === 'single-hung' || fam === 'double-hung';
const SASHED = (fam: string): boolean => HUNG(fam) || fam === 'casement' || fam === 'awning' || fam === 'hopper' || fam === 'win-sliding';
const WINDOW_UNIT = (fam: string): boolean => SASHED(fam) || fam === 'win-fixed' || fam === 'shaped';

// ---------------------------------------------------------------------------
// Panels

export function specGroups(t: Target): SpecGroup[] {
  const { app, o, spec, r } = t;
  const fam = spec.family;
  if (fam === 'mulled') return mulledGroups(t);
  const door = traits.isDoor(fam);
  const isWindow = o.kind === 'window';
  const typeInf = t.defaults ? typeInfo.get(t.defaults) : undefined;
  const out: SpecGroup[] = [];
  const label = openingStyles.get(o.style ?? '')?.label ?? spec.label;

  // ---- General
  const gen: Field[] = [preview(t)];
  const groups = styleGroups(o.kind, typeInf?.families);
  gen.push(groupedSelect(door ? 'Door Style' : isWindow ? 'Window Type' : 'Style', o.style ?? spec.id, groups, (id) => t.edit((x) => applyStyle(x, id))));
  // Bays: the swing of casement / awning components and the lift of hung ones.
  const bayUnits = hasComponents(fam) ? (fam === 'bow' && r.bowSections < 3 ? [r.bayCenter] : [r.bayCenter, r.baySides]) : [];
  const baySwings = bayUnits.some((u) => u === 'casement' || u === 'awning');
  const bayHung = bayUnits.some((u) => u === 'double-hung' || u === 'single-hung');
  if (SWINGS_IN_PLAN(fam) || fam === 'casement' || fam === 'awning' || fam === 'hopper' || baySwings) {
    const max = fam === 'bifold' || (r.pair && fam === 'double') ? 90 : fam === 'casement' || fam === 'awning' || fam === 'hopper' || baySwings ? 90 : 180;
    gen.push({ kind: 'angle', label: 'Swing Angle', value: r.openAngle, set: (v) => t.edit((x) => (x.openAngle = Math.max(0, Math.min(max, v)))) });
  }
  if (traits.slides(fam) || HUNG(fam) || fam === 'win-sliding' || bayHung) {
    gen.push({ kind: 'number', label: 'Percent Open', value: r.openPct, min: 0, max: 100, step: 5, unit: '%', set: (v) => t.edit((x) => (x.openPct = v)) });
  }
  out.push({ panel: 'General', title: label, fields: gen });
  // Chief's Bay/Box and Bow Window Specification: Sections (Bay Angle or Quantity).
  if (hasBayAngle(fam)) {
    out.push({
      panel: 'General',
      title: 'Sections',
      fields: [{ kind: 'angle', label: 'Bay Angle', value: r.bayAngle, set: (v) => t.edit((x) => (x.bayAngle = Math.max(15, Math.min(90, Math.round(v))))) }],
    });
  } else if (fam === 'bow') {
    out.push({
      panel: 'General',
      title: 'Sections',
      fields: [{ kind: 'number', label: 'Quantity', value: r.bowSections, min: 2, max: 12, step: 1, set: (v) => t.edit((x) => (x.bowSections = Math.round(v))) }],
    });
  }

  const size: Field[] = [];
  const presets = sizePresets(spec);
  const cur = presets.find(([w, h]) => Math.abs(w - o.width) < 0.01 && Math.abs(h - o.height) < 0.01);
  size.push({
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
      t.edit((x) => {
        x.width = w;
        x.height = h;
      });
    },
  });
  size.push(
    { kind: 'length', label: 'Width', value: o.width, min: 6, set: (v) => t.edit((x) => (x.width = v)) },
    { kind: 'length', label: 'Height', value: o.height, min: 6, set: (v) => t.edit((x) => (x.height = v)) },
  );
  if (traits.projects(fam)) size.push({ kind: 'length', label: 'Depth', value: r.bayDepth, min: 4, max: 48, set: (v) => t.edit((x) => (x.bayDepth = v)) });
  if (door && fam !== 'garage') size.push({ kind: 'length', label: 'Thickness', value: r.thickness, min: 0.25, max: 4, set: (v) => t.edit((x) => (x.thickness = v)) });
  out.push({ panel: 'General', title: 'Size', fields: size });

  // Chief's Elevation Reference "Floor": Floor to Top and Floor to Bottom stay linked to Height.
  const elev: Field[] = [
    { kind: 'length', label: 'Floor to Top', value: o.sill + o.height, min: 6, set: (v) => t.edit((x) => (x.height = Math.max(6, v - x.sill))) },
    {
      kind: 'length',
      label: 'Floor to Bottom',
      value: o.sill,
      min: 0,
      set: (v) =>
        t.edit((x) => {
          const top = x.sill + x.height;
          x.sill = Math.max(0, v);
          // Doors keep their height; windows keep their top (Chief aligns window tops).
          if (x.kind === 'window') x.height = Math.max(6, top - x.sill);
        }),
    },
  ];
  if (door && traits.hasHardware(fam) && fam !== 'garage') elev.push({ kind: 'length', label: 'Panel Bottom Offset', value: r.undercut, min: 0, max: 12, set: (v) => t.edit((x) => (x.undercut = v)) });
  out.push({ panel: 'General', title: 'Elevation (from floor)', fields: elev });

  const gopt: Field[] = [];
  if (door && (fam === 'hinged' || fam === 'double' || fam === 'entry' || fam === 'sliding' || fam === 'bypass') && !t.defaults) {
    gopt.push({
      kind: 'select',
      label: 'Door Type',
      value: o.location ?? (t.exterior ? 'exterior' : 'interior'),
      options: [
        { value: 'interior', label: 'Interior Door' },
        { value: 'exterior', label: 'Exterior Door' },
      ],
      set: (v) => t.edit((x) => (x.location = v === 'exterior' ? 'exterior' : 'interior')),
    });
  }
  if (!t.defaults) {
    gopt.push({ kind: 'checkbox', label: 'Reverse Interior/Exterior', value: !!o.reverseSides, set: (v) => t.edit((x) => (v ? (x.reverseSides = true) : delete x.reverseSides)) });
    const flipHinge = (): void => t.edit((x) => (x.hingeAtB = !x.hingeAtB || undefined));
    const flipSwing = (): void => t.edit((x) => (x.swingRight = !x.swingRight || undefined));
    if (traits.swings(fam) || fam === 'pocket' || fam === 'barn' || fam === 'sliding') {
      const hingeLabel = fam === 'pocket' ? 'Flip pocket side' : fam === 'barn' ? 'Flip opening direction' : fam === 'sliding' ? 'Flip panels' : 'Change Opening/Hinge Side';
      const symmetric = fam === 'double' || ((fam === 'hinged' || fam === 'pocket') && r.pair) || (fam === 'bifold' && r.bifoldPanels === 4) || (fam === 'sliding' && (spec.panels ?? 2) === 3);
      if (!symmetric) gopt.push({ kind: 'button', label: hingeLabel, run: flipHinge });
      if (traits.swings(fam) || fam === 'barn') gopt.push({ kind: 'button', label: fam === 'barn' ? 'Mount on other face' : 'Change Swing Side', run: flipSwing });
    } else if (fam === 'casement' && (spec.panels ?? 1) === 1) gopt.push({ kind: 'button', label: 'Flip hinge side', run: flipHinge });
    gopt.push({ kind: 'button', label: `Delete ${label.toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() });
  }
  if (gopt.length) out.push({ panel: 'General', title: 'Options', fields: gopt });

  // ---- Options
  const ops: Field[] = [];
  if (fam === 'hinged' || fam === 'pocket' || fam === 'bifold' || fam === 'double') {
    ops.push({ kind: 'select', label: 'Door Panels', value: o.doorPanels ?? 'auto', options: opt(DOOR_PANEL_OPTIONS), set: (v) => t.edit((x) => (v === 'auto' ? delete x.doorPanels : (x.doorPanels = v as DoorPanels))) });
  }
  if (r.pair && fam === 'hinged') ops.push({ kind: 'info', label: 'Panels', value: 'Double door' });
  if (fam === 'bifold') ops.push({ kind: 'info', label: 'Panels', value: String(r.bifoldPanels) });
  if (ops.length) out.push({ panel: 'Options', title: 'Door Panels', fields: ops });
  if (o.kind !== 'window') {
    out.push({
      panel: 'Options',
      title: 'Plan Display',
      fields: [{ kind: 'select', label: 'Wall surface lines', value: o.topEdge ?? 'auto', options: opt(TOP_EDGE_OPTIONS), set: (v) => t.edit((x) => (v === 'auto' ? delete x.topEdge : (x.topEdge = v as TopEdge))) }],
    });
  }
  const openable = door ? fam !== 'fixed-door' : SASHED(fam) || bayOperable(fam, r, '3d');
  if (openable) {
    const shows: Field[] = [];
    if (!hasComponents(fam) || bayOperable(fam, r, '2d')) shows.push(check(t, 'Show Open in 2D', r.showOpen2d, 'showOpen2d'));
    shows.push(check(t, 'Show Open in 3D', r.showOpen3d, 'showOpen3d'));
    out.push({ panel: 'Options', title: 'Open/Close Display', fields: shows });
  }
  if (hasComponents(fam)) {
    const unitSel = (lab: string, value: BayUnit, k: 'bayCenter' | 'baySides'): Field => ({ kind: 'select', label: lab, value, options: opt(BAY_UNIT_OPTIONS), set: (v) => t.edit((x) => (x[k] = v as BayUnit)) });
    const comps: Field[] =
      fam === 'bow'
        ? [unitSel('Middle Units', r.bayCenter, 'bayCenter'), ...(r.bowSections >= 3 ? [unitSel('End Units', r.baySides, 'baySides')] : [])]
        : [unitSel('Center Unit', r.bayCenter, 'bayCenter'), unitSel('Side Units', r.baySides, 'baySides')];
    out.push({ panel: 'Options', title: 'Components', fields: comps });
  }
  if (fam === 'hinged' || fam === 'double') {
    // Chief's Door Swing [M p.588]: double doors choose which leaves swing and where they hinge.
    const swing: Field[] = [];
    if (r.pair) {
      swing.push(
        { kind: 'select', label: 'Door Swing', value: r.pairSwing, options: opt(PAIR_SWING_OPTIONS), set: (v) => t.edit((x) => (x.pairSwing = v as PairSwing)) },
        check(t, 'Swings from Center', r.swingFromCenter, 'swingFromCenter'),
      );
    }
    swing.push(check(t, 'Swings Both Directions', r.swingBoth, 'swingBoth'));
    out.push({ panel: 'Options', title: 'Door Swing', fields: swing });
  }
  // Opaque Glass for glazed doors [M p.588]: Automatic follows the view (glass is transparent here).
  if (door && (traits.glazed(fam, spec.design) || fam === 'garage' || fam === 'fixed-door')) {
    out.push({
      panel: 'Options',
      title: 'Opaque Glass',
      fields: [{ kind: 'select', label: 'Glass', value: r.opaqueGlass, options: opt(OPAQUE_GLASS_OPTIONS), set: (v) => t.edit((x) => (v === 'auto' ? delete x.opaqueGlass : (x.opaqueGlass = v as OpaqueGlass))) }],
    });
  }
  const safety: Field[] = [];
  if (door) {
    safety.push(check(t, 'Tempered Glass', r.tempered, 'tempered'), check(t, 'Fire Door', r.fireDoor, 'fireDoor'));
  } else if (isWindow && WINDOW_UNIT(fam)) {
    safety.push(check(t, 'Egress', r.egress, 'egress'), check(t, 'Tempered Glass', r.tempered, 'tempered'));
  }
  if (safety.length) out.push({ panel: 'Options', title: 'Safety', fields: safety });
  const unit: Field[] = [];
  if (fam === 'garage') unit.push(check(t, 'Windows in the top section', r.garageWindows, 'garageWindows'));
  if (fam === 'niche') unit.push({ kind: 'length', label: 'Niche depth', value: r.nicheDepth, min: 1, max: 24, set: (v) => t.edit((x) => (x.nicheDepth = v)) });
  if (!t.defaults) unit.push({ kind: 'info', label: 'Location', value: t.exterior ? 'Exterior wall' : 'Interior wall' });
  if (unit.length) out.push({ panel: 'Options', title: door ? 'Door' : isWindow ? 'Window' : 'Opening', fields: unit });

  // ---- Hardware (doors; window hardware is on the Sash panel)
  const hardware: Field = { kind: 'select', label: 'Hardware Finish', value: r.hardware, options: opt(HARDWARE_OPTIONS), set: (v) => t.edit((x) => (x.hardware = v as HardwareFinish)) };
  if (traits.hasHardware(fam) && !isWindow) out.push({ panel: 'Hardware', title: 'Hardware', fields: [hardware] });

  // ---- Casing, Lintel, Sill/Threshold
  if (fam !== 'shower') {
    const c = r.casing;
    const setCasing = (patch: Partial<CasingSpec>): void =>
      t.edit((x) => {
        const curr = resolve(x, spec).casing;
        x.casing = { style: curr.style, width: curr.width, interior: curr.interior, exterior: curr.exterior, extStyle: curr.extStyle, extWidth: curr.extWidth, ...patch };
      });
    out.push({
      panel: 'Casing',
      title: 'Interior Casing',
      fields: [
        { kind: 'checkbox', label: 'Use Interior Casing', value: c.interior, set: (v) => setCasing({ interior: v }) },
        { kind: 'select', label: 'Profile', value: c.style, options: opt(CASING_OPTIONS), set: (v) => setCasing({ style: v as CasingStyle, width: v === 'brickmould' ? 2 : c.style === 'brickmould' ? 3.5 : c.width }) },
        { kind: 'length', label: 'Width', value: c.width, min: 0.5, max: 16, set: (v) => setCasing({ width: v }) },
      ],
    });
    out.push({
      panel: 'Casing',
      title: 'Exterior Casing',
      fields: [
        { kind: 'checkbox', label: 'Use Exterior Casing (exterior walls)', value: c.exterior, set: (v) => setCasing({ exterior: v }) },
        { kind: 'select', label: 'Profile', value: c.extStyle, options: opt(CASING_OPTIONS), set: (v) => setCasing({ extStyle: v as CasingStyle, extWidth: v === 'brickmould' ? 2 : c.extStyle === 'brickmould' ? 3.5 : c.extWidth }) },
        { kind: 'length', label: 'Width', value: c.extWidth, min: 0.5, max: 16, set: (v) => setCasing({ extWidth: v }) },
        {
          kind: 'button',
          label: t.defaults ? 'Reset casing' : 'Use the default casing',
          run: () =>
            t.edit((x) => {
              delete x.casing;
            }),
        },
      ],
    });
    const l = r.lintel;
    const setLintel = (patch: Partial<LintelSpec>): void => t.edit((x) => (x.lintel = { ...resolve(x, spec).lintel, ...patch }));
    out.push({
      panel: 'Lintel',
      title: 'Lintel',
      fields: [
        { kind: 'checkbox', label: 'Use Interior Lintel', value: l.interior, set: (v) => setLintel({ interior: v }) },
        { kind: 'checkbox', label: 'Use Exterior Lintel', value: l.exterior, set: (v) => setLintel({ exterior: v }) },
        { kind: 'length', label: 'Width', value: l.width, min: 1, max: 16, set: (v) => setLintel({ width: v }) },
        { kind: 'length', label: 'Extend', value: l.extend, min: 0, max: 6, set: (v) => setLintel({ extend: v }) },
      ],
    });
    if (!traits.projects(fam) && fam !== 'garage') {
      const list = o.kind === 'door' ? DOOR_SILL_OPTIONS : SILL_OPTIONS;
      out.push({
        panel: 'Sill/Threshold',
        title: o.kind === 'door' ? 'Threshold' : 'Sill',
        fields: [
          {
            kind: 'select',
            label: o.kind === 'door' ? 'Threshold' : 'Sill',
            value: o.sillTrim ?? (t.defaults ? 'auto' : 'auto'),
            options: [{ value: 'auto', label: o.kind === 'door' ? 'Automatic (exterior doors)' : 'Automatic' }, ...opt(list)],
            set: (v) => t.edit((x) => (v === 'auto' ? delete x.sillTrim : (x.sillTrim = v as SillTrim))),
          },
        ],
      });
    }
  }

  // ---- Sash and Frame (windows)
  if (isWindow && SASHED(fam)) {
    const sash: Field[] = [{ kind: 'length', label: 'Sash Width', value: r.sashWidth, min: 0.5, max: 6, set: (v) => t.edit((x) => (x.sashWidth = v)) }];
    if (HUNG(fam)) sash.push({ kind: 'number', label: 'Bottom Sash Height', value: r.bottomSash, min: 20, max: 80, step: 5, unit: '%', set: (v) => t.edit((x) => (x.bottomSash = v)) });
    sash.push(hardware);
    out.push({ panel: 'Sash', title: 'Sash', fields: sash });
  }
  if (isWindow && WINDOW_UNIT(fam)) {
    out.push({ panel: 'Frame', title: 'Frame', fields: [{ kind: 'length', label: 'Frame Width', value: r.frameWidth, min: 0.5, max: 6, set: (v) => t.edit((x) => (x.frameWidth = v)) }] });
  }

  // ---- Lites
  if (traits.glazed(fam, spec.design) || fam === 'garage') {
    const g: Field[] = [];
    if (fam !== 'garage' || r.garageWindows) {
      g.push({ kind: 'select', label: 'Glass', value: r.glass, options: opt(GLASS_OPTIONS), set: (v) => t.edit((x) => (x.glass = v as GlassKind)) });
      g.push({ kind: 'select', label: 'Lites (muntins)', value: r.lites, options: opt(LITE_OPTIONS), set: (v) => t.edit((x) => (x.lites = v as LiteStyle)) });
      if (r.lites === 'colonial') {
        g.push(
          { kind: 'number', label: 'Lites Across', value: r.liteCols, min: 0, max: 12, step: 1, set: (v) => t.edit((x) => (v > 0 ? (x.liteCols = Math.round(v)) : delete x.liteCols)) },
          { kind: 'number', label: 'Lites Down', value: r.liteRows, min: 0, max: 12, step: 1, set: (v) => t.edit((x) => (v > 0 ? (x.liteRows = Math.round(v)) : delete x.liteRows)) },
        );
      }
      if (r.lites !== 'none') {
        g.push({ kind: 'length', label: 'Muntin Width', value: r.muntinWidth, min: 0.25, max: 3, set: (v) => t.edit((x) => (x.muntinWidth = v)) });
        if (HUNG(fam)) g.push(check(t, 'Top Sash Only', r.topSashOnly, 'topSashOnly'));
      }
    }
    if (g.length) out.push({ panel: 'Lites', title: 'Glass and Lites', fields: g });
  }

  // ---- Arch
  if (traits.arches(fam)) {
    const type = o.arch?.type ?? spec.arch ?? 'none';
    const a: Field[] = [
      {
        kind: 'select',
        label: 'Arch',
        value: type,
        options: opt(ARCH_OPTIONS),
        set: (v) =>
          t.edit((x) => {
            const ty = v as ArchType;
            const rise = x.arch?.type === ty ? x.arch.rise : ty === spec.arch && spec.archRise ? spec.archRise : defaultRise(ty, x.width);
            x.arch = { type: ty, rise };
            // Room for a round top: grow the opening rather than squash the arch.
            if (ty === 'round' && x.height < x.width / 2 + 12) x.height = x.width / 2 + 12;
          }),
      },
    ];
    if (type === 'round') a.push({ kind: 'info', label: 'Rise', value: `${formatLength(r.rise)} (half the width)` });
    else if (type !== 'none') a.push({ kind: 'length', label: 'Rise', value: r.rise, min: 1, set: (v) => t.edit((x) => (x.arch = { type: x.arch?.type ?? type, rise: v })) });
    if (type !== 'none') a.push({ kind: 'info', label: 'Spring line', value: `${formatLength(r.spring)} above the bottom` });
    out.push({ panel: 'Arch', title: 'Arch', fields: a });
  }

  // ---- Treatments (windows) and Shutters
  if (isWindow && WINDOW_UNIT(fam)) {
    const tr = r.treatment;
    const f: Field[] = [{ kind: 'select', label: 'Treatment', value: tr.kind, options: opt(TREATMENT_OPTIONS), set: (v) => t.edit((x) => (x.treatment = { kind: v as TreatmentKind, color: resolve(x, spec).treatment.color })) }];
    if (tr.kind !== 'none') f.push({ kind: 'color', label: 'Color', value: tr.color, set: (v) => t.edit((x) => (x.treatment = { kind: resolve(x, spec).treatment.kind, color: v })) });
    if (tr.kind !== 'none' && hasOwnTreatments(o)) f.push({ kind: 'info', label: 'Note', value: 'This window has its own Curtains or Blinds, which are shown instead.' });
    out.push({ panel: 'Treatments', title: 'Window Treatments', fields: f });
  }
  if ((isWindow && WINDOW_UNIT(fam)) || fam === 'hinged' || fam === 'double' || fam === 'entry') {
    const sh = r.shutters;
    const setSh = (patch: Partial<ShutterSpec>): void => t.edit((x) => (x.shutters = { ...resolve(x, spec).shutters, ...patch }));
    const f: Field[] = [{ kind: 'select', label: 'Shutters', value: sh.style, options: opt(SHUTTER_OPTIONS), set: (v) => setSh({ style: v as ShutterStyle }) }];
    if (sh.style !== 'none') {
      f.push({ kind: 'length', label: 'Width (0 = automatic)', value: sh.width, min: 0, max: 48, set: (v) => setSh({ width: v }) });
      f.push({ kind: 'info', label: 'Shown on', value: 'The exterior face of exterior walls' });
    }
    out.push({ panel: 'Shutters', title: 'Shutters', fields: f });
  }

  // ---- Rough Opening and Framing [M p.598-601]: clearance gaps, header size, trimmers and king studs
  if (!t.defaults && traits.framed(fam)) {
    const ro = roughOpening(o);
    const floor = atFloor(o);
    const gap = (label: string, value: number, k: 'roSide' | 'roTop' | 'roBottom'): Field => ({ kind: 'length', label, value, min: 0, max: 12, set: (v) => t.edit((x) => (x[k] = Math.max(0, Math.min(12, v)))) });
    const roFields: Field[] = [
      { kind: 'info', label: 'Total Width', value: formatLength(ro.width) },
      { kind: 'info', label: 'Total Height', value: formatLength(ro.height) },
      { kind: 'info', label: 'Header Bottom Height', value: formatLength(o.sill + o.height + ro.top) },
      gap('Side Clearance', ro.side, 'roSide'),
      gap('Top Clearance', ro.top, 'roTop'),
    ];
    if (!floor) roFields.push(gap('Bottom Clearance', ro.bottom, 'roBottom'));
    roFields.push({
      kind: 'button',
      label: 'Use Default Clearances',
      run: () =>
        t.edit((x) => {
          delete x.roSide;
          delete x.roTop;
          delete x.roBottom;
        }),
    });
    out.push({ panel: 'Rough Opening', title: 'Rough Opening', fields: roFields });
    const count = (label: string, value: number, k: 'trimmers' | 'kings'): Field => ({ kind: 'number', label, value, min: 0, max: 4, step: 1, set: (v) => t.edit((x) => (x[k] = Math.max(0, Math.min(4, Math.round(v))))) });
    out.push({
      panel: 'Framing',
      title: 'Header and Supports',
      fields: [
        {
          kind: 'select',
          label: 'Header Size',
          value: ro.headerSize ?? 'auto',
          options: [{ value: 'auto', label: 'Calculate From Width' }, ...HEADER_SIZES.map((h) => ({ value: h, label: h }))],
          set: (v) => t.edit((x) => (v === 'auto' ? delete x.headerSize : (x.headerSize = v))),
        },
        count('Trimmer Count (each side)', ro.trimmers, 'trimmers'),
        count('King Stud Count (each side)', ro.kings, 'kings'),
        { kind: 'info', label: 'Built', value: 'When wall framing is built (Build > Framing > Build Framing)' },
      ],
    });
  }

  // ---- Energy Values
  if ((isWindow && WINDOW_UNIT(fam)) || (door && fam !== 'shower')) {
    const num = (label: string, value: number | null, k: 'uFactor' | 'shgc', max: number): Field => ({
      kind: 'number',
      label,
      value: value ?? 0,
      min: 0,
      max,
      step: 0.01,
      set: (v) => t.edit((x) => (v > 0 ? (x[k] = v) : delete x[k])),
    });
    out.push({ panel: 'Energy Values', title: 'Energy Values', fields: [num('U-Factor', r.uFactor, 'uFactor', 2), num('SHGC', r.shgc, 'shgc', 1)] });
  }

  // ---- Label
  if (!t.defaults) {
    out.push({
      panel: 'Label',
      title: 'Label',
      fields: [
        { kind: 'info', label: 'Automatic label', value: autoLabel(o, spec) },
        { kind: 'text', label: 'Label text', value: o.labelText ?? '', set: (v) => t.edit((x) => (v.trim() ? (x.labelText = v.trim()) : delete x.labelText)) },
        { kind: 'info', label: 'Shown on', value: `Layer "${o.kind === 'window' ? (fam === 'niche' ? 'Wall Niches, Labels' : 'Windows, Labels') : 'Doors, Labels'}"` },
      ],
    });
  }
  // Bays, boxes and bows: one label, the components' labels (and schedule rows), or none [M p.614].
  if (hasComponents(fam)) {
    const lf: Field[] = [{ kind: 'select', label: 'Label Display', value: r.bayLabel, options: opt(BAY_LABEL_OPTIONS), set: (v) => t.edit((x) => (x.bayLabel = v as BayLabel)) }];
    if (r.bayLabel === 'components') lf.push({ kind: 'info', label: 'Component labels', value: bayComponents(fam, o.width, 0, r).map((k) => componentLabel(k, o.height)).join(', ') });
    out.push({ panel: 'Label', title: 'Bay, Box and Bow Labels', fields: lf });
  }
  return out;
}

/** A mulled unit: its components (style and width each), Treat as Door, Explode. */
function mulledGroups(t: Target): SpecGroup[] {
  const { app, o } = t;
  const comps = mullComponents(o);
  const fields: Field[] = [preview(t)];
  comps.forEach((c, k) => {
    const cs = specFor(c);
    fields.push(
      groupedSelect(`Unit ${k + 1}`, c.style ?? cs.id, styleGroups(c.kind), (id) =>
        t.edit((x) => {
          const comp = x.mulled?.components[k];
          if (!comp) return;
          applyStyle(comp as unknown as Opening, id);
          relayout(x);
        }),
      ),
      {
        kind: 'length',
        label: `Unit ${k + 1} width`,
        value: c.width,
        min: 6,
        set: (v) =>
          t.edit((x) => {
            const comp = x.mulled?.components[k];
            if (!comp) return;
            comp.width = v;
            relayout(x);
          }),
      },
    );
  });
  const out: SpecGroup[] = [
    { panel: 'General', title: 'Mulled Unit', fields },
    {
      panel: 'General',
      title: 'Options',
      fields: [
        { kind: 'info', label: 'Size', value: `${formatLength(o.width)} × ${formatLength(o.height)}` },
        { kind: 'info', label: 'Treat as Door', value: o.kind === 'door' ? 'Yes (the unit has a door)' : 'No' },
        {
          kind: 'button',
          label: 'Explode Mulled Unit',
          run: () => {
            let ids: string[] = [];
            app.store.commit((d) => (ids = explodeMulled(d, o.id)));
            app.select(ids.map((id) => ({ type: 'opening', id })) as never);
          },
        },
        { kind: 'button', label: 'Delete mulled unit', danger: true, run: () => app.editor.deleteSelection() },
      ],
    },
  ];
  if (!t.defaults) {
    out.push({
      panel: 'Label',
      title: 'Label',
      fields: [
        { kind: 'info', label: 'Automatic label', value: autoLabel(o) },
        { kind: 'text', label: 'Label text', value: o.labelText ?? '', set: (v) => t.edit((x) => (v.trim() ? (x.labelText = v.trim()) : delete x.labelText)) },
      ],
    });
  }
  return out;
}

/** The opening's own (General) sections: replaces the core 'opening' provider. */
export function mainSection(app: App, o: Opening): PropSection[] {
  return specGroups(openingTarget(app, o))
    .filter((g) => g.panel === 'General')
    .map((g, i) => ({ title: g.title, order: i * 0.01, fields: g.fields, panel: 'General' }));
}

/** The other panels' sections. */
export function extraSections(app: App, o: Opening): PropSection[] {
  return specGroups(openingTarget(app, o))
    .filter((g) => g.panel !== 'General')
    .map((g) => ({ title: g.title, order: 1 + PANEL_ORDER.indexOf(g.panel) * 0.1, fields: g.fields, panel: g.panel, collapsed: g.panel !== 'Options' }));
}

/** Style spec by id (for other modules). */
export function specById(id: string): StyleSpec | undefined {
  return specs.get(id);
}
