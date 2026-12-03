// Curved walls (Build > Wall > Curved Exterior / Interior / ... Wall).
//
// A curved wall is built of straight facets, like Chief Architect's own 3D
// model of one (Automatic Facet Angle 7.5° [M p.424]): each facet is an
// ordinary wall carrying `curve` {id, center, radius, facet}, so rooms,
// floors, ceilings, roofs, framing, foundations and wall types all work on
// it unchanged. At 7.5° the facets are within a quarter inch of the true arc
// for a 10' radius, so the plan reads as a curve. Clicking any facet selects
// the whole curved wall; its Wall Specification shows the Radius (ends stay
// put, the center moves, Chief's "Ends" option) and the Facet Angle.
//
// Drawing (Chief's Start/End/On Arc mode): press at the start, drag to the
// end, then move to bend the wall and click. A plain click selects a wall;
// while one is selected, the first press in empty space only deselects.

import type { App } from '../../core/app';
import { add, dist, norm, perp, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
import { addWallPieces, clone, newId, registerWallMergeSpec, type PlanData, type Wall } from '../../core/model';
import { registerFeature, registerMigration, registerNormalizer, type Tool, type ToolPointer } from '../../core/registry';
import { formatLength } from '../../core/units';
import { deselectOnly, newWallFields, selectWallClick, toolSizes } from './chain';
import { DRAG_PX, drawSnap, lengthDimension, minWallLength, PREVIEW, toolWallType, type NewWallSettings } from './common';
import type { WallCurve } from './data';

/** Chief's Automatic Facet Angle. */
export const DEFAULT_FACET = 7.5;

const r3 = (x: number): number => Math.round(x * 1000) / 1000;
const rp = (p: Vec2): Vec2 => ({ x: r3(p.x), y: r3(p.y) });

// ---------------------------------------------------------------------------
// Geometry (pure)

export interface Arc {
  c: Vec2;
  r: number;
  /** Start angle (plan atan2, y down) and signed sweep in radians; the arc runs a0 -> a0 + sweep. */
  a0: number;
  sweep: number;
}

/** The arc from `a` to `b` through `p`, or null when the three points are (nearly) in line. */
export function arcThrough(a: Vec2, b: Vec2, p: Vec2): Arc | null {
  // Too flat to be worth curving (p within 1/2" of the chord's line).
  if (dist(a, b) < 1e-6 || sagittaOf(a, b, p) < 0.5) return null;
  const ax = a.x;
  const ay = a.y;
  const bx = b.x;
  const by = b.y;
  const px = p.x;
  const py = p.y;
  const D = 2 * (ax * (by - py) + bx * (py - ay) + px * (ay - by));
  if (Math.abs(D) < 1e-9) return null;
  const a2 = ax * ax + ay * ay;
  const b2 = bx * bx + by * by;
  const p2 = px * px + py * py;
  const c = { x: (a2 * (by - py) + b2 * (py - ay) + p2 * (ay - by)) / D, y: (a2 * (px - bx) + b2 * (ax - px) + p2 * (bx - ax)) / D };
  const r = dist(c, a);
  if (!Number.isFinite(r) || r > 1e5) return null;
  const ang = (q: Vec2): number => Math.atan2(q.y - c.y, q.x - c.x);
  const a0 = ang(a);
  const TAU = Math.PI * 2;
  const norm2 = (x: number): number => ((x % TAU) + TAU) % TAU;
  const toB = norm2(ang(b) - a0);
  const toP = norm2(ang(p) - a0);
  // Going "up" in angle from a reaches p before b: that is the arc; otherwise go the other way.
  const sweep = toP < toB ? toB : toB - TAU;
  return { c, r, a0, sweep };
}

function cross(a: Vec2, b: Vec2, p: Vec2): number {
  return (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
}

/** Distance of p from the line a-b. */
function sagittaOf(a: Vec2, b: Vec2, p: Vec2): number {
  const L = dist(a, b);
  return L < 1e-9 ? dist(a, p) : Math.abs(cross(a, b, p)) / L;
}

/** Points of the facets of an arc (first = start, last = end), `facet` degrees apart at most. */
export function arcPoints(arc: Arc, facet = DEFAULT_FACET, start?: Vec2, end?: Vec2): Vec2[] {
  const step = (Math.max(0.5, facet) * Math.PI) / 180;
  const n = Math.max(1, Math.ceil(Math.abs(arc.sweep) / step - 1e-9));
  const pts: Vec2[] = [];
  for (let i = 0; i <= n; i++) {
    const t = arc.a0 + (arc.sweep * i) / n;
    pts.push(rp({ x: arc.c.x + arc.r * Math.cos(t), y: arc.c.y + arc.r * Math.sin(t) }));
  }
  if (start) pts[0] = { ...start };
  if (end) pts[pts.length - 1] = { ...end };
  return pts;
}

/** An arc with the same ends and bulge side but radius `r` (at least half the chord). */
export function arcWithRadius(a: Vec2, b: Vec2, old: Arc, r: number): Arc {
  const chord = dist(a, b);
  const R = Math.max(r, chord / 2 + 1e-6);
  const m = scale(add(a, b), 0.5);
  const n = perp(norm(sub(b, a)));
  const h = Math.sqrt(Math.max(0, R * R - (chord / 2) ** 2));
  // The new center stays on the old center's side of the chord. A minor arc
  // bulges away from its center, a major one (over 180°) past it.
  const side = Math.sign((old.c.x - m.x) * n.x + (old.c.y - m.y) * n.y) || (old.sweep > 0 ? 1 : -1);
  const major = Math.abs(old.sweep) > Math.PI;
  const c = add(m, scale(n, side * h));
  const through = add(c, scale(n, (major ? side : -side) * R));
  return arcThrough(a, b, through) ?? { ...old, r: R, c };
}

// ---------------------------------------------------------------------------
// Curves in the plan

export interface CurveChain {
  id: string;
  /** Facets in order from the curved wall's start to its end. */
  walls: Wall[];
  start: Vec2;
  end: Vec2;
  arc: Arc;
  facet: number;
}

/** The facets of a curved wall in order, with its arc. */
export function curveChain(d: PlanData, id: string): CurveChain | null {
  const facets = d.walls.filter((w) => w.curve?.id === id);
  if (!facets.length) return null;
  const count = (p: Vec2): number => facets.reduce((n, w) => n + (samePoint(w.a, p) ? 1 : 0) + (samePoint(w.b, p) ? 1 : 0), 0);
  let startPt: Vec2 | null = null;
  for (const w of facets) {
    if (count(w.a) === 1) {
      startPt = w.a;
      break;
    }
    if (count(w.b) === 1) {
      startPt = w.b;
      break;
    }
  }
  startPt ??= facets[0].a;
  const ordered: Wall[] = [];
  const used = new Set<string>();
  let p = startPt;
  for (let guard = 0; guard < facets.length; guard++) {
    const next = facets.find((w) => !used.has(w.id) && (samePoint(w.a, p) || samePoint(w.b, p)));
    if (!next) break;
    used.add(next.id);
    ordered.push(next);
    p = samePoint(next.a, p) ? next.b : next.a;
  }
  // Facets that are not in one chain (split apart by hand): order what connects.
  for (const w of facets) if (!used.has(w.id)) ordered.push(w);
  const first = facets[0].curve!;
  const c = { x: first.cx, y: first.cy };
  const mid = ordered[Math.floor(ordered.length / 2)];
  const through = (() => {
    const m = scale(add(mid.a, mid.b), 0.5);
    const dir = norm(sub(m, c));
    return dir.x === 0 && dir.y === 0 ? m : add(c, scale(dir, first.r));
  })();
  const found = arcThrough(startPt, p, through);
  // The stored center and radius are exact; the facets' rounded corners are not.
  const arc = found ? { ...found, c, r: first.r } : { c, r: first.r, a0: 0, sweep: 0 };
  return { id, walls: ordered, start: { ...startPt }, end: { ...p }, arc, facet: first.facet ?? DEFAULT_FACET };
}

export interface CurveInfo {
  id: string;
  r: number;
  facet: number;
  arcLength: number;
  sweepDeg: number;
  center: Vec2;
}

export function curveInfo(d: PlanData, id: string): CurveInfo | null {
  const ch = curveChain(d, id);
  if (!ch) return null;
  return {
    id,
    r: r3(ch.arc.r),
    facet: ch.facet,
    arcLength: Math.abs(ch.arc.sweep) * ch.arc.r,
    sweepDeg: (Math.abs(ch.arc.sweep) * 180) / Math.PI,
    center: ch.arc.c,
  };
}

/**
 * Change a curved wall's radius and/or facet angle inside a commit. Its ends
 * stay put (the center moves, Chief's "Ends"); its facets are rebuilt,
 * reusing the existing walls (and their doors and windows) where it can.
 */
export function setCurve(d: PlanData, id: string, change: { r?: number; facet?: number }): void {
  const ch = curveChain(d, id);
  if (!ch || !ch.walls.length || Math.abs(ch.arc.sweep) < 1e-6) return;
  if (change.r !== undefined && samePoint(ch.start, ch.end)) return;
  const facet = Math.min(45, Math.max(1, change.facet ?? ch.facet));
  const arc = change.r !== undefined && Math.abs(change.r - ch.arc.r) > 1e-3 ? arcWithRadius(ch.start, ch.end, ch.arc, change.r) : ch.arc;
  if (Math.abs(facet - ch.facet) < 1e-6 && arc === ch.arc) return;
  const pts = arcPoints(arc, facet, ch.start, ch.end);
  if (pts.length < 2) return;
  const curve: WallCurve = { id, cx: r3(arc.c.x), cy: r3(arc.c.y), r: r3(arc.r), ...(Math.abs(facet - DEFAULT_FACET) > 1e-6 ? { facet } : {}) };
  const template = clone(ch.walls[0]);
  const keep = ch.walls.slice(0, pts.length - 1);
  const drop = new Set(ch.walls.slice(pts.length - 1).map((w) => w.id));
  for (let i = 0; i + 1 < pts.length; i++) {
    let w = keep[i];
    if (!w) {
      w = { ...clone(template), id: newId('w') };
      d.walls.push(w);
    }
    w.a = { ...pts[i] };
    w.b = { ...pts[i + 1] };
    w.curve = { ...curve };
  }
  if (drop.size) {
    d.walls = d.walls.filter((w) => !drop.has(w.id));
    d.openings = d.openings.filter((o) => !drop.has(o.wallId));
    for (const k of Object.keys(d.materials)) {
      const colon = k.indexOf(':');
      if (colon > 0 && drop.has(k.slice(0, colon))) delete d.materials[k];
    }
  }
}

/** Facets of a curved wall that no longer lie on its circle (edited one by one) become straight walls. */
export function normalizeCurves(d: PlanData): void {
  for (const w of d.walls) {
    const c = w.curve;
    if (!c) continue;
    const ok =
      c &&
      typeof c === 'object' &&
      typeof c.id === 'string' &&
      [c.cx, c.cy, c.r].every((x) => Number.isFinite(x)) &&
      c.r > 0 &&
      Math.abs(dist(w.a, { x: c.cx, y: c.cy }) - c.r) < 0.75 &&
      Math.abs(dist(w.b, { x: c.cx, y: c.cy }) - c.r) < 0.75;
    if (!ok) delete w.curve;
    else if (c.facet !== undefined && !(Number.isFinite(c.facet) && c.facet > 0)) delete c.facet;
  }
}

registerMigration(normalizeCurves);
registerNormalizer(normalizeCurves);

// The facets of a curved wall are its pieces, never merged (Auto Merge Collinear Walls) into each other or a straight wall.
registerWallMergeSpec((w) => (w.curve ? false : undefined));

/** Every facet of the curved walls in `ids` (for selecting a curved wall as one). */
export function wholeCurves(d: PlanData, ids: string[]): string[] {
  const curves = new Set<string>();
  for (const id of ids) {
    const w = d.walls.find((x) => x.id === id);
    if (w?.curve) curves.add(w.curve.id);
  }
  if (!curves.size) return ids;
  const out = new Set(ids);
  for (const w of d.walls) if (w.curve && curves.has(w.curve.id)) out.add(w.id);
  return [...out];
}

// ---------------------------------------------------------------------------
// Selecting a curved wall selects all its facets; its overlay shows the radius.

registerFeature({
  id: 'walls-curved',
  init(app) {
    app.editor?.onSelectionChange?.(() => {
      const sel = app.editor.selection;
      const wallIds = sel.filter((r) => r.type === 'wall').map((r) => r.id);
      if (!wallIds.length) return;
      const all = wholeCurves(app.store.data, wallIds);
      if (all.length === wallIds.length) return;
      const have = new Set(wallIds);
      app.editor.setSelection([...sel, ...all.filter((id) => !have.has(id)).map((id) => ({ type: 'wall', id }))]);
    });
  },
});

/** The center, a radius line and "R … Arc …" for a curved wall (its overlay while selected or drawn). */
export function drawCurveReadout(app: App, d: Parameters<typeof lengthDimension>[1], ch: CurveChain, t: number): void {
  const px = 1 / Math.max(app.editor.zoom, 0.02);
  const c = ch.arc.c;
  const midAng = ch.arc.a0 + ch.arc.sweep / 2;
  const onArc = { x: c.x + ch.arc.r * Math.cos(midAng), y: c.y + ch.arc.r * Math.sin(midAng) };
  d.line({ x: c.x - 6 * px, y: c.y }, { x: c.x + 6 * px, y: c.y }, { color: PREVIEW });
  d.line({ x: c.x, y: c.y - 6 * px }, { x: c.x, y: c.y + 6 * px }, { color: PREVIEW });
  d.line(c, onArc, { color: PREVIEW, dash: [4, 3] });
  const label = `R ${formatLength(ch.arc.r)}   Arc ${formatLength(Math.abs(ch.arc.sweep) * ch.arc.r)}`;
  const at = add(onArc, scale(norm(sub(onArc, c)), t / 2 + 22 * px));
  d.text(at, label, { px: 12, bold: true, color: PREVIEW, bg: 'rgba(255,255,255,0.92)' });
}

// ---------------------------------------------------------------------------
// Tools

export interface CurvedToolOptions {
  id: string;
  label: string;
  order: number;
  /** Wall kind drawn (null: a plain wall). */
  kind: string | null;
  settings: NewWallSettings;
  menu: string;
  icon: string;
  noun: string;
  description?: string;
  extra?: (app: App) => Partial<Wall>;
  /** Defaults from the plan (see ChainToolOptions.defaults). */
  defaults?: (app: App) => { thickness?: number; height?: number };
}

/** Points of the preview band of an arc wall (outer arc then inner arc back). */
function bandPolygon(pts: Vec2[], arc: Arc, t: number): Vec2[] {
  const out: Vec2[] = [];
  const inner: Vec2[] = [];
  for (const p of pts) {
    const u = norm(sub(p, arc.c));
    out.push(add(p, scale(u, t / 2)));
    inner.push(sub(p, scale(u, t / 2)));
  }
  return [...out, ...inner.reverse()];
}

/** A Curved Wall tool: start, end, then a point the arc passes through. */
export function curvedTool(opts: CurvedToolOptions): Tool {
  const st = {
    start: null as Vec2 | null,
    end: null as Vec2 | null,
    mouse: null as Vec2 | null,
    press: null as Vec2 | null,
    /** The floor the wall is drawn on. */
    levelId: '',
  };
  const kindOf = (): string => opts.kind ?? opts.settings.kind;
  const reset = (): void => {
    st.start = null;
    st.end = null;
    st.mouse = null;
    st.press = null;
  };
  /** Drawing ends on another floor: no wall is built from ends picked on the floor left behind. */
  const checkLevel = (app: App): void => {
    if (st.start && st.levelId !== app.levelId) reset();
  };
  const sizes = (app: App): { thickness: number; height: number } => toolSizes(app, kindOf(), opts.settings, opts.defaults);
  const arcNow = (): Arc | null => (st.start && st.end && st.mouse ? arcThrough(st.start, st.end, st.mouse) : null);
  const commit = (app: App): void => {
    const a = st.start;
    const b = st.end;
    const arc = arcNow();
    reset();
    if (!a || !b) return;
    const kind = kindOf();
    const { thickness: t, height: h } = sizes(app);
    if (dist(a, b) < minWallLength(app, t)) return;
    const base: Partial<Wall> = { ...(kind === 'wall' ? {} : { kind }), ...toolWallType(opts.settings, kind), ...(opts.extra?.(app) ?? {}) };
    app.store.commit((d) => {
      if (!arc) {
        // Not bent: a straight wall.
        addWallPieces(d, app.levelId, a, b, t, h, base);
        return;
      }
      const curve: WallCurve = { id: newId('c'), cx: r3(arc.c.x), cy: r3(arc.c.y), r: r3(arc.r) };
      const pts = arcPoints(arc, DEFAULT_FACET, a, b);
      for (let i = 0; i + 1 < pts.length; i++) addWallPieces(d, app.levelId, pts[i], pts[i + 1], t, h, { ...base, curve: { ...curve } });
    });
  };
  const snapOf = (e: ToolPointer): Vec2 => e.snap({ from: st.start && !st.end ? st.start : null, ...drawSnap(e) }).point;
  return {
    id: opts.id,
    label: opts.label,
    group: 'walls',
    menu: opts.menu,
    order: opts.order,
    icon: opts.icon,
    description: opts.description,
    hint: () =>
      !st.start
        ? `Press at the start of ${opts.noun} and drag to its end. Click a wall to select it.`
        : !st.end
          ? 'Release at the end of the curved wall. Esc cancels.'
          : 'Move to bend the wall and click to place it (a point the arc passes through). Esc cancels.',
    deactivate: () => reset(),
    // Two mouse buttons, or a floor change (after the floor has changed): the wall being drawn is dropped.
    cancel: () => reset(),
    pointerDown(app, e) {
      checkLevel(app);
      if (e.button === 2) {
        reset();
        return;
      }
      if (e.button !== 0) return;
      if (!st.start && deselectOnly(app, e)) return;
      const p = snapOf(e);
      if (!st.start) {
        st.start = p;
        st.mouse = p;
        st.press = e.screen;
        st.levelId = app.levelId;
        return;
      }
      if (!st.end) return;
      st.mouse = e.p;
      commit(app);
    },
    pointerMove(app, e) {
      checkLevel(app);
      st.mouse = st.end ? e.p : snapOf(e);
    },
    // Chief's Start/End/On Arc: drag from the start to the end, release, then click to bend.
    pointerUp(app, e) {
      checkLevel(app);
      const press = st.press;
      st.press = null;
      if (!press || !st.start || st.end || e.button !== 0) return;
      if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= DRAG_PX) {
        // A plain click draws nothing: it selects a wall (like the straight wall tools).
        reset();
        selectWallClick(app, e);
        return;
      }
      const p = snapOf(e);
      if (dist(p, st.start) < minWallLength(app, sizes(app).thickness)) {
        reset();
        return;
      }
      st.end = p;
      st.mouse = p;
    },
    keyDown(_app, e) {
      if (e.key === 'Escape' && st.start) {
        reset();
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const a = st.start;
      if (!a || !st.mouse) return;
      const t = sizes(app).thickness;
      if (!st.end) {
        if (dist(a, st.mouse) < 0.5) return;
        d.line(a, st.mouse, { color: PREVIEW, width: 1, dash: [6, 4] });
        lengthDimension(app, d, a, st.mouse, t);
        return;
      }
      const arc = arcNow();
      if (!arc) {
        const n = perp(norm(sub(st.end, a)));
        d.polygon([add(a, scale(n, t / 2)), add(st.end, scale(n, t / 2)), sub(st.end, scale(n, t / 2)), sub(a, scale(n, t / 2))], {
          fill: 'rgba(47,125,225,0.35)',
          stroke: { color: PREVIEW, width: 1 },
        });
        lengthDimension(app, d, a, st.end, t);
        return;
      }
      const pts = arcPoints(arc, 2, a, st.end);
      d.polygon(bandPolygon(pts, arc, t), { fill: 'rgba(47,125,225,0.35)', stroke: { color: PREVIEW, width: 1 } });
      drawCurveReadout(app, d, { id: '', walls: [], start: a, end: st.end, arc, facet: DEFAULT_FACET }, t);
    },
    idleProps: (app) =>
      newWallFields(
        app,
        opts.kind,
        opts.settings,
        `New ${opts.label.toLowerCase()}s`,
        [{ kind: 'info', label: 'Facet angle', value: `${DEFAULT_FACET}° (change it in the wall's specification)` }],
        opts.defaults,
      ),
  };
}
