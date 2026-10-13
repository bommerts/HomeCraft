// Roof style presets (OURS, the Build Roof dialog's Roof Styles panel): set
// the exterior walls' roof directives the way Chief's roof styles are made —
// gable ends on the short wing ends, Dutch gables, a shed's high wall,
// gambrel / mansard upper pitches, saltbox pitches, flat.

import { cross, dist, dot, norm, perp, sub, type Vec2 } from '../../core/geometry';
import type { PlanData, PlanStore, Wall } from '../../core/model';
import { isRaked } from '../walls/data';
import { storeFor } from './generate';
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

/** The top of a raked wall's slope line at plan point p (beyond its ends too). */
function lineTop(w: Wall, p: Vec2): number {
  const L = dist(w.a, w.b);
  return w.height + (((w.heightB ?? w.height) - w.height) * dot(sub(p, w.a), norm(sub(w.b, w.a)))) / L;
}

/**
 * The wall top an upper pitch over wall w starts above: its height, or for a
 * raked wall the top where the longest stretch of its slope line under the
 * edge starts (the first of equal length), where the roof also bears on it
 * (generate.ts wallTops). The same for a raked wall kept whole at its T's as
 * for every piece of it split there.
 */
function upperBase(st: PlanStore, e: FootEdge, w: Wall): number {
  if (!isRaked(w)) return w.height;
  const u = norm(sub(e.b, e.a));
  const along = (p: Vec2): number => dot(sub(p, e.a), u);
  const [lo, hi] = [0, dist(e.a, e.b)];
  let best: { len: number; at: number; top: number } | null = null;
  for (const x of e.walls) {
    // Raked walls on w's slope line.
    if (!isRaked(x) || Math.abs(lineTop(x, w.a) - lineTop(w, w.a)) > 0.01 || Math.abs(lineTop(x, w.b) - lineTop(w, w.b)) > 0.01) continue;
    for (const s of st.wallStretches(x.levelId).get(x.id) ?? []) {
      const [s0, s1] = [Math.min(along(s.a), along(s.b)), Math.max(along(s.a), along(s.b))];
      if (Math.min(hi, s1) - Math.max(lo, s0) < 1) continue;
      const len = s.s1 - s.s0;
      if (!best || len > best.len + 1e-6 || (len > best.len - 1e-6 && s0 < best.at)) best = { len, at: s0, top: Math.round(lineTop(x, s.a) * 1000) / 1000 };
    }
  }
  return best?.top ?? w.height;
}

/** Apply a roof style to the exterior walls of every floor (inside a commit). */
export function applyRoofStyle(d: PlanData, style: RoofStyle, pitch: number, rs: RoofSettings): void {
  if (style === 'keep') return;
  const st = storeFor(d);
  for (const level of d.levels) {
    if (level.kind === 'basement') continue;
    for (const edges of footprintEdges(d, level.id, st)) {
      if (!edges.length) continue;
      const xs = edges.map((e) => e.a.x);
      const ys = edges.map((e) => e.a.y);
      const halfDepth = Math.min(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)) / 2;
      const ends = wingEnds(edges);
      const T = verticalThickness(rs.roofThickness, rs.roofPitch);
      const startAt = (e: FootEdge, w: Wall, inset: number, lowerPitch: number): number => Math.round(upperBase(st, e, w) + T + (inset * lowerPitch) / 12);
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
              setRoof(w, pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'gable':
              setRoof(w, end ? { gable: true } : pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'dutch':
              setRoof(w, end ? { dutch: true, upperStart: startAt(e, w, Math.min(halfDepth * 0.4, 72), pitch) } : pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'shed': {
              const hd = edir(high!);
              const parallel = Math.abs(cross(edir(e), hd)) < 0.1;
              const sameSide = parallel && dot(eout(e), eout(high!)) > 0.9;
              if (sameSide) setRoof(w, { shedHigh: true });
              else if (parallel) setRoof(w, { pitch });
              else setRoof(w, { gable: true });
              break;
            }
            case 'gambrel': {
              const lower = Math.min(24, Math.max(16, pitch * 3));
              setRoof(w, end ? { gable: true } : { pitch: lower, upperPitch: pitch, upperStart: startAt(e, w, Math.max(24, halfDepth * 0.3), lower) });
              break;
            }
            case 'mansard': {
              const lower = 24;
              setRoof(w, { pitch: lower, upperPitch: Math.min(pitch, 4), upperStart: startAt(e, w, Math.min(48, Math.max(18, halfDepth * 0.2)), lower) });
              break;
            }
            case 'saltbox': {
              const front = eout(e).y > 0.5;
              setRoof(w, end ? { gable: true } : front ? { pitch: Math.min(24, pitch * 2) } : { pitch });
              break;
            }
            case 'flat':
              setRoof(w, { pitch: 0 });
              break;
          }
        }
      }
    }
  }
}
