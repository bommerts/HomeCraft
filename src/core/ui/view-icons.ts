// Small full-colour 16 px icons for view types (tabs, tile title bars, the
// Project Browser) and side windows, in the spirit of Chief's detailed
// toolbar art: a white sheet with a blue plan, a camera, a house overview, a
// section marker, a layout page, a table. Kept here (not in the toolbar's
// icon set) so the view tabs stand on their own.

import type { ViewKind } from '../registry';

const svg = (body: string): string => `<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">${body}</svg>`;

export const VIEW_ICONS: Record<ViewKind, string> = {
  plan: svg(
    '<rect x="1.5" y="1.5" width="13" height="13" fill="#fff" stroke="#3b6fb6"/><path d="M3.5 3.5h9v9h-9z" fill="none" stroke="#1d3f73" stroke-width="1.4"/><path d="M8 3.5v4.5h4.5M3.5 9h2.5" fill="none" stroke="#1d3f73" stroke-width="1"/>',
  ),
  camera: svg(
    '<rect x="1.5" y="5" width="9.5" height="7" rx="1" fill="#5b6f86" stroke="#2c3a4b"/><path d="M11 7.2 14.5 5v7L11 9.8z" fill="#8aa1bb" stroke="#2c3a4b" stroke-linejoin="round"/><circle cx="6.2" cy="8.5" r="2" fill="#bfe0ff" stroke="#2c3a4b"/>',
  ),
  overview: svg(
    '<path d="M2 8.5 8 3.5l6 5" fill="none" stroke="#a5402d" stroke-width="1.6" stroke-linejoin="round"/><path d="M3.5 8v6h9V8" fill="#f3e6c9" stroke="#6b5a3e"/><rect x="7" y="10.5" width="2.2" height="3.5" fill="#7a5532"/><rect x="4.6" y="9.4" width="1.8" height="1.6" fill="#9fd0f5"/><rect x="10" y="9.4" width="1.8" height="1.6" fill="#9fd0f5"/>',
  ),
  elevation: svg(
    '<rect x="1.5" y="6" width="13" height="8" fill="#e9eef4" stroke="#55606d"/><path d="M1.5 6 8 2l6.5 4" fill="none" stroke="#55606d"/><path d="M8 1v14" stroke="#d13b2a" stroke-width="1.4" stroke-dasharray="2 1.2"/><path d="m10.5 3 3 0-1.5 2z" fill="#d13b2a"/>',
  ),
  walk: svg(
    '<circle cx="8.5" cy="2.8" r="1.6" fill="#2f6db5"/><path d="M8 5 6 9l2.2 1.5L7 15M8 5l2.2 3.2 2.3.8M6.3 8.6 4 9.5M8.4 10.6l2.3 4" fill="none" stroke="#2f6db5" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>',
  ),
  raytrace: svg(
    '<circle cx="7" cy="9" r="5" fill="#ffd36b" stroke="#a87412"/><path d="M12.5 1.5v4M10.5 3.5h4" stroke="#e08a00" stroke-width="1.3"/><circle cx="5.6" cy="7.6" r="1.4" fill="#fff6d6"/>',
  ),
  layout: svg(
    '<rect x="2" y="1.5" width="12" height="13" fill="#fff" stroke="#55606d"/><rect x="3.5" y="3" width="6" height="5" fill="#cfe2f7" stroke="#3b6fb6" stroke-width=".8"/><path d="M3.5 10h9M3.5 12h6" stroke="#8b939c"/><rect x="10.5" y="3" width="2" height="5" fill="#e8c46a"/>',
  ),
  'materials-list': svg(
    '<rect x="1.5" y="2" width="13" height="12" fill="#fff" stroke="#55606d"/><path d="M1.5 5h13M1.5 8h13M1.5 11h13M6 2v12" stroke="#8b939c"/><rect x="1.5" y="2" width="13" height="3" fill="#3f8d4e" opacity=".85"/>',
  ),
  workspace: svg('<rect x="1.5" y="2" width="13" height="12" fill="#fff" stroke="#55606d"/><path d="M1.5 5h13" stroke="#3b6fb6" stroke-width="2"/>'),
};

export const SIDE_ICONS: Record<string, string> = {
  'library-browser': svg(
    '<rect x="1.5" y="2" width="3" height="12" fill="#c8693a" stroke="#6e3417"/><rect x="5" y="3" width="3" height="11" fill="#3b78c4" stroke="#1d3f73"/><path d="m9 4.2 2.8-.8 2.7 10-2.8.8z" fill="#5aa555" stroke="#2c5a28"/>',
  ),
  'project-browser': svg(
    '<path d="M1.5 4h5l1.2 1.4h6.8V14h-13z" fill="#f2c94c" stroke="#9c7a17"/><rect x="4" y="7.5" width="8" height="5" fill="#fff" stroke="#3b6fb6"/><path d="M5.5 9h5M5.5 11h3" stroke="#3b6fb6"/>',
  ),
  layers: svg(
    '<path d="m8 2 6.5 3.2L8 8.4 1.5 5.2z" fill="#7fb3e8" stroke="#1d3f73"/><path d="m1.5 8 6.5 3.2L14.5 8" fill="none" stroke="#1d3f73"/><path d="m1.5 10.8 6.5 3.2 6.5-3.2" fill="none" stroke="#1d3f73"/>',
  ),
  properties: svg(
    '<rect x="2" y="1.5" width="12" height="13" fill="#fff" stroke="#55606d"/><path d="M4 4.5h3M4 7.5h3M4 10.5h3" stroke="#55606d"/><rect x="8" y="3.5" width="4" height="2" fill="#cfe2f7" stroke="#3b6fb6" stroke-width=".7"/><rect x="8" y="6.5" width="4" height="2" fill="#cfe2f7" stroke="#3b6fb6" stroke-width=".7"/><rect x="8" y="9.5" width="4" height="2" fill="#cfe2f7" stroke="#3b6fb6" stroke-width=".7"/>',
  ),
};

