// Framing drawn with the Build > Framing tools: manual members that keep to
// their platform or roof plane, Blocking runs (blocks between the joists or
// rafters a line crosses), and drawn Roof, Girder and Floor/Ceiling Trusses
// (built along their line from the roof planes or platform they span).

import { add, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlanStore } from '../../core/model';
import { platformAt } from './floors';
import { lumber } from './lumber';
import { at3, cross3, dir3, norm3, scale3, sub3, UP, type Member, type MemberGroup, type V3 } from './members';
import { lineRef, linesOf, memberOf, type FramingLine, type StoredMember } from './objects';
import { roofFramingAt, sloped } from './roofs';
import type { FramingSettings } from './settings';

/** A drawn (manual) stored member with its heights resolved from its platform or roof plane. */
export function resolveDrawn(store: PlanStore, s: FramingSettings, sm: StoredMember): Member {
  const m = memberOf(sm);
  const pa = { x: m.a.x, y: m.a.z };
  const pb = { x: m.b.x, y: m.b.z };
  const mid = scale(add(pa, pb), 0.5);
  if (sm.follow === 'platform') {
    const plat = platformAt(store, s, sm.levelId, mid);
    if (plat) {
      const y = plat.top - m.depth / 2;
      m.a = at3(pa, y);
      m.b = at3(pb, y);
      m.depthDir = UP;
      m.group = plat.kind;
      if (m.role === 'floor-joist' || m.role === 'ceiling-joist') m.role = plat.kind === 'floor' ? 'floor-joist' : 'ceiling-joist';
    }
  } else if (sm.follow === 'roof') {
    const at = (q: Vec2) => roofFramingAt(store, q) ?? roofFramingAt(store, mid);
    const ra = at(pa);
    const rb = at(pb);
    if (ra && rb) {
      if (m.role === 'roof-beam') {
        // Directly under the rafters.
        const ya = ra.top - ra.dV - m.depth / 2;
        const yb = rb.top - rb.dV - m.depth / 2;
        m.a = at3(pa, ya);
        m.b = at3(pb, yb);
        m.depthDir = UP;
        m.plumb = Math.abs(ya - yb) > 0.5;
      } else {
        const r = sloped(m.role, m.size, at3(pa, ra.top - m.depth / ra.cos / 2), at3(pb, rb.top - m.depth / rb.cos / 2), m.width, m.depth, m.levelId, m.ref);
        m.a = r.a;
        m.b = r.b;
        m.depthDir = r.depthDir;
        m.plumb = true;
      }
    }
  }
  return m;
}

const BLOCKABLE = new Set<Member['role']>(['floor-joist', 'ceiling-joist', 'rafter', 'trimmer-joist']);

interface Crossing {
  t: number;
  y: number;
  w: number;
  depth: number;
  size: string;
  group: MemberGroup;
  levelId: string;
}

/** Where a line a-b crosses members in plan. */
function crossingsOf(line: { a: Vec2; b: Vec2 }, members: Member[]): Crossing[] {
  const L = Math.hypot(line.b.x - line.a.x, line.b.y - line.a.y);
  if (L < 1) return [];
  const u = scale(sub(line.b, line.a), 1 / L);
  const out: Crossing[] = [];
  for (const m of members) {
    const p0 = { x: m.a.x, y: m.a.z };
    const p1 = { x: m.b.x, y: m.b.z };
    const e = sub(p1, p0);
    const den = u.x * e.y - u.y * e.x;
    if (Math.abs(den) < 1e-6 * Math.hypot(e.x, e.y)) continue;
    const w0 = sub(p0, line.a);
    const t = (w0.x * e.y - w0.y * e.x) / den;
    const k = (w0.x * u.y - w0.y * u.x) / den;
    if (t < -1 || t > L + 1 || k < -1e-3 || k > 1 + 1e-3) continue;
    out.push({ t, y: m.a.y + (m.b.y - m.a.y) * k, w: m.width, depth: m.depth, size: m.size, group: m.group, levelId: m.levelId });
  }
  return out.sort((x, y) => x.t - y.t);
}

/** Blocks between the joists or rafters a Blocking line crosses. */
export function blockingRun(line: FramingLine, members: Member[], s: FramingSettings): Member[] {
  const cand = members.filter((m) => m.planLevelId === line.levelId && (BLOCKABLE.has(m.role) || (m.role === 'truss-chord' && m.chord === 'top')));
  const xs = crossingsOf(line, cand);
  const L = Math.hypot(line.b.x - line.a.x, line.b.y - line.a.y);
  if (L < 1) return [];
  const u = scale(sub(line.b, line.a), 1 / L);
  const n = perp(u);
  const stagger = (line.style ?? s.blockingStyle) === 'stagger';
  const out: Member[] = [];
  let k = 0;
  for (let i = 0; i + 1 < xs.length; i++) {
    const A = xs[i];
    const B = xs[i + 1];
    const t0 = A.t + A.w / 2;
    const t1 = B.t - B.w / 2;
    if (t1 - t0 < 2 || t1 - t0 > 48) continue;
    const off = stagger ? (k % 2 ? 0.75 : -0.75) : 0;
    k += 1;
    const pa = add(add(line.a, scale(u, t0)), scale(n, off));
    const pb = add(add(line.a, scale(u, t1)), scale(n, off));
    const depth = Math.min(A.depth, B.depth);
    const size = line.size ?? A.size;
    const y = (A.y + B.y) / 2;
    out.push({
      role: 'blocking',
      group: A.group,
      size,
      a: at3(pa, y),
      b: at3(pb, y),
      width: 1.5,
      depth,
      depthDir: UP,
      levelId: A.levelId,
      planLevelId: line.levelId,
      ref: lineRef(line.id),
      owner: `line:${line.id}`,
    });
  }
  return out;
}

