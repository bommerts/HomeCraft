// Icons of the Build > Trim tools (20 x 20, the Chief icon set's palette and
// helpers). They join the central icon map, so menus, toolbars and the
// Child Tool Palette all show them (ids under "moldings." otherwise share
// the Molding Defaults icon).

import { ICONS } from '../../core/ui/icons/index';
import { C, l, p, r, svg } from '../../core/ui/icons/parts';

export const TRIM_ICON_BODIES: Record<string, string> = {
  'moldings.line': p('M2 14L14 2l4 4L6 18z', C.wood, C.line, 0.9) + p('M4.5 15.5L15.5 4.5', 'none', C.woodD, 0.8),
  'moldings.polyline': p('M2 3h16v14H2zM5.5 6.5v7h9v-7z', C.wood, C.line, 0.9) + p('M3.7 4.7h12.6v10.6H3.7z', 'none', C.woodD, 0.6),
  'moldings.cornerBoards': r(3, 3, 14, 14, C.greyL, C.line, 0.8) + p('M3 3h5v14H3z', C.paper, C.line, 1) + p('M3 3h14v4H3z', C.paper, C.line, 1),
  'moldings.quoins':
    r(3, 3, 14, 14, C.greyL, C.line, 0.8) +
    p('M3 3h9v3H3z', C.concrete, C.line, 0.9) +
    p('M3 7h5v3H3z', C.concrete, C.line, 0.9) +
    p('M3 11h9v3H3z', C.concrete, C.line, 0.9) +
    p('M3 15h5v2H3z', C.concrete, C.line, 0.9),
  'moldings.autoCornerBoards': r(3, 3, 14, 14, C.greyL, C.line, 0.8) + p('M3 3h4v14H3zM13 3h4v14h-4z', C.paper, C.line, 0.9) + l(8.5, 10, 11.5, 10, C.green, 1.4) + l(10, 8.5, 10, 11.5, C.green, 1.4),
  'moldings.autoQuoins': r(3, 3, 14, 14, C.greyL, C.line, 0.8) + p('M3 3h6v3H3zM3 8h3v3H3zM3 13h6v3H3zM11 3h6v3h-6zM14 8h3v3h-3zM11 13h6v3h-6z', C.concrete, C.line, 0.8),
  'moldings.replace': p('M2 4h16v3H6v10H2z', C.wood, C.line, 0.9) + p('M9 10h7m-2.5-2.5L16 10l-2.5 2.5', 'none', C.blue, 1.4) + p('M16 15H9m2.5 2.5L9 15l2.5-2.5', 'none', C.green, 1.4),
};

for (const [id, body] of Object.entries(TRIM_ICON_BODIES)) if (!ICONS[id]) ICONS[id] = body;

/** Full SVG markup of a trim icon (for a tool's or command's own `icon`). */
export const trimIcon = (id: string): string => svg(TRIM_ICON_BODIES[id] ?? '');
