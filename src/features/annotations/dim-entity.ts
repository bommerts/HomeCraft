// The 'dimension' entity (Chief's dimension lines): select, move the line
// (drag it), edit handles (extension ends: move or drag off to delete; the
// Add Extension diamond; Add Segments past each end; Move and Rotate
// Dimension Label; extension lengths in Edit Extensions mode), rotate,
// reflect, copy/paste, delete, Open Object = the Dimension Line
// Specification dialog (DIMENSION, EXTENSIONS/MARKERS, SEGMENTS, PRIMARY /
// SECONDARY FORMAT, ARROW, LINE STYLE, TEXT STYLE, LAYER), the Edit Toolbar
// (Edit Extensions, Add Additional Text, Mark as Centerline), and typing a
// new length into a dimension that measures one wall.

import { getApp, type App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, cross, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData, type Wall } from '../../core/model';
import { entityTypes, registerEntityType, registerOverlay, registerProps, type DragSession, type Field, type Handle, type PropSection } from '../../core/registry';
import { registerEditTool } from '../../core/edit-tools';
import { SELECT_COLOR } from '../../core/render2d';
import { formatAngle, parseLength } from '../../core/units';
import { reflectPoint, rotateAbout } from '../cad-tools/geom';
import { moveWallEnd } from '../walls/anchors';
import { straightLine, walkRun, wallU, type AnchorWorld } from './anchors';
import { anchorWorld, dimFormat2Of, dimFormatOf, dimLayer, dimPoints, dimStyleOf, findDim, hintField, resolvedPoints } from './data';
import { extAt, fixAxis, insertDimPoint, linearCount, removeDimPoint, tidyExts } from './dimedit';
import { formatDim, formatDimNumber, measureAxis } from './dimgeom';
import { arrowSelect, formatFields } from './dimfields';
import { locateAlong } from './locate';
import { locateInput, locateSettings } from './dimlocate';
import { currentLayout, dimDrawStyle } from './draw';
import { openValueEditor } from './inline';
import { layerField } from './anno-entity';
import { annoSnap } from './snapping';
import { ARROW_OPTIONS } from './arrows';
import { DEFAULT_FORMAT, type ArrowStyle, type DimAnchor, type DimFormat, type DimSegment, type Dimension, type DimTool } from './types';

export { ARROW_OPTIONS };

function setPoint(dim: Dimension, i: number, p: Vec2): void {
  const n = 2 + (dim.mid?.length ?? 0);
  const q = { x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 };
  if (i === 0) dim.a = q;
  else if (i === n - 1) dim.b = q;
  else if (i < n - 1 && dim.mid) dim.mid[i - 1] = q;
  else if (i === n) dim.c = q;
}

function setAnchor(dim: Dimension, i: number, an: DimAnchor | undefined): void {
  const count = dimPoints(dim).length;
  const list = dim.anchors ? [...dim.anchors] : [];
  while (list.length < count) list.push(null);
  list[i] = an ?? null;
  if (list.some(Boolean)) dim.anchors = list;
  else delete dim.anchors;
}

/** An edited auto dimension becomes a manual one so re-running Auto Dimensions keeps it. */
function markEdited(dim: Dimension): void {
  if (dim.auto) {
    delete dim.auto;
    delete dim.autoRoom;
  }
}

const TOOL_TITLES: Record<DimTool, string> = {
  manual: 'Manual Dimension',
  p2p: 'Point to Point Dimension',
  end: 'End-to-End Dimension',
  interior: 'Interior Dimension',
  baseline: 'Baseline Dimension',
  running: 'Running Dimension',
  centerline: 'Centerline Dimension',
  angular: 'Angular Dimension',
  'auto-exterior': 'Auto Exterior Dimension',
  'auto-room': 'Auto Room Dimension',
};

export function dimTitle(dim: Dimension | undefined): string {
  if (!dim) return 'Dimension';
  if (dim.kind === 'angular') return 'Angular Dimension';
  if (dim.auto) return dim.autoKind === 'room' || dim.autoKind === 'interior' ? 'Auto Room Dimension' : 'Auto Exterior Dimension';
  if (dim.running) return 'Running Dimension';
  return dim.tool ? TOOL_TITLES[dim.tool] : 'Dimension';
}

// ---------------------------------------------------------------------------
// Typing a wall's length into its dimension

export interface WallResize {
  levelId: string;
  /** The centerline joint that moves, and the unit direction it moves to lengthen. */
  joint: Vec2;
  t: Vec2;
  /** Current measured value along the dimension axis. */
  value: number;
  /** Factor from a change of the measured value to a move of the joint. */
  k: number;
  /**
   * The wall line(s) meeting the moving end: they move parallel (stretching
   * the walls connected to them), like Chief Architect. Empty for a free end,
   * where just the joint moves.
   */
  moveWalls: string[];
}

/**
 * If a two-point dimension measures exactly one wall (both of its points
 * are the two ends of the same straight wall run), how to resize that wall
 * by typing a new value. Chief keeps a wall whole where another tees into
 * it, so a T on the measured face ends the run there as the split pieces
 * would: a point at a T is located through the end of the wall teeing in,
 * and that wall (or, at the other end of the dimension, the run of the
 * wall it tees into) moves.
 */
