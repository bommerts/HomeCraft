// Wall tools that are wall types [M p.374, p.381]:
//   Straight / Curved Pony Wall   walls with a lower wall type below a split
//                                 (Pony Wall Defaults: lower type, split height,
//                                 alignment, cap)
//   Straight Glass Wall           single-layer glass walls (the Glass Wall type)
//   Straight Glass Pony Wall      a glass partition over a half-height wall
// and the Pony Wall Defaults in Default Settings > Walls.

import type { App } from '../../core/app';
import type { PlanData, Wall } from '../../core/model';
import { registerDefaultsSection, registerTool, type Field } from '../../core/registry';
import { chainTool } from '../walls/chain';
import type { NewWallSettings } from '../walls/common';
import { curvedTool } from '../walls/curved';
import { GLASS_WALL } from './library';
import { ALIGN_LABELS, DEFAULT_PONY_HEIGHT, defaultType, findType, newPony, PONY_ALIGNS, ponyDefaults, typeThickness, type PonyAlign } from './logic';
import { typeLabel } from './props';

const MENU = 'Build/Walls';

/** The pony setting of a wall drawn with the Pony Wall tool (from the Pony Wall Defaults). */
function toolPony(app: App, height: number): Partial<Wall> {
  return { pony: newPony(app.store.data, { height, typeId: undefined, extSide: undefined }, true) };
}

// Above the split a pony wall is the plan's exterior Wall Type, wherever it is drawn (walls/common toolWallType).
const ponySettings: NewWallSettings = { thickness: null, height: null, kind: 'wall', interior: false, wallType: 'exterior' };
const ponyIcon = '<svg viewBox="0 0 16 16"><rect x="1.5" y="3" width="13" height="5" fill="currentColor" opacity=".45"/><rect x="1.5" y="8" width="13" height="5.5" fill="currentColor"/></svg>';

/** "Lower wall: Stone-8, split at 3'" for the tools' settings. */
function ponyInfo(app: App): Field {
  const def = ponyDefaults(app.store.data);
  const lower = findType(app.store.data, def.lowerTypeId);
  return { kind: 'info', label: 'Pony Wall Defaults', value: `${lower?.name ?? '—'} below ${def.height}" (${ALIGN_LABELS[def.align]})` };
}

registerTool(
  chainTool({
    id: 'pony-wall',
    label: 'Pony Wall',
    order: 4,
    kind: 'wall',
    settings: ponySettings,
    menu: MENU,
    noun: 'a pony wall',
    description: 'Draws pony (split) walls: the exterior wall type above, the Pony Wall Defaults lower type below.',
    propsTitle: 'New pony walls',
    extra: (app) => toolPony(app, ponySettings.height ?? app.level().height),
    moreFields: (app) => [ponyInfo(app)],
    icon: ponyIcon,
  }),
);

registerTool(
  curvedTool({
    id: 'curved-pony-wall',
    label: 'Curved Pony Wall',
    order: 33,
    kind: 'wall',
    settings: ponySettings,
    menu: MENU,
    noun: 'a curved pony wall',
    extra: (app) => toolPony(app, ponySettings.height ?? app.level().height),
    icon: '<svg viewBox="0 0 16 16"><path d="M2 14 A 12 12 0 0 1 14 2" fill="none" stroke="currentColor" stroke-width="3.2"/></svg>',
  }),
);

/** The plan's Glass Wall type thickness (1/2" unless edited). */
function glassThickness(d: PlanData): number {
  const t = findType(d, GLASS_WALL);
  return t ? typeThickness(t) : 0.5;
}

const glassSettings: NewWallSettings = { thickness: null, height: null, kind: 'wall', interior: true };

registerTool(
  chainTool({
    id: 'glass-wall',
    label: 'Glass Wall',
    order: 5,
    kind: 'wall',
    settings: glassSettings,
    defaults: (app) => ({ thickness: glassThickness(app.store.data) }),
    menu: MENU,
    noun: 'a glass wall',
    description: 'Draws single-layer glass walls (the Glass Wall type), e.g. shower partitions.',
    propsTitle: 'New glass walls',
    extra: () => ({ typeId: GLASS_WALL }),
    icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="6" width="13" height="4" fill="currentColor" opacity=".35"/><path d="M1.5 8h13" stroke="currentColor"/></svg>',
  }),
);

const glassPonySettings: NewWallSettings = { thickness: null, height: null, kind: 'wall', interior: true };

registerTool(
  chainTool({
    id: 'glass-pony-wall',
    label: 'Glass Pony Wall',
    order: 5.5,
    kind: 'wall',
    settings: glassPonySettings,
    defaults: (app) => ({ thickness: glassThickness(app.store.data) }),
    menu: MENU,
    noun: 'a glass pony wall',
    description: 'Draws a glass partition over a half-height framed wall.',
    propsTitle: 'New glass pony walls',
    extra: (app) => {
      const d = app.store.data;
      const lower = defaultType(d, 'interior') ?? findType(d, 'interior-4');
      const h = glassPonySettings.height ?? app.level().height;
      return {
        typeId: GLASS_WALL,
        pony: { height: Math.min(DEFAULT_PONY_HEIGHT, Math.max(1, h - 12)), lowerTypeId: lower?.id ?? GLASS_WALL, align: 'center', cap: true },
      };
    },
    icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="3" width="13" height="5" fill="currentColor" opacity=".3"/><rect x="1.5" y="8" width="13" height="5.5" fill="currentColor"/></svg>',
  }),
);

// ---------------------------------------------------------------------------
// Pony Wall Defaults

registerDefaultsSection({
  id: 'pony-walls',
  title: 'Pony Wall Defaults',
  order: 2,
  path: ['Walls', 'Pony Wall Defaults'],
  keywords: ['pony', 'split wall', 'lower wall', 'wainscot', 'stone base', 'water table', 'cap'],
  fields: (app) => {
    const d = app.store.data;
    const def = ponyDefaults(d);
    const set = (fn: (p: NonNullable<PlanData['settings']['ponyDefaults']>) => void): void =>
      app.store.commit((dd) => {
        const p = { ...ponyDefaults(dd), ...(dd.settings.ponyDefaults ?? {}) };
        fn(p);
        dd.settings.ponyDefaults = p;
      });
    return [
      {
        kind: 'select',
        label: 'Lower wall type',
        value: def.lowerTypeId,
        options: (d.wallTypes ?? []).map((t) => ({ value: t.id, label: typeLabel(t) })),
        set: (v) => set((p) => (p.lowerTypeId = v)),
      },
      { kind: 'length', label: 'Height off floor (split)', value: def.height, min: 1, max: 240, set: (v) => set((p) => (p.height = v)) },
      {
        kind: 'select',
        label: 'Align pony walls at',
        value: def.align,
        options: PONY_ALIGNS.map((a) => ({ value: a, label: ALIGN_LABELS[a] })),
        set: (v) => set((p) => (p.align = v as PonyAlign)),
      },
      { kind: 'checkbox', label: 'Cap over the lower wall (exterior pony walls)', value: def.cap, set: (v) => set((p) => (p.cap = v)) },
    ];
  },
});
