// Where our Default Settings and Preferences sections go in Chief's
// dialogs (docs/UI-REFERENCE.md §8.3–8.4). Pure data and functions, no DOM.

// ---------------------------------------------------------------------------
// Default Settings tree [M p.101–102]

/** registerDefaultsSection id → place in the tree (sections may set `path` themselves). */
export const DEFAULTS_PATHS: Record<string, string[]> = {
  cabinets: ['Cabinets', 'Cabinet Defaults'],
  cameras: ['Camera Tools', '3D View Defaults'],
  dimensions: ['Dimension', 'Dimensions'],
  doors: ['Doors', 'Door Defaults'],
  electrical: ['Electrical', 'Electrical Defaults'],
  floors: ['Floors and Rooms', 'Floor Defaults'],
  'room-labels': ['Floors and Rooms', 'Room Labels'],
  moldings: ['Floors and Rooms', 'Moldings'],
  foundation: ['Foundation'],
  framing: ['Framing'],
  estimating: ['Materials', 'Materials List / Estimating'],
  location: ['Plan', 'Location and North'],
  sun: ['Plan', 'Sun and Time Zone'],
  roofs: ['Roofs and Custom Ceilings', 'Build Roof'],
  stairs: ['Stairs and Ramps'],
  site: ['Terrain', 'Terrain and Site'],
  text: ['Text, Callouts and Markers', 'Text'],
  walls: ['Walls', 'General Wall Defaults'],
  windows: ['Windows', 'Window Defaults'],
};

/** Search words for the built-in sections (X18's search matches what people call things). */
export const DEFAULTS_KEYWORDS: Record<string, string[]> = {
  walls: ['wall', 'thickness', 'wall type', 'exterior', 'interior', 'merge', 'collinear'],
  floors: ['floor', 'ceiling', 'height', 'level', 'story'],
  doors: ['door', 'opening'],
  windows: ['window', 'sill', 'opening'],
  roofs: ['roof', 'pitch', 'overhang', 'eave', 'gable'],
  stairs: ['stair', 'ramp', 'riser', 'tread', 'landing'],
  cabinets: ['cabinet', 'base', 'wall cabinet', 'countertop', 'kitchen'],
  dimensions: ['dimension', 'dim'],
  text: ['text', 'callout', 'marker', 'label'],
  location: ['north', 'latitude', 'longitude', 'location'],
  sun: ['sun', 'time zone', 'shadow'],
  site: ['terrain', 'site', 'driveway', 'sidewalk', 'fence', 'plant'],
  cameras: ['camera', 'walkthrough', '3d view', 'overview'],
  foundation: ['foundation', 'footing', 'slab', 'basement'],
  framing: ['framing', 'joist', 'rafter', 'stud', 'truss'],
  moldings: ['molding', 'trim', 'baseboard', 'crown'],
  'room-labels': ['room', 'label', 'area'],
  electrical: ['electrical', 'outlet', 'switch', 'light'],
  estimating: ['materials list', 'estimate', 'cost', 'price'],
};

/** Chief categories we have nothing for: listed greyed, so the tree looks like Chief's. */
export const DEFAULTS_PLACEHOLDERS: { path: string[]; action?: 'layers' }[] = [
  { path: ['CAD', 'General CAD'] },
  { path: ['CAD', 'Arrows'] },
  { path: ['CAD', 'Line Styles'] },
  { path: ['Default Sets'] },
  { path: ['Layer Sets'], action: 'layers' },
  { path: ['Layout'] },
  { path: ['Materials', 'Material Defaults'] },
  { path: ['Schedules'] },
  { path: ['Structural Member Reporting'] },
];

export interface DefaultsSectionLike {
  id: string;
  title: string;
  order?: number;
  path?: string[];
  keywords?: string[];
}

export interface DefaultsNode {
  label: string;
  /** Section id for an editable item. */
  id?: string;
  /** Category or item we have no settings for. */
  missing?: boolean;
  /** Not a defaults section, but opens another window. */
  action?: 'layers';
  keywords: string[];
  children: DefaultsNode[];
}

/** The section's place in the tree. */
export function defaultsPathOf(s: DefaultsSectionLike): string[] {
  if (s.path?.length) return s.path;
  return DEFAULTS_PATHS[s.id] ?? [s.title.replace(/&/g, 'and')];
}

function child(list: DefaultsNode[], label: string): DefaultsNode {
  let n = list.find((x) => x.label === label);
  if (!n) {
    n = { label, keywords: [], children: [] };
    list.push(n);
  }
  return n;
}