export function wallResizeFor(world: AnchorWorld, dim: Dimension, pts: Vec2[]): WallResize | null {
  if (dim.kind === 'angular' || dim.mid?.length || !dim.anchors) return null;
  const A = dim.anchors[0];
  const B = dim.anchors[dim.anchors.length - 1];
  if (A?.k !== 'wend' || B?.k !== 'wend') return null;
  const { ix } = world;
  const wa = ix.walls.get(A.w);
  const wb = ix.walls.get(B.w);
  if (!wa || !wb) return null;
  const ra = walkRun(ix, wa, A.end, A.side);
  const rb = walkRun(ix, wb, B.end, B.side);
  if (dist(ra.joint, rb.joint) < 1) return null;
  const t = scale(sub(rb.joint, ra.joint), 1 / dist(ra.joint, rb.joint));
  const runOf = (w: Wall, side: -1 | 0 | 1): Set<string> => new Set([...walkRun(ix, w, 'a', side).walls, ...walkRun(ix, w, 'b', side).walls].map((x) => x.id));
  /** Walls along t whose middle a run end lies on (a T). */
  const hostsAlong = (p: Vec2): string[] => ix.hostsAt(p).flatMap((h) => (Math.abs(dot(wallU(h), t)) > 0.9999 ? [h.id] : []));
  // Same straight run: the whole run of A's wall on A's face must contain B's wall (or the wall B's tees
  // into), or the other way round, or both must tee into one wall.
  const runA = runOf(wa, A.side);
  const runB = runOf(wb, B.side);
  let line: Set<string> | null = null;
  if (runA.has(wb.id) || hostsAlong(rb.joint).some((id) => runA.has(id))) line = runA;
  else if (hostsAlong(ra.joint).some((id) => runB.has(id))) line = runB;
  else {
    const host = hostsAlong(ra.joint).find((id) => hostsAlong(rb.joint).includes(id));
    if (host) line = new Set(straightLine(ix, ix.walls.get(host)!).map((w) => w.id));
  }
  if (!line) return null;
  // A wall teeing into the measured face (any, for the centerline) between the two points divides the run.
  const side = Math.sign(cross(t, sub(ra.point, ra.joint)));
  const L = dist(ra.joint, rb.joint);
  for (const id of line) {
    for (const J of ix.tees.get(id) ?? []) {
      const s = dot(sub(J, ra.joint), t);
      if (s < 0.5 || s > L - 0.5 || Math.abs(cross(t, sub(J, ra.joint))) > 0.5) continue;
      for (const e of ix.at(J)) {
        if (!line.has(e.wall.id) && (!side || Math.sign(cross(t, sub(e.wall[e.end === 'a' ? 'b' : 'a'], J))) === side)) return null;
      }
    }
  }
  const u = measureAxis(dim.kind, pts[0], pts[pts.length - 1], dim.dir);
  const c = Math.abs(dot(t, u));
  if (c < 0.99) return null;
  const value = Math.abs(dot(sub(pts[pts.length - 1], pts[0]), u));
  const moveWalls = new Set<string>();
  // The walls meeting the moving end: ending there, or running through it (it is a T on them).
  const away = [
    ...ix.at(rb.joint).map((e) => ({ wall: e.wall, dir: e.end === 'a' ? wallU(e.wall) : scale(wallU(e.wall), -1) })),
    ...ix.hostsAt(rb.joint).map((h) => ({ wall: h, dir: wallU(h) })),
  ];
  for (const e of away) {
    if (line.has(e.wall.id) || Math.abs(dot(e.dir, t)) > 0.9999) continue;
    for (const w of straightLine(ix, e.wall)) moveWalls.add(w.id);
  }
  for (const w of line) moveWalls.delete(w);
  return { levelId: dim.levelId, joint: rb.joint, t, value, k: 1 / c, moveWalls: [...moveWalls] };
}

/** Resize the wall a dimension measures so the dimension reads `target`. */
export function applyWallResize(app: App, r: WallResize, target: number): boolean {
  if (!(target > 1)) return false;
  const delta = (target - r.value) * r.k;
  if (Math.abs(delta) < 1e-6) return true;
  const move = scale(r.t, delta);
  const wallType = entityTypes.get('wall');
  if (r.moveWalls.length && wallType?.translate) {
    const moving = r.moveWalls.map((id) => ({ type: 'wall', id }));
    const dd = { x: Math.round(move.x * 1000) / 1000, y: Math.round(move.y * 1000) / 1000 };
    app.store.commit((d) => {
      for (const m of moving) wallType.translate!(d, m.id, dd, moving);
    });
    return true;
  }
  const to = add(r.joint, move);
  // As a typed Wall length does: doors and windows stay where they are, and walls joined end to end there merge.
  app.store.commit((d) => moveWallEnd(d, r.levelId, r.joint, { x: Math.round(to.x * 1000) / 1000, y: Math.round(to.y * 1000) / 1000 }));
  return true;
}

export function dimWallResize(app: App, id: string): WallResize | null {
  const dim = findDim(app.store.data, id);
  if (!dim) return null;
  const world = anchorWorld(app, dim.levelId);
  return wallResizeFor(world, dim, resolvedPoints(dim, world));
}

/** Open the inline box to type a wall length at the dimension's label. */
export function editWallLength(app: App, id: string, at?: Vec2): boolean {
  const r = dimWallResize(app, id);
  const dim = findDim(app.store.data, id);
  if (!r || !dim) return false;
  const L = currentLayout(app, dim);
  const pos = at ?? L.texts[0]?.center ?? dim.a;
  openValueEditor(app, {
    at: pos,
    value: formatDim(r.value),
    title: 'New wall length (Enter applies, Esc cancels)',
    commit: (text) => {
      const v = parseLength(text);
      return v !== null && applyWallResize(app, r, v);
    },
  });
  return true;
}

// ---------------------------------------------------------------------------
// Selection state: where the dimension was clicked (its selected extension and
// segment), Edit Extensions mode.

export const dimPick = { at: null as Vec2 | null, editExt: null as string | null };

/** Index (into the points) of the extension nearest the click that selected the dimension. */
export function selectedExtension(app: App, dim: Dimension): number {
  const L = currentLayout(app, dim);
  const at = dimPick.at;
  if (!at || !L.order.length) return L.order[0] ?? 0;
  let best = L.order[0];
  let bestD = Infinity;
  for (const i of L.order) {
    const f = L.feet[L.order.indexOf(i)];
    const d = Math.abs(dot(sub(at, f), L.u));
    if (d < bestD) {
      bestD = d;
      best = i;
    }
  }
  return best;
}

/** The segment (index of its first point) under the click that selected the dimension. */
export function selectedSegment(app: App, dim: Dimension): number {
  const L = currentLayout(app, dim);
  const at = dimPick.at;
  const texts = L.texts.filter((t) => !t.secondary);
  if (!texts.length) return L.order[0] ?? 0;
  let best = texts[0];
  let bestD = Infinity;
  for (const t of texts) {
    const m = scale(add(t.seg[0], t.seg[1]), 0.5);
    const d = at ? dist(at, t.center) * 0.5 + Math.abs(dot(sub(at, m), L.u)) : 0;
    if (d < bestD) {
      bestD = d;
      best = t;
    }
  }
  return dim.running ? L.order[best.ends[1]] : L.order[best.ends[0]];
}

