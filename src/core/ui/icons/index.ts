// The Chief Architect style icon set: one 20 x 20 SVG per toolbar button,
// tool, command and Edit Toolbar action, looked up by id. Features need no
// edits: the central map covers every registered id; a command's or tool's
// own `icon` is the fallback, then a prefix rule (e.g. every door preset of
// the door/window library shares the door icon), then a lettered tile.
//
// Colours are CSS custom properties (see css/toolbars.css), so the set
// switches to its dark variant with the interface theme.

import { commands, tools } from '../../registry';
import { BUILD_ICONS, MOTIFS } from './set-build';
import { COMMON_ICONS } from './set-common';
import { C, l, p, r, svg, t } from './parts';

export { C as ICON_COLORS, svg as iconSvgWrap } from './parts';

/** Icon bodies (inside a 20 x 20 SVG), keyed by id. */
export const ICONS: Record<string, string> = { ...COMMON_ICONS, ...BUILD_ICONS };
// The Edit Toolbar click modes are tools too; they share their button's icon.
for (const [tool, btn] of [
  ['edit-p2p-move', 'edit.p2pMove'],
  ['edit-center', 'edit.center'],
  ['edit-break', 'edit.addBreak'],
  ['edit-parallel', 'edit.parallel'],
  ['edit-reflect', 'edit.reflect'],
  ['edit-cad-pick', 'cad.trim'],
  ['cad.addBreak', 'edit.addBreak'],
]) ICONS[tool] = ICONS[btn];

const fridge = (): string => r(5, 1.5, 10, 17, C.paper, C.line, 1, 1) + l(5, 7, 15, 7, C.line, 0.8) + l(7, 3, 7, 5.5, C.soft, 1.1) + l(7, 9, 7, 13, C.soft, 1.1);
const sink = (): string => p('M2 8h16l-2 7H4z', C.paper, C.line, 1) + p('M5 9.5h10l-1.2 4H6.2z', C.glass, C.line, 0.7) + p('M10 8V4h3', 'none', C.soft, 1.3);
const fireplace = (): string => r(2, 4, 16, 14, C.brick, C.line, 1) + r(2, 2.5, 16, 2, C.greyL, C.line, 0.8) + p('M5 18v-7a5 4 0 0 1 10 0v7z', '#3c3c3c', C.line, 0.8) + p('M10 17c-2.5-1-2.5-3.5 0-6c2.5 2.5 2.5 5 0 6z', C.orange, C.yellow, 0.6);
const furniture = (): string => p('M3 18v-7h3v-4h8v4h3v7', C.wood, C.line, 0.9) + p('M3 14h14', 'none', C.woodD, 0.8);