const ftIn = (inches: number): string => {
  const total = Math.round(inches);
  const ft = Math.floor(total / 12);
  const inch = total - ft * 12;
  return `${ft}'${inch ? `-${inch}"` : ''}`;
};

/** A drawn roof or girder truss: chords and webs along its line under the roof planes it crosses. */
export function drawnRoofTruss(store: PlanStore, s: FramingSettings, line: FramingLine): Member[] {
  const L = Math.hypot(line.b.x - line.a.x, line.b.y - line.a.y);
  if (L < 24) return [];
  const u = scale(sub(line.b, line.a), 1 / L);
  const level = store.level(line.levelId);
  if (!level) return [];
  const chordSize = line.size ?? s.trussChord;
  const chord = lumber(chordSize);
  // Sample the roof framing along the line; keep the longest covered stretch.
  const n = Math.max(2, Math.ceil(L / 3));
  const samples: { t: number; top: number }[] = [];
  let best: { t: number; top: number }[] = [];
  for (let i = 0; i <= n; i++) {
    const t = (L * i) / n;
    const rf = roofFramingAt(store, add(line.a, scale(u, t)));
    if (rf) samples.push({ t, top: rf.top - chord.depth / rf.cos / 2 });
    else {
      if (samples.length > best.length) best = [...samples];
      samples.length = 0;
    }
  }
  if (samples.length > best.length) best = [...samples];
  if (best.length < 3) return [];
  const ext = store.exteriorWalls(line.levelId);
  const plate = level.elevation + (ext.length ? Math.max(...ext.map((w) => w.height)) : level.height);
  const ta = best[0].t;
  const tb = best[best.length - 1].t;
  // Breakpoints where the top chord changes slope.
  const pts = [best[0]];
  for (let i = 1; i + 1 < best.length; i++) {
    const s0 = (best[i].top - best[i - 1].top) / (best[i].t - best[i - 1].t);
    const s1 = (best[i + 1].top - best[i].top) / (best[i + 1].t - best[i].t);
    if (Math.abs(s1 - s0) > 0.03) pts.push(best[i]);
  }
  pts.push(best[best.length - 1]);
  const plies = line.kind === 'girder-truss' ? Math.max(1, Math.min(4, line.plies ?? 2)) : 1;
  const nrm = perp(u);
  const at = (t: number, y: number, k: number): V3 => at3(add(add(line.a, scale(u, t)), scale(nrm, (k - (plies - 1) / 2) * chord.width)), y);
  const members: Member[] = [];
  const ref = lineRef(line.id);
  const owner = `line:${line.id}`;
  const tW = dir3(nrm);
  const span = tb - ta;
  const bcY = plate + chord.depth / 2;
  const bcTop = plate + chord.depth;
  const topAt = (t: number): number => {
    for (let i = 0; i + 1 < pts.length; i++) {
      if (t <= pts[i + 1].t + 1e-6) return pts[i].top + ((pts[i + 1].top - pts[i].top) * (t - pts[i].t)) / Math.max(1e-6, pts[i + 1].t - pts[i].t);
    }
    return pts[pts.length - 1].top;
  };
  for (let k = 0; k < plies; k++) {
    const web = (a: V3, b: V3): void => {
      if (Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z) < 3) return;
      const axis = norm3(sub3(b, a));
      let D = norm3(cross3(tW, axis));
      if (D.y < 0) D = scale3(D, -1);
      members.push({ role: 'truss-web', group: 'roof', size: chordSize, a, b, width: chord.width, depth: chord.depth, depthDir: D, levelId: line.levelId, planLevelId: line.levelId, ref, owner });
    };
    const bc: Member = { role: 'truss-chord', group: 'roof', size: chordSize, a: at(ta, bcY, k), b: at(tb, bcY, k), width: chord.width, depth: chord.depth, depthDir: UP, levelId: line.levelId, planLevelId: line.levelId, ref, owner, chord: 'bottom' };
    if (k === 0) bc.truss = { label: `${line.kind === 'girder-truss' ? `Girder truss, ${plies}-ply` : 'Roof truss'}, ${ftIn(span)} span (drawn)`, span };
    members.push(bc);
    for (let i = 0; i + 1 < pts.length; i++) {
      const p = pts[i];
      const q = pts[i + 1];
      if (q.t - p.t < 1) continue;
      const tc = sloped('truss-chord', chordSize, at(p.t, p.top, k), at(q.t, q.top, k), chord.width, chord.depth, line.levelId, ref);
      tc.chord = 'top';
      tc.owner = owner;
      members.push(tc);
    }
    // Verticals at the ends (heels) and peaks; a diagonal in each longer top-chord bay.
    const dv = (t: number): number => topAt(t) - chord.depth / 2;
    for (const t of [ta + 0.75, tb - 0.75]) if (dv(t) - bcTop > 2) web(at(t, bcTop, k), at(t, dv(t), k));
    for (let i = 1; i + 1 < pts.length; i++) if (pts[i].top >= pts[i - 1].top && pts[i].top >= pts[i + 1].top && dv(pts[i].t) - bcTop > 2) web(at(pts[i].t, bcTop, k), at(pts[i].t, dv(pts[i].t), k));
    for (let i = 0; i + 1 < pts.length; i++) {
      const p = pts[i];
      const q = pts[i + 1];
      if (q.t - p.t < 72) continue;
      const low = p.top < q.top ? p.t : q.t;
      const high = p.top < q.top ? q.t : p.t;
      const tb0 = low + (high - low) / 3;
      const tt = (low + high) / 2;
      if (dv(tt) - bcTop > 6) web(at(tb0, bcTop, k), at(tt, dv(tt), k));
      const tt2 = low + ((high - low) * 5) / 6;
      if (dv(tt2) - bcTop > 6) web(at(tb0 + (high - low) / 3, bcTop, k), at(tt2, dv(tt2), k));
    }
  }
  return members;
}