registerOverlay({
  id: 'dimension-pick',
  order: 0,
  draw() {},
  click(app, e) {
    // Remember where a press in the Select tool happened (Chief: the selected extension / segment).
    dimPick.at = { ...e.p };
    if (dimPick.editExt && !(app.selection.length === 1 && app.selection[0].id === dimPick.editExt)) dimPick.editExt = null;
    return false;
  },
});

// ---------------------------------------------------------------------------
// Handles

function snapBackPx(app: App): number {
  return 8 / Math.max(app.editor.zoom, 0.05);
}

/** Add Segments: extend the dimension line from one end, locating what it passes. */
function addSegmentsDrag(app: App, id: string, end: 'lo' | 'hi'): DragSession {
  const dim0 = findDim(app.store.data, id);
  const orig = dim0 ? clone(dim0) : null;
  return {
    move(q) {
      const x = findDim(app.store.data, id);
      if (!x || !orig) return;
      Object.assign(x, clone(orig));
      if (!orig.mid) delete x.mid;
      if (!orig.anchors) delete x.anchors;
      if (!orig.exts) delete x.exts;
      const L = currentLayout(app, x);
      if (L.feet.length < 2) return;
      const lo = L.feet[0];
      const hi = L.feet[L.feet.length - 1];
      const from = end === 'lo' ? lo : hi;
      const along = dot(sub(q, from), L.u);
      if ((end === 'lo' && along > -1) || (end === 'hi' && along < 1)) return;
      const to = add(from, scale(L.u, along));
      const style = dimStyleOf(app.store.data.settings);
      // Locate from just past the current end to the new end.
      const start = add(from, scale(L.u, end === 'lo' ? -0.5 : 0.5));
      const found = locateAlong(locateInput(app, x.levelId), start, to, locateSettings(style, x.tool ?? 'manual'), style.reach);
      for (const f of found) insertDimPoint(x, f.p, f.anchor, f.center && x.tool === 'centerline' ? { center: true } : null);
      markEdited(x);
    },
  };
}

function handlesOf(app: App, id: string): Handle[] {
  const dim = findDim(app.store.data, id);
  if (!dim) return [];
  const world = anchorWorld(app, dim.levelId);
  const pts = resolvedPoints(dim, world);
  const L = currentLayout(app, dim);
  const size = dimDrawStyle(app, dim).textSize;
  const hs: Handle[] = [];
  // Edit Extensions mode: two handles on each extension line set its gap and its length past the line.
  if (dimPick.editExt === id && dim.kind !== 'angular') {
    L.exts.forEach(([s, e], k) => {
      const i = L.extIdx[k];
      const p = pts[i];
      const foot = L.feet[L.order.indexOf(i)];
      for (const which of ['gap', 'over'] as const) {
        hs.push({
          p: which === 'gap' ? s : e,
          kind: 'edge',
          cursor: 'ns-resize',
          drag: (a: App): DragSession => ({
            move(q) {
              const x = findDim(a.store.data, id);
              if (!x || !foot) return;
              const dir = norm(sub(foot, p));
              if (which === 'gap') extAt(x, i).gap = Math.max(0, Math.round(dot(sub(q, p), dir) * 100) / 100);
              else extAt(x, i).over = Math.max(0, Math.round(dot(sub(q, foot), dir) * 100) / 100);
              markEdited(x);
            },
          }),
        });
      }
    });
    return hs;
  }
  // Extension Line End handles (located points): move to another mark, or drag off to delete.
  pts.forEach((p, i) => {
    hs.push({
      p,
      kind: 'corner',
      cursor: 'crosshair',
      drag: (a: App): DragSession => {
        let last: { point: Vec2; anchor?: DimAnchor } | null = null;
        return {
          move(q, e) {
            const x = findDim(a.store.data, id);
            if (!x) return;
            const s = annoSnap(a, q, { free: e.shift });
            if (x.kind !== 'angular' && (i === 0 || i === linearCount(x) - 1)) fixAxis(x);
            setPoint(x, i, s.point);
            setAnchor(x, i, s.anchor);
            markEdited(x);
            last = s;
          },
          end() {
            const x = findDim(a.store.data, id);
            if (!x || !last || x.kind === 'angular' || last.anchor || linearCount(x) <= 2) return;
            // Dragged off, away from anything it could locate: the extension is removed (Chief).
            const u = measureAxis(x.kind, x.a, x.b, x.dir);
            const mv = sub(last.point, p);
            if (Math.abs(dot(mv, perp(u))) > 6 && Math.abs(dot(mv, u)) < Math.abs(dot(mv, perp(u))) * 0.5) removeDimPoint(x, i);
          },
        };
      },
    });
  });
  if (dim.kind === 'angular' || L.feet.length < 2) return hs;
  // Move and Rotate Dimension Label, per segment.
  for (const t of L.texts) {
    if (t.secondary) continue;
    const segStart = dim.running ? L.order[t.ends[1]] : L.order[t.ends[0]];
    hs.push({
      p: t.center,
      kind: 'move',
      cursor: 'move',
      drag: (a: App, start: Vec2): DragSession => {
        const x0 = findDim(a.store.data, id);
        const seg0 = x0 ? { ...(x0.exts?.[segStart]?.seg ?? {}) } : {};
        const c0 = t.center;
        return {
          move(q) {
            const x = findDim(a.store.data, id);
            if (!x) return;
            const target = add(c0, sub(q, start));
            const seg: DimSegment = { ...seg0 };
            if (dist(target, t.home) < snapBackPx(a)) {
              delete seg.dx;
              delete seg.dy;
            } else {
              seg.dx = Math.round((target.x - t.home.x) * 100) / 100;
              seg.dy = Math.round((target.y - t.home.y) * 100) / 100;
            }
            extAt(x, segStart).seg = seg;
            tidyExts(x);
            markEdited(x);
          },
        };
      },
    });
    const up = { x: Math.sin(t.angle), y: -Math.cos(t.angle) };
    const rp = add(t.center, scale(up, size * 1.1));
    hs.push({
      p: rp,
      kind: 'rotate',
      cursor: 'grab',
      drag: (a: App): DragSession => ({
        move(q, e) {
          const x = findDim(a.store.data, id);
          if (!x) return;
          let ang = Math.atan2(q.y - t.center.y, q.x - t.center.x) + Math.PI / 2;
          const step = e.shift ? Math.PI / 180 : Math.PI / 12;
          ang = Math.round(ang / step) * step;
          ang = Math.atan2(Math.sin(ang), Math.cos(ang));
          const seg = { ...(x.exts?.[segStart]?.seg ?? {}) };
          if (Math.abs(Math.atan2(Math.sin(ang - L.angle), Math.cos(ang - L.angle))) < 1e-6) delete seg.angle;
          else seg.angle = Math.round(ang * 1e6) / 1e6;
          extAt(x, segStart).seg = seg;
          tidyExts(x);
          markEdited(x);
        },
      }),
    });
  }
  // Add Segments: just past each end of the dimension line.
  const lo = L.feet[0];
  const hi = L.feet[L.feet.length - 1];
  hs.push({ p: add(lo, scale(L.u, -size * 1.6)), kind: 'edge', cursor: 'ew-resize', drag: (a) => addSegmentsDrag(a, id, 'lo') });
  hs.push({ p: add(hi, scale(L.u, size * 1.6)), kind: 'edge', cursor: 'ew-resize', drag: (a) => addSegmentsDrag(a, id, 'hi') });
  // Add Extension Line: the diamond beside the middle of the line; drag it to what it should locate.
  const midLine = scale(add(lo, hi), 0.5);
  const addExt: Handle & { secondary?: boolean } = {
    p: add(add(midLine, scale(L.u, size * 2.2)), scale(L.up, -size * 0.2)),
    kind: 'edge',
    cursor: 'crosshair',
    secondary: true,
    drag: (a: App): DragSession => {
      const x0 = findDim(a.store.data, id);
      const orig = x0 ? clone(x0) : null;
      return {
        move(q, e) {
          const x = findDim(a.store.data, id);
          if (!x || !orig) return;
          Object.assign(x, clone(orig));
          if (!orig.mid) delete x.mid;
          if (!orig.anchors) delete x.anchors;
          if (!orig.exts) delete x.exts;
          const s = annoSnap(a, q, { free: e.shift });
          insertDimPoint(x, s.point, s.anchor ?? null);
          markEdited(x);
        },
      };
    },
  };
  hs.push(addExt);
  return hs;
}

