// Roof style presets (OURS, the Build Roof dialog's Roof Styles panel): set
// the exterior walls' roof directives the way Chief's roof styles are made —
// gable ends on the short wing ends, Dutch gables, a shed's high wall,
// gambrel / mansard upper pitches, saltbox pitches, flat.

import { cross, dist, dot, norm, perp, sub, type Vec2 } from '../../core/geometry';
import type { PlanData, PlanStore, Wall } from '../../core/model';
import { isRaked } from '../walls/data';
import { roofBearings, storeFor } from './generate';
import { distToSegment } from './poly';
import { verticalThickness, type RoofSettings, type WallRoofDirectives } from './types';

export type RoofStyle = 'keep' | 'hip' | 'gable' | 'dutch' | 'shed' | 'gambrel' | 'mansard' | 'saltbox' | 'flat';

export const STYLE_OPTIONS: { value: RoofStyle; label: string }[] = [
  { value: 'keep', label: 'Use each wall’s roof settings' },
  { value: 'hip', label: 'Hip' },
  { value: 'gable', label: 'Gable' },
  { value: 'dutch', label: 'Dutch gable' },
  { value: 'shed', label: 'Shed' },
  { value: 'gambrel', label: 'Gambrel' },
  { value: 'mansard', label: 'Mansard' },
  { value: 'saltbox', label: 'Saltbox' },
  { value: 'flat', label: 'Flat' },
];

// ---------------------------------------------------------------------------
// Presets: set the walls' roof directives the way Chief's roof styles do.

interface FootEdge {
  a: Vec2;
  b: Vec2;
  walls: Wall[];
}

/** Each footprint of a level as edges (collinear wall pieces merged) with the walls under them. */
export function footprintEdges(d: PlanData, levelId: string, st: PlanStore = storeFor(d)): FootEdge[][] {
  const walls = st.exteriorWalls(levelId);
  const out: FootEdge[][] = [];
  for (const poly of st.footprints(levelId)) {
    let edges: FootEdge[] = poly.map((a, i) => {
      const b = poly[(i + 1) % poly.length];
      const m = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
      const ws = walls.filter((w) => distToSegment(m, w.a, w.b) < w.thickness / 2 + 1.5 && Math.abs(cross(norm(sub(b, a)), norm(sub(w.b, w.a)))) < 0.05);
      return { a, b, walls: ws };
    });
    let merged = true;
    while (merged && edges.length > 3) {
      merged = false;
      for (let i = 0; i < edges.length; i++) {
        const e = edges[i];
        const f = edges[(i + 1) % edges.length];
        const de = norm(sub(e.b, e.a));
        const df = norm(sub(f.b, f.a));
        if (Math.abs(cross(de, df)) < 2e-3 && dot(de, df) > 0) {
          const next = edges.filter((x) => x !== e && x !== f);
          next.splice(Math.min(i, next.length), 0, { a: e.a, b: f.b, walls: [...new Set([...e.walls, ...f.walls])] });
          edges = next;
          merged = true;
          break;
        }
      }
    }
    out.push(edges);
  }
  return out;
}

const elen = (e: FootEdge): number => dist(e.a, e.b);
const edir = (e: FootEdge): Vec2 => norm(sub(e.b, e.a));
/** Outward normal of a counter-clockwise footprint edge. */
const eout = (e: FootEdge): Vec2 => {
  const n = perp(edir(e));
  return { x: -n.x, y: -n.y };
};

/** Ends of wings: both corners convex, neighbours running back the same way, and the shorter way across. */
export function wingEnds(edges: FootEdge[]): Set<FootEdge> {
  const ends = new Set<FootEdge>();
  const n = edges.length;
  for (let i = 0; i < n; i++) {
    const e = edges[i];
    const prev = edges[(i - 1 + n) % n];
    const next = edges[(i + 1) % n];
    if (cross(edir(prev), edir(e)) <= 0.5 || cross(edir(e), edir(next)) <= 0.5) continue;
    if (dot(edir(prev), edir(next)) > -0.95) continue;
    const longest = Math.max(elen(prev), elen(next));
    const L = elen(e);
    if (L < longest - 0.5 || (Math.abs(L - longest) <= 0.5 && Math.abs(edir(e).y) > Math.abs(edir(e).x))) ends.add(e);
  }
  return ends;
}