/** Prefix rules for families of ids (presets, library shortcuts...). Longest prefix first. */
const PREFIX_RULES: [string, () => string][] = [
  // Camera navigation commands (core/view3d-nav.ts) share the 3D Navigation buttons' icons.
  ['view3d.move', () => ICONS['view3d.dolly']],
  ['view3d.mouseTilt', () => ICONS['view3d.tilt']],
  ['view3d.keyTilt', () => ICONS['view3d.tilt']],
  ['view3d.keyPan', () => ICONS['view3d.pan']],
  ['view3d.keyDolly', () => ICONS['view3d.dolly']],
  ['view3d.', () => ICONS['view3d.orbit']],
  ['view.actionHistory', () => ICONS['edit.undo']],
  // Layer Painter / Layer Eyedropper (core/plan-layers.ts).
  ['layer-painter', () => ICONS['edit.objectLayer']],
  ['layer-eyedropper', () => ICONS['paint-eyedropper']],
  ['dwl.place.door-', MOTIFS.hinged],
  ['dwl.place.window-', MOTIFS.winFront],
  ['dwl.place.opening-', MOTIFS.doorway],
  ['dwl.place.', MOTIFS.hinged],
  ['fixtures.place.fx-fireplace', fireplace],
  ['fixtures.place.fx-wood-stove', fireplace],
  ['fixtures.place.fx-toilet', sink],
  ['fixtures.place.fx-tub', sink],
  ['fixtures.place.fx-shower', sink],
  ['fixtures.place.fx-sink', sink],
  ['fixtures.place.', fridge],
  ['fixtures.library.', () => ICONS['interior.library']],
  ['rendering.technique.', () => ICONS['rendering.technique.standard']],
  ['rendering.', () => ICONS['rendering.technique.standard']],
  ['cameras.', () => ICONS.camera],
  ['layout.', () => ICONS['layout.open']],
  ['site-', () => ICONS['site.showContours']],
  ['site.', () => ICONS['site.showContours']],
  ['plants.', MOTIFS.tree],
  ['electrical.', MOTIFS.outlet],
  ['plumbing.', () => ICONS.pipe],
  ['hvac.', () => ICONS.duct],
  ['cabinet', MOTIFS.baseCab],
  ['furniture', furniture],
  ['materials.', () => ICONS.paint],
  ['annotate.', () => ICONS['dim-manual']],
  ['dim-', () => ICONS['dim-manual']],
  ['stair', () => ICONS.stair],
  ['roofs.', () => ICONS['roofs.build']],
  ['ceilings.', () => ICONS['ceilings.flat']],
  ['framing.', () => ICONS['framing.settings']],
  ['foundation.', () => ICONS['foundation.build']],
  ['levels.', () => ICONS['levels.change']],
  ['estimating.', () => ICONS['estimating.all']],
  ['moldings.', () => ICONS['moldings.defaults']],
  ['schedules.', () => ICONS['schedules.open']],
  ['wallTypes.', () => ICONS['wallTypes.edit']],
  ['cad', () => ICONS['cad-line']],
  ['templates.', () => ICONS['templates.new']],
];
PREFIX_RULES.sort((a, b) => b[0].length - a[0].length);

function isSvgMarkup(s: string | undefined): boolean {
  return !!s && s.trim().startsWith('<svg');
}

/** The icon body for an id from the central map or a prefix rule, or null. */
export function iconBody(id: string): string | null {
  const own = ICONS[id];
  if (own) return own;
  for (const [prefix, make] of PREFIX_RULES) if (id.startsWith(prefix)) return make();
  return null;
}

/** True when the central set (or a prefix rule) draws this id. */
export function hasChiefIcon(id: string): boolean {
  return iconBody(id) !== null;
}

/**
 * The designed icon for an id (central set, prefix rule, or the command's or
 * tool's own SVG), without the lettered placeholder; undefined when there is
 * none. Menus use this, so an item shows the same icon as its toolbar button.
 */
export function designedIcon(id: string): string | undefined {
  const body = iconBody(id);
  if (body) return svg(body);
  const reg = (commands.get(id) as { icon?: string } | undefined)?.icon ?? tools.get(id)?.icon;
  return reg && isSvgMarkup(reg) ? reg : undefined;
}

/** A lettered tile used when nothing else draws an id. */
export function letterIcon(label: string): string {
  const ch = (label.replace(/[^A-Za-z0-9]/g, '')[0] ?? '?').toUpperCase();
  return svg(r(2, 2, 16, 16, C.blueL, C.blue, 1, 3) + t(10, 14, ch, 10, C.line, 800));
}

/**
 * Full SVG markup for a toolbar / menu / Edit Toolbar id. Order: the
 * central Chief set, then the command's or tool's own `icon` (SVG markup or
 * a glyph), then a prefix rule, then a lettered tile.
 */
export function iconFor(id: string, label?: string): string {
  const own = ICONS[id];
  if (own) return svg(own);
  const reg = (commands.get(id) as { icon?: string } | undefined)?.icon ?? tools.get(id)?.icon;
  if (reg && isSvgMarkup(reg)) return reg;
  const body = iconBody(id);
  if (body) return svg(body);
  if (reg && reg.trim()) return svg(r(2, 2, 16, 16, C.paper, C.line, 1, 3) + t(10, 14, reg.trim().slice(0, 2), 9, C.line, 800));
  const lab = label ?? commands.get(id)?.label ?? tools.get(id)?.label ?? id.split('.').pop() ?? id;
  return letterIcon(lab);
}

/** An <span class="ico"> element holding the icon for an id. */
export function iconEl(id: string, label?: string): HTMLSpanElement {
  const s = document.createElement('span');
  s.className = 'ico';
  s.innerHTML = iconFor(id, label);
  return s;
}

