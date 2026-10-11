// The 'dimension' entity: select, move (drag the line to change its
// offset), re-locate its points with handles, rotate, copy/paste, delete,
// properties (offset, orientation, text override, arrows, text size), and
// typing a new length into a dimension that measures one wall.

import type { App } from '../../core/app';
import { add, dist, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, moveJoint, newId, type PlanData } from '../../core/model';
import { entityTypes, registerEntityType, registerProps, type Field, type Handle, type PropSection } from '../../core/registry';
import { formatAngle, formatLength, parseLength } from '../../core/units';
import { rotateAbout } from '../cad-tools/geom';
import { straightLine, walkRun, wallU, type AnchorWorld } from './anchors';
import { anchorWorld, dimPoints, dimStyleOf, findDim, hintField, resolvedPoints } from './data';
import { formatDim, measureAxis } from './dimgeom';
import { currentLayout } from './draw';
import { openValueEditor } from './inline';
import { annoSnap } from './snapping';
import { TEXT_SIZES, type ArrowStyle, type DimAnchor, type Dimension } from './types';

export const ARROW_OPTIONS: { value: ArrowStyle; label: string }[] = [
  { value: 'tick', label: 'Architectural tick' },
  { value: 'arrow', label: 'Filled arrow' },
  { value: 'open', label: 'Open arrow' },
  { value: 'dot', label: 'Dot' },
  { value: 'none', label: 'None' },
];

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
    delete dim.autoKind;
  }
}

