// CAD edit tools on the Edit Toolbar and the contextual menu (Chief X18
// [M p.290–302]): Add Break, Intersect/Join Two Lines, Fillet Lines,
// Chamfer Lines, Trim Objects, Extend Objects (select the boundary, click the
// objects to trim or extend; Esc ends), Change Line/Arc, Close/Open Polyline,
// Simplify Polyline, Convert Polyline (spline, construction line, revision
// cloud, polyline from a curve) and Offset. Clicking modes run in the
// internal 'edit-cad-pick' tool.

import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerTool } from '../../core/registry';
import { registerEditTool } from '../../core/edit-tools';
import { hitTest, SELECT_COLOR } from '../../core/render2d';
import { formatLength } from '../../core/units';
import { annoSnap, drawSnapMarker, type AnnoSnap } from '../annotations/snapping';
import { dimPick } from '../annotations/dim-entity';
import {
  arcPoint,
  arcThrough,
  chamferLines,
  crossings,
  dropCollinear,
  extendLine,
  filletLines,
  inSweep,
  joinChains,
  nearestOnPiece,
  offsetPolyline,
  sampleArc,
  shapeOutline,
  shapePieces,
  trimLine,
  type Piece,
} from './geom';
import { cadDefaultsOf, findShape, r3 } from './data';
import { drawShape } from './draw';
import type { CadShape } from './types';

type PickOp = 'break' | 'join' | 'fillet' | 'chamfer' | 'trim' | 'extend';

const mode = { op: null as PickOp | null, refs: [] as EntityRef[], hover: null as AnnoSnap | null, target: null as string | null };

const OP_HINTS: Record<PickOp, string> = {
  break: 'Click the selected line, polyline or arc where it should break. Esc cancels.',
  join: 'Click the other line to join to: both lengthen or shorten to meet. Esc cancels.',
  fillet: 'Click the other line: the corner is rounded with the fillet radius. Esc cancels.',
  chamfer: 'Click the other line: the corner is cut back by the chamfer distance. Esc cancels.',
  trim: 'Click the parts of lines to trim back to the selected boundary; Esc when done.',
  extend: 'Click lines to extend them to the selected boundary; Esc when done.',
};

function startPick(app: App, op: PickOp, refs: EntityRef[]): void {
  mode.op = op;
  mode.refs = [...refs];
  app.setTool('edit-cad-pick');
}

function endPick(app: App, select: EntityRef[] = mode.refs): void {
  mode.op = null;
  app.setTool('select');
  const live = select.filter((r) => findShape(app.store.data, r.id));
  if (live.length) app.editor.setSelection(live);
}

/** The CAD shape under a plan point (not one of `except`). */
function shapeAt(app: App, p: Vec2, except: string[] = []): CadShape | null {
  const zoom = app.editor.zoom;
  const prims = app.editor.prims.filter((x) => x.ref?.type === 'cad' && !except.includes(x.ref.id));
  const hit = hitTest(prims, p, 5 / zoom, zoom)?.ref;
  return hit ? findShape(app.store.data, hit.id) ?? null : null;
}

const asLine = (s: CadShape): { a: Vec2; b: Vec2 } | null => (s.kind === 'line' && s.pts.length >= 2 ? { a: s.pts[0], b: s.pts[1] } : null);

/** Style fields to carry over to pieces made from a shape. */
function styleOf(s: CadShape): Partial<CadShape> {
  const out: Partial<CadShape> = {};
  for (const k of ['color', 'weight', 'dash', 'layer', 'construction'] as const) if (s[k] !== undefined) (out as Record<string, unknown>)[k] = s[k];
  return out;
}

function piece(s: CadShape, kind: CadShape['kind'], pts: Vec2[], extra: Partial<CadShape> = {}): CadShape {
  return { id: newId('cad'), levelId: s.levelId, kind, pts: pts.map(r3), ...styleOf(s), ...extra };
}

