// Default Settings > Cabinets: Base, Wall and Full Height Cabinet Defaults
// (laid out like the specification dialog: size, countertop, backsplash, toe
// kick, box construction, doors and drawers, moldings, materials) and the
// General Cabinet Defaults [M p.643-645]. The Cabinet parent button and the
// Build > Cabinet > Cabinet Defaults command open the same dialog as Default
// Settings (OK / Cancel, one undo step).

import type { App } from '../../core/app';
import type { PlanData } from '../../core/model';
import { materialDefs, registerCommand, registerDefaultsSection, registerMigration, type Field } from '../../core/registry';
import { formatLength } from '../../core/units';
import {
  BACKSPLASH,
  BUILTIN_FAMILY,
  BUILTIN_GENERAL,
  CONSTRUCTIONS,
  COUNTER_CORNERS,
  COUNTER_EDGES,
  DOOR_STYLES,
  familyValue,
  generalValue,
  HARDWARE,
  HARDWARE_FINISHES,
  OVERLAYS,
  type Backsplash,
  type CabinetDefaults,
  type Construction,
  type CounterCorner,
  type CounterEdge,
  type DefaultsFamily,
  type DoorStyle,
  type FamilyDefaults,
  type Hardware,
  type Overlay,
  type Slot,
} from './spec';

/** Ids of the defaults sections (Default Settings tree items). */
export const DEFAULTS_IDS: Record<DefaultsFamily | 'general', string> = {
  base: 'cabinets-base',
  wall: 'cabinets-wall',
  tall: 'cabinets-tall',
  general: 'cabinets-general',
};

const TITLES: Record<DefaultsFamily | 'general', string> = {
  base: 'Base Cabinet Defaults',
  wall: 'Wall Cabinet Defaults',
  tall: 'Full Height Cabinet Defaults',
  general: 'General Cabinet Defaults',
};

/** A group heading inside a defaults panel. */
export function heading(text: string): Field {
  return {
    kind: 'custom',
    render(el) {
      const h = document.createElement('div');
      h.className = 'cab-heading';
      h.textContent = text;
      el.append(h);
      el.closest('.fld')?.classList.add('cab-heading-row');
    },
  };
}

function materialName(id: string): string {
  return materialDefs.get(id)?.name ?? id;
}

function editFamily(app: App, fam: DefaultsFamily, fn: (f: FamilyDefaults, d: PlanData) => void): void {
  app.store.commit((d) => {
    const c: CabinetDefaults = { ...(d.settings.cabinets ?? {}) };
    const f: FamilyDefaults = { ...(c[fam] ?? {}) };
    fn(f, d);
    c[fam] = f;
    d.settings.cabinets = c;
  });
}

function editGeneral(app: App, fn: (c: CabinetDefaults) => void): void {
  app.store.commit((d) => {
    const c: CabinetDefaults = { ...(d.settings.cabinets ?? {}) };
    fn(c);
    d.settings.cabinets = c;
  });
}

function setFamMat(f: FamilyDefaults, slots: Slot[], v: string | null): void {
  const mat = { ...(f.mat ?? {}) };
  for (const s of slots) {
    if (v) mat[s] = v;
    else delete mat[s];
  }
  f.mat = mat;
}

