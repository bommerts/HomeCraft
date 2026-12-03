// Molding Polylines and Molding Lines (Chief Architect's Build > Trim >
// Molding Polyline / Molding Line [M p.978–986]): data and geometry. A
// polyline carries a molding list swept along its path at its height; by
// default the profiles sit inside a closed polyline (Extrude Inside
// Polyline) and on the right of a line as drawn. No DOM or WebGL.

import { dist, norm, perp, pointInPolygon, sub, type Vec2 } from '../../core/geometry';
import type { MoldingRun } from './runs';
import type { MoldingItem } from './settings';

export interface MoldingPolyline {
  id: string;
  levelId: string;
  pts: Vec2[];
  closed: boolean;
  /** Height above the floor the profiles are measured from (Chief: Height). */
  height: number;
  /** Profiles on the other side (Chief: Extrude Inside Polyline unchecked / Reverse Direction). */
  flip?: boolean;
  items: MoldingItem[];
  /** Material of the moldings (absent = the plan's molding material). */
  material?: string;
  /** Edges (index i = pts[i] -> pts[i+1]) without molding (Chief: No Molding on Selected Edge). */
  skip?: number[];
}

declare module '../../core/model' {
  interface PlanData {
    /** Molding polylines and molding lines. */
    moldingPolylines?: MoldingPolyline[];
  }
}

/** Unit normal of each edge on the side the profiles sit. */
export function polylineNormals(pl: Pick<MoldingPolyline, 'pts' | 'closed' | 'flip'>): Vec2[] {
  const n = pl.pts.length;
  const segs = pl.closed ? n : n - 1;
  const out: Vec2[] = [];
  for (let i = 0; i < segs; i++) {
    const a = pl.pts[i];
    const b = pl.pts[(i + 1) % n];
    // Right-hand side on screen (plan y runs down): perp of the direction.
    let nrm = perp(norm(sub(b, a)));
    if (pl.closed && n >= 3) {
      const mid = { x: (a.x + b.x) / 2 + nrm.x * 0.05, y: (a.y + b.y) / 2 + nrm.y * 0.05 };
      if (!pointInPolygon(mid, pl.pts)) nrm = { x: -nrm.x, y: -nrm.y };
    }
    out.push(pl.flip ? { x: -nrm.x, y: -nrm.y } : nrm);
  }
  return out;
}

/** The runs a polyline's moldings sweep along (split where edges are skipped). */
export function polylineRuns(pl: Pick<MoldingPolyline, 'pts' | 'closed' | 'flip' | 'skip'>): MoldingRun[] {
  const origLen = pl.pts.length;
  const pts: Vec2[] = [];
  const origIdx: number[] = [];
  for (let i = 0; i < origLen; i++) {
    if (i === 0 || dist(pl.pts[i], pl.pts[i - 1]) > 1e-6) {
      pts.push(pl.pts[i]);
      origIdx.push(i);
    }
  }
  let poppedCloseIdx: number | undefined;
  if (pl.closed && pts.length > 2 && dist(pts[0], pts[pts.length - 1]) < 1e-6) {
    pts.pop();
    poppedCloseIdx = origIdx.pop();
  }
  const closed = pl.closed && pts.length >= 3;
  if (pts.length < 2) return [];
  const normals = polylineNormals({ pts, closed, flip: pl.flip });
  const segs = normals.length;
  const rawSkip = pl.skip?.length ? new Set(pl.skip) : null;
  const skip = new Set<number>();
  if (rawSkip) {
    for (let k = 0; k < segs; k++) {
      const endOrig = k + 1 < pts.length ? origIdx[k + 1] : poppedCloseIdx ?? origLen;
      const origEdge = endOrig - 1;
      if (rawSkip.has(origEdge)) skip.add(k);
    }
  }
  if (!skip.size) return [{ pts: pts.map((p) => ({ ...p })), normals, closed }];
  const runs: MoldingRun[] = [];
  // Start just after a skipped edge so a closed path's run wraps round.
  const start = closed ? ([...skip].sort((a, b) => a - b).find((i) => i < segs) ?? -1) + 1 : 0;
  let cur: MoldingRun | null = null;
  for (let k = 0; k < segs; k++) {
    const i = (start + k) % segs;
    if (skip.has(i)) {
      if (cur) runs.push(cur);
      cur = null;
      continue;
    }
    const a = pts[i];
    const b = pts[(i + 1) % pts.length];
    if (!cur) cur = { pts: [{ ...a }], normals: [], closed: false };
    cur.pts.push({ ...b });
    cur.normals.push(normals[i]);
  }
  if (cur) runs.push(cur);
  return runs;
}

/** Path length (along the edges that carry molding). */
export function polylineLength(pl: Pick<MoldingPolyline, 'pts' | 'closed' | 'skip'>): number {
  const n = pl.pts.length;
  const segs = pl.closed ? n : n - 1;
  const skip = new Set(pl.skip ?? []);
  let s = 0;
  for (let i = 0; i < segs; i++) if (!skip.has(i)) s += dist(pl.pts[i], pl.pts[(i + 1) % n]);
  return s;
}

/** Height of an item's reference above the floor on a polyline. */
export function polylineItemY(pl: Pick<MoldingPolyline, 'height'>, item: MoldingItem): number {
  return item.type === 'crown' ? pl.height - (item.vOffset ?? 0) : pl.height + (item.vOffset ?? 0);
}

/**
 * A rectangle from two corners, clockwise on screen (Chief draws molding
 * polylines clockwise with the profile on the right, i.e. inside).
 */
export function rectanglePath(a: Vec2, b: Vec2): Vec2[] {
  const x0 = Math.min(a.x, b.x);
  const x1 = Math.max(a.x, b.x);
  const y0 = Math.min(a.y, b.y);
  const y1 = Math.max(a.y, b.y);
  return [
    { x: x0, y: y0 },
    { x: x1, y: y0 },
    { x: x1, y: y1 },
    { x: x0, y: y1 },
  ];
}
