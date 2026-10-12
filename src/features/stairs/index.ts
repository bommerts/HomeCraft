// Stairs, ramps, landings, railings and stairwell openings.
//
//   Data      plan.stairs (straight, L, U, winder, spiral and curved stairs,
//             ramps, landings); plan.settings.stairs (defaults); railing
//             fields on walls of kind 'railing'.
//   Tools     Build > Stairs (toolbar group "Stairs"): Draw Stairs, Straight
//             Stairs, L-Shaped (New Shaped Staircase dialog), Winder,
//             U-Shaped, Spiral, Curved, Ramp, Landing (tools.ts);
//             Build > Railings: Railing (walls toolbar group).
//   Plan      Chief-style symbols with walkline, UP/DN, break line; the upper
//             part with DN on the floor above; stairwell guards.
//   3D        treads, risers, runner, stringers, landings, railings per
//             section; floor openings (registerFloorHoles) with guard
//             railings in line with the stairs' own; walk surfaces.
//   Dialog    Staircase Specification panels (spec.ts).
//
// See model.ts (data and riser arithmetic), layout.ts (geometry),
// heights.ts (automatic heights, landings), railsides.ts (railings per
// section), stairwell.ts (openings and guards).

import { add, dist, norm, perp, pointInPolygon, scale, sub } from '../../core/geometry';
import {
  registerBuilder3D,
  registerDefaultsSection,
  registerDrawer,
  registerFloorHoles,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerToolGroup,
} from '../../core/registry';
import { buildAllStairs, stairwellOf } from './build3d';
import { drawRailingSymbol, drawStairSymbol, railingPosts } from './draw2d';
import { stairInfo, stairsOn } from './heights';
import { footprint, toPlan } from './layout';
import { RAIL_STYLE_LABELS, clampStair, sanitizeStair, stairDefaults, type RailStyle, type StairDefaults, type StringerStyle } from './model';
import { newShapedDialog } from './tools';
import './materials';
import './entity';
import './spec';
import './autostairwell';
import './stairs.css';
import './railing';
import './estimate';

export type { Stair, StairType, RailStyle, StairDefaults } from './model';
export { stairInfo, resolveHeights, findStair, stairsOn } from './heights';
export { layoutStair } from './layout';

registerLayer({ id: 'stairs', name: 'Stairs, Ramps & Landings', group: 'Architectural', order: 35, has3d: true });
registerLayer({ id: 'railings', name: 'Railings', group: 'Architectural', order: 34, has3d: true });
registerToolGroup({ id: 'stairs', label: 'Stairs', order: 32 });

// ---------------------------------------------------------------------------
// Data

/** The stair defaults plans stored as a full copy before only changed values were kept. */
const LEGACY_DEFAULT_KEYS: (keyof StairDefaults)[] = ['width', 'tread', 'nosing', 'railHeight', 'railStyle', 'stringers', 'targetRiser', 'maxRiser', 'headroom'];

registerMigration((d) => {
  const levelIds = new Set(d.levels.map((l) => l.id));
  const first = d.levels.find((l) => l.kind === 'floor')?.id ?? d.levels[0]?.id ?? 'L1';
  const raw = (d as unknown as Record<string, unknown>).stairs;
  d.stairs = Array.isArray(raw) ? raw.map((s) => sanitizeStair(s, levelIds, first)).filter((s): s is NonNullable<typeof s> => !!s) : [];
  for (const s of d.stairs) clampStair(s);
  // Older plans stored every stair default when any one was changed, freezing
  // the old 7" best fit target; Chief's best fit is 6 3/4". Only that full
  // copy (every old key, none of the newer ones) is moved: a 7" target the
  // user set on purpose is stored on its own and stays.
  const def = d.settings.stairs as Partial<StairDefaults> | undefined;
  if (def && def.targetRiser === 7 && LEGACY_DEFAULT_KEYS.every((k) => k in def) && !('minTread' in def)) delete def.targetRiser;
});

registerNormalizer((d) => {
  if (!Array.isArray(d.stairs)) {
    if (d.stairs !== undefined) d.stairs = [];
    return;
  }
  const ids = new Set(d.levels.map((l) => l.id));
  if (d.stairs.some((s) => !ids.has(s.levelId))) d.stairs = d.stairs.filter((s) => ids.has(s.levelId));
  for (const s of d.stairs) clampStair(s);
});

// ---------------------------------------------------------------------------
// Plan