/** Same line style (Chief: Connect CAD Segments joins only shapes with the same properties). */
const sameStyle = (a: CadShape, b: CadShape): boolean => a.color === b.color && a.weight === b.weight && a.dash === b.dash && a.layer === b.layer && !!a.construction === !!b.construction;

function replace(d: PlanData, remove: string[], add: CadShape[]): void {
  d.cadShapes = (d.cadShapes ?? []).filter((s) => !remove.includes(s.id));
  d.cadShapes.push(...add);
}

// ---------------------------------------------------------------------------
// Operations

/** Break a shape at a point: returns the new shapes (or null when it can't). */
export function breakShape(s: CadShape, at: Vec2): CadShape[] | null {
  if (s.kind === 'line') {
    const [a, b] = s.pts;
    const ab = sub(b, a);
    const t = dot(sub(at, a), ab) / Math.max(dot(ab, ab), 1e-9);
    if (t < 0.01 || t > 0.99) return null;
    const x = add(a, scale(ab, t));
    return [piece(s, 'line', [a, x], { arrowStart: s.arrowStart }), piece(s, 'line', [x, b], { arrowEnd: s.arrowEnd })];
  }
  if (s.kind === 'polyline') {
    const ps = shapePieces(s);
    let best = -1;
    let bestD = Infinity;
    ps.forEach((pc, i) => {
      const n = nearestOnPiece(pc, at);
      if (n.d < bestD) {
        bestD = n.d;
        best = i;
      }
    });
    if (best < 0) return null;
    const x = nearestOnPiece(ps[best], at).point;
    const k = best;
    if (s.closed) {
      const n = s.pts.length;
      const order = [x, ...Array.from({ length: n }, (_, i) => s.pts[(k + 1 + i) % n]), x];
      return [piece(s, 'polyline', order)];
    }
    const first = [...s.pts.slice(0, k + 1), x];
    const second = [x, ...s.pts.slice(k + 1)];
    return [piece(s, 'polyline', first, { arrowStart: s.arrowStart }), piece(s, 'polyline', second, { arrowEnd: s.arrowEnd })].map((p) => (p.pts.length === 2 ? { ...p, kind: 'line' as const } : p));
  }
  if (s.kind === 'arc' && s.pts.length === 3) {
    const a = arcThrough(s.pts[0], s.pts[1], s.pts[2]);
    if (!a) return null;
    const t = Math.atan2(at.y - a.c.y, at.x - a.c.x);
    if (!inSweep(a, t)) return null;
    const x = arcPoint(a, t);
    if (dist(x, s.pts[0]) < 0.5 || dist(x, s.pts[2]) < 0.5) return null;
    const mid = (p: Vec2, q: Vec2): Vec2 => {
      const a1 = arcThrough(p, x, q);
      void a1;
      const tp = Math.atan2(p.y - a.c.y, p.x - a.c.x);
      const tq = Math.atan2(q.y - a.c.y, q.x - a.c.x);
      // The middle of the sub-arc from p to q along the original sweep.
      let dt = tq - tp;
      if (a.ccw) while (dt < 0) dt += Math.PI * 2;
      else while (dt > 0) dt -= Math.PI * 2;
      return arcPoint(a, tp + dt / 2);
    };
    return [piece(s, 'arc', [s.pts[0], mid(s.pts[0], x), x]), piece(s, 'arc', [x, mid(x, s.pts[2]), s.pts[2]])];
  }
  if (s.kind === 'circle') {
    // A circle opens into a full arc starting at the break.
    const c = s.pts[0];
    const r = s.r ?? 0;
    const t = Math.atan2(at.y - c.y, at.x - c.x);
    const p = (k: number): Vec2 => ({ x: c.x + Math.cos(t + k) * r, y: c.y + Math.sin(t + k) * r });
    return [piece(s, 'arc', [p(0.001), p(Math.PI), p(Math.PI * 2 - 0.001)])];
  }
  return null;
}

