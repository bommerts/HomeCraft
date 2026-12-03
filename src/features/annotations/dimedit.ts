// Pure edits of a dimension's point list that keep its parallel arrays
// (anchors, extension options) aligned and its dimension line where it is:
// adding an extension, removing one, and fixing an aligned dimension's axis
// before its end points change. No DOM.

import { dot, perp, type Vec2 } from '../../core/geometry';
import { measureAxis } from './dimgeom';
import type { DimAnchor, DimExt, Dimension } from './types';

const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

/** Number of located points of a linear dimension ([a, ...mid, b]). */
export function linearCount(dim: Dimension): number {
  return 2 + (dim.mid?.length ?? 0);
}

/** An aligned dimension measures along a-b; before a or b changes, fix that direction so the line stays put. */
export function fixAxis(dim: Dimension): void {
  if (dim.kind !== 'aligned') return;
  const u = measureAxis('aligned', dim.a, dim.b);
  if (Math.abs(u.y) < 1e-9) dim.kind = 'horizontal';
  else if (Math.abs(u.x) < 1e-9) dim.kind = 'vertical';
  else {
    dim.kind = 'linear';
    dim.dir = Math.round(Math.atan2(u.y, u.x) * 1e6) / 1e6;
  }
  const nu = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
  if (dot(u, nu) < 0) dim.offset = -dim.offset;
}

function padded<T>(list: (T | null)[] | undefined, n: number): (T | null)[] {
  const out = list ? [...list] : [];
  while (out.length < n) out.push(null);
  return out.slice(0, n);
}

function tidy(dim: Dimension, anchors: (DimAnchor | null)[], exts: (DimExt | null)[]): void {
  if (anchors.some(Boolean)) dim.anchors = anchors;
  else delete dim.anchors;
  if (exts.some((e) => e && Object.keys(e).length)) dim.exts = exts;
  else delete dim.exts;
}

/** Add a located point (an extension line) to a linear dimension. Returns its index. */
export function insertDimPoint(dim: Dimension, p: Vec2, anchor: DimAnchor | null = null, ext: DimExt | null = null): number {
  fixAxis(dim);
  const n = linearCount(dim);
  const at = n - 1; // just before b, so a (the offset reference) stays
  const anchors = padded(dim.anchors, n);
  const exts = padded(dim.exts, n);
  dim.mid = [...(dim.mid ?? []), r3(p)];
  anchors.splice(at, 0, anchor);
  exts.splice(at, 0, ext);
  tidy(dim, anchors, exts);
  return at;
}

/** Remove point i of a linear dimension that has more than two, keeping the dimension line in place. */
export function removeDimPoint(dim: Dimension, i: number): boolean {
  const n = linearCount(dim);
  if (n <= 2 || i < 0 || i >= n || dim.kind === 'angular') return false;
  fixAxis(dim);
  const pts = [dim.a, ...(dim.mid ?? []), dim.b];
  const u = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
  const nrm = perp(u);
  const lineC = dot(dim.a, nrm) + dim.offset;
  const anchors = padded(dim.anchors, n);
  const exts = padded(dim.exts, n);
  pts.splice(i, 1);
  anchors.splice(i, 1);
  exts.splice(i, 1);
  dim.a = pts[0];
  dim.b = pts[pts.length - 1];
  const mid = pts.slice(1, -1);
  if (mid.length) dim.mid = mid;
  else delete dim.mid;
  dim.offset = Math.round((lineC - dot(dim.a, nrm)) * 1000) / 1000;
  tidy(dim, anchors, exts);
  return true;
}

/** The extension options of point i (created on demand). */
export function extAt(dim: Dimension, i: number): DimExt {
  const n = dim.kind === 'angular' ? 3 : linearCount(dim);
  const exts = padded(dim.exts, n);
  const e = exts[i] ?? {};
  exts[i] = e;
  dim.exts = exts;
  return e;
}

/** Drop empty extension options. */
export function tidyExts(dim: Dimension): void {
  if (!dim.exts) return;
  const exts = dim.exts.map((e) => {
    if (!e) return null;
    if (e.seg && !Object.keys(e.seg).length) delete e.seg;
    return Object.keys(e).length ? e : null;
  });
  if (exts.some(Boolean)) dim.exts = exts;
  else delete dim.exts;
}