registerDrawer({
  id: 'stairs',
  order: 45,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const data = app.store.data;
    // The stairwell openings read as voids (white), with the upper part of
    // stairs coming up from the floor below (DN) and stairs going down from
    // this floor drawn over them.
    const well = stairwellOf(app, level);
    if (well.outlines.length) d.with({ layer: 'stairs', ref: null }, () => well.outlines.forEach((o) => d.polygon(o, { fill: '#ffffff' })));
    // Stairs on this floor.
    for (const s of stairsOn(data, level.id)) {
      const info = stairInfo(data, s);
      d.with({ layer: 'stairs', ref: { type: 'stair', id: s.id }, pick: 2 }, () => drawStairSymbol(d, app, info, 'below'));
    }
    const below = app.store.levelBelow(level.id);
    if (below) {
      const rooms = app.store.rooms(level.id);
      for (const s of stairsOn(data, below.id)) {
        if (s.displayAbove === false || s.down || s.type === 'landing' || s.type === 'ramp') continue;
        const always = s.displayAbove === 'always';
        const info = stairInfo(data, s);
        if (!info.h.reachesAbove && !always) continue;
        // Automatic: only where the floor above is (not for a stair up to nowhere outside the house).
        const lastPiece = footprint(info.L).pop() ?? [];
        const inside = lastPiece.map((p) => toPlan(info.f, p));
        const c = inside.reduce((m, p) => ({ x: m.x + p.x / inside.length, y: m.y + p.y / inside.length }), { x: 0, y: 0 });
        if (!always && !rooms.some((r) => pointInPolygon(c, r.center))) continue;
        d.with({ layer: 'stairs', ref: null }, () => drawStairSymbol(d, app, info, 'above'));
      }
    }
    // Stairwell guard railings.
    if (well.guards.length) {
      d.with({ layer: 'railings', ref: null }, () => {
        for (const g of well.guards) {
          const a = g.ra;
          const b = g.rb;
          if (dist(a, b) < 0.5) continue;
          const n = perp(norm(sub(b, a)));
          const h = 1.75;
          const s = data.stairs?.find((x) => x.id === g.stairId);
          drawRailingSymbol(d, {
            left: [add(a, scale(n, h)), add(b, scale(n, h))],
            right: [sub(a, scale(n, h)), sub(b, scale(n, h))],
            a,
            b,
            posts: railingPosts(a, b, 72, [g.postA, g.postB]),
            postSize: s?.newelWidth ?? 3.5,
            solid: s?.railStyle === 'solid',
          });
        }
      });
    }
  },
});

// ---------------------------------------------------------------------------
// 3D and stairwells

registerBuilder3D({
  id: 'stairs',
  order: 45,
  build(ctx) {
    buildAllStairs(ctx, ctx.app);
  },
});

registerFloorHoles({
  id: 'stairs',
  holes: (app, level) => stairwellOf(app, level).holes,
});

// ---------------------------------------------------------------------------
// Default Settings > Stairs and Ramps

registerDefaultsSection({
  id: 'stairs',
  title: 'Stairs and Ramps',
  order: 40,
  fields(app) {
    const def = stairDefaults(app.store.data);
    // Only the changed value is stored, so the built-in defaults can improve later.
    const set = <K extends keyof StairDefaults>(k: K, val: StairDefaults[K]): void =>
      app.store.commit((d) => {
        d.settings.stairs = { ...(d.settings.stairs ?? {}), [k]: val } as StairDefaults;
      });
    return [
      { kind: 'length', label: 'Stair width', value: def.width, min: 24, set: (v) => set('width', v) },
      { kind: 'length', label: 'Tread depth', value: def.tread, min: 8, max: 14, set: (v) => set('tread', v) },
      { kind: 'length', label: 'Minimum tread (Draw Stairs)', value: def.minTread, min: 6, max: 14, set: (v) => set('minTread', v) },
      { kind: 'length', label: 'Tread overhang', value: def.nosing, min: 0, max: 2, set: (v) => set('nosing', v) },
      { kind: 'length', label: 'Best fit riser height', value: def.targetRiser, min: 4, max: 9, set: (v) => set('targetRiser', v) },
      { kind: 'length', label: 'Maximum riser height', value: def.maxRiser, min: 4, max: 9.5, set: (v) => set('maxRiser', v) },
      { kind: 'length', label: 'Handrail height', value: def.railHeight, min: 30, max: 42, set: (v) => set('railHeight', v) },
      {
        kind: 'select',
        label: 'Railing style',
        value: def.railStyle,
        options: Object.entries(RAIL_STYLE_LABELS).map(([value, label]) => ({ value, label })),
        set: (v) => set('railStyle', v as RailStyle),
      },
      {
        kind: 'select',
        label: 'Stringers',
        value: def.stringers,
        options: [
          { value: 'closed', label: 'Closed (skirt boards)' },
          { value: 'open', label: 'Open (cut stringers)' },
          { value: 'center', label: 'Centre beam (mono)' },
        ],
        set: (v) => set('stringers', v as StringerStyle),
      },
      { kind: 'length', label: 'Stairwell headroom', value: def.headroom, min: 72, max: 120, set: (v) => set('headroom', v) },
      { kind: 'button', label: 'New Shaped Staircase…', run: () => void newShapedDialog(app, 'u') },
      {
        kind: 'button',
        label: 'Reset stair defaults',
        run: () =>
          app.store.commit((d) => {
            delete d.settings.stairs;
          }),
      },
    ];
  },
});

