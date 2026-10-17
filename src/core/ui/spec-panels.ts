// Section → Chief panel table for the Specification dialogs
// (docs/UI-REFERENCE.md §8.1–8.2). Pure data and functions, no DOM.
//
// Our property sections (registerProps) become the panels of Chief's
// "<Object> Specification" dialogs. How a section finds its panel:
//   1. its own `panel` field (a feature can name the Chief panel);
//   2. the provider rule of the entity type's table (by registerProps id);
//   3. the entity's own first section (from the provider whose id is the
//      entity type) is the GENERAL panel;
//   4. the title rule of the type's table, then the shared title rules;
//   5. otherwise the section becomes a panel of its own, named after it.
// Panels follow Chief's order for the dialog; panels Chief doesn't have
// come after them in the order they were met. Sections that land in the
// same panel are shown one after another (each as a group box).

export interface SpecPanelTable {
  /** Dialog name when it can't come from the entity's title, e.g. "Room". */
  dialog?: string;
  /** Name of the first panel (Chief: "General"; cameras: "Camera"). */
  general?: string;
  /** Chief's panels for this dialog, in order [M]. */
  panels: string[];
  /** Section title → panel. */
  titles?: Record<string, string>;
  /** registerProps provider id → panel (wins over titles). */
  providers?: Record<string, string>;
}

/** Title rules that apply to every type (after the type's own rules). */
export const SHARED_TITLES: Record<string, string> = {
  'Surface Materials': 'Materials',
  Materials: 'Materials',
  Finish: 'Materials',
  Label: 'Label',
  Layer: 'Layer',
  'Line Style': 'Line Style',
  'Fill Style': 'Fill Style',
  Arrow: 'Arrow',
  Schedule: 'Schedule',
  Components: 'Components',
  Estimating: 'Components',
  'Object Information': 'Object Information',
  Actions: 'General',
};

/** Providers whose sections go to the same panel on every type. */
export const SHARED_PROVIDERS: Record<string, string> = {
  'materials.surfaces': 'Materials',
};

const TAIL = ['Layer', 'Fill Style', 'Materials', 'Label', 'Components', 'Object Information', 'Schedule'];

