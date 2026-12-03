// Wall Hatching [M p.384]: a fill pattern over a wall in plan views (layer
// "Walls, Hatching"). The Wall Hatching tool hatches the wall clicked (click
// a hatched wall again to remove it); the Wall Specification's Fill Style
// panel picks the pattern.

import type { App } from '../../core/app';
import { closestOnSegment, dist, norm, sub, type Vec2 } from '../../core/geometry';
import { registerDrawer, registerLayer, registerProps, registerTool, wallKindOf } from '../../core/registry';
import { findWall } from './common';
import { HATCH_LABELS, type WallHatch } from './data';
import { wallPieces } from './pieces';

registerLayer({ id: 'wall-hatching', name: 'Walls, Hatching', group: 'Architectural', order: 30.6 });

const HATCH_COLOR = '#4a4a4a';

/** Hatch spacing (plan inches) and angle relative to the wall for each pattern. */
const PATTERNS: Record<WallHatch, { spacing: number; angle: number; cross?: boolean }> = {
  diagonal: { spacing: 3, angle: 45 },
  cross: { spacing: 3, angle: 45, cross: true },
  dense: { spacing: 1.25, angle: 45 },
};

registerDrawer({
  id: 'wall-hatching',
  order: 32,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const outlines = app.store.outlines(level.id);
    const walls = app.store.wallsOn(level.id);
    if (!walls.some((w) => w.hatch && PATTERNS[w.hatch])) return;
    const openingsByWall = new Map<string, ReturnType<typeof app.store.openingsOn>>();
    for (const o of app.store.openingsOn(level.id)) {
      let list = openingsByWall.get(o.wallId);
      if (!list) openingsByWall.set(o.wallId, (list = []));
      list.push(o);
    }
    d.with({ layer: 'wall-hatching', ref: null }, () => {
      for (const w of walls) {
        const pattern = w.hatch ? PATTERNS[w.hatch] : undefined;
        const outline = outlines.get(w.id);
        if (!pattern || !outline || wallKindOf(w).draw2d) continue;
        const u = norm(sub(w.b, w.a));
        const wallDeg = (Math.atan2(-u.y, u.x) * 180) / Math.PI;
        const { pieces } = wallPieces(w, outline, openingsByWall.get(w.id) ?? []);
        for (const p of pieces) d.polygon(p.poly, { hatch: { spacing: pattern.spacing, angle: wallDeg + pattern.angle, color: HATCH_COLOR, cross: pattern.cross } });
      }
    });
  },
});

/** The wall under a plan point on the current floor (within its thickness and a few pixels). */
function wallAt(app: App, p: Vec2): string | null {
  const px = 4 / Math.max(app.editor.zoom, 0.01);
  let best: string | null = null;
  let bestD = Infinity;
  for (const w of app.store.wallsOn(app.levelId)) {
    if (wallKindOf(w).draw2d || dist(w.a, w.b) < 1e-6) continue;
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d <= w.thickness / 2 + px && c.d < bestD) {
      best = w.id;
      bestD = c.d;
    }
  }
  return best;
}

registerTool({
  id: 'wall-hatching',
  label: 'Wall Hatching',
  group: 'walls',
  menu: 'Build/Walls',
  order: 50,
  description: 'Click a wall to cover it with a fill pattern in plan view; click a hatched wall to remove it.',
  icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="5.5" width="13" height="5" fill="none" stroke="currentColor"/><path d="M3 10.5l4-5M6.5 10.5l4-5M10 10.5l4-5" stroke="currentColor" stroke-width=".9"/></svg>',
  hint: () => 'Click a wall to hatch it in plan view; click a hatched wall to remove its hatching.',
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const id = wallAt(app, e.p);
    if (!id) {
      app.ui.toast('Click on a wall to hatch it.');
      return;
    }
    app.store.commit((d) => {
      const w = findWall(d, id);
      if (!w) return;
      if (w.hatch) delete w.hatch;
      else w.hatch = 'diagonal';
    });
  },
});

// Fill Style panel of the Wall Specification.
registerProps({
  id: 'walls-hatching',
  type: 'wall',
  order: 8,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    if (!w || wallKindOf(w).draw2d) return null;
    return {
      title: 'Wall Hatching',
      panel: 'Fill Style',
      order: 8,
      fields: [
        {
          kind: 'select',
          label: 'Wall hatching',
          value: w.hatch ?? '',
          options: [{ value: '', label: 'None' }, ...(Object.keys(HATCH_LABELS) as WallHatch[]).map((k) => ({ value: k, label: HATCH_LABELS[k] }))],
          set: (v) =>
            app.store.commit((d) => {
              const x = findWall(d, w.id);
              if (!x) return;
              if (v) x.hatch = v as WallHatch;
              else delete x.hatch;
            }),
        },
      ],
    };
  },
});