/** The fields of a Base / Wall / Full Height Cabinet Defaults panel. */
export function familyFields(app: App, fam: DefaultsFamily): Field[] {
  const plan = app.store.data;
  const val = <K extends Parameters<typeof familyValue>[2]>(key: K) => familyValue(plan, fam, key);
  const set = (fn: (f: FamilyDefaults) => void): void => editFamily(app, fam, fn);
  const famMat = plan.settings.cabinets?.[fam]?.mat ?? {};
  const legacyMat = plan.settings.cabinets?.mat ?? {};
  const f: Field[] = [];

  f.push(heading('Size'));
  f.push({ kind: 'length', label: 'Width', value: val('width'), min: 1, max: 120, set: (v) => set((x) => (x.width = v)) });
  f.push({ kind: 'length', label: 'Depth', value: val('depth'), min: 1, max: 48, set: (v) => set((x) => (x.depth = v)) });
  f.push({ kind: 'length', label: fam === 'base' ? 'Height (box)' : 'Height', value: val('height'), min: 6, max: 144, set: (v) => set((x) => (x.height = v)) });
  if (fam === 'base') f.push({ kind: 'info', label: 'Height with counter', value: formatLength(val('height') + val('counterThickness')) });
  if (fam === 'wall') f.push({ kind: 'length', label: 'Floor to Bottom', value: val('bottom'), min: 0, max: 144, set: (v) => set((x) => (x.bottom = v)) });

  if (fam === 'base') {
    f.push(heading('Countertop'));
    f.push({ kind: 'length', label: 'Thickness', value: val('counterThickness'), min: 0.25, max: 6, set: (v) => set((x) => (x.counterThickness = v)) });
    f.push({ kind: 'length', label: 'Overhang', value: val('overhang'), min: 0, max: 24, set: (v) => set((x) => (x.overhang = v)) });
    f.push({ kind: 'select', label: 'Edge Profile', value: val('counterEdge'), options: COUNTER_EDGES, set: (v) => set((x) => (x.counterEdge = v as CounterEdge)) });
    f.push({ kind: 'select', label: 'Corner Treatment', value: val('counterCorner'), options: COUNTER_CORNERS, set: (v) => set((x) => (x.counterCorner = v as CounterCorner)) });
    if (val('counterCorner') !== 'none') f.push({ kind: 'length', label: 'Corner Width', value: val('counterCornerWidth'), min: 0.25, max: 24, set: (v) => set((x) => (x.counterCornerWidth = Math.max(0.25, v))) });
    f.push({ kind: 'material', label: 'Material', value: famMat.countertop ?? legacyMat.countertop ?? null, set: (v) => set((x) => setFamMat(x, ['countertop'], v)) });
    f.push(heading('Backsplash'));
    f.push({ kind: 'select', label: 'Backsplash', value: val('backsplash'), options: BACKSPLASH, set: (v) => set((x) => (x.backsplash = v as Backsplash)) });
    f.push({ kind: 'length', label: 'Height', value: val('backsplashHeight'), min: 0.25, max: 48, set: (v) => set((x) => (x.backsplashHeight = v)) });
    f.push({ kind: 'material', label: 'Material', value: famMat.backsplash ?? legacyMat.backsplash ?? null, set: (v) => set((x) => setFamMat(x, ['backsplash'], v)) });
  }
  if (fam !== 'wall') {
    f.push(heading('Toe Kick'));
    f.push({ kind: 'checkbox', label: 'Toe Kick', value: val('toeKick'), set: (v) => set((x) => (x.toeKick = v)) });
    f.push({ kind: 'length', label: 'Height', value: val('toeHeight'), min: 0, max: 12, set: (v) => set((x) => (x.toeHeight = v)) });
    f.push({ kind: 'length', label: 'Depth', value: val('toeDepth'), min: 0, max: 12, set: (v) => set((x) => (x.toeDepth = v)) });
  }

  f.push(heading('Box Construction'));
  f.push({ kind: 'select', label: 'Construction', value: val('construction'), options: CONSTRUCTIONS, set: (v) => set((x) => (x.construction = v as Construction)) });
  if (val('construction') === 'framed') {
    f.push({ kind: 'select', label: 'Door/Drawer Overlay', value: val('overlay'), options: OVERLAYS, set: (v) => set((x) => (x.overlay = v as Overlay)) });
    f.push({ kind: 'length', label: 'Stiles / Separation', value: val('stile'), min: 0.5, max: 4, set: (v) => set((x) => (x.stile = v)) });
    if (val('overlay') === 'traditional') f.push({ kind: 'length', label: 'Overlap', value: val('overlap'), min: 0, max: 2, set: (v) => set((x) => (x.overlap = v)) });
  }
  if (val('construction') === 'frameless' || val('overlay') === 'full') {
    f.push({ kind: 'length', label: 'Reveal', value: val('reveal'), min: 0, max: 1, set: (v) => set((x) => (x.reveal = v)) });
  }

  f.push(heading('Doors and Drawers'));
  f.push({ kind: 'select', label: 'Door Style', value: val('doorStyle'), options: DOOR_STYLES.filter((x) => x.value !== 'open'), set: (v) => set((x) => (x.doorStyle = v as DoorStyle)) });
  const ds = plan.settings.cabinets?.[fam]?.drawerStyle ?? '';
  f.push({
    kind: 'select',
    label: 'Drawer Style',
    value: ds,
    options: [{ value: '', label: 'Same as doors' }, ...DOOR_STYLES.filter((x) => x.value !== 'open' && x.value !== 'glass')],
    set: (v) => set((x) => (x.drawerStyle = (v || undefined) as DoorStyle | undefined)),
  });
  f.push({ kind: 'select', label: 'Hardware', value: val('hardware'), options: HARDWARE, set: (v) => set((x) => (x.hardware = v as Hardware)) });
  f.push({
    kind: 'select',
    label: 'Hardware Finish',
    value: famMat.hardware ?? legacyMat.hardware ?? BUILTIN_FAMILY[fam].mat.hardware,
    options: HARDWARE_FINISHES,
    set: (v) => set((x) => setFamMat(x, ['hardware'], v)),
  });

  f.push(heading('Moldings'));
  if (fam !== 'base') f.push({ kind: 'checkbox', label: 'Crown Molding', value: val('crown'), set: (v) => set((x) => (x.crown = v)) });
  if (fam === 'wall') f.push({ kind: 'checkbox', label: 'Light Rail', value: val('lightRail'), set: (v) => set((x) => (x.lightRail = v)) });
  if (fam !== 'wall') f.push({ kind: 'checkbox', label: 'Base Molding', value: val('baseMolding'), set: (v) => set((x) => (x.baseMolding = v)) });

  f.push(heading('Materials'));
  f.push({
    kind: 'material',
    label: 'Cabinet Finish',
    value: famMat.door ?? legacyMat.door ?? null,
    set: (v) => set((x) => setFamMat(x, ['door', 'box'], v)),
  });
  f.push({ kind: 'info', label: 'Default finish', value: materialName(BUILTIN_FAMILY[fam].mat.door) });
  return f;
}