function dimTitle(dim: Dimension | undefined): string {
  if (!dim) return 'Dimension';
  if (dim.kind === 'angular') return 'Angular Dimension';
  if (dim.auto) return dim.autoKind === 'interior' ? 'Auto Interior Dimension' : 'Auto Exterior Dimension';
  return 'Dimension';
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
 * by typing a new value.
 */
export function wallResizeFor(world: AnchorWorld, dim: Dimension, pts: Vec2[]): WallResize | null {
  if (dim.kind === 'angular' || dim.mid?.length || !dim.anchors) return null;
  const A = dim.anchors[0];
  const B = dim.anchors[dim.anchors.length - 1];
  if (A?.k !== 'wend' || B?.k !== 'wend') return null;
  const wa = world.ix.walls.get(A.w);
  const wb = world.ix.walls.get(B.w);
  if (!wa || !wb) return null;
  const ra = walkRun(world.ix, wa, A.end, A.side);
  const rb = walkRun(world.ix, wb, B.end, B.side);
  // Same straight run: the whole run of A's wall on A's face must contain B's wall.
  const run = new Set([...walkRun(world.ix, wa, 'a', A.side).walls, ...walkRun(world.ix, wa, 'b', A.side).walls].map((w) => w.id));
  if (!run.has(wb.id)) return null;
  if (dist(ra.joint, rb.joint) < 1) return null;
  const t = scale(sub(rb.joint, ra.joint), 1 / dist(ra.joint, rb.joint));
  const u = measureAxis(dim.kind, pts[0], pts[pts.length - 1], dim.dir);
  const c = Math.abs(dot(t, u));
  if (c < 0.99) return null;
  const value = Math.abs(dot(sub(pts[pts.length - 1], pts[0]), u));
  const moveWalls = new Set<string>();
  for (const e of world.ix.at(rb.joint)) {
    if (run.has(e.wall.id)) continue;
    const away = e.end === 'a' ? wallU(e.wall) : scale(wallU(e.wall), -1);
    if (Math.abs(dot(away, t)) > 0.9999) continue;
    for (const w of straightLine(world.ix, e.wall)) moveWalls.add(w.id);
  }
  for (const w of run) moveWalls.delete(w);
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
  app.store.commit((d) => moveJoint(d, r.levelId, r.joint, { x: Math.round(to.x * 1000) / 1000, y: Math.round(to.y * 1000) / 1000 }));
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
// Entity type

registerEntityType({
  id: 'dimension',
  title: (app, id) => dimTitle(findDim(app.store.data, id)),
  exists: (app, id) => !!findDim(app.store.data, id),
  levelOf: (app, id) => findDim(app.store.data, id)?.levelId,
  remove(d, id) {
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
    }
    dimPoints(dim).forEach((p, i) => {
      if (!dim.anchors?.[i]) setPoint(dim, i, rotateAbout(p, about, angle));
    });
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
  handles(app, id): Handle[] {
    const dim = findDim(app.store.data, id);
    if (!dim) return [];
    const pts = resolvedPoints(dim, anchorWorld(app, dim.levelId));
    return pts.map((p, i) => ({
      p,
      kind: 'corner' as const,
      cursor: 'crosshair',
      drag: (a: App) => ({
        move(q, e) {
          const x = findDim(a.store.data, id);
          if (!x) return;
          const s = annoSnap(a, q, { free: e.shift });
          setPoint(x, i, s.point);
          setAnchor(x, i, s.anchor);
          markEdited(x);
        },
      }),
    }));
  },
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
    return {
      move(p) {
        const x = findDim(app.store.data, id);
        if (!x) return;
        x.offset = Math.round(offset0 + dot(sub(p, start), n));
        markEdited(x);
      },
    };
  },
  open(app, id) {
    if (!editWallLength(app, id)) app.ui.showPanel('properties');
  },
});

// ---------------------------------------------------------------------------
// Properties

function editDim(app: App, id: string, fn: (x: Dimension, d: PlanData) => void): void {
  app.store.commit((d) => {
    const x = findDim(d, id);
    if (x) {
      fn(x, d);
      markEdited(x);
    }
  });
}

registerProps({
  id: 'dimension',
  type: 'dimension',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const dim = findDim(app.store.data, ref.id);
    if (!dim) return null;
    const L = currentLayout(app, dim);
    const plan = dimStyleOf(app.store.data.settings);
    const fields: Field[] = [];
    if (dim.kind === 'angular') {
      fields.push({ kind: 'info', label: 'Angle', value: formatAngle(Math.round(L.total * 100) / 100) });
      fields.push({ kind: 'length', label: 'Arc radius', value: Math.abs(dim.offset), min: 1, set: (v) => editDim(app, dim.id, (x) => (x.offset = v)) });
    } else {
      const resize = dimWallResize(app, dim.id);
      if (resize) {
        fields.push({
          kind: 'length',
          label: 'Wall length',
          value: resize.value,
          min: 2,
          set: (v) => {
            const r = dimWallResize(app, dim.id);
            if (r) applyWallResize(app, r, v);
          },
        });
      } else {
        fields.push({ kind: 'info', label: L.texts.length > 1 ? 'Overall' : 'Measures', value: formatLength(L.total) });
      }
      if (L.texts.length > 1) fields.push({ kind: 'info', label: 'Segments', value: String(L.texts.length) });
      fields.push({ kind: 'length', label: 'Offset', value: dim.offset, set: (v) => editDim(app, dim.id, (x) => (x.offset = v)) });
      fields.push({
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
          editDim(app, dim.id, (x) => {
            if (v === 'linear') return;
            x.kind = v as Dimension['kind'];
            delete x.dir;
          }),
      });
    }
    fields.push({
      kind: 'text',
      label: 'Text override',
      value: dim.textOverride ?? '',
      set: (v) => editDim(app, dim.id, (x) => (v.trim() ? (x.textOverride = v) : delete x.textOverride)),
    });
    fields.push(hintField('Use <> in the override to include the measured value, e.g. "<> CLR".'));
    fields.push({
      kind: 'select',
      label: 'Arrows',
      value: dim.arrow ?? 'default',
      options: [{ value: 'default', label: `Plan default (${ARROW_OPTIONS.find((o) => o.value === plan.arrow)?.label ?? plan.arrow})` }, ...ARROW_OPTIONS],
      set: (v) => editDim(app, dim.id, (x) => (v === 'default' ? delete x.arrow : (x.arrow = v as ArrowStyle))),
    });
    fields.push({
      kind: 'select',
      label: 'Text size',
      value: dim.textSize !== undefined ? String(dim.textSize) : 'default',
      options: [
        { value: 'default', label: `Plan default (${formatLength(plan.textSize)})` },
        ...TEXT_SIZES.map((t) => ({ value: String(t.value), label: `${t.label} (${formatLength(t.value)})` })),
        ...(dim.textSize !== undefined && !TEXT_SIZES.some((t) => t.value === dim.textSize) ? [{ value: String(dim.textSize), label: formatLength(dim.textSize) }] : []),
      ],
      set: (v) => editDim(app, dim.id, (x) => (v === 'default' ? delete x.textSize : (x.textSize = Number(v)))),
    });
    const anchored = (dim.anchors ?? []).filter(Boolean).length;
    const total = dimPoints(dim).length;
    const info: Field[] = [
      { kind: 'info', label: 'Follows the model', value: anchored ? `${anchored} of ${total} points` : 'No (fixed points)' },
    ];
    if (dim.auto) info.push({ kind: 'info', label: 'Made by', value: dim.autoKind === 'interior' ? 'Auto Interior Dimensions' : 'Auto Exterior Dimensions' });
    if (anchored)
      info.push({
        kind: 'button',
        label: 'Detach from the model',
        run: () =>
          editDim(app, dim.id, (x) => {
            const pts = resolvedPoints(x, anchorWorld(app, x.levelId));
            pts.forEach((p, i) => setPoint(x, i, p));
            delete x.anchors;
          }),
      });
    info.push({ kind: 'button', label: 'Delete dimension', danger: true, run: () => app.editor.deleteSelection() });
    return [
      { title: dimTitle(dim), order: 0, fields },
      { title: 'Locating', order: 5, fields: info },
    ];
  },
});