export function sideIcon(id: string): string {
  return SIDE_ICONS[id] ?? svg('<rect x="2" y="2" width="12" height="12" fill="#fff" stroke="#55606d"/><path d="M2 5h12" stroke="#3b6fb6" stroke-width="2"/>');
}

/** Library Browser item and folder icons. */
export const LIB_ICONS = {
  folder: svg('<path d="M1.5 3.5h5l1.3 1.5h6.7v8.5h-13z" fill="#f2c94c" stroke="#9c7a17"/>'),
  folderOpen: svg('<path d="M1.5 3.5h5l1.3 1.5h5.7v2H4.2l-2.7 6.5z" fill="#e7b934" stroke="#9c7a17"/><path d="M4.2 7h11l-2.6 6.5h-11z" fill="#f6d872" stroke="#9c7a17"/>'),
  catalog: svg('<rect x="2" y="2" width="12" height="12" rx="1.5" fill="#2f6db5" stroke="#1d3f73"/><path d="M5 5h6M5 8h6M5 11h4" stroke="#fff" stroke-width="1.3"/>'),
  user: svg('<rect x="2" y="2" width="12" height="12" rx="1.5" fill="#3f8d4e" stroke="#21522a"/><circle cx="8" cy="6.5" r="2.2" fill="#fff"/><path d="M4 12.5c.6-2.3 2.1-3.3 4-3.3s3.4 1 4 3.3" fill="#fff"/>'),
  star: svg('<path d="m8 1.8 1.9 3.9 4.3.6-3.1 3 .7 4.3L8 11.6l-3.8 2 .7-4.3-3.1-3 4.3-.6z" fill="#f5c518" stroke="#a37f00" stroke-linejoin="round"/>'),
  starOff: svg('<path d="m8 1.8 1.9 3.9 4.3.6-3.1 3 .7 4.3L8 11.6l-3.8 2 .7-4.3-3.1-3 4.3-.6z" fill="none" stroke="#7b7b7b" stroke-linejoin="round"/>'),
  back: svg('<path d="M10 3 5 8l5 5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>'),
  forward: svg('<path d="m6 3 5 5-5 5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>'),
  list: svg('<path d="M2 3.5h2M6 3.5h8M2 8h2M6 8h8M2 12.5h2M6 12.5h8" stroke="currentColor" stroke-width="1.6"/>'),
  tiles: svg('<rect x="2" y="2" width="5" height="5" fill="currentColor"/><rect x="9" y="2" width="5" height="5" fill="currentColor"/><rect x="2" y="9" width="5" height="5" fill="currentColor"/><rect x="9" y="9" width="5" height="5" fill="currentColor"/>'),
  settings: svg('<circle cx="8" cy="8" r="2.3" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M8 1.5v2.2M8 12.3v2.2M1.5 8h2.2M12.3 8h2.2M3.4 3.4 5 5M11 11l1.6 1.6M3.4 12.6 5 11M11 5l1.6-1.6" stroke="currentColor" stroke-width="1.4"/>'),
  refresh: svg('<path d="M13 8a5 5 0 1 1-1.6-3.7" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M12.6 1.8v3.2H9.4" fill="none" stroke="currentColor" stroke-width="1.5"/>'),
  search: svg('<circle cx="6.8" cy="6.8" r="4.3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="m10 10 4.2 4.2" stroke="currentColor" stroke-width="1.7"/>'),
  floor: svg('<rect x="1.5" y="9" width="13" height="4.5" fill="#d9c8a7" stroke="#6b5a3e"/><path d="M1.5 9 5 5.5h9.5V9" fill="#efe3c9" stroke="#6b5a3e"/>'),
  schedule: svg('<rect x="1.5" y="2" width="13" height="12" fill="#fff" stroke="#55606d"/><path d="M1.5 5.5h13M1.5 9h13M5.5 2v12" stroke="#8b939c"/><rect x="1.5" y="2" width="13" height="3.5" fill="#b9d3f6"/>'),
  page: svg('<path d="M3 1.5h7l3 3v10H3z" fill="#fff" stroke="#55606d"/><path d="M10 1.5v3h3" fill="none" stroke="#55606d"/><rect x="4.5" y="6" width="7" height="4.5" fill="#cfe2f7" stroke="#3b6fb6" stroke-width=".7"/>'),
  planView: svg('<rect x="1.5" y="1.5" width="13" height="13" fill="#fff" stroke="#3b6fb6"/><path d="M4 4h8v8H4z" fill="none" stroke="#6b7f99"/><path d="M4 8h8M8 8v4" stroke="#6b7f99"/><path d="M10.5 11.5l3-3" stroke="#3b6fb6" stroke-width="1.4"/>'),
};

/** Tree expand arrows (9 x 9 triangles in the muted text colour): closed points right, open points down. */
export function twisty(open: boolean): string {
  return open
    ? '<svg viewBox="0 0 9 9" width="9" height="9" aria-hidden="true"><path d="M1 2.5h7L4.5 7z" fill="currentColor"/></svg>'
    : '<svg viewBox="0 0 9 9" width="9" height="9" aria-hidden="true"><path d="M2.5 1v7L7 4.5z" fill="currentColor"/></svg>';
}
