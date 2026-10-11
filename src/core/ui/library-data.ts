// The Library Browser's catalog tree [M p.990–996; spec §9.1]: our library
// objects, door and window styles and materials, arranged like Chief's Core
// Catalogs (Architectural, Interiors, Exteriors, Materials, Shapes) and User
// Catalog. Folders and items are always alphabetical. Pure data: the browser
// (library-browser.ts) feeds it the registries; tests feed it plain lists.

export type LibKind = 'object' | 'door' | 'window' | 'doorway' | 'material';
export type CatalogRoot = 'core' | 'user';

export interface LibItem {
  /** Unique key: 'obj:<id>', 'open:<styleId>', 'mat:<id>'. */
  key: string;
  /** Registry id of the object, opening style or material. */
  id: string;
  name: string;
  kind: LibKind;
  catalog: CatalogRoot;
  /** Folder path below the catalog root, e.g. ['Architectural', 'Cabinets', 'Base']. */
  path: string[];
  /** Size text, e.g. 36" × 24" × 34 1/2". */
  size?: string;
  keywords: string[];
}

export interface LibFolder {
  /** 'core', 'core/Architectural', 'core/Architectural/Doors', 'user/Materials'... */
  key: string;
  name: string;
  children: LibFolder[];
  items: LibItem[];
}

export const ROOT_NAMES: Record<CatalogRoot, string> = { core: 'Core Catalogs', user: 'User Catalog' };

/** Top-level order inside Core Catalogs (the rest alphabetical after these). */
const CORE_ORDER = ['Architectural', 'Interiors', 'Exteriors', 'Materials', 'Shapes'];

/** Where a library object's category ("Cabinets/Base", "Plumbing/Bath"...) lives in Core Catalogs. */
export function objectPath(category: string): string[] {
  const parts = category
    .split('/')
    .map((s) => s.trim())
    .filter(Boolean);
  const [top = 'Other', ...rest] = parts;
  switch (top) {
    case 'Cabinets':
    case 'Electrical':
    case 'Fireplaces':
    case 'Structure':
    case 'Mechanical':
    case 'Stairs':
      return ['Architectural', top, ...rest];
    case 'Appliances':
    case 'Furniture':
    case 'Lighting':
    case 'Decor':
      return ['Interiors', top, ...rest];
    case 'Plumbing':
      return ['Interiors', 'Bath and Kitchen Fixtures', ...rest];
    case 'Plants':
    case 'Outdoor':
      return ['Exteriors', top, ...rest];
    case 'Shapes':
      return ['Shapes', ...rest];
    default:
      return ['Other', top, ...rest];
  }
}

/** Door, window and doorway styles: Core Catalogs ▸ Architectural ▸ Doors / Windows / Doorways. */
export function openingPath(category: string | undefined, kind: string): { path: string[]; kind: LibKind } {
  const parts = (category ?? '')
    .split('/')
    .map((s) => s.trim())
    .filter(Boolean);
  const top = parts[0] ?? (kind === 'window' ? 'Windows' : 'Doors');
  if (top === 'Windows') return { path: ['Architectural', 'Windows', ...parts.slice(1)], kind: 'window' };
  if (top === 'Doors') return { path: ['Architectural', 'Doors', ...parts.slice(1)], kind: 'door' };
  if (top === 'Openings' || kind === 'opening') return { path: ['Architectural', 'Doorways', ...parts.slice(1)], kind: 'doorway' };
  return { path: ['Architectural', kind === 'window' ? 'Windows' : 'Doors', ...parts], kind: kind === 'window' ? 'window' : 'door' };
}

/** Materials: Core Catalogs ▸ Materials ▸ <category>; the user's own materials in User Catalog ▸ Materials. */
export function materialPath(category: string, customCategory: string): { catalog: CatalogRoot; path: string[] } {
  const parts = category
    .split('/')
    .map((s) => s.trim())
    .filter(Boolean);
  if (parts[0] === customCategory) return { catalog: 'user', path: ['Materials', ...parts.slice(1)] };
  return { catalog: 'core', path: ['Materials', ...(parts.length ? parts : ['Other'])] };
}

export function folderKey(catalog: CatalogRoot, path: readonly string[]): string {
  return [catalog, ...path].join('/');
}