/** Two lines made to meet (radius 0), with a fillet arc, or a chamfer; joined into one polyline when they match. */
export function cornerLines(a: CadShape, pickA: Vec2, b: CadShape, pickB: Vec2, op: 'join' | 'fillet' | 'chamfer', radius: number, chamfer: number): CadShape[] | null {
  const la = asLine(a);
  const lb = asLine(b);
  if (!la || !lb) return null;
  if (op === 'chamfer') {
    const c = chamferLines(la, pickA, lb, pickB, chamfer, chamfer);
    if (!c) return null;
    if (sameStyle(a, b)) return [piece(a, 'polyline', c.cut ? [c.l1.a, c.l1.b, c.l2.b, c.l2.a] : [c.l1.a, c.l1.b, c.l2.a])];
    const out = [piece(a, 'line', [c.l1.a, c.l1.b]), piece(b, 'line', [c.l2.a, c.l2.b])];
    if (c.cut) out.push(piece(a, 'line', [c.cut[0], c.cut[1]]));
    return out;
  }
  const f = filletLines(la, pickA, lb, pickB, op === 'fillet' ? radius : 0);
  if (!f) return null;
  if (!f.arc) {
    if (sameStyle(a, b)) return [piece(a, 'polyline', [f.l1.a, f.l1.b, f.l2.a])];
    return [piece(a, 'line', [f.l1.a, f.l1.b]), piece(b, 'line', [f.l2.a, f.l2.b])];
  }
  return [piece(a, 'line', [f.l1.a, f.l1.b]), piece(a, 'arc', f.arc), piece(b, 'line', [f.l2.a, f.l2.b])];
}

/** The boundary pieces of the selected shapes. */
function boundaryOf(d: PlanData, refs: EntityRef[]): Piece[] {
  return refs.flatMap((r) => {
    const s = findShape(d, r.id);
    return s ? shapePieces(s) : [];
  });
}

/** Trim a line or open polyline at the boundary around the clicked point. */
export function trimShape(s: CadShape, pick: Vec2, boundary: Piece[]): CadShape[] | null {
  if (s.kind === 'line') {
    const parts = trimLine(s.pts[0], s.pts[1], pick, boundary);
    if (!parts) return null;
    return parts.map(([a, b], i) => piece(s, 'line', [a, b], i === 0 && dist(a, s.pts[0]) < 1e-6 ? { arrowStart: s.arrowStart } : dist(b, s.pts[1]) < 1e-6 ? { arrowEnd: s.arrowEnd } : {}));
  }
  if (s.kind === 'polyline' && !s.closed) {
    // Work on the clicked edge: cut it at the crossings around the click.
    const ps = shapePieces(s);
    let k = -1;
    let bestD = Infinity;
    ps.forEach((pc, i) => {
      const n = nearestOnPiece(pc, pick);
      if (n.d < bestD) {
        bestD = n.d;
        k = i;
      }
    });
    if (k < 0) return null;
    const a = s.pts[k];
    const b = s.pts[k + 1];
    const ts = crossings(a, b, boundary);
    const ab = sub(b, a);
    const tp = dot(sub(pick, a), ab) / Math.max(dot(ab, ab), 1e-9);
    let lo = -1;
    let hi = 2;
    for (const t of ts) {
      if (t <= tp) lo = t;
      else if (hi > 1) hi = t;
    }
    if (lo < 0 && hi > 1) return null;
    const out: CadShape[] = [];
    if (lo >= 0) out.push(piece(s, 'polyline', [...s.pts.slice(0, k + 1), add(a, scale(ab, lo))], { arrowStart: s.arrowStart }));
    if (hi <= 1) out.push(piece(s, 'polyline', [add(a, scale(ab, hi)), ...s.pts.slice(k + 1)], { arrowEnd: s.arrowEnd }));
    return out.map((p) => (p.pts.length === 2 ? { ...p, kind: 'line' as const } : p));
  }
  return null;
}