/** The fields of the General Cabinet Defaults panel. */
export function generalFields(app: App): Field[] {
  const plan = app.store.data;
  const set = (fn: (c: CabinetDefaults) => void): void => editGeneral(app, fn);
  return [
    heading('Automatic Behaviors'),
    { kind: 'length', label: 'Minimum Cabinet Width', value: generalValue(plan, 'minWidth'), min: 0.0625, max: 48, set: (v) => set((c) => (c.minWidth = Math.max(0.0625, v))) },
    { kind: 'length', label: 'Auto Door Threshold', value: generalValue(plan, 'autoDoorThreshold'), min: 1, max: 96, set: (v) => set((c) => (c.autoDoorThreshold = v)) },
    { kind: 'checkbox', label: 'Create Automatic Fillers', value: generalValue(plan, 'autoFillers'), set: (v) => set((c) => (c.autoFillers = v)) },
    { kind: 'checkbox', label: 'Create Automatic Blind Corner Cabinets', value: generalValue(plan, 'autoBlind'), set: (v) => set((c) => (c.autoBlind = v)) },
    heading('Cabinet Resizing'),
    {
      kind: 'select',
      label: 'Resize Using',
      value: generalValue(plan, 'useResizeIncrement') ? 'increment' : 'grid',
      options: [
        { value: 'grid', label: 'Grid Snaps' },
        { value: 'increment', label: 'Resize Increment' },
      ],
      set: (v) => set((c) => (c.useResizeIncrement = v === 'increment')),
    },
    { kind: 'length', label: 'Resize Increment', value: generalValue(plan, 'resizeIncrement'), min: 0.0625, max: 24, set: (v) => set((c) => (c.resizeIncrement = Math.max(0.0625, v))) },
    heading('Plan Display Options'),
    { kind: 'checkbox', label: 'Show Closed Doors/Drawers in Plan Views', value: generalValue(plan, 'showClosedFronts'), set: (v) => set((c) => (c.showClosedFronts = v)) },
  ];
}

const KEYWORDS = ['cabinet', 'kitchen', 'base', 'wall cabinet', 'full height', 'countertop', 'toe kick', 'backsplash', 'door style', 'filler', 'blind'];

