// Roof planes in the plan: dashed eave and rake lines (the roof edge above),
// solid ridges, hips and valleys, and a pitch label with an uphill arrow on
// each plane. Planes are selectable by their lines only (an invisible,
// open hit polyline per plane), so clicking inside a room still selects
// the room.

import type { App } from '../../core/app';
import type { DrawingBuilder, EntityRef, Stroke } from '../../core/drawing';
import { add, dist, labelPoint, scale, sub } from '../../core/geometry';
import type { DrawOptions } from '../../core/registry';
import type { RoofPlane } from '../../core/shared';
import { analyzeRoof, planArea, type LineKind, type RoofLine } from './analysis';
import { lineInside } from './poly';
import { pitchText } from './types';

export const ROOF_COLOR = '#4d5b78';
export const ROOF_SELECTABLE = 0.5;

const STYLE: Record<LineKind, Stroke> = {
  eave: { color: ROOF_COLOR, width: 1, dash: [9, 4] },
  rake: { color: ROOF_COLOR, width: 1, dash: [9, 4] },
  top: { color: ROOF_COLOR, width: 1, dash: [9, 4] },
  wall: { color: ROOF_COLOR, width: 0.75, dash: [9, 4] },
  ridge: { color: ROOF_COLOR, width: 1.25 },
  hip: { color: ROOF_COLOR, width: 1 },
  valley: { color: ROOF_COLOR, width: 1 },
  break: { color: ROOF_COLOR, width: 0.75 },
};

export const refOfPlane = (p: RoofPlane): EntityRef => (p.dormerId ? { type: 'dormer', id: p.dormerId } : { type: 'roofPlane', id: p.id });

let cache: { key: string; lines: RoofLine[] } | null = null;

function linesFor(app: App, levelId: string, planes: RoofPlane[]): RoofLine[] {
  const key = `${app.store.revision}|${levelId}`;
  if (cache?.key !== key) cache = { key, lines: analyzeRoof(planes).lines };
  return cache.lines;
}

/** Pitch text and an arrow pointing up the slope, inside the plane. */
function pitchLabel(d: DrawingBuilder, p: RoofPlane): void {
  if (planArea(p.outline) < 144 * 16) return;
  const c = labelPoint(p.outline);
  if (p.pitch < 0.01) {
    d.text(c, 'FLAT', { size: 7, color: ROOF_COLOR, italic: true });
    return;
  }
  d.text(c, pitchText(p.pitch), { size: 7, color: ROOF_COLOR, bold: true });
  const span = lineInside(p.outline, c, p.up).find(([a, b]) => a <= 0 && b >= 0);
  const room = span ? span[1] : 0;
  const len = Math.min(26, room - 12);
  if (len < 8) return;
  const tail = add(c, scale(p.up, 7));
  const head = add(c, scale(p.up, 7 + len));
  const stroke: Stroke = { color: ROOF_COLOR, width: 0.9 };
  d.line(tail, head, stroke);
  const back = scale(p.up, -6);
  const side = { x: -p.up.y * 2.8, y: p.up.x * 2.8 };
  d.polygon([head, add(add(head, back), side), sub(add(head, back), side)], { fill: ROOF_COLOR });
}

export function drawRoofs(app: App, d: DrawingBuilder, levelId: string, opts: DrawOptions): void {
  const all = app.store.data.roofPlanes ?? [];
  const planes = all.filter((p) => p.levelId === levelId && p.outline.length >= 3);
  if (!planes.length) return;
  const lines = linesFor(app, levelId, planes);
  d.with({ layer: 'roof' }, () => {
    if (!opts.print) {
      // Invisible hit lines: hover and selection tint them.
      for (const p of planes) {
        d.with({ ref: refOfPlane(p), pick: ROOF_SELECTABLE }, () => d.poly([...p.outline, p.outline[0]], { stroke: { color: 'rgba(0,0,0,0)', width: 1.5 } }));
      }
    }
    for (const l of lines) if (dist(l.a, l.b) > 0.05) d.line(l.a, l.b, STYLE[l.kind]);
    for (const p of planes) if (!p.dormerId) pitchLabel(d, p);
  });
}