export const SPEC_PANELS: Record<string, SpecPanelTable> = {
  // [M p.422–440]
  wall: {
    panels: [
      'General',
      'Structure',
      'Roof',
      'Foundation',
      'Wall Types',
      'Wall Cap',
      'Wall Covering',
      'Rail Style',
      'Newels/Balusters',
      'Rails',
      'Framing',
      'Layer',
      'Fill Style',
      'Materials',
      'Label',
      'Components',
      'Object Information',
      'Schedule',
    ],
    titles: {
      Wall: 'General',
      'Wall Type': 'Wall Types',
      'Pony Wall': 'Wall Types',
      Roof: 'Roof',
      Foundation: 'Foundation',
      'Foundation Wall': 'Foundation',
      Railing: 'Rail Style',
      'Railing Style': 'Rail Style',
      Moldings: 'Wall Covering',
      Framing: 'Framing',
    },
    providers: {
      'wall-types': 'Wall Types',
      'roofs-wall': 'Roof',
      'foundation-wall': 'Foundation',
      railing: 'Rail Style',
      'framing-wall': 'Framing',
    },
  },
  // Door [M p.585] and Window [M p.618] share our 'opening' type.
  opening: {
    panels: [
      'General',
      'Options',
      'Casing',
      'Lintel',
      'Sill/Threshold',
      'Sash',
      'Frame',
      'Lites',
      'Shape',
      'Jamb',
      'Arch',
      'Hardware',
      'Treatments',
      'Shutters',
      'Opening Indicators',
      'Rough Opening',
      'Framing',
      'Energy Values',
      'Layer',
      'Materials',
      'Label',
      'Manufacturer',
      'Components',
      'Object Information',
      'Schedule',
    ],
    titles: {
      Door: 'Options',
      Window: 'Options',
      Opening: 'Options',
      Trim: 'Casing',
      'Casing & Sill': 'Casing',
      Glass: 'Lites',
      Grilles: 'Lites',
      'Glass & Lites': 'Lites',
      Arch: 'Arch',
      Hardware: 'Hardware',
      Framing: 'Framing',
    },
    providers: { 'framing-opening': 'Framing' },
  },
  // [M p.464–475]
  room: {
    dialog: 'Room',
    panels: ['General', 'Structure', 'Deck', 'Deck Support', 'Moldings', 'Wall Covering', ...TAIL],
    titles: { Room: 'General', Ceiling: 'Structure', Framing: 'Structure', Moldings: 'Moldings', Label: 'Label' },
    providers: { ceilings: 'Structure', 'framing-room': 'Structure', moldings: 'Moldings', 'room-label': 'Label', 'estimating-room': 'Components' },
  },
  // Cabinets [M p.668] and symbol objects (fixtures, furniture, appliances, electrical) [M p.1029].
  object: {
    panels: [
      'General',
      'Box Construction',
      'Front/Sides/Back',
      'Door/Drawer',
      'Accessories',
      'Light Data',
      'Options',
      // Plant images [M p.1363–1365]
      'Image',
      'Plant Information',
      'Plant Description',
      'Plant Growth',
      'Advanced Sizing',
      'Opening',
      'Plan View',
      'Opening Indicators',
      'Moldings',
      ...TAIL,
      'Manufacturer',
    ],
    titles: {
      Object: 'General',
      Cabinet: 'General',
      'Doors & Drawers': 'Door/Drawer',
      'Doors/Drawers': 'Door/Drawer',
      'Countertop & Backsplash': 'Front/Sides/Back',
      Countertop: 'Front/Sides/Back',
      Finish: 'Materials',
      Electrical: 'Options',
      Light: 'Light Data',
      'Plant Information': 'Plant Information',
      'Plant Growth': 'Plant Growth',
    },
    providers: { 'electrical-device': 'Options' },
  },
  // [M p.845]
  roofPlane: {
    dialog: 'Roof Plane',
    panels: [
      'General',
      'Options',
      'Structure',
      'Rafter Tails',
      'Ridge Caps',
      'Gutter',
      'Frieze',
      'Shadow Boards',
      'Polyline',
      'Selected Line',
      'Line Style',
      'Fill Style',
      'Arrow',
      'Materials',
      'Label',
      'Components',
      'Object Information',
      'Schedule',
    ],
    titles: { 'Roof Plane': 'General', Structure: 'Structure', Gutter: 'Gutter', Trim: 'Frieze' },
  },
  // [M p.927] framing members (features/framing): one Framing Specification dialog for every role
  'framing-member': {
    dialog: 'Framing',
    panels: ['General', 'Layer', 'Fill Style', 'Materials', 'Label', 'Components', 'Object Information', 'Schedule'],
  },
  // [M p.802]
  stair: {
    panels: ['General', 'Style', 'Stringers', 'Plan Display', 'Railing', 'Newels/Balusters', 'Rails', 'Line Style', 'Fill Style', 'Materials', 'Arrow', 'Components'],
    titles: {
      Stair: 'General',
      'Style and Materials': 'Style',
      Railings: 'Railing',
      Railing: 'Railing',
      'Plan Display and Stairwell': 'Plan Display',
      Stairwell: 'Plan Display',
    },
  },
  // [M p.1186]
  camera: {
    dialog: 'Camera',
    general: 'Camera',
    panels: ['Camera', 'Positioning', 'Below Grade', 'Selected Defaults', 'Plan Display', 'Backdrop', 'Layer', 'Label'],
    titles: { Camera: 'Camera', View: 'Camera' },
  },
  // Dimension Line Specification [M p.513–520]
  dimension: {
    dialog: 'Dimension Line',
    general: 'Dimension',
    panels: ['Dimension', 'Extensions/Markers', 'Segments', 'Primary Format', 'Secondary Format', 'Arrow', 'Line Style', 'Text Style', 'Layer'],
    titles: { Locating: 'Dimension' },
  },
  // Railing/deck rooms in Chief; our deck is its own entity.
  deck: {
    dialog: 'Deck',
    panels: ['General', 'Deck', 'Deck Support', 'Rail Style', 'Steps', ...TAIL],
    titles: { Paving: 'General', Decking: 'Deck', Framing: 'Deck Support', Railing: 'Rail Style', Steps: 'Steps' },
  },
  cad: {
    panels: ['General', 'Line Style', 'Fill Style', 'Arrow', 'Layer'],
  },
  'cad-import': {
    dialog: 'CAD Drawing',
    panels: ['General', 'Layers', 'Line Style', 'Layer'],
    titles: { 'CAD Drawing': 'General', 'DXF Layers': 'Layers' },
  },
  foundation: {
    dialog: 'Foundation',
    panels: ['General', 'Stem Walls and Footings', 'Basement Walls and Footings', 'Piers and Beams', 'Slabs', 'Grade'],
    titles: {
      'Foundation type': 'General',
      'Stem walls and footings': 'Stem Walls and Footings',
      'Basement walls and footings': 'Basement Walls and Footings',
      'Piers and beams': 'Piers and Beams',
      Slabs: 'Slabs',
      Grade: 'Grade',
    },
  },
  terrain: {
    dialog: 'Terrain',
    // [M p.1322–1327]
    panels: ['General', 'Contours', 'Polyline', 'Line Style', 'Fill Style', 'Elevation Data', 'Layer', 'Materials', 'Label', 'Object Information'],
    titles: { Terrain: 'General', Contours: 'Contours', 'Elevation data': 'Elevation Data', Materials: 'Materials' },
  },
  fence: { panels: ['General', 'Gates', 'Materials'], titles: { Gates: 'Gates' } },
  walkpath: { dialog: 'Walkthrough Path', panels: ['General', 'Walkthrough'], titles: { 'Walkthrough Path': 'General', Walkthrough: 'Walkthrough' } },
};