/** Extend the end of a line or open polyline nearer the click to the boundary. */
export function extendShape(s: CadShape, pick: Vec2, boundary: Piece[]): CadShape | null {
  if (s.kind === 'line') {
    const r = extendLine(s.pts[0], s.pts[1], pick, boundary);
    return r ? { ...s, pts: [r3(r.a), r3(r.b)] } : null;
  }
  if (s.kind === 'polyline' && !s.closed && s.pts.length >= 2) {
    const n = s.pts.length;
    const atEnd = dist(pick, s.pts[n - 1]) <= dist(pick, s.pts[0]);
    const r = atEnd ? extendLine(s.pts[n - 2], s.pts[n - 1], s.pts[n - 1], boundary) : extendLine(s.pts[0], s.pts[1], s.pts[0], boundary);
    if (!r) return null;
    const pts = [...s.pts];
    if (atEnd) pts[n - 1] = r3(r.b);
    else pts[0] = r3(r.a);
    return { ...s, pts };
  }
  return null;
}

// ---------------------------------------------------------------------------
// The click mode

registerTool({
  id: 'edit-cad-pick',
  label: 'CAD Edit',
  cursor: 'crosshair',
  description: 'Click mode of the CAD edit tools (Add Break, Join, Fillet, Chamfer, Trim, Extend).',
  hint: () => (mode.op ? OP_HINTS[mode.op] : 'Esc cancels.'),
  deactivate() {
    mode.hover = null;
    mode.target = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return endPick(app);
    const op = mode.op;
    if (!op) return endPick(app);
    const ids = mode.refs.map((r) => r.id);
    const d = app.store.data;
    const cfg = cadDefaultsOf(d.settings);
    if (op === 'break') {
      const s = findShape(d, ids[0]);
      const at = annoSnap(app, e.p, { free: true }).point;
      const parts = s && breakShape(s, at);
      if (!s || !parts) {
        app.ui.toast('Click on the selected line, polyline or arc, away from its ends.');
        return;
      }
      app.store.commit((x) => replace(x, [s.id], parts));
      endPick(app, parts.map((p) => ({ type: 'cad', id: p.id })));
      return;
    }
    if (op === 'join' || op === 'fillet' || op === 'chamfer') {
      const a = findShape(d, ids[0]);
      const b = shapeAt(app, e.p, ids);
      if (!a || !b) {
        app.ui.toast('Click another line.');
        return;
      }
      // Each line keeps the part on the side that was clicked (the first: where it was selected).
      const pickA = selectPoint ?? a.pts[0];
      const res = cornerLines(a, pickA, b, e.p, op, cfg.filletRadius, cfg.chamfer);
      if (!res) {
        app.ui.toast(op === 'fillet' ? 'These lines are parallel, or too short for that fillet radius.' : 'These lines are parallel or cannot meet.');
        return;
      }
      app.store.commit((x) => replace(x, [a.id, b.id], res));
      endPick(app, res.map((p) => ({ type: 'cad', id: p.id })));
      return;
    }
    // Trim / Extend: the selection is the boundary; stay in the mode (Chief's Sticky Mode) until Esc.
    const target = shapeAt(app, e.p, ids);
    if (!target) return;
    const boundary = boundaryOf(d, mode.refs);
    if (op === 'trim') {
      const parts = trimShape(target, e.p, boundary);
      if (!parts) {
        app.ui.toast('That part does not cross the boundary.');
        return;
      }
      app.store.commit((x) => replace(x, [target.id], parts));
    } else {
      const ext = extendShape(target, e.p, boundary);
      if (!ext) {
        app.ui.toast('That line would not reach the boundary.');
        return;
      }
      app.store.commit((x) => replace(x, [target.id], [ext]));
    }
  },
  pointerMove(app, e) {
    mode.hover = mode.op === 'break' ? annoSnap(app, e.p, { free: true }) : null;
    mode.target = mode.op && mode.op !== 'break' ? shapeAt(app, e.p, mode.refs.map((r) => r.id))?.id ?? null : null;
  },
  keyDown(app, e) {
    if (e.key === 'Escape') {
      endPick(app);
      return true;
    }
    return false;
  },
  overlay(app, d) {
    for (const r of mode.refs) {
      const s = findShape(app.store.data, r.id);
      if (s) drawShape(d, { ...s, weight: Math.max(2, (s.weight ?? 1) + 1) }, SELECT_COLOR);
    }
    const t = mode.target && findShape(app.store.data, mode.target);
    if (t) drawShape(d, { ...t, weight: Math.max(2, (t.weight ?? 1) + 1), dash: 'dashed' }, '#d97706');
    drawSnapMarker(app, d, mode.hover);
  },
});