/** A drawn floor/ceiling truss: flat 2x4 chords at the platform's top and bottom with zig-zag webs. */
export function drawnFloorTruss(store: PlanStore, s: FramingSettings, line: FramingLine): Member[] {
  const L = Math.hypot(line.b.x - line.a.x, line.b.y - line.a.y);
  if (L < 24) return [];
  const u = norm(sub(line.b, line.a));
  const mid = scale(add(line.a, line.b), 0.5);
  const plat = platformAt(store, s, line.levelId, mid);
  if (!plat) return [];
  const depth = Math.max(9.25, lumber(plat.size).depth);
  const top = plat.top;
  const chord = lumber(line.size ?? '2x4');
  const ref = lineRef(line.id);
  const owner = `line:${line.id}`;
  const group: MemberGroup = plat.kind;
  const nrm = perp(u);
  const tW = dir3(nrm);
  const P = (t: number, y: number): V3 => at3(add(line.a, scale(u, t)), y);
  const members: Member[] = [];
  const flat = (y: number): Member => ({
    role: 'truss-chord',
    group,
    size: chord.id,
    a: P(0, y),
    b: P(L, y),
    width: chord.depth,
    depth: 1.5,
    depthDir: UP,
    levelId: line.levelId,
    planLevelId: line.levelId,
    ref,
    owner,
  });
  const tc = flat(top - 0.75);
  tc.chord = 'top';
  const bc = flat(top - depth + 0.75);
  bc.chord = 'bottom';
  bc.truss = { label: `Floor truss, ${Math.round(depth * 8) / 8}" deep, ${ftIn(L)} span (drawn)`, span: L };
  members.push(tc, bc);
  const y0 = top - depth + 1.5;
  const y1 = top - 1.5;
  const web = (a: V3, b: V3): void => {
    const axis = norm3(sub3(b, a));
    let D = norm3(cross3(tW, axis));
    if (D.y < 0) D = scale3(D, -1);
    members.push({ role: 'truss-web', group, size: '2x4', a, b, width: 1.5, depth: 3.5, depthDir: D, levelId: line.levelId, planLevelId: line.levelId, ref, owner });
  };
  web(P(1.75, y0), P(1.75, y1));
  web(P(L - 1.75, y0), P(L - 1.75, y1));
  const panels = Math.max(2, Math.round((L - 3.5) / 24));
  const pw = (L - 3.5) / panels;
  for (let i = 0; i < panels; i++) {
    const t0 = 1.75 + i * pw;
    const t1 = t0 + pw;
    if (i % 2 === 0) web(P(t0 + 1.75, y0), P(t1 - 1.75, y1));
    else web(P(t0 + 1.75, y1), P(t1 - 1.75, y0));
  }
  return members;
}

/** All framing generated by drawn framing lines (blocking runs need the other members). */
export function drawnMembers(store: PlanStore, s: FramingSettings, members: Member[]): Member[] {
  const out: Member[] = [];
  for (const line of linesOf(store.data)) {
    try {
      if (line.kind === 'roof-truss' || line.kind === 'girder-truss') out.push(...drawnRoofTruss(store, s, line));
      else if (line.kind === 'floor-truss') out.push(...drawnFloorTruss(store, s, line));
    } catch (err) {
      console.error(`Framing "${line.kind}" failed`, err);
    }
  }
  const all = [...members, ...out];
  for (const line of linesOf(store.data)) {
    if (line.kind !== 'blocking') continue;
    try {
      out.push(...blockingRun(line, all, s));
    } catch (err) {
      console.error('Blocking failed', err);
    }
  }
  return out;
}
