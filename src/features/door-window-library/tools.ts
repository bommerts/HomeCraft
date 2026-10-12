// Placement tools and their door / window types. The Build > Door and Window
// children each place their own type from that type's defaults (Chief
// Architect [M p.572-574, p.604]): Hinged Door and Sliding Door pick the
// interior or exterior defaults from the rooms on either side of the wall;
// Doorway, Garage, Bay and Bow Window tools, and the Pocket, Bifold, Fixed,
// Barn, Shower, Box Window, Pass-Through and Wall Niche menu items, place
// their type. Library styles place through the core's 'place-opening' tool
// (and fill a doorway they are clicked on). The plan hook here turns a click
// into a style, size and interior/exterior choice.

import type { App } from '../../core/app';
import { wallDir, type Opening, type Wall } from '../../core/model';
import { openingStyles, registerCommand, tools } from '../../core/registry';
import { perp } from '../../core/geometry';
import { PLACE_OPENING_TOOL, placementHooks, placingPreset, registerPlacementTool, startPlacingOpening, type PlacementPlan, type PlacementRequest } from '../openings/index';
import { keyForFamily, placedDefaults, TOOL_TYPES, TYPE_COMMANDS, typeInfo, type DefaultsKey } from './defaults';
import { openTypeDefaults, sectionId } from './defaults-ui';
import { sideInfo } from './resolve';
import { specs } from './styles';

/** Is a door at this spot of the wall an exterior door (Chief: an interior room on one side only)? */
export function exteriorAt(app: App, wall: Wall, offset: number): boolean {
  const o: Opening = { id: 'probe', wallId: wall.id, kind: 'door', offset, width: 30, height: 80, sill: 0 };
  const u = wallDir(wall);
  try {
    return sideInfo(app, o, wall, u, perp(u)).exterior;
  } catch {
    return false;
  }
}

/** The door / window type a tool or preset places at this spot. */
export function typeFor(app: App, req: Pick<PlacementRequest, 'toolId' | 'style' | 'typeMode' | 'wall' | 'offset'>): { key: DefaultsKey; exterior: boolean } | null {
  const exterior = exteriorAt(app, req.wall, req.offset);
  if (req.style === null) {
    const t = TOOL_TYPES[req.toolId];
    return t ? { key: t(exterior), exterior } : null;
  }
  const spec = specs.get(req.style);
  if (!spec) return null;
  return { key: keyForFamily(spec.family, exterior), exterior };
}

/** Chief's placement: a type's style and size from its defaults, or a library style at its own size. */
export function planPlacement(app: App, req: PlacementRequest): PlacementPlan | null {
  const t = typeFor(app, req);
  if (!t) return null;
  const info = typeInfo.get(t.key)!;
  const d = placedDefaults(t.key, app.store.data.settings);
  const styleId = req.style === null || req.typeMode ? d.style : req.style;
  const style = openingStyles.get(styleId) ?? openingStyles.get(info.style);
  if (!style) return null;
  const fromDefaults = style.id === d.style;
  const size = fromDefaults ? d : style.defaults;
  const extra: Partial<Opening> = {};
  if (style.kind === 'door') extra.location = t.exterior ? 'exterior' : 'interior';
  return {
    style: style.id,
    kind: style.kind,
    width: size.width,
    height: size.height,
    sill: style.kind === 'door' ? 0 : size.sill,
    extra,
    label: fromDefaults ? info.label : style.label,
  };
}

placementHooks.plan = planPlacement;
// Chief names door dialogs by type ("Exterior Door Specification") and units "Mulled Unit".
placementHooks.title = (o) => {
  if (o.mulled) return 'Mulled Unit';
  if (o.kind === 'door' && o.location) return o.location === 'exterior' ? 'Exterior Door' : 'Interior Door';
  return null;
};
placementHooks.openDefaults = (app, toolId, style) => {
  const keys: DefaultsKey[] = [];
  if (style === null || toolId !== PLACE_OPENING_TOOL) {
    const t = TOOL_TYPES[toolId];
    if (t) keys.push(...new Set([t(false), t(true)]));
  }
  if (!keys.length && style) {
    const spec = specs.get(style);
    if (spec) keys.push(...new Set([keyForFamily(spec.family, false), keyForFamily(spec.family, true)]));
  }
  if (keys.length) openTypeDefaults(app, keys);
};