// ---------------------------------------------------------------------------
// Entity type

registerEntityType({
  id: 'dimension',
  title: (app, id) => dimTitle(findDim(app.store.data, id)),
  exists: (app, id) => !!findDim(app.store.data, id),
  levelOf: (app, id) => findDim(app.store.data, id)?.levelId,
  layerOf: (app, id) => {
    const d = findDim(app.store.data, id);
    return d ? dimLayer(d, dimStyleOf(app.store.data.settings)) : 'dimensions';
  },
  remove(d, id) {
    const dim = findDim(d, id);
    if (dim?.auto && dim.autoKind === 'exterior' && dimStyleOf(d.settings).autoRefresh) scheduleAutoRefreshPrompt('exterior');
    if (dim?.auto && dim.autoKind === 'room' && dimStyleOf(d.settings).roomAutoRefresh) scheduleAutoRefreshPrompt('room');
    if (d.dimensions) d.dimensions = d.dimensions.filter((x) => x.id !== id);
  },
  translate(d, id, delta) {
    const dim = findDim(d, id);
    if (!dim) return;
    const pts = dimPoints(dim);
    const anchored = (i: number): boolean => !!dim.anchors?.[i];
    if (dim.kind !== 'angular' && anchored(0)) {
      const u = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
      dim.offset = Math.round((dim.offset + dot(delta, perp(u))) * 1000) / 1000;
    }
    pts.forEach((p, i) => {
      if (!anchored(i)) setPoint(dim, i, add(p, delta));
    });
    markEdited(dim);
  },
  rotate(d, id, angle, about) {
    const dim = findDim(d, id);
    if (!dim) return;
    if (dim.kind !== 'angular' && dim.kind !== 'aligned') {
      const u = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
      const a = Math.atan2(u.y, u.x) + angle;
      const c = Math.cos(a);
      const s = Math.sin(a);
      if (Math.abs(s) < 1e-6) dim.kind = 'horizontal';
      else if (Math.abs(c) < 1e-6) dim.kind = 'vertical';
      else {
        dim.kind = 'linear';
        dim.dir = Math.round(a * 1e6) / 1e6;
      }
      if (dim.kind !== 'linear') delete dim.dir;
      const nu = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
      if (c * nu.x + s * nu.y < 0) dim.offset = -dim.offset;
    }
    dimPoints(dim).forEach((p, i) => {
      if (!dim.anchors?.[i]) setPoint(dim, i, rotateAbout(p, about, angle));
    });
    markEdited(dim);
  },
  reflect(d, id, pa, pb) {
    const dim = findDim(d, id);
    if (!dim) return;
    fixAxis(dim);
    const before = dimPoints(dim);
    const u = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
    const lineP = add(dim.a, scale(perp(u), dim.offset));
    before.forEach((p, i) => {
      if (!dim.anchors?.[i]) setPoint(dim, i, reflectPoint(p, pa, pb));
    });
    if (dim.kind !== 'angular') {
      const m = norm(sub(pb, pa));
      const ru = sub(scale(m, 2 * dot(u, m)), u);
      const nk = Math.abs(ru.y) < 1e-6 ? 'horizontal' : Math.abs(ru.x) < 1e-6 ? 'vertical' : 'linear';
      dim.kind = nk;
      if (nk === 'linear') dim.dir = Math.round(Math.atan2(ru.y, ru.x) * 1e6) / 1e6;
      else delete dim.dir;
      const nu = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
      const rl = reflectPoint(lineP, pa, pb);
      const refA = dim.anchors?.[0] ? reflectPoint(before[0], pa, pb) : dim.a;
      dim.offset = Math.round((dot(rl, perp(nu)) - dot(refA, perp(nu))) * 1000) / 1000;
    }
    markEdited(dim);
  },
  copy(app, id) {
    const dim = findDim(app.store.data, id);
    if (!dim) return null;
    const world = anchorWorld(app, dim.levelId);
    const pts = resolvedPoints(dim, world);
    const c = clone(dim);
    pts.forEach((p, i) => setPoint(c, i, p));
    delete c.anchors;
    return c;
  },
  paste(d, data, levelId, delta) {
    const src = data as Dimension;
    if (!src || typeof src !== 'object' || !src.a || !src.b) return null;
    const dim: Dimension = { ...clone(src), id: newId('dim'), levelId };
    dimPoints(dim).forEach((p, i) => setPoint(dim, i, add(p, delta)));
    delete dim.anchors;
    markEdited(dim);
    (d.dimensions ??= []).push(dim);
    return dim.id;
  },
  handles: (app, id) => handlesOf(app, id),
  drag(app, id, start) {
    const dim0 = findDim(app.store.data, id);
    if (!dim0) return null;
    const world = anchorWorld(app, dim0.levelId);
    const pts = resolvedPoints(dim0, world);
    const offset0 = dim0.offset;
    if (dim0.kind === 'angular') {
      const c = pts[pts.length - 1];
      return {
        move(p) {
          const x = findDim(app.store.data, id);
          if (x) x.offset = Math.max(4, Math.round(dist(p, c)));
        },
      };
    }
    const u = measureAxis(dim0.kind, pts[0], pts[pts.length - 1], dim0.dir);
    const n = perp(u);
    const style = dimStyleOf(app.store.data.settings);
    return {
      move(p) {
        const x = findDim(app.store.data, id);
        if (!x) return;
        let off = Math.round(offset0 + dot(sub(p, start), n));
        // Dimension Line Separation Snaps: rows snap to First Line Offset and Line Separation from the nearest located point.
        if (app.prefs.get('dimSeparationSnaps') !== false) {
          const lineC = dot(pts[0], n) + off;
          let best: number | null = null;
          const tol = 6 / Math.max(app.editor.zoom, 0.05);
          for (const q of pts) {
            const base = dot(q, n);
            const sgn = Math.sign(lineC - base) || 1;
            for (let k = 0; k < 4; k++) {
              const want = base + sgn * (style.firstOffset + k * style.separation);
              if (Math.abs(want - lineC) < tol && (best === null || Math.abs(want - lineC) < Math.abs(best - lineC))) best = want;
            }
          }
          if (best !== null) off = Math.round((best - dot(pts[0], n)) * 1000) / 1000;
        }
        x.offset = off;
        markEdited(x);
      },
    };
  },
  open(app) {
    app.ui.showPanel('properties');
  },
  overlay(app, id, d: DrawingBuilder) {
    // Extension Line Numbers at the end of each extension line (Chief), the selected one highlighted.
    const dim = findDim(app.store.data, id);
    if (!dim || dim.kind === 'angular') return;
    const L = currentLayout(app, dim);
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    const sel = selectedExtension(app, dim);
    L.order.forEach((i, k) => {
      const f = L.feet[k];
      const e = L.exts[L.extIdx.indexOf(i)];
      const dir = e ? norm(sub(e[1], e[0])) : L.n;
      const at = add(e ? e[1] : f, scale(dir, 9 * px));
      d.text(at, String(k + 1), { px: 10, bold: i === sel, color: SELECT_COLOR, bg: 'rgba(255,255,255,0.85)' });
    });
  },
});

