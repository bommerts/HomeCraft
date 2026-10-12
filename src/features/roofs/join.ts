// Join Roof Planes [M p.843]: select a roof (or ceiling) plane, click the
// Join Roof Planes edit button, then click the plane to join it to. The
// selected plane's edge nearest that click is extended or trimmed to
// the line where the two planes meet, as for a porch roof running into the
// main roof or a manual valley.

import type { App } from '../../core/app';
import { registerEditTool } from '../../core/edit-tools';
import { add, cross, dist, dot, scale, sub, type Vec2 } from '../../core/geometry';
import { registerTool } from '../../core/registry';
import type { RoofPlane } from '../../core/shared';
import { editPlane, findCeilingPlane, findPlane } from './planes';
import { distToSegment, insideOrOn } from './poly';

/** The plan line where two planes are at the same height: a point and a unit direction, or null if they are parallel. */
export function meetLine(A: RoofPlane, B: RoofPlane): { p: Vec2; d: Vec2 } | null {
  const kA = A.pitch / 12;
  const kB = B.pitch / 12;
  const N = sub(scale(A.up, kA), scale(B.up, kB));
  const n2 = dot(N, N);
  if (n2 < 1e-10) return null;
  const C = B.baseHeight - A.baseHeight + kA * dot(A.baseA, A.up) - kB * dot(B.baseA, B.up);
  const p = scale(N, C / n2);
  const l = Math.sqrt(n2);
  return { p, d: { x: -N.y / l, y: N.x / l } };
}

function intersect(p: Vec2, d: Vec2, q: Vec2, e: Vec2): Vec2 | null {
  const den = cross(d, e);
  if (Math.abs(den) < 1e-9) return null;
  const t = cross(sub(q, p), e) / den;
  return add(p, scale(d, t));
}

const area2 = (poly: Vec2[]): number => poly.reduce((s, p, i) => s + p.x * poly[(i + 1) % poly.length].y - poly[(i + 1) % poly.length].x * p.y, 0);

/**
 * A's outline with its edge nearest `near` moved onto the line where A meets
 * B (its neighbouring edges extended or trimmed to it), or null when that
 * can't be done (parallel planes, an edge along the line's direction...).
 */
export function joinOutline(A: RoofPlane, B: RoofPlane, near: Vec2): Vec2[] | null {
  const L = meetLine(A, B);
  if (!L) return null;
  const o = A.outline;
  const n = o.length;
  if (n < 3) return null;
  let best = -1;
  let bestD = Infinity;
  for (let i = 0; i < n; i++) {
    const dd = distToSegment(near, o[i], o[(i + 1) % n]);
    if (dd < bestD) {
      bestD = dd;
      best = i;
    }
  }
  const i = best;
  const p0 = o[(i - 1 + n) % n];
  const p1 = o[i];
  const p2 = o[(i + 1) % n];
  const p3 = o[(i + 2) % n];
  const a = intersect(p0, sub(p1, p0), L.p, L.d);
  const b = intersect(p3, sub(p2, p3), L.p, L.d);
  if (!a || !b || dist(a, b) < 1) return null;
  const out = o.map((q, k) => (k === i ? a : k === (i + 1) % n ? b : q)).map((q) => ({ x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 }));
  // The plane must keep its orientation and stay a sensible size.
  const before = area2(o);
  const after = area2(out);
  if (Math.sign(before) !== Math.sign(after) || Math.abs(after) < 16 || Math.abs(after) > Math.abs(before) * 50) return null;
  return out;
}

const st = { planeId: null as string | null };

const planeOf = (app: App, id: string): RoofPlane | undefined => findPlane(app.store.data, id) ?? findCeilingPlane(app.store.data, id);

registerTool({
  id: 'edit-roof-join',
  label: 'Join Roof Planes',
  hint: () => 'Click the roof plane to join the selected plane to (near the edge that should meet it). Esc cancels.',
  deactivate() {
    st.planeId = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0 || !st.planeId) return;
    const A = planeOf(app, st.planeId);
    if (!A) {
      app.setTool('select');
      return;
    }
    const kind = findPlane(app.store.data, A.id) ? 'roof' : 'ceiling';
    const pool = (kind === 'roof' ? app.store.data.roofPlanes : app.store.data.ceilingPlanes) ?? [];
    const B = pool.filter((p) => p.id !== A.id && !p.dormerId && p.levelId === A.levelId && insideOrOn(e.p, p.outline, 2)).sort((x, y) => y.baseHeight - x.baseHeight)[0];
    if (!B) {
      app.ui.toast('Click inside the roof plane to join to.', 'info');
      return;
    }
    const outline = joinOutline(A, B, e.p);
    if (!outline) {
      app.ui.toast('These roof planes can’t be joined (they are parallel or the edge can’t reach their intersection).', 'error');
      return;
    }
    editPlane(app, A.id, (p) => (p.outline = outline));
    const id = A.id;
    app.setTool('select');
    app.select({ type: kind === 'roof' ? 'roofPlane' : 'ceilingPlane', id });
  },
  keyDown(app, e) {
    if (e.key === 'Escape') {
      app.setTool('select');
      return true;
    }
    return false;
  },
});

registerEditTool({
  id: 'roofs.join',
  label: 'Join Roof Planes',
  icon: 'roofs.join',
  order: 310,
  types: ['roofPlane', 'ceilingPlane'],
  multi: false,
  views: ['plan'],
  description: 'Extend or trim the selected roof plane to meet another one: click Join Roof Planes, then the other plane.',
  run(app, refs) {
    const ref = refs[0];
    if (!ref) return;
    app.setTool('edit-roof-join');
    st.planeId = ref.id;
    app.editor.updateStatus();
  },
});