/** The table for a type (a default one for types without their own). */
export function tableFor(type: string): SpecPanelTable {
  return SPEC_PANELS[type] ?? { panels: ['General', ...TAIL] };
}

export interface SectionInfo {
  title: string;
  /** registerProps id that produced the section. */
  provider: string;
  panel?: string;
}

export interface SpecPanel<S extends SectionInfo = SectionInfo> {
  name: string;
  sections: S[];
}

/** "DXF Layers (3 hidden)" → "DXF Layers". */
export function cleanTitle(title: string): string {
  return title.replace(/\s*\([^)]*\)\s*$/, '').trim() || title;
}

/** The Chief panel for one section of an entity of `type`. */
export function panelFor(type: string, s: SectionInfo, primary: boolean): string {
  const t = tableFor(type);
  const general = t.general ?? 'General';
  if (s.panel) return s.panel;
  const byProvider = t.providers?.[s.provider] ?? SHARED_PROVIDERS[s.provider];
  if (byProvider) return byProvider;
  if (primary) return general;
  const title = cleanTitle(s.title);
  const byTitle = t.titles?.[s.title] ?? t.titles?.[title] ?? SHARED_TITLES[s.title] ?? SHARED_TITLES[title];
  if (byTitle) return byTitle === 'General' ? general : byTitle;
  return title;
}

/**
 * Group an entity's sections (in display order) into Chief panels, in
 * Chief's order. The primary section is the first from the provider named
 * after the type, or else the first section.
 */
export function groupPanels<S extends SectionInfo>(type: string, sections: S[]): SpecPanel<S>[] {
  if (!sections.length) return [];
  let primary = sections.findIndex((s) => s.provider === type);
  if (primary < 0) primary = 0;
  const byName = new Map<string, S[]>();
  const met: string[] = [];
  sections.forEach((s, i) => {
    const name = panelFor(type, s, i === primary);
    if (!byName.has(name)) {
      byName.set(name, []);
      met.push(name);
    }
    byName.get(name)!.push(s);
  });
  const order = tableFor(type).panels;
  const known = order.filter((n) => byName.has(n));
  const extra = met.filter((n) => !order.includes(n));
  // Chief's General panel always leads; panels Chief doesn't list go right before the shared tail (Layer, Materials…).
  const tailStart = known.findIndex((n) => TAIL.includes(n) || n === 'Manufacturer');
  const ordered = tailStart < 0 ? [...known, ...extra] : [...known.slice(0, tailStart), ...extra, ...known.slice(tailStart)];
  return ordered.map((name) => ({ name, sections: byName.get(name)! }));
}

/** Dialog title: "Wall Specification", "Room Specification"… */
export function specTitle(type: string, entityTitles: string[], typeLabel?: string): string {
  const t = SPEC_PANELS[type]?.dialog;
  if (t) return `${t} Specification`;
  const uniq = [...new Set(entityTitles.filter(Boolean))];
  const name = uniq.length === 1 ? cleanTitle(uniq[0]) : typeLabel ?? type.charAt(0).toUpperCase() + type.slice(1);
  return `${name} Specification`;
}

/** Panels that are best previewed in plan view [M p.22]. */
export const PLAN_PREVIEW_PANELS = new Set(['Fill Style', 'Plan Display', 'Line Style', 'Arrow', 'Label', 'Plan View', 'Opening Indicators', 'Layer']);