export function setRoof(w: Wall, r: WallRoofDirectives | null): void {
  if (!r || !Object.keys(r).length) delete w.roof;
  else w.roof = r;
}

/**
 * Set the directives a roof style gives an exterior wall. Its Knee Wall
 * setting stays: that acts only where the wall is not exterior (beside a
 * wing teeing into it, as Chief keeps the wall whole), which no style shapes.
 */
function restyle(w: Wall, r: WallRoofDirectives | null): void {
  const knee = w.roof?.knee;
  setRoof(w, knee ? { ...(r ?? {}), knee } : r);
}

/** Apply a roof style to the exterior walls of every floor (inside a commit). */
export function applyRoofStyle(d: PlanData, style: RoofStyle, pitch: number, rs: RoofSettings): void {
  if (style === 'keep') return;
  const st = storeFor(d);
  const T = verticalThickness(rs.roofThickness, rs.roofPitch);
  // Upper pitches start a rise above the wall top the roof bears on. Over a
  // raked wall that top depends on how the generator merges the roof edges
  // along it (generate.ts roofBearings), so those starts are set last, the
  // same for the wall kept whole at its T's as for its pieces split there.
  const raked = new Map<Wall, number>();
  const startAt = (w: Wall, inset: number, lowerPitch: number): number => {
    const rise = T + (inset * lowerPitch) / 12;
    if (isRaked(w)) raked.set(w, rise);
    return Math.round(w.height + rise);
  };
  for (const level of d.levels) {
    if (level.kind === 'basement') continue;
    for (const edges of footprintEdges(d, level.id, st)) {
      if (!edges.length) continue;
      const xs = edges.map((e) => e.a.x);
      const ys = edges.map((e) => e.a.y);
      const halfDepth = Math.min(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)) / 2;
      const ends = wingEnds(edges);
      // Shed: the longest back-facing edge is the high wall.
      let high: FootEdge | null = null;
      if (style === 'shed') {
        const score = (e: FootEdge): number => elen(e) * (eout(e).y < -0.7 ? 2 : 1);
        high = [...edges].sort((p, q) => score(q) - score(p))[0];
      }
      for (const e of edges) {
        const end = ends.has(e);
        for (const w of e.walls) {
          if (w.levelId !== level.id) continue;
          switch (style) {
            case 'hip':
              restyle(w, pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'gable':
              restyle(w, end ? { gable: true } : pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'dutch':
              restyle(w, end ? { dutch: true, upperStart: startAt(w, Math.min(halfDepth * 0.4, 72), pitch) } : pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'shed': {
              const hd = edir(high!);
              const parallel = Math.abs(cross(edir(e), hd)) < 0.1;
              const sameSide = parallel && dot(eout(e), eout(high!)) > 0.9;
              if (sameSide) restyle(w, { shedHigh: true });
              else if (parallel) restyle(w, { pitch });
              else restyle(w, { gable: true });
              break;
            }
            case 'gambrel': {
              const lower = Math.min(24, Math.max(16, pitch * 3));
              restyle(w, end ? { gable: true } : { pitch: lower, upperPitch: pitch, upperStart: startAt(w, Math.max(24, halfDepth * 0.3), lower) });
              break;
            }
            case 'mansard': {
              const lower = 24;
              restyle(w, { pitch: lower, upperPitch: Math.min(pitch, 4), upperStart: startAt(w, Math.min(48, Math.max(18, halfDepth * 0.2)), lower) });
              break;
            }
            case 'saltbox': {
              const front = eout(e).y > 0.5;
              restyle(w, end ? { gable: true } : front ? { pitch: Math.min(24, pitch * 2) } : { pitch });
              break;
            }
            case 'flat':
              restyle(w, { pitch: 0 });
              break;
          }
        }
      }
    }
  }
  if (!raked.size) return;
  const bearing = roofBearings(d, st);
  for (const [w, rise] of raked) {
    const top = bearing.get(w.id);
    if (top !== undefined && typeof w.roof?.upperStart === 'number') w.roof.upperStart = Math.round(top + rise);
  }
}