/** Where the first line was clicked when it was selected (the part of it that is kept). */
let selectPoint: Vec2 | null = null;

// ---------------------------------------------------------------------------
// Edit Toolbar

const isLine = (app: App, r: EntityRef): boolean => findShape(app.store.data, r.id)?.kind === 'line';
const kindOf = (app: App, r: EntityRef): CadShape['kind'] | undefined => findShape(app.store.data, r.id)?.kind;

registerEditTool({
  id: 'cad.addBreak',
  label: 'Add Break',
  order: 251,
  types: ['cad'],
  multi: false,
  views: ['plan'],
  description: 'Click the selected line, polyline, arc or circle to break it in two there.',
  appliesTo: (app, refs) => ['line', 'polyline', 'arc', 'circle'].includes(kindOf(app, refs[0]) ?? ''),
  run: (app, refs) => startPick(app, 'break', refs),
});

function cornerTool(id: string, label: string, order: number, op: 'join' | 'fillet' | 'chamfer', description: string): void {
  registerEditTool({
    id,
    label,
    order,
    types: ['cad'],
    multi: false,
    views: ['plan'],
    description,
    appliesTo: (app, refs) => isLine(app, refs[0]),
    run: (app, refs) => {
      // The part of the first line that is kept: where it was clicked to select it (else its middle).
      const s = findShape(app.store.data, refs[0].id);
      selectPoint = null;
      if (s) {
        const at = dimPick.at;
        const nearLine = at && nearestOnPiece({ kind: 'line', a: s.pts[0], b: s.pts[1], edge: 0 }, at).d < 12 / Math.max(app.editor.zoom, 0.05);
        selectPoint = nearLine ? { ...at! } : scale(add(s.pts[0], s.pts[1]), 0.5);
      }
      startPick(app, op, refs);
    },
  });
}

cornerTool('cad.join', 'Intersect/Join Two Lines', 252, 'join', 'Click another line: both lengthen or shorten to meet at a corner.');
cornerTool('cad.fillet', 'Fillet Lines', 253, 'fillet', 'Click another line: the corner between them is rounded with the fillet radius.');
cornerTool('cad.chamfer', 'Chamfer Lines', 254, 'chamfer', 'Click another line: the corner between them is cut back by the chamfer distance.');