function sortFolders(list: LibFolder[], top: boolean): void {
  list.sort((a, b) => {
    if (top) {
      const ia = CORE_ORDER.indexOf(a.name);
      const ib = CORE_ORDER.indexOf(b.name);
      if (ia !== ib) return (ia < 0 ? 99 : ia) - (ib < 0 ? 99 : ib);
    }
    return a.name.localeCompare(b.name);
  });
  for (const f of list) {
    sortFolders(f.children, false);
    f.items.sort((a, b) => a.name.localeCompare(b.name));
  }
}

/** The two catalog roots with their folder trees. User Catalog is always there (empty until the user makes materials). */
export function buildTree(items: readonly LibItem[]): LibFolder[] {
  const roots: Record<CatalogRoot, LibFolder> = {
    core: { key: 'core', name: ROOT_NAMES.core, children: [], items: [] },
    user: { key: 'user', name: ROOT_NAMES.user, children: [], items: [] },
  };
  for (const it of items) {
    let node = roots[it.catalog];
    const acc: string[] = [];
    for (const part of it.path) {
      acc.push(part);
      let next = node.children.find((c) => c.name === part);
      if (!next) {
        next = { key: folderKey(it.catalog, acc), name: part, children: [], items: [] };
        node.children.push(next);
      }
      node = next;
    }
    node.items.push(it);
  }
  sortFolders(roots.core.children, true);
  sortFolders(roots.user.children, false);
  return [roots.core, roots.user];
}

export function findFolder(roots: readonly LibFolder[], key: string): LibFolder | null {
  for (const r of roots) {
    if (r.key === key) return r;
    if (key.startsWith(`${r.key}/`)) {
      const f = findFolder(r.children, key);
      if (f) return f;
    }
  }
  return null;
}

/** Every item in a folder and (optionally) its subfolders. */
export function itemsIn(folder: LibFolder, subfolders: boolean): LibItem[] {
  const out = [...folder.items];
  if (subfolders) for (const c of folder.children) out.push(...itemsIn(c, true));
  return out;
}

/** The folder keys from the root down to `key` (to expand the tree to it). */
export function ancestors(key: string): string[] {
  const parts = key.split('/');
  return parts.map((_, i) => parts.slice(0, i + 1).join('/'));
}

export interface LibFilter {
  /** Folder to look in; null = all catalogs. */
  folder: string | null;
  subfolders: boolean;
  /** Committed search parameters (chips) plus the text being typed. "Path: A/B" limits the folder path. */
  terms: readonly string[];
  favorites?: ReadonlySet<string> | null;
}

/** Split a search string into words (quotes keep phrases). */
export function searchWords(text: string): string[] {
  const out: string[] = [];
  const re = /"([^"]+)"|(\S+)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) out.push((m[1] ?? m[2]).toLowerCase());
  return out;
}

const KIND_WORDS: Record<LibKind, string> = { object: 'object', door: 'door', window: 'window', doorway: 'doorway opening', material: 'material' };

export function matches(it: LibItem, term: string): boolean {
  const t = term.trim();
  if (!t) return true;
  const path = /^path\s*:\s*(.+)$/i.exec(t);
  if (path) {
    const want = path[1].toLowerCase().replace(/\s*\/\s*/g, '/');
    return [ROOT_NAMES[it.catalog], ...it.path].join('/').toLowerCase().includes(want);
  }
  const hay = `${it.name} ${it.path.join(' ')} ${it.keywords.join(' ')} ${KIND_WORDS[it.kind]}`.toLowerCase();
  return searchWords(t).every((w) => hay.includes(w));
}

/** The Filter Results list: items in the folder that match every term, alphabetical. */
export function filterItems(roots: readonly LibFolder[], f: LibFilter): LibItem[] {
  let pool: LibItem[];
  const folder = f.folder ? findFolder(roots, f.folder) : null;
  if (folder) pool = itemsIn(folder, f.subfolders || f.terms.some((t) => t.trim()));
  else pool = roots.flatMap((r) => itemsIn(r, true));
  const out = pool.filter((it) => (!f.favorites || f.favorites.has(it.key)) && f.terms.every((t) => matches(it, t)));
  return out.sort((a, b) => a.name.localeCompare(b.name) || a.key.localeCompare(b.key));
}

/** Total items under a folder (shown in the tree's tooltips). */
export function countItems(folder: LibFolder): number {
  return folder.items.length + folder.children.reduce((n, c) => n + countItems(c), 0);
}