const ICON = {
  opening: '<svg viewBox="0 0 16 16"><path d="M1.5 6h3v4h-3zM11.5 6h3v4h-3z" fill="currentColor"/><path d="M4.5 4.5c1-2 6-2 7 0" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4.5 8h7" stroke="currentColor" stroke-width="1" stroke-dasharray="1.5 1.5"/></svg>',
  sliding: '<svg viewBox="0 0 16 16"><path d="M1 7h2M13 7h2" stroke="currentColor" stroke-width="2"/><rect x="3" y="5" width="6" height="2" fill="none" stroke="currentColor" stroke-width="1.1"/><rect x="7" y="8" width="6" height="2" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M8 13h5m-1.5-1.3L13 13l-1.5 1.3" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
  garage: '<svg viewBox="0 0 16 16"><path d="M1 13V6l7-4 7 4v7" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4 13V8h8v5M4 9.7h8M4 11.4h8" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
  bay: '<svg viewBox="0 0 16 16"><path d="M1 6h3l2.5 3.5h3L12 6h3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M4 4.5h8" stroke="currentColor" stroke-width="1"/></svg>',
  bow: '<svg viewBox="0 0 16 16"><path d="M1 6h2.5" stroke="currentColor" stroke-width="1.5"/><path d="M3.5 6q4.5 6 9 0" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M12.5 6H15" stroke="currentColor" stroke-width="1.5"/></svg>',
};

/** Default Settings sections a tool's type uses (Hinged and Sliding Door: interior and exterior). */
function toolDefaults(toolId: string): string[] {
  const t = TOOL_TYPES[toolId];
  return t ? [...new Set([t(false), t(true)])].map(sectionId) : [];
}

registerPlacementTool({ id: 'opening', label: 'Doorway', group: 'doors', menu: 'Openings', key: 'o', order: 5, icon: ICON.opening, style: 'cased-opening', noun: 'doorway', defaults: toolDefaults('opening'), description: 'Place a doorway (a cased opening without a door) from the Doorway Defaults.' });
registerPlacementTool({ id: 'sliding-door', label: 'Sliding Door', group: 'doors', menu: 'Openings', order: 10, icon: ICON.sliding, style: 'door-sliding-2', noun: 'door', defaults: toolDefaults('sliding-door'), description: 'Place a sliding door: bypass doors in interior walls, a glass patio door in exterior walls.' });
registerPlacementTool({ id: 'garage-door', label: 'Garage Door', group: 'doors', menu: 'Openings', order: 20, icon: ICON.garage, style: 'door-garage-16', noun: 'door', defaults: toolDefaults('garage-door'), description: 'Place a sectional garage door from the Garage Door Defaults.' });
registerPlacementTool({ id: 'bay-window', label: 'Bay Window', group: 'windows', menu: 'Openings', order: 10, icon: ICON.bay, style: 'window-bay', noun: 'window', defaults: toolDefaults('bay-window'), description: 'Place a bay window (three units at 45°).' });
registerPlacementTool({ id: 'bow-window', label: 'Bow Window', group: 'windows', menu: 'Openings', order: 11, icon: ICON.bow, style: 'window-bow', noun: 'window', defaults: toolDefaults('bow-window'), description: 'Place a bow window (a curved series of units).' });
// The core's Hinged Door and Window tools.
for (const id of ['door', 'window']) {
  const t = tools.get(id);
  if (t) t.defaults = toolDefaults(id);
}

// ---------------------------------------------------------------------------
// Menu commands: Openings > Doors / Windows / Doorways & Niches (also the Library Browser's items)

/** Start placing a style; Build menu presets that stand for a type place that type from its defaults. */
export function placeStyle(app: App, styleId: string): void {
  startPlacingOpening(app, styleId, { type: !!TYPE_COMMANDS[styleId] });
}

const MENU: [string, string[]][] = [
  ['Openings/Doors', ['hinged', 'door-slab', 'door-shaker', 'door-double', 'door-entry', 'door-sliding-2', 'door-bypass', 'door-pocket', 'door-bifold-2', 'door-barn', 'door-garage-16', 'door-fixed', 'door-shower']],
  ['Openings/Windows', ['double-hung', 'window-single-hung', 'window-fixed', 'window-casement', 'window-awning', 'window-hopper', 'window-sliding-2', 'window-bay', 'window-box', 'window-bow', 'window-garden', 'window-round-top', 'window-transom', 'window-octagon', 'window-round', 'opening-pass-through', 'window-niche']],
  ['Openings/Doorways', ['cased-opening', 'opening-arched', 'opening-wrapped']],
];

MENU.forEach(([menu, ids], mi) => {
  ids.forEach((id, i) => {
    const s = specs.get(id);
    if (!s) return;
    const type = TYPE_COMMANDS[id];
    const defaults = type ? [sectionId(type)] : [...new Set([keyForFamily(s.family, false), keyForFamily(s.family, true)])].map(sectionId);
    registerCommand({
      id: `dwl.place.${id}`,
      label: type ? typeInfo.get(type)!.label : s.family === 'garage' ? 'Garage Door' : s.label,
      menu,
      order: 100 + mi * 100 + i,
      description: type ? `Place a ${typeInfo.get(type)!.label.toLowerCase()} from its defaults.` : `Place a ${s.label.toLowerCase()} from the library.`,
      checked: (app) => placingPreset(app) === id,
      defaults,
      run: (app) => placeStyle(app, id),
    });
  });
});

registerCommand({
  id: 'dwl.library',
  label: 'Doors & Windows Library…',
  menu: 'Openings',
  order: 40,
  separator: true,
  run: (app) => app.ui.showPanel('openings-library'),
});
