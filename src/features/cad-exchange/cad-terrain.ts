// Import Drawing's "Convert To" (Chief: Terrain Perimeter or Elevation Data
// per layer, manual p.1293 and "Importing DWG/DXF Elevation Data"): survey
// drawings become the plan's terrain.
//
// - Terrain Perimeter: the layer's largest closed outline (polylines, or
//   lines chained end to end); an open one is closed.
// - Elevation Data: points become Elevation Points; a line or polyline whose
//   points share one elevation becomes an Elevation Line (contour), else
//   each of its points becomes an Elevation Point.
// Other entities on those layers (text, circles, fills) import as CAD.

import type { Vec2 } from '../../core/geometry';
import { bulgePoints, type DxfDocument, type DxfShape } from './dxf-parser';

export type ConvertTo = 'perimeter' | 'elevation';

export interface TerrainImport {
  /** Closed outline in plan inches, or null when no layer was converted to a perimeter. */
  perimeter: Vec2[] | null;
  points: { p: Vec2; z: number }[];
  lines: { pts: Vec2[]; z: number; closed: boolean }[];
}

export interface TerrainConvertOptions {
  /** Layer name -> what it converts to. */
  convert: Map<string, ConvertTo>;
  /** Inches per drawing unit (for elevations). */
  unit: number;
  /** Drawing point (drawing units, y up) -> plan point. */
  toPlan: (x: number, y: number) => Vec2;
}

/** Does a shape carry linework or points a conversion can use? */
export function convertible(s: DxfShape): boolean {
  if (s.kind === 'line' || s.kind === 'point') return true;
  return s.kind === 'polyline' && !s.fill && !s.hatch;
}

/** Elevation of point i of a shape (0 when it has none). */
function zAt(s: DxfShape, i: number): number {
  const z = (s as { z?: number[] }).z;
  if (!z || !z.length) return 0;
  return z.length === 1 ? z[0] : (z[i] ?? z[z.length - 1]);
}

/** Points of a line or polyline in drawing units (bulges approximated). */
function pointsOf(s: DxfShape): { x: number; y: number }[] {
  if (s.kind === 'line') return [s.a, s.b];
  if (s.kind !== 'polyline') return [];
  if (!s.bulges?.some((b) => Math.abs(b) > 1e-9)) return s.pts;
  const out = [s.pts[0]];
  const n = s.closed ? s.pts.length : s.pts.length - 1;
  for (let k = 0; k < n; k++) out.push(...bulgePoints(s.pts[k], s.pts[(k + 1) % s.pts.length], s.bulges[k] ?? 0));
  if (s.closed && out.length > 1) out.pop();
  return out;
}

function area(pts: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    a += p.x * q.y - q.x * p.y;
  }
  return Math.abs(a) / 2;
}

function length(pts: Vec2[]): number {
  let l = 0;
  for (let i = 1; i < pts.length; i++) l += Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
  return l;
}

/** Chain open pieces that meet end to end (within `tol`) into longer runs; closed when a run meets itself. */
export function chainRuns(pieces: Vec2[][], tol: number): { pts: Vec2[]; closed: boolean }[] {
  const key = (p: Vec2): string => `${Math.round(p.x / tol)},${Math.round(p.y / tol)}`;
  const ends = new Map<string, number[]>();
  pieces.forEach((pc, i) => {
    for (const k of [key(pc[0]), key(pc[pc.length - 1])]) {
      const l = ends.get(k);
      if (l) l.push(i);
      else ends.set(k, [i]);
    }
  });
  const used = new Uint8Array(pieces.length);
  const out: { pts: Vec2[]; closed: boolean }[] = [];
  const extend = (run: Vec2[]): void => {
    for (;;) {
      const tail = run[run.length - 1];
      const next = (ends.get(key(tail)) ?? []).find((j) => !used[j]);
      if (next === undefined) return;
      used[next] = 1;
      const pc = pieces[next];
      const fwd = key(pc[0]) === key(tail);
      const seq = fwd ? pc : [...pc].reverse();
      run.push(...seq.slice(1));
    }
  };
  for (let i = 0; i < pieces.length; i++) {
    if (used[i]) continue;
    used[i] = 1;
    const run = [...pieces[i]];
    extend(run);
    run.reverse();
    extend(run);
    const closed = run.length > 3 && key(run[0]) === key(run[run.length - 1]);
    if (closed) run.pop();
    out.push({ pts: run, closed });
  }
  return out;
}

