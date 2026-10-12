// The automatic Living Area label [M p.448]: one label per floor, inside the
// building, reading the floor's living area (the standard area of the rooms
// that count as living space, as Tools > Area Summary totals it). It updates
// as rooms change, can be dragged to a clearer spot, and deleting it hides
// it for that floor (the Living Area Labels layer hides them all).

import type { App } from '../../core/app';
import { labelPoint, polygonArea, type Vec2 } from '../../core/geometry';
import { registerDrawer, registerEntityType, registerLayer } from '../../core/registry';
import { formatArea } from '../../core/units';
import { countsAsLiving, roomStandardArea } from '../room-types/area';

interface LivingLabel {
  /** Offset from the automatic position, plan inches. */
  dx?: number;
  dy?: number;
  hidden?: boolean;
}

declare module '../../core/model' {
  interface PlanData {
    /** Living Area label placement per floor (features/schedules). */
    livingAreaLabels?: Record<string, LivingLabel>;
  }
}

export const LIVING_LAYER = 'living-area';
const TYPE = 'living-area';

registerLayer({ id: LIVING_LAYER, name: 'Living Area Labels', group: 'Annotation', order: 86 });

/** Living area of a floor (square inches) and where its label goes, or null when the floor has no living space. */
export function livingArea(app: App, levelId: string): { area: number; at: Vec2 } | null {
  const store = app.store;
  const ext = new Set(store.exteriorWalls(levelId).map((w) => w.id));
  let area = 0;
  for (const r of store.rooms(levelId)) if (countsAsLiving(store, r)) area += roomStandardArea(store, r, ext);
  if (!(area > 0)) return null;
  const fps = store.footprints(levelId);
  if (!fps.length) return null;
  const big = fps.reduce((a, b) => (Math.abs(polygonArea(b)) > Math.abs(polygonArea(a)) ? b : a));
  const c = labelPoint(big);
  const own = store.data.livingAreaLabels?.[levelId];
  // Default: a little below the building's label point, clear of the room name there.
  return { area, at: { x: c.x + (own?.dx ?? 0), y: c.y + 30 + (own?.dy ?? 0) } };
}

registerDrawer({
  id: 'living-area-label',
  order: 84,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    if (app.store.data.livingAreaLabels?.[level.id]?.hidden) return;
    const la = livingArea(app, level.id);
    if (!la) return;
    d.with({ layer: LIVING_LAYER, ref: { type: TYPE, id: level.id }, pick: 4 }, () => {
      d.text(la.at, `Living Area\n${formatArea(la.area)}`, { size: 9, bold: true, color: '#3f3a30', align: 'center', baseline: 'middle', bg: 'rgba(255,255,255,0.75)' });
    });
  },
});

registerEntityType({
  id: TYPE,
  title: () => 'Living Area Label',
  exists: (app, id) => !!app.store.level(id) && !app.store.data.livingAreaLabels?.[id]?.hidden,
  levelOf: (_app, id) => id,
  translate(d, id, delta) {
    d.livingAreaLabels ??= {};
    const l = (d.livingAreaLabels[id] ??= {});
    l.dx = (l.dx ?? 0) + delta.x;
    l.dy = (l.dy ?? 0) + delta.y;
  },
  remove(d, id) {
    d.livingAreaLabels ??= {};
    (d.livingAreaLabels[id] ??= {}).hidden = true;
  },
  layerOf: () => LIVING_LAYER,
});
