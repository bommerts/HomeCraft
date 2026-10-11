// Where a fence's posts, bays and gates go (pure): posts at every corner and
// end, and evenly between them at no more than the post spacing; each gate
// gets a post on both sides and no posts inside its opening.

import type { Vec2 } from '../../core/geometry';
import { pointAt } from './geom';

export interface FencePost {
  s: number;
  p: Vec2;
  dir: Vec2;
  /** End, corner or gate post (heavier in some styles). */
  end: boolean;
}

export interface FenceBay {
  s0: number;
  s1: number;
  a: Vec2;
  b: Vec2;
  gate: boolean;
}

export interface FenceLayout {
  length: number;
  posts: FencePost[];
  bays: FenceBay[];
}

export function fenceLayout(pts: Vec2[], closed: boolean, spacing: number, gates: { s: number; width: number }[] = []): FenceLayout {
  const verts = closed && pts.length >= 3 ? [...pts, pts[0]] : pts;
  const cum: number[] = [0];
  for (let i = 1; i < verts.length; i++) cum.push(cum[i - 1] + Math.hypot(verts[i].x - verts[i - 1].x, verts[i].y - verts[i - 1].y));
  const length = cum[cum.length - 1] ?? 0;
  if (verts.length < 2 || length < 1) return { length, posts: [], bays: [] };
  const step = Math.max(12, spacing);
  const stops: { s: number; end: boolean }[] = [];
  for (let i = 0; i + 1 < verts.length; i++) {
    const L = cum[i + 1] - cum[i];
    const n = Math.max(1, Math.ceil(L / step - 1e-6));
    stops.push({ s: cum[i], end: true });
    for (let k = 1; k < n; k++) stops.push({ s: cum[i] + (L * k) / n, end: false });
  }
  stops.push({ s: length, end: true });
  const spans = gates.map((g) => ({ s0: g.s - g.width / 2, s1: g.s + g.width / 2 }));
  for (const sp of spans) stops.push({ s: sp.s0, end: true }, { s: sp.s1, end: true });
  const inGate = (s: number): boolean => spans.some((sp) => s > sp.s0 + 0.5 && s < sp.s1 - 0.5);
  const sorted = stops.filter((st) => st.s >= -1e-6 && st.s <= length + 1e-6 && !inGate(st.s)).sort((a, b) => a.s - b.s);
  const uniq: { s: number; end: boolean }[] = [];
  for (const st of sorted) {
    const last = uniq[uniq.length - 1];
    if (last && st.s - last.s < 0.5) last.end ||= st.end;
    else uniq.push({ ...st });
  }
  // Drop posts too close to a gate post (keep the gate's).
  const cleaned = uniq.filter((st, i) => {
    if (st.end) return true;
    const prev = uniq[i - 1];
    const next = uniq[i + 1];
    return !((prev && prev.end && st.s - prev.s < 12) || (next && next.end && next.s - st.s < 12));
  });
  const posts: FencePost[] = cleaned
    .filter((st, i) => !(closed && i === cleaned.length - 1 && Math.abs(st.s - length) < 0.5 && cleaned[0].s < 0.5))
    .map((st) => {
      const at = pointAt(verts, Math.min(st.s, length - 1e-6));
      return { s: st.s, p: st.s >= length - 1e-6 ? { ...verts[verts.length - 1] } : at.p, dir: at.dir, end: st.end };
    });
  const bays: FenceBay[] = [];
  for (let i = 0; i + 1 < cleaned.length; i++) {
    const s0 = cleaned[i].s;
    const s1 = cleaned[i + 1].s;
    if (s1 - s0 < 0.5) continue;
    const mid = (s0 + s1) / 2;
    bays.push({
      s0,
      s1,
      a: pointAt(verts, s0).p,
      b: s1 >= length - 1e-6 ? { ...verts[verts.length - 1] } : pointAt(verts, s1).p,
      gate: spans.some((sp) => mid > sp.s0 && mid < sp.s1),
    });
  }
  return { length, posts, bays };
}