/** Convert the chosen layers; returns the terrain data and the shapes it used. */
export function convertTerrain(doc: DxfDocument, opts: TerrainConvertOptions, layers?: Set<string>): { data: TerrainImport; used: Set<DxfShape> } {
  const used = new Set<DxfShape>();
  const data: TerrainImport = { perimeter: null, points: [], lines: [] };
  const perimeterPieces: { pts: Vec2[]; closed: boolean }[] = [];
  const P = (p: { x: number; y: number }): Vec2 => opts.toPlan(p.x, p.y);
  const r3 = (n: number): number => Math.round(n * 1000) / 1000;
  for (const s of doc.shapes) {
    const conv = opts.convert.get(s.layer);
    if (!conv || (layers && !layers.has(s.layer)) || !convertible(s)) continue;
    used.add(s);
    if (conv === 'perimeter') {
      if (s.kind === 'point') continue;
      const pts = pointsOf(s).map(P);
      if (pts.length >= 2) perimeterPieces.push({ pts, closed: s.kind === 'polyline' && s.closed });
      continue;
    }
    // Elevation data.
    if (s.kind === 'point') {
      data.points.push({ p: P(s.at), z: r3(zAt(s, 0) * opts.unit) });
      continue;
    }
    const raw = pointsOf(s);
    const z = (s as { z?: number[] }).z;
    const flat = !z || z.length === 1 || z.every((v) => Math.abs(v - z[0]) < 1e-9);
    const bulged = raw !== (s as { pts?: unknown }).pts && s.kind === 'polyline';
    if (flat || bulged) {
      const pts = raw.map(P);
      if (pts.length >= 2) data.lines.push({ pts, z: r3(zAt(s, 0) * opts.unit), closed: s.kind === 'polyline' && s.closed && pts.length > 2 });
    } else {
      raw.forEach((p, i) => data.points.push({ p: P(p), z: r3(zAt(s, i) * opts.unit) }));
    }
  }
  if (perimeterPieces.length) {
    const closed = perimeterPieces.filter((p) => p.closed && p.pts.length >= 3);
    const open = perimeterPieces.filter((p) => !p.closed).map((p) => p.pts);
    const chained = chainRuns(open, 0.5);
    const loops = [...closed, ...chained.filter((c) => c.closed && c.pts.length >= 3)];
    let best: Vec2[] | null = null;
    if (loops.length) best = loops.reduce((a, b) => (area(b.pts) > area(a.pts) ? b : a)).pts;
    else {
      // An open outline: the longest run, closed by the program.
      const runs = chained.filter((c) => c.pts.length >= 3);
      if (runs.length) best = runs.reduce((a, b) => (length(b.pts) > length(a.pts) ? b : a)).pts;
    }
    if (best && area(best) > 1) data.perimeter = best.map((p) => ({ x: r3(p.x), y: r3(p.y) }));
  }
  return { data, used };
}

/** A rectangle around the elevation data (for a plan without a terrain perimeter), with a margin. */
export function extentsPerimeter(t: TerrainImport, margin = 0): Vec2[] | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const add = (p: Vec2): void => {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  };
  for (const p of t.points) add(p.p);
  for (const l of t.lines) l.pts.forEach(add);
  if (!(maxX - minX > 1 && maxY - minY > 1)) return null;
  return [
    { x: minX - margin, y: minY - margin },
    { x: maxX + margin, y: minY - margin },
    { x: maxX + margin, y: maxY + margin },
    { x: minX - margin, y: maxY + margin },
  ];
}