// ---------------------------------------------------------------------------
// Auto Refresh: deleting an auto exterior or room dimension asks to turn it off (Chief).

const promptPending = { exterior: false, room: false };

function scheduleAutoRefreshPrompt(kind: 'exterior' | 'room'): void {
  if (promptPending[kind] || typeof window === 'undefined') return;
  promptPending[kind] = true;
  window.setTimeout(async () => {
    promptPending[kind] = false;
    let app: App;
    try {
      app = getApp();
    } catch {
      return;
    }
    const key = kind === 'room' ? 'roomAutoRefresh' : 'autoRefresh';
    if (!dimStyleOf(app.store.data.settings)[key]) return;
    const what = kind === 'room' ? 'Auto Room Dimensions' : 'Auto Exterior Dimensions';
    const ok = await app.ui.confirm(`Auto Refresh is on, so deleted ${what} come back when the model changes. Turn Auto Refresh off for ${what}?`, 'Turn Off');
    if (ok)
      app.store.commit((d) => {
        d.settings.dimStyle = { ...dimStyleOf(d.settings), [key]: false };
      });
  }, 0);
}

// ---------------------------------------------------------------------------
// Edit Toolbar

registerEditTool({
  id: 'annotate.editExtensions',
  label: 'Edit Extensions',
  order: 210,
  types: ['dimension'],
  multi: false,
  views: ['plan'],
  description: 'Show handles along each extension line to change its gap and its length past the dimension line.',
  appliesTo: (app, refs) => findDim(app.store.data, refs[0].id)?.kind !== 'angular',
  checked: (_app, refs) => dimPick.editExt === refs[0]?.id,
  run(app, refs) {
    dimPick.editExt = dimPick.editExt === refs[0].id ? null : refs[0].id;
    app.editor.requestDraw();
    app.ui.refreshPanels();
  },
});