/** Build the tree, categories alphabetical as in X18. */
export function buildDefaultsTree(sections: DefaultsSectionLike[]): DefaultsNode[] {
  const roots: DefaultsNode[] = [];
  for (const s of sections) {
    const path = defaultsPathOf(s);
    let list = roots;
    let node: DefaultsNode | null = null;
    for (const label of path) {
      node = child(list, label);
      list = node.children;
    }
    if (!node) continue;
    if (node.id && node.id !== s.id) {
      // Two sections at one place: keep both as siblings named after their titles.
      const parent = path.length > 1 ? path.slice(0, -1) : [];
      let plist = roots;
      for (const label of parent) plist = child(plist, label).children;
      node = child(plist, s.title);
    }
    node.id = s.id;
    node.keywords = [...new Set([...(s.keywords ?? []), ...(DEFAULTS_KEYWORDS[s.id] ?? []), s.title.toLowerCase()])];
  }
  for (const p of DEFAULTS_PLACEHOLDERS) {
    let list = roots;
    let node: DefaultsNode | null = null;
    for (const label of p.path) {
      node = child(list, label);
      list = node.children;
    }
    if (node && !node.id && !node.children.length) {
      node.missing = !p.action;
      node.action = p.action;
    }
  }
  // Only the top-level categories are alphabetical (X18); items keep their registration order.
  roots.sort((a, b) => a.label.localeCompare(b.label));
  for (const n of roots) {
    if (n.children.length && n.children.every((c) => c.missing)) n.missing = true;
  }
  return roots;
}

/** Section ids under a node (itself, or every descendant). */
export function sectionIdsUnder(n: DefaultsNode): string[] {
  return [...(n.id ? [n.id] : []), ...n.children.flatMap(sectionIdsUnder)];
}

/**
 * Filter the tree by a search: a node stays when its label, keywords or
 * `extra(node)` text match every word, or when a descendant does. A
 * matching category keeps all its children.
 */
export function filterDefaultsTree(nodes: DefaultsNode[], query: string, extra?: (n: DefaultsNode) => string): DefaultsNode[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return nodes;
  const hit = (n: DefaultsNode): boolean => {
    const text = `${n.label} ${n.keywords.join(' ')} ${extra?.(n) ?? ''}`.toLowerCase();
    return words.every((w) => text.includes(w));
  };
  const walk = (list: DefaultsNode[]): DefaultsNode[] => {
    const out: DefaultsNode[] = [];
    for (const n of list) {
      if (hit(n)) out.push(n);
      else {
        const kids = walk(n.children);
        if (kids.length) out.push({ ...n, children: kids });
      }
    }
    return out;
  };
  return walk(nodes);
}

/** Find the node of a section id (and its ancestors' labels). */
export function findDefaultsNode(nodes: DefaultsNode[], id: string, trail: string[] = []): { node: DefaultsNode; trail: string[] } | null {
  for (const n of nodes) {
    if (n.id === id) return { node: n, trail };
    const r = findDefaultsNode(n.children, id, [...trail, n.label]);
    if (r) return r;
  }
  return null;
}

// ---------------------------------------------------------------------------
// Preferences panels [M p.123–155]

export const PREFS_PANELS = [
  'Appearance',
  'Colors',
  'Dialogs/Side Windows',
  'Library Browser',
  'Project Browser',
  'Text',
  'Pattern Editor',
  'General',
  'File Management',
  'Folders',
  'Project Management',
  'Ruby',
  'New Plans',
  'Unit Conversions',
  'Time Tracker',
  'Architectural',
  'CAD',
  'Edit',
  'Coordinate System',
  'Behaviors',
  'Snap Properties',
  'Master List',
  'Render',
  'Video Card Status',
  'Reset Options',
] as const;

/** Panels shown as live even before any section lands in them (§8.4). */
export const LIVE_PREFS_PANELS = new Set<string>([
  'Appearance',
  'Colors',
  'Dialogs/Side Windows',
  'Library Browser',
  'General',
  'File Management',
  'New Plans',
  'Edit',
  'Behaviors',
  'Snap Properties',
  'Render',
  'Reset Options',
]);

/** registerPrefsSection id → panel (sections may set `path` themselves). */
export const PREFS_PATHS: Record<string, string> = {
  core: 'New Plans',
  'core.snap': 'Snap Properties',
  'core.autosave': 'File Management',
  'core.dialogs': 'Dialogs/Side Windows',
  'core.reset': 'Reset Options',
  templates: 'New Plans',
  annotations: 'Appearance',
  'door-window-library': 'Library Browser',
  'interior-lighting': 'Render',
};

export interface PrefsSectionLike {
  id: string;
  title: string;
  path?: string[];
}

export function prefsPanelOf(s: PrefsSectionLike): string {
  return s.path?.[0] ?? PREFS_PATHS[s.id] ?? s.title;
}

export interface PrefsPanelInfo<S> {
  name: string;
  live: boolean;
  sections: S[];
}

/** Chief's 25 panels in order (greyed when we have nothing), then panels for unknown sections. */
export function groupPrefs<S extends PrefsSectionLike>(sections: S[]): PrefsPanelInfo<S>[] {
  const by = new Map<string, S[]>();
  for (const s of sections) {
    const p = prefsPanelOf(s);
    by.set(p, [...(by.get(p) ?? []), s]);
  }
  const out: PrefsPanelInfo<S>[] = PREFS_PANELS.map((name) => ({ name, live: LIVE_PREFS_PANELS.has(name) || by.has(name), sections: by.get(name) ?? [] }));
  for (const [name, list] of by) if (!(PREFS_PANELS as readonly string[]).includes(name)) out.push({ name, live: true, sections: list });
  return out;
}
