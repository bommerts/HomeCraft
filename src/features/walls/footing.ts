// Straight Slab Footing [M p.379, p.386]: a single-layer concrete footing
// wall, as wide as the footings (Foundation Defaults), for monolithic slab
// edges, garage curbs and interior footings under bearing walls. Its top is
// the floor it is drawn on (the top of the slab) and it reaches `height`
// below it (the footing depth). It does not define rooms, take doors or
// windows, or carry a wall type; framing and roofs ignore it.
//
// Plan view: on the foundation level (Floor 0) it is concrete like a
// foundation wall; on a living floor it is below the floor surface, so only
// its outline shows, dashed (hidden), over a faint concrete tint.

import type { App } from '../../core/app';
import { prismSides } from '../../core/build3d';
import { dist, type Vec2 } from '../../core/geometry';
import { wallLength, type Wall } from '../../core/model';
import { registerEstimator, registerTool, registerWallKind, type EstimateLine } from '../../core/registry';
import { chainTool } from './chain';
import type { NewWallSettings } from './common';
import { outlinePolygon } from './pieces';

export const SLAB_FOOTING = 'slab-footing';

const CONCRETE_FILL = '#e4e0d6';
const CONCRETE_HATCH = { spacing: 4, angle: 45, color: '#a39d90' };
const HIDDEN_TINT = 'rgba(164,157,144,0.16)';
const EDGE = '#55524b';

/** Slab Footing Defaults: the footing width and the slab's thickened-edge depth of the plan's Foundation Defaults (16" x 20"). */
export function slabFootingDefaults(d: { foundation?: { footingWidth?: number; slabEdgeDepth?: number } }): { thickness: number; height: number } {
  const f = d.foundation;
  const w = Number(f?.footingWidth);
  const h = Number(f?.slabEdgeDepth);
  return { thickness: Number.isFinite(w) && w > 0 ? w : 16, height: Number.isFinite(h) && h > 0 ? h : 20 };
}

registerWallKind({
  id: SLAB_FOOTING,
  label: 'Slab Footing',
  boundsRooms: false,
  hostsOpenings: false,
  snapsObjects: false,
  exterior: false,
  defaults: { thickness: 16, height: 20 },
  draw2d(app, d, w, outline, opts) {
    if (opts.ghost) return;
    const poly = outlinePolygon(w, outline);
    const onFoundation = app.store.level(w.levelId)?.kind === 'basement';
    d.with({ layer: 'foundation' }, () => {
      if (onFoundation) d.polygon(poly, { fill: CONCRETE_FILL, hatch: CONCRETE_HATCH, stroke: { color: '#3b3a36', width: 1.25 } });
      else d.polygon(poly, { fill: HIDDEN_TINT, stroke: { color: EDGE, width: 1, dash: [7, 4] } });
    });
  },
  build3d(ctx, w, outline) {
    const level = ctx.store.level(w.levelId);
    if (!level) return;
    const top = level.elevation;
    const depth = Math.max(1, w.height);
    const left = ctx.mat(`${w.id}:left`, 'concrete');
    const right = ctx.mat(`${w.id}:right`, 'concrete');
    const plain = ctx.mat(null, 'concrete');
    const u = { x: (w.b.x - w.a.x) / (wallLength(w) || 1), y: (w.b.y - w.a.y) / (wallLength(w) || 1) };
    const n = { x: -u.y, y: u.x };
    const sideOf = (out: Vec2): 'left' | 'right' | null => {
      const k = out.x * n.x + out.y * n.y;
      return k > 0.7 ? 'left' : k < -0.7 ? 'right' : null;
    };
    // The top sits 1/16" under the floor so it never fights the slab or floor surface.
    const mesh = prismSides(
      outlinePolygon(w, outline),
      top - depth,
      top - 0.0625,
      (_i, out) => {
        const s = sideOf(out);
        return s === 'left' ? left : s === 'right' ? right : plain;
      },
      plain,
      plain,
      { sideSurface: (_i, out) => (sideOf(out) ? `${w.id}:${sideOf(out)}` : null) },
    );
    if (mesh) ctx.add(mesh, { layer: 'foundation', ref: { type: 'wall', id: w.id }, levelId: level.id });
  },
});

const footingSettings: NewWallSettings = { thickness: null, height: null, kind: SLAB_FOOTING, interior: false };

registerTool(
  chainTool({
    id: 'slab-footing',
    label: 'Slab Footing',
    order: 3.5,
    kind: SLAB_FOOTING,
    settings: footingSettings,
    defaults: (app: App) => slabFootingDefaults(app.store.data),
    menu: 'Build/Walls',
    noun: 'a slab footing',
    description: 'Draws concrete slab footings (monolithic slab edges, garage curbs, interior footings) as wide as the Foundation Defaults footing, reaching below the floor.',
    propsTitle: 'New slab footings',
    sizeLabels: { thickness: 'Width', height: 'Depth below floor' },
    icon: '<svg viewBox="0 0 16 16"><rect x="1" y="5" width="14" height="2" fill="currentColor" opacity=".45"/><rect x="3.5" y="7" width="9" height="6" fill="currentColor"/></svg>',
  }),
);

/** Concrete and rebar for the slab footings in a plan (Materials List, Foundation). */
export function slabFootingEstimate(walls: Pick<Wall, 'kind' | 'a' | 'b' | 'thickness' | 'height'>[]): EstimateLine[] {
  let concrete = 0;
  let length = 0;
  for (const w of walls) {
    if (w.kind !== SLAB_FOOTING) continue;
    const L = dist(w.a, w.b);
    length += L;
    concrete += L * w.thickness * Math.max(0, w.height);
  }
  if (!length) return [];
  return [
    {
      category: 'Foundation',
      item: 'Concrete, slab footings',
      code: 'concrete-slab-footing',
      qty: Math.ceil((concrete / 46656) * 10) / 10,
      unit: 'cy',
      unitCost: 165,
      notes: `${Math.ceil(length / 12)} lf of footing`,
    },
    // Two continuous #4 bars, 10% for laps (as the foundation's own takeoff).
    { category: 'Foundation', item: 'Rebar #4 (1/2")', code: 'rebar-4', qty: Math.ceil((2 * length * 1.1) / 12), unit: 'lf', unitCost: 0.85, notes: 'Slab footings; includes 10% for laps' },
  ];
}

registerEstimator({ id: 'slab-footings', estimate: (app) => slabFootingEstimate(app.store.data.walls) });