/** The Additional Text dialog for one segment. */
export async function additionalTextDialog(app: App, id: string, segStart?: number): Promise<void> {
  const dim = findDim(app.store.data, id);
  if (!dim || dim.kind === 'angular') return;
  const L = currentLayout(app, dim);
  const segs = L.texts.filter((t) => !t.secondary).map((t) => ({ start: dim.running ? L.order[t.ends[1]] : L.order[t.ends[0]], text: t.text, value: t.value }));
  if (!segs.length) return;
  let start = segStart ?? selectedSegment(app, dim);
  if (!segs.some((s) => s.start === start)) start = segs[0].start;
  const cur = { ...(dim.exts?.[start]?.seg ?? {}) };
  const fmt = dimFormatOf(dimStyleOf(app.store.data.settings), dim);
  const fields: Field[] = [
    {
      kind: 'select',
      label: 'Segment',
      value: String(start),
      options: segs.map((s, k) => ({ value: String(s.start), label: `${k + 1}: ${formatDimNumber(s.value, fmt)}` })),
      set: (v) => {
        start = Number(v);
      },
    },
    { kind: 'text', label: 'Leading Text', value: cur.lead ?? '', set: (v) => (cur.lead = v) },
    { kind: 'text', label: 'Trailing Text', value: cur.trail ?? '', set: (v) => (cur.trail = v) },
    { kind: 'checkbox', label: 'Suppress Dimension Value', value: !!cur.suppress, set: (v) => (cur.suppress = v) },
  ];
  const r = await app.ui.dialog({
    title: 'Additional Text',
    sections: [{ title: 'Text Added to Segment', fields }],
    width: '420px',
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  app.store.commit((d) => {
    const x = findDim(d, id);
    if (!x) return;
    const seg: DimSegment = { ...(x.exts?.[start]?.seg ?? {}) };
    if (cur.lead?.trim()) seg.lead = cur.lead.trim();
    else delete seg.lead;
    if (cur.trail?.trim()) seg.trail = cur.trail.trim();
    else delete seg.trail;
    if (cur.suppress) seg.suppress = true;
    else delete seg.suppress;
    extAt(x, start).seg = seg;
    tidyExts(x);
    markEdited(x);
  });
}

registerEditTool({
  id: 'annotate.addText',
  label: 'Add Additional Text',
  order: 211,
  types: ['dimension'],
  multi: false,
  views: ['plan'],
  description: 'Add leading or trailing text to the label of the segment you clicked, or suppress its value.',
  appliesTo: (app, refs) => findDim(app.store.data, refs[0].id)?.kind !== 'angular',
  run: (app, refs) => additionalTextDialog(app, refs[0].id),
});

registerEditTool({
  id: 'annotate.markCenterline',
  label: 'Mark as Centerline',
  order: 212,
  types: ['dimension'],
  multi: false,
  views: ['plan'],
  description: 'Mark the extension line you clicked as a centerline (or remove the mark).',
  appliesTo: (app, refs) => findDim(app.store.data, refs[0].id)?.kind !== 'angular',
  checked: (app, refs) => {
    const dim = findDim(app.store.data, refs[0].id);
    return !!dim && !!dim.exts?.[selectedExtension(app, dim)]?.center;
  },
  run(app, refs) {
    const dim = findDim(app.store.data, refs[0].id);
    if (!dim) return;
    const i = selectedExtension(app, dim);
    app.store.commit((d) => {
      const x = findDim(d, refs[0].id);
      if (!x) return;
      const e = extAt(x, i);
      if (e.center) delete e.center;
      else e.center = true;
      tidyExts(x);
      markEdited(x);
    });
  },
});

// ---------------------------------------------------------------------------
// Dimension Line Specification

function editDim(app: App, id: string, fn: (x: Dimension, d: PlanData) => void): void {
  app.store.commit((d) => {
    const x = findDim(d, id);
    if (x) {
      fn(x, d);
      tidyExts(x);
      markEdited(x);
    }
  });
}

function describeAnchor(an: DimAnchor | null | undefined): string {
  if (!an) return 'Point';
  switch (an.k) {
    case 'wend':
      return an.side === 0 ? 'Wall center (end)' : 'Wall corner';
    case 'wpt':
      return an.side === 0 ? 'Wall center' : 'Wall surface';
    case 'open':
      return an.at === 'c' ? 'Opening center' : an.d ? 'Rough opening' : 'Opening side';
    case 'obj':
      return an.lx === 0 && an.ly === 0 ? 'Object center' : 'Object side';
    case 'cad':
      return 'CAD point';
  }
}

function h<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (text !== undefined) e.textContent = text;
  return e;
}

/** An editable table (the EXTENSIONS/MARKERS and SEGMENTS panels). */
function tableField(head: string[], rows: (HTMLElement | string)[][], selected = -1): Field {
  return {
    kind: 'custom',
    render(el) {
      const t = h('table');
      t.className = 'anno-table';
      const tr = h('tr');
      for (const c of head) tr.append(h('th', c));
      t.append(tr);
      rows.forEach((r, k) => {
        const row = h('tr');
        if (k === selected) row.className = 'sel';
        for (const c of r) {
          const td = h('td');
          if (typeof c === 'string') td.textContent = c;
          else td.append(c);
          row.append(td);
        }
        t.append(row);
      });
      el.append(t);
    },
  };
}

function inputCell(value: string, width: string, commit: (v: string) => void): HTMLInputElement {
  const i = h('input');
  i.type = 'text';
  i.className = 'fld-input';
  i.style.width = width;
  i.value = value;
  i.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter') i.blur();
  });
  i.addEventListener('change', () => commit(i.value));
  return i;
}

function checkCell(value: boolean, commit: (v: boolean) => void): HTMLInputElement {
  const i = h('input');
  i.type = 'checkbox';
  i.checked = value;
  i.addEventListener('change', () => commit(i.checked));
  return i;
}

function formatOverrideFields(app: App, dim: Dimension, which: 'fmt' | 'fmt2'): Field[] {
  const s = dimStyleOf(app.store.data.settings);
  const own = dim[which];
  const fields: Field[] = [
    {
      kind: 'checkbox',
      label: 'Use Default Formatting',
      value: !own,
      set: (v) =>
        editDim(app, dim.id, (x) => {
          if (v) delete x[which];
          else x[which] = which === 'fmt' ? { ...s.fmt } : { ...s.fmt2 };
        }),
    },
  ];
  if (which === 'fmt2') {
    const f2 = { ...s.fmt2, ...(dim.fmt2 ?? {}) };
    if (own) fields.push({ kind: 'checkbox', label: 'Include Second Format', value: !!f2.on, set: (v) => editDim(app, dim.id, (x) => (x.fmt2 = { ...(x.fmt2 ?? {}), on: v })) });
    else fields.push({ kind: 'info', label: 'Second Format', value: f2.on ? 'Shown (from the defaults)' : 'Off (from the defaults)' });
    if (!own || !f2.on) return fields;
    return [...fields, ...formatFields({ ...DEFAULT_FORMAT, ...f2 }, (patch) => editDim(app, dim.id, (x) => (x.fmt2 = { ...(x.fmt2 ?? {}), ...patch })))];
  }
  const f = dimFormatOf(s, dim);
  if (!own) return [...fields, { kind: 'info', label: 'Example', value: formatDimNumber(150.5, f) }];
  return [...fields, ...formatFields(f, (patch: Partial<DimFormat>) => editDim(app, dim.id, (x) => (x.fmt = { ...(x.fmt ?? {}), ...patch })))];
}