registerEditTool({
  id: 'cad.filletRadius',
  label: 'Fillet Radius / Chamfer Distance…',
  order: 255,
  types: ['cad'],
  multi: false,
  views: ['plan'],
  appliesTo: (app, refs) => isLine(app, refs[0]),
  async run(app) {
    const cfg = cadDefaultsOf(app.store.data.settings);
    const st = { r: cfg.filletRadius, c: cfg.chamfer };
    const res = await app.ui.dialog({
      title: 'Fillet Radius and Chamfer Distance',
      width: '380px',
      sections: [
        {
          title: 'Corners',
          fields: [
            { kind: 'length', label: 'Fillet Radius', value: st.r, min: 0, set: (v) => (st.r = v) },
            { kind: 'length', label: 'Chamfer Distance', value: st.c, min: 0, set: (v) => (st.c = v) },
          ],
        },
      ],
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (res !== 'ok') return;
    app.store.commit((d) => {
      d.settings.cadDefaults = { ...(d.settings.cadDefaults ?? {}), filletRadius: st.r, chamfer: st.c };
    });
  },
});

registerEditTool({
  id: 'cad.trim',
  label: 'Trim Objects',
  order: 256,
  types: ['cad'],
  views: ['plan'],
  description: 'With the cutting lines selected, click the parts of other lines to trim them back to the cutting lines.',
  run: (app, refs) => startPick(app, 'trim', refs),
});

registerEditTool({
  id: 'cad.extend',
  label: 'Extend Objects',
  order: 257,
  types: ['cad'],
  views: ['plan'],
  description: 'With the boundary selected, click lines to lengthen them to the boundary.',
  run: (app, refs) => startPick(app, 'extend', refs),
});

registerEditTool({
  id: 'cad.changeLineArc',
  label: 'Change Line/Arc',
  order: 258,
  types: ['cad'],
  views: ['plan'],
  description: 'Change the selected lines to arcs, or arcs to lines.',
  appliesTo: (app, refs) => refs.every((r) => kindOf(app, r) === 'line' || kindOf(app, r) === 'arc'),
  run(app, refs) {
    app.store.commit((d) => {
      for (const r of refs) {
        const s = findShape(d, r.id);
        if (!s) continue;
        if (s.kind === 'line') {
          const [a, b] = s.pts;
          const L = dist(a, b);
          const mid = add(scale(add(a, b), 0.5), scale(perp(norm(sub(b, a))), -L * 0.2));
          s.kind = 'arc';
          s.pts = [a, r3(mid), b];
        } else if (s.kind === 'arc') {
          s.kind = 'line';
          s.pts = [s.pts[0], s.pts[2]];
        }
      }
    });
  },
});

registerEditTool({
  id: 'cad.closePolyline',
  label: 'Close/Open Polyline',
  order: 259,
  types: ['cad'],
  views: ['plan'],
  appliesTo: (app, refs) => refs.every((r) => {
    const s = findShape(app.store.data, r.id);
    return !!s && (s.kind === 'polyline' || s.kind === 'spline') && s.pts.length >= 3;
  }),
  checked: (app, refs) => refs.every((r) => !!findShape(app.store.data, r.id)?.closed),
  run(app, refs) {
    app.store.commit((d) => {
      for (const r of refs) {
        const s = findShape(d, r.id);
        if (!s) continue;
        if (s.closed) {
          delete s.closed;
          delete s.fill;
          delete s.rect;
          delete s.box;
        } else s.closed = true;
      }
    });
  },
});

registerEditTool({
  id: 'cad.simplify',
  label: 'Simplify Polyline',
  order: 260,
  types: ['cad'],
  views: ['plan'],
  appliesTo: (app, refs) => refs.every((r) => kindOf(app, r) === 'polyline'),
  run(app, refs) {
    app.store.commit((d) => {
      for (const r of refs) {
        const s = findShape(d, r.id);
        if (s?.kind !== 'polyline') continue;
        s.pts = dropCollinear(s.pts.filter((p, i, all) => i === 0 || dist(p, all[i - 1]) > 0.05), !!s.closed);
      }
    });
  },
});

registerEditTool({
  id: 'cad.convertPolyline',
  label: 'Convert Polyline…',
  order: 261,
  types: ['cad'],
  multi: false,
  views: ['plan'],
  description: 'Convert the selected CAD object to a plain polyline, a spline, a construction line, a revision cloud or straight segments.',
  async run(app, refs) {
    const s = findShape(app.store.data, refs[0].id);
    if (!s) return;
    const options: { value: string; label: string }[] = [];
    if (s.kind !== 'polyline') options.push({ value: 'polyline', label: 'Plain Polyline (straight segments)' });
    if (s.kind === 'polyline' && s.pts.length >= 3) options.push({ value: 'spline', label: 'Spline' });
    if (s.kind === 'spline') options.push({ value: 'unspline', label: 'Polyline Through the Spline Points' });
    if (s.kind === 'line') options.push({ value: s.construction ? 'line' : 'construction', label: s.construction ? 'Plain Line' : 'Construction Line' });
    if ((s.kind === 'polyline' && s.closed) || s.kind === 'circle' || s.kind === 'ellipse') options.push({ value: 'cloud', label: 'Revision Cloud' });
    if (!options.length) {
      app.ui.toast('This object has nothing to convert to.', 'info');
      return;
    }
    const st = { to: options[0].value, sides: 24 };
    const res = await app.ui.dialog({
      title: 'Convert Polyline',
      width: '400px',
      sections: [
        {
          title: 'Polyline Types',
          fields: [
            { kind: 'select', label: 'Convert To', value: st.to, options, set: (v) => (st.to = v) },
            ...(s.kind === 'circle' || s.kind === 'arc' || s.kind === 'ellipse' ? [{ kind: 'number', label: 'Number of Sides', value: st.sides, min: 3, max: 360, step: 1, set: (v: number) => (st.sides = Math.round(v)) } as const] : []),
          ],
        },
      ],
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (res !== 'ok') return;
    let newSel: EntityRef = refs[0];
    app.store.commit((d) => {
      const x = findShape(d, s.id);
      if (!x) return;
      switch (st.to) {
        case 'polyline': {
          let pts: Vec2[];
          if (x.kind === 'circle') pts = sampleArc({ c: x.pts[0], r: x.r ?? 0, a0: 0, a1: Math.PI * 2, ccw: true }, st.sides).slice(0, -1);
          else if (x.kind === 'arc') {
            const a = arcThrough(x.pts[0], x.pts[1], x.pts[2]);
            pts = a ? sampleArc(a, st.sides) : x.pts;
          } else if (x.kind === 'ellipse') pts = shapeOutline(x).filter((_, i, all) => i % Math.max(1, Math.round(all.length / st.sides)) === 0);
          else pts = shapeOutline(x);
          const closed = x.kind === 'circle' || x.kind === 'ellipse' || !!x.closed;
          if (closed && pts.length > 1 && dist(pts[0], pts[pts.length - 1]) < 1e-6) pts = pts.slice(0, -1);
          x.kind = 'polyline';
          x.pts = pts.map(r3);
          delete x.r;
          delete x.rx;
          delete x.ry;
          delete x.rot;
          delete x.oval;
          if (closed) x.closed = true;
          break;
        }
        case 'spline':
          x.kind = 'spline';
          delete x.rect;
          delete x.box;
          break;
        case 'unspline':
          x.kind = 'polyline';
          break;
        case 'construction':
          x.construction = true;
          break;
        case 'line':
          delete x.construction;
          delete x.infinite;
          break;
        case 'cloud': {
          const pts = x.kind === 'polyline' ? x.pts : shapeOutline(x).filter((_, i) => i % 4 === 0);
          d.cadShapes = (d.cadShapes ?? []).filter((q) => q.id !== x.id);
          const id = newId('an');
          (d.annotations ??= []).push({ kind: 'cloud', id, levelId: x.levelId, pts: pts.map(r3), arc: 15 });
          newSel = { type: 'revision-cloud', id };
          break;
        }
      }
    });
    app.editor.setSelection([newSel]);
  },
});

registerEditTool({
  id: 'cad.offset',
  label: 'Offset…',
  order: 262,
  types: ['cad'],
  views: ['plan'],
  description: 'Make a copy of the selected lines, polylines, arcs or circles at a distance (concentric for curves).',
  appliesTo: (app, refs) => refs.every((r) => ['line', 'polyline', 'circle', 'arc', 'ellipse'].includes(kindOf(app, r) ?? '')),
  async run(app, refs) {
    const cfg = cadDefaultsOf(app.store.data.settings);
    const st = { dist: cfg.offset, side: 'out' };
    const res = await app.ui.dialog({
      title: 'Offset',
      width: '380px',
      sections: [
        {
          title: 'Offset',
          fields: [
            { kind: 'length', label: 'Distance', value: st.dist, min: 0.1, set: (v) => (st.dist = v) },
            {
              kind: 'select',
              label: 'Side',
              value: st.side,
              options: [
                { value: 'out', label: 'Outside / Left' },
                { value: 'in', label: 'Inside / Right' },
                { value: 'both', label: 'Both Sides' },
              ],
              set: (v) => (st.side = v),
            },
          ],
        },
      ],
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (res !== 'ok') return;
    const made: EntityRef[] = [];
    app.store.commit((d) => {
      d.settings.cadDefaults = { ...(d.settings.cadDefaults ?? {}), offset: st.dist };
      const signs = st.side === 'both' ? [1, -1] : st.side === 'in' ? [-1] : [1];
      for (const r of refs) {
        const s = findShape(d, r.id);
        if (!s) continue;
        for (const sg of signs) {
          const k = sg * st.dist;
          let copy: CadShape | null = null;
          if (s.kind === 'circle') copy = { ...s, id: newId('cad'), r: Math.max(0.1, (s.r ?? 0) + k) };
          else if (s.kind === 'ellipse') copy = { ...s, id: newId('cad'), rx: Math.max(0.1, (s.rx ?? 0) + k), ry: Math.max(0.1, (s.ry ?? 0) + k) };
          else if (s.kind === 'arc') {
            const a = arcThrough(s.pts[0], s.pts[1], s.pts[2]);
            if (!a) continue;
            const rr = Math.max(0.1, a.r + k);
            const on = (p: Vec2): Vec2 => r3(add(a.c, scale(norm(sub(p, a.c)), rr)));
            copy = { ...s, id: newId('cad'), pts: s.pts.map(on) };
          } else {
            // Closed outlines grow outward for "Outside"; open ones move to their left.
            let d0 = k;
            if (s.closed) {
              let area = 0;
              for (let i = 0; i < s.pts.length; i++) {
                const p = s.pts[i];
                const q = s.pts[(i + 1) % s.pts.length];
                area += p.x * q.y - q.x * p.y;
              }
              d0 = area > 0 ? -k : k;
            }
            copy = { ...s, id: newId('cad'), pts: offsetPolyline(s.pts, d0, !!s.closed) };
          }
          if (copy) {
            (d.cadShapes ??= []).push(copy);
            made.push({ type: 'cad', id: copy.id });
          }
        }
      }
    });
    if (made.length) app.editor.setSelection(made);
    app.ui.toast(`Offset ${formatLength(st.dist)}.`, 'success');
  },
});

/** Join two lines/polylines that share an end into one polyline (Chief: Connect CAD Segments). */
registerEditTool({
  id: 'cad.joinChains',
  label: 'Join Polylines',
  order: 263,
  types: ['cad'],
  views: ['plan'],
  description: 'Join the selected lines and open polylines that meet end to end into one polyline.',
  appliesTo: (app, refs) => refs.length >= 2 && refs.every((r) => {
    const s = findShape(app.store.data, r.id);
    return !!s && (s.kind === 'line' || (s.kind === 'polyline' && !s.closed));
  }),
  run(app, refs) {
    let result: CadShape | null = null;
    app.store.commit((d) => {
      const shapes = refs.map((r) => findShape(d, r.id)).filter((s): s is CadShape => !!s);
      let chain = [...shapes[0].pts];
      const used = new Set([shapes[0].id]);
      let progress = true;
      while (progress) {
        progress = false;
        for (const s of shapes) {
          if (used.has(s.id)) continue;
          const j = joinChains(chain, s.pts);
          if (j) {
            chain = j;
            used.add(s.id);
            progress = true;
          }
        }
      }
      if (used.size < 2) return;
      const closed = chain.length > 3 && dist(chain[0], chain[chain.length - 1]) < 0.5;
      if (closed) chain = chain.slice(0, -1);
      result = { ...piece(shapes[0], 'polyline', dropCollinear(chain, closed)), ...(closed ? { closed: true } : {}) };
      replace(d, [...used], [result]);
    });
    if (result) app.editor.setSelection([{ type: 'cad', id: (result as CadShape).id }]);
    else app.ui.toast('The selected lines do not meet end to end.', 'info');
  },
});