registerDefaultsSection({ id: DEFAULTS_IDS.base, title: TITLES.base, order: 60, path: ['Cabinets', 'Base Cabinet Defaults'], keywords: KEYWORDS, fields: (app) => familyFields(app, 'base') });
registerDefaultsSection({ id: DEFAULTS_IDS.wall, title: TITLES.wall, order: 61, path: ['Cabinets', 'Wall Cabinet Defaults'], keywords: KEYWORDS, fields: (app) => familyFields(app, 'wall') });
registerDefaultsSection({ id: DEFAULTS_IDS.tall, title: TITLES.tall, order: 62, path: ['Cabinets', 'Full Height Cabinet Defaults'], keywords: KEYWORDS, fields: (app) => familyFields(app, 'tall') });
registerDefaultsSection({ id: DEFAULTS_IDS.general, title: TITLES.general, order: 63, path: ['Cabinets', 'General Cabinet Defaults'], keywords: [...KEYWORDS, 'auto door threshold', 'resize increment', 'closed doors'], fields: generalFields });

/** Which defaults dialog a cabinet tool belongs to. */
const TOOL_FAMILY: Record<string, DefaultsFamily> = {
  'cabinet-base': 'base',
  'cabinet-island': 'base',
  'cabinet-vanity': 'base',
  'cabinet-filler': 'base',
  'cabinet-wall': 'wall',
  'wall-filler': 'wall',
  'cabinet-tall': 'tall',
  'tall-filler': 'tall',
};

/**
 * Cabinet Defaults: the Base, Wall, Full Height and General Cabinet Defaults
 * in one Default Settings dialog, opening on the panel of the cabinet tool in
 * use (double-clicking a child button selects that tool first).
 */
export async function openCabinetDefaults(app: App): Promise<void> {
  const { openDefaultsSections } = await import('../../core/ui/defaults-dialog');
  const first = TOOL_FAMILY[app.tool] ?? 'base';
  const order: (DefaultsFamily | 'general')[] = [first, ...(['base', 'wall', 'tall'] as const).filter((f) => f !== first), 'general'];
  const labels: Record<string, string> = {};
  for (const f of order) labels[DEFAULTS_IDS[f]] = TITLES[f];
  await openDefaultsSections(
    app,
    order.map((f) => DEFAULTS_IDS[f]),
    labels,
  );
}

registerCommand({
  id: 'cabinets.defaults',
  label: 'Cabinet Defaults…',
  menu: 'Interior/Cabinets',
  order: 20,
  separator: true,
  description: 'Base, Wall, Full Height and General Cabinet Defaults.',
  run: (app) => openCabinetDefaults(app),
});

// Older plans kept one set of cabinet defaults for every family: spread it over Base, Wall and Full Height.
registerMigration((d) => {
  const s = d.settings.cabinets;
  if (s !== undefined && (typeof s !== 'object' || s === null)) {
    delete d.settings.cabinets;
    return;
  }
  if (!s) return;
  const legacy = ['doorStyle', 'hardware', 'backsplash', 'counterThickness', 'overhang', 'toeKick', 'crown', 'mat'] as const;
  if (!legacy.some((k) => s[k] !== undefined)) return;
  for (const fam of ['base', 'wall', 'tall'] as const) {
    const f: FamilyDefaults = { ...(s[fam] ?? {}) };
    if (s.doorStyle !== undefined && f.doorStyle === undefined) f.doorStyle = s.doorStyle;
    if (s.hardware !== undefined && f.hardware === undefined) f.hardware = s.hardware;
    if (s.mat) f.mat = { ...s.mat, ...(f.mat ?? {}) };
    if (fam === 'base') {
      if (s.backsplash !== undefined && f.backsplash === undefined) f.backsplash = s.backsplash;
      if (s.counterThickness !== undefined && f.counterThickness === undefined) f.counterThickness = s.counterThickness;
      if (s.overhang !== undefined && f.overhang === undefined) f.overhang = s.overhang;
    }
    if (fam !== 'wall' && s.toeKick !== undefined && f.toeKick === undefined) f.toeKick = s.toeKick;
    if (fam !== 'base' && s.crown !== undefined && f.crown === undefined) f.crown = s.crown;
    s[fam] = f;
  }
  for (const k of legacy) delete s[k];
});

/** Built-in values, for tests and the help text. */
export const BUILTINS = { family: BUILTIN_FAMILY, general: BUILTIN_GENERAL };