registerProps({
  id: 'dimension',
  type: 'dimension',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const dim = findDim(app.store.data, ref.id);
    if (!dim) return null;
    const L = currentLayout(app, dim);
    const s = dimStyleOf(app.store.data.settings);
    const fmt = dimFormatOf(s, dim);
    const id = dim.id;
    const out: PropSection[] = [];
    const general: Field[] = [{ kind: 'info', label: 'Type', value: dimTitle(dim) }];
    if (dim.kind === 'angular') {
      general.push({ kind: 'info', label: 'Angle', value: formatAngle(Math.round(L.total * 100) / 100) });
      general.push({ kind: 'length', label: 'Arc Radius', value: Math.abs(dim.offset), min: 1, set: (v) => editDim(app, id, (x) => (x.offset = v)) });
    } else {
      const resize = dimWallResize(app, id);
      if (resize) {
        general.push({
          kind: 'length',
          label: 'Wall Length',
          value: resize.value,
          min: 2,
          set: (v) => {
            const r = dimWallResize(app, id);
            if (r) applyWallResize(app, r, v);
          },
        });
      } else general.push({ kind: 'info', label: L.texts.length > 1 ? 'Overall' : 'Measures', value: formatDimNumber(L.total, fmt) });
      if (L.feet.length > 2) general.push({ kind: 'info', label: 'Segments', value: String(L.feet.length - 1) });
    }
    general.push({
      kind: 'length',
      label: 'Number Height',
      value: dim.textSize ?? s.textSize,
      min: 0.5,
      max: 96,
      set: (v) => editDim(app, id, (x) => (Math.abs(v - s.textSize) < 1e-6 ? delete x.textSize : (x.textSize = v))),
    });
    if (dim.kind !== 'angular') {
      general.push(
        {
          kind: 'checkbox',
          label: 'Display Wall Widths',
          value: dim.wallWidths !== false,
          set: (v) => editDim(app, id, (x) => (v ? delete x.wallWidths : (x.wallWidths = false))),
        },
        {
          kind: 'select',
          label: 'Text Position',
          value: dim.textPos ?? 'default',
          options: [
            { value: 'default', label: `Default (${s.textPos === 'centered' ? 'Centered' : s.textPos === 'below' ? 'Below' : 'Above'})` },
            { value: 'centered', label: 'Centered on Dimension Line' },
            { value: 'above', label: 'Above Dimension Line' },
            { value: 'below', label: 'Below Dimension Line' },
          ],
          set: (v) => editDim(app, id, (x) => (v === 'default' ? delete x.textPos : (x.textPos = v as Dimension['textPos']))),
        },
        {
          kind: 'select',
          label: 'Orientation',
          value: dim.kind === 'linear' ? 'linear' : dim.kind,
          options: [
            { value: 'aligned', label: 'Aligned (along its points)' },
            { value: 'horizontal', label: 'Horizontal' },
            { value: 'vertical', label: 'Vertical' },
            ...(dim.kind === 'linear' ? [{ value: 'linear', label: 'Rotated' }] : []),
          ],
          set: (v) =>
            editDim(app, id, (x) => {
              if (v === 'linear') return;
              x.kind = v as Dimension['kind'];
              delete x.dir;
            }),
        },
        { kind: 'length', label: 'Offset', value: dim.offset, set: (v) => editDim(app, id, (x) => (x.offset = v)) },
        { kind: 'checkbox', label: 'Running Dimension', value: !!dim.running, set: (v) => editDim(app, id, (x) => (v ? (x.running = true) : delete x.running)) },
      );
    }
    general.push({
      kind: 'text',
      label: 'Text Override',
      value: dim.textOverride ?? '',
      set: (v) => editDim(app, id, (x) => (v.trim() ? (x.textOverride = v) : delete x.textOverride)),
    });
    general.push(hintField('Use <> in the override to include the measured value, e.g. "<> CLR".'));
    const anchored = (dim.anchors ?? []).filter(Boolean).length;
    const total = dimPoints(dim).length;
    general.push({ kind: 'info', label: 'Follows the Model', value: anchored ? `${anchored} of ${total} points` : 'No (fixed points)' });
    if (dim.auto) general.push({ kind: 'info', label: 'Made By', value: dim.autoKind === 'room' || dim.autoKind === 'interior' ? 'Auto Room Dimensions' : 'Auto Exterior Dimensions' });
    if (anchored)
      general.push({
        kind: 'button',
        label: 'Detach from the Model',
        run: () =>
          editDim(app, id, (x) => {
            const pts = resolvedPoints(x, anchorWorld(app, x.levelId));
            pts.forEach((p, i) => setPoint(x, i, p));
            delete x.anchors;
          }),
      });
    general.push({ kind: 'button', label: 'Delete dimension', danger: true, run: () => app.editor.deleteSelection() });
    out.push({ title: dim.kind === 'angular' ? 'Angular Dimension' : 'Dimension', panel: 'Dimension', order: 0, fields: general });

    if (dim.kind !== 'angular') {
      // EXTENSIONS/MARKERS
      const world = anchorWorld(app, dim.levelId);
      const pts = resolvedPoints(dim, world);
      const selExt = selectedExtension(app, dim);
      const extRows = L.order.map((i, k) => {
        const e = dim.exts?.[i] ?? null;
        const gap = e?.gap;
        const over = e?.over;
        return [
          String(k + 1),
          describeAnchor(dim.anchors?.[i]),
          checkCell(!!e?.center, (v) => editDim(app, id, (x) => (v ? (extAt(x, i).center = true) : delete extAt(x, i).center))),
          inputCell(gap === undefined ? '' : formatDim(gap), '64px', (v) =>
            editDim(app, id, (x) => {
              const n = parseLength(v);
              if (!v.trim() || n === null) delete extAt(x, i).gap;
              else extAt(x, i).gap = Math.max(0, n);
            }),
          ),
          inputCell(over === undefined ? '' : formatDim(over), '64px', (v) =>
            editDim(app, id, (x) => {
              const n = parseLength(v);
              if (!v.trim() || n === null) delete extAt(x, i).over;
              else extAt(x, i).over = Math.max(0, n);
            }),
          ),
        ];
      });
      out.push({
        title: 'Extension Lines',
        panel: 'Extensions/Markers',
        order: 1,
        fields: [
          tableField(['#', 'Locates', 'Centerline', 'Gap', 'Past Line'], extRows, L.order.indexOf(selExt)),
          hintField(`Empty Gap / Past Line use the defaults (${formatDim(s.extGap)} / ${formatDim(s.extOver)}). Drag an extension's end handle off everything to remove it; Edit Extensions shows length handles.`),
          {
            kind: 'button',
            label: 'Use Default Extensions',
            run: () =>
              editDim(app, id, (x) =>
                x.exts?.forEach((e) => {
                  if (!e) return;
                  delete e.gap;
                  delete e.over;
                }),
              ),
          },
        ],
      });
      void pts;
      // SEGMENTS
      const texts = L.texts.filter((t) => !t.secondary);
      const segOf = (t: (typeof texts)[number]): number => (dim.running ? L.order[t.ends[1]] : L.order[t.ends[0]]);
      const selSeg = selectedSegment(app, dim);
      const segRows = texts.map((t, k) => {
        const start = segOf(t);
        const seg = dim.exts?.[start]?.seg ?? {};
        const setSeg = (fn: (sg: DimSegment) => void): void =>
          editDim(app, id, (x) => {
            const e = extAt(x, start);
            const sg = { ...(e.seg ?? {}) };
            fn(sg);
            e.seg = sg;
          });
        return [
          String(k + 1),
          formatDimNumber(t.value, fmt),
          inputCell(seg.lead ?? '', '72px', (v) => setSeg((sg) => (v.trim() ? (sg.lead = v.trim()) : delete sg.lead))),
          inputCell(seg.trail ?? '', '72px', (v) => setSeg((sg) => (v.trim() ? (sg.trail = v.trim()) : delete sg.trail))),
          checkCell(!!seg.suppress, (v) => setSeg((sg) => (v ? (sg.suppress = true) : delete sg.suppress))),
          checkCell(!!seg.blank, (v) => setSeg((sg) => (v ? (sg.blank = true) : delete sg.blank))),
          checkCell(seg.angle === undefined && seg.dx === undefined, (v) =>
            setSeg((sg) => {
              if (v) {
                delete sg.angle;
                delete sg.dx;
                delete sg.dy;
              }
            }),
          ),
        ];
      });
      out.push({
        title: 'Segments',
        panel: 'Segments',
        order: 2,
        fields: [
          tableField(['#', 'Value', 'Leading', 'Trailing', 'Suppress', 'Blank', 'Auto'], segRows, texts.findIndex((t) => segOf(t) === selSeg)),
          hintField('Labels can also be moved and rotated with their handles; Auto Position puts a moved label back.'),
        ],
      });
      out.push({ title: 'Primary Format', panel: 'Primary Format', order: 3, fields: formatOverrideFields(app, dim, 'fmt') });
      out.push({ title: 'Secondary Format', panel: 'Secondary Format', order: 4, fields: formatOverrideFields(app, dim, 'fmt2') });
      void dimFormat2Of;
    }
    // ARROW
    const ds = dimDrawStyle(app, dim);
    out.push({
      title: 'Arrow',
      panel: 'Arrow',
      order: 5,
      fields: [
        arrowSelect(dim.arrow ?? 'default', (v) => editDim(app, id, (x) => (v === 'default' ? delete x.arrow : (x.arrow = v as ArrowStyle))), ARROW_OPTIONS.find((o) => o.value === s.arrow)?.label ?? s.arrow),
        { kind: 'length', label: 'Arrow Size', value: ds.arrowSize, min: 0.5, max: 96, set: (v) => editDim(app, id, (x) => (x.arrowSize = v)) },
        ...(dim.arrowSize !== undefined ? [{ kind: 'button', label: 'Use Default Arrow Size', run: () => editDim(app, id, (x) => delete x.arrowSize) } as Field] : []),
      ],
    });
    // LINE STYLE
    out.push({
      title: 'Line Style',
      panel: 'Line Style',
      order: 6,
      fields: [
        { kind: 'color', label: 'Line Color', value: dim.color ?? s.color, set: (v) => editDim(app, id, (x) => (v.toLowerCase() === s.color.toLowerCase() ? delete x.color : (x.color = v))) },
        { kind: 'number', label: 'Line Weight', value: dim.weight ?? s.weight, min: 0.25, max: 6, step: 0.25, unit: 'px', set: (v) => editDim(app, id, (x) => (Math.abs(v - s.weight) < 1e-6 ? delete x.weight : (x.weight = v))) },
        ...(dim.color || dim.weight !== undefined ? [{ kind: 'button', label: 'Use Default Line Style', run: () => editDim(app, id, (x) => (delete x.color, delete x.weight)) } as Field] : []),
      ],
    });
    // TEXT STYLE (inherited from the defaults, like Chief)
    out.push({
      title: 'Text Style',
      panel: 'Text Style',
      order: 7,
      fields: [
        { kind: 'info', label: 'Character Height', value: formatDim(s.textSize) },
        { kind: 'info', label: 'Style', value: [s.textBold ? 'Bold' : '', s.textItalic ? 'Italic' : ''].filter(Boolean).join(', ') || 'Regular' },
        { kind: 'info', label: 'Fill', value: s.textFill ? 'Background color' : 'Transparent' },
        hintField('Dimension labels use the text style of the Dimension Defaults (CAD > Dimensions > Dimension Defaults). The number height of this line is on the DIMENSION panel.'),
      ],
    });
    // LAYER
    out.push({
      title: 'Layer',
      panel: 'Layer',
      order: 8,
      fields: [
        layerField(dimLayer(dim, s), (v) => editDim(app, id, (x) => (v === (x.auto ? 'dimensions-auto' : s.layer) ? delete x.layer : (x.layer = v)))),
        { kind: 'info', label: 'Default (Automatic)', value: dim.auto ? 'Yes' : 'No' },
      ],
    });
    return out;
  },
});
