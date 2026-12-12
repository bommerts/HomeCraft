// Walls: the 'wall' entity (move, stretch, reshape by corners), the plan
// drawer and the 3D builder (with hooks other features use to shape wall
// tops and default face materials), and the Wall family of tools:
//   - Straight Exterior / Interior Wall, Room Divider, Rectangular Room (here)
//   - Foundation, Pony, Glass, Half-Wall tools, Polygon Shaped Room and
//     Fix Wall Connections (tools.ts), Curved walls (curved.ts)
// The Wall Specification's General and Structure panels are in general.ts,
// Chief's Enter Coordinates dialog (Tab while drawing) in coords.ts, Slab
// Footings in footing.ts, Wall Hatching in hatching.ts and Wall Material
// Regions in regions.ts.

import type * as THREE from 'three';
import type { App } from '../../core/app';
import type { Prim } from '../../core/drawing';
import type { Build3DContext, DragSession, EntityRef, Handle, SnapOptions, Tool, ToolPointer } from '../../core/registry';
import { prismSides } from '../../core/build3d';
import { add, closestOnSegment, cross, dist, dot, len, lineIntersect, norm, perp, POINT_EPS, pointInPolygon, samePoint, scale, sub, v, type Vec2 } from '../../core/geometry';
import { addWallPieces, clone, deleteWall, newId, registerNormalizer, registerWallMergeSpec, registerWallReverseHook, requestWallMerge, type Opening, type PlanData, type Wall } from '../../core/model';
import { registerBuilder3D, registerDrawer, registerEntityType, registerFeature, registerLayer, registerTool, registerToolGroup, registerWallKind, wallKinds } from '../../core/registry';
import { formatLength } from '../../core/units';
import { STOCK } from '../../core/plan-style';
import { editPrefs, handlePixels } from '../../core/view-colors';
import { faceSpans, paintedFace, type FaceSpan } from '../rooms/faces';
import { acrossWall, anchorOpenings, applyEndMoves, followTurnedWalls, joinedAcross, plainMoves, restoreOpenings, segmentMoves, TurnedCorners, wallRun, wallsWithEndAt, type WallEnd } from './anchors';
import { chainTool, newWallFields } from './chain';
import { drawSnap, exteriorSettings, findWall, interiorSettings, lengthDimension, minWallLength, PREVIEW, WALL_FILL, wallHeight, wallThickness, wallTitle, type NewWallSettings } from './common';
import { curveChain, drawCurveReadout } from './curved';
import { isRaked, pastedCurveId, rotateCurve, translateCurve } from './data';
import { clipToStrip, outlinePolygon, wallFrame, wallPieces } from './pieces';
import './walls.css';

export { drawSnap, lengthDimension, wallTitle } from './common';
export { moveWallEnd } from './anchors';
export type { NewWallSettings } from './common';

registerLayer({ id: 'walls', name: 'Walls', group: 'Architectural', order: 30, has3d: true });
registerLayer({ id: 'walls-ghost', name: 'Floor Below (reference)', group: 'Architectural', order: 31 });
registerToolGroup({ id: 'walls', label: 'Walls', order: 10 });

// ---------------------------------------------------------------------------
// Hooks for other features (roofs, wall types, pony walls...)

/** A point of a wall's top profile: height `y` (absolute) at distance `s` along the wall from end a. */
export interface WallProfilePoint {
  s: number;
  y: number;
}

/**
 * Extension hooks consulted by the default wall builder. Push functions onto
 * these arrays from a feature's module or init(); the first hook returning a
 * value wins. Importing this module also guarantees walls are registered first.
 */
export const wallHooks = {
  /**
   * The wall's top as a polyline of (s, y) points sorted by s (e.g. a gable
   * wall raised to the roof planes). Return null to keep the flat top at the
   * wall's height. Heights between points are interpolated linearly; beyond
   * the ends the nearest point's height is used.
   */
  topProfile: [] as ((ctx: Build3DContext, wall: Wall) => WallProfilePoint[] | null)[],
  /** Default material id for a face (before any painted override), e.g. siding outside, drywall inside. */
  faceMaterial: [] as ((wall: Wall, side: 'left' | 'right' | 'end') => string | undefined)[],
  /**
   * Holes through a wall that are not doors or windows, e.g. a masonry
   * fireplace built into it: spans along the wall (`offset` of the centre
   * from end a, `width`) from `sill` to `sill + height` above the floor. The
   * 3D wall is cut there; the hook's owner builds what fills the hole.
   */
  cuts: [] as ((plan: PlanData, wall: Wall) => Pick<Opening, 'id' | 'offset' | 'width' | 'sill' | 'height'>[])[],
};

// A raked wall (different top heights at its two ends, Wall Specification >
// Structure) slopes from end to end. It is the first hook, so a top typed by
// hand wins over gables and vaulted ceilings; framing follows it too.
wallHooks.topProfile.push((ctx, w) => {
  if (!isRaked(w)) return null;
  const elev = ctx.elevation(w.levelId);
  return [
    { s: 0, y: elev + w.height },
    { s: dist(w.a, w.b), y: elev + (w.heightB as number) },
  ];
});

function firstHook<T>(fns: (() => T | null | undefined)[]): T | undefined {
  for (const fn of fns) {
    try {
      const r = fn();
      if (r !== null && r !== undefined) return r;
    } catch (err) {
      console.error('Wall hook failed', err);
    }
  }
  return undefined;
}

// ---------------------------------------------------------------------------
// Divider

registerWallKind({
  id: 'divider',
  label: 'Room Divider',
  boundsRooms: true,
  hostsOpenings: false,
  snapsObjects: false,
  exterior: false,
  defaults: { thickness: 2 },
  draw2d(_app, d, wall, _outline, opts) {
    d.line(wall.a, wall.b, { color: opts.ghost ? '#b9b5ab' : '#6f6c63', width: 1.25, dash: [6, 4] });
  },
  build3d() {
    // Invisible in 3D.
  },
});

// ---------------------------------------------------------------------------
// Joint dragging (corner handles and unselected corners)

/** Every wall end on a level that sits at p. */
function endsAt(app: App, levelId: string, p: Vec2): WallEnd[] {
  const out: WallEnd[] = [];
  for (const w of app.store.wallsOn(levelId)) {
    if (samePoint(w.a, p)) out.push({ id: w.id, end: 'a' });
    if (samePoint(w.b, p)) out.push({ id: w.id, end: 'b' });
  }
  return out;
}

function setEnds(d: PlanData, ends: WallEnd[], to: Vec2): void {
  for (const e of ends) {
    const w = findWall(d, e.id);
    if (w) w[e.end] = { ...to };
  }
}

/**
 * Snapping for dragged wall ends (core/editor2d reads the extra options):
 * Allowed Angles before Object Snaps, and ends that join other walls within
 * `joinDistance` inches even with Object Snaps off.
 */
type WallSnapOptions = SnapOptions & { preferAngle?: boolean; joinDistance?: number };

/**
 * The walls a click can select on the current floor: walls on locked or
 * hidden layers cannot be picked (Chief), so a press never drags their
 * corners. Null when the editor has no display list.
 */
function selectableWalls(app: App): Set<string> | null {
  let prims: Prim[] | undefined;
  try {
    prims = app.editor.prims;
  } catch {
    return null;
  }
  if (!Array.isArray(prims)) return null;
  const out = new Set<string>();
  for (const p of prims) if (p.ref?.type === 'wall' && (p.pick ?? 0) > 0) out.add(p.ref.id);
  return out;
}

/** Two wall pieces closer than this to in line (the sine of 0.5°) are one wall split in two. */
const IN_LINE = Math.sin(Math.PI / 360);

/** The wall that runs straight through a T: from far end `a` along `u`; the joint stays between `lo` and `hi` along it. */
interface ThroughWall {
  a: Vec2;
  u: Vec2;
  lo: number;
  hi: number;
}

/**
 * The walls that run straight through the joint at `at`, where a third wall
 * ends too or runs whole through it (`hosts` of them): two of the wall ends
 * there continue each other in a straight line, as the pieces of a wall
 * split at a T (as older plans keep it), or as two walls teeing into a
 * whole wall from both sides in line, which cross it as one wall would.
 * Each piece keeps at least the shortest wall's length.
 */
function throughWalls(app: App, at: Vec2, ends: WallEnd[], farOf: (e: WallEnd) => Vec2, hosts = 0): ThroughWall[] {
  const out: ThroughWall[] = [];
  if (ends.length + hosts < 3) return out;
  for (let i = 0; i < ends.length; i++) {
    for (let j = i + 1; j < ends.length; j++) {
      const p = farOf(ends[i]);
      const q = farOf(ends[j]);
      const up = norm(sub(p, at));
      const uq = norm(sub(q, at));
      if (Math.abs(cross(up, uq)) >= IN_LINE || dot(up, uq) >= 0) continue;
      const min = (e: WallEnd): number => minWallLength(app, app.store.wall(e.id)!.thickness);
      out.push({ a: p, u: norm(sub(q, p)), lo: min(ends[i]), hi: dist(p, q) - min(ends[j]) });
    }
  }
  return out;
}

/**
 * The walls that run whole through the joint at `at` (Chief keeps a wall
 * whole where other walls end on its middle), each as a through wall from
 * the T or end before the joint: it stays between the T's next to it, as
 * between the pieces of a wall split there.
 */
function wholeThrough(app: App, levelId: string, at: Vec2): { wall: Wall; line: ThroughWall }[] {
  const walls = app.store.wallsOn(levelId);
  const out: { wall: Wall; line: ThroughWall }[] = [];
  for (const w of walls) {
    const L = dist(w.a, w.b);
    if (w.curve || L < 1e-6 || samePoint(w.a, at) || samePoint(w.b, at) || closestOnSegment(at, w.a, w.b).d >= POINT_EPS) continue;
    const u = norm(sub(w.b, w.a));
    const s = dot(sub(at, w.a), u);
    let lo = 0;
    let hi = L;
    for (const o of walls) {
      if (o === w) continue;
      for (const q of [o.a, o.b]) {
        if (samePoint(q, at) || closestOnSegment(q, w.a, w.b).d >= POINT_EPS) continue;
        const t = dot(sub(q, w.a), u);
        if (t <= POINT_EPS || t >= L - POINT_EPS) continue;
        if (t < s) lo = Math.max(lo, t);
        else hi = Math.min(hi, t);
      }
    }
    const min = minWallLength(app, w.thickness);
    out.push({ wall: w, line: { a: add(w.a, scale(u, lo)), u, lo: min, hi: hi - lo - min } });
  }
  return out;
}

/** A wall teeing into another (an end on its middle): the end at the T, its far end and its shortest length. */
interface StemEnd {
  at: Vec2;
  far: Vec2;
  min: number;
}

/** The walls teeing into wall `id`, as they are now. */
function stemsOf(app: App, levelId: string, id: string): StemEnd[] {
  return (app.store.teeStems(levelId).get(id) ?? []).flatMap((t) => {
    const s = app.store.wall(t.stemId);
    return s ? [{ at: { ...s[t.stemEnd] }, far: { ...s[t.stemEnd === 'a' ? 'b' : 'a'] }, min: minWallLength(app, s.thickness) }] : [];
  });
}

/**
 * Would one of `stems` vanish or turn around with the wall they tee into
 * running from a to b? Each stem's end slides along its own line onto that
 * wall's line (PlanStore.followTees), so a move or turn that takes the wall
 * up to or past a stem's far end stops short of it, as one taking it past
 * the far end of a wall joined at its end does.
 */
function stemsCollapse(stems: StemEnd[], a: Vec2, b: Vec2): boolean {
  const L = dist(a, b);
  if (L < 1) return false;
  const u = scale(sub(b, a), 1 / L);
  return stems.some((s) => {
    const q = lineIntersect(s.far, sub(s.at, s.far), a, u);
    if (!q) return false;
    const along = dot(sub(q, a), u);
    if (along < -POINT_EPS || along > L + POINT_EPS) return false;
    return dot(sub(q, s.far), sub(s.at, s.far)) <= 0 || dist(q, s.far) < s.min;
  });
}

const round3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000 + 0, y: Math.round(p.y * 1000) / 1000 + 0 });

/**
 * Drag the joint at `from`: the wall ends there when the drag starts move
 * together (passing over or stopping on another corner never picks up that
 * corner's walls); dropped on another wall's middle they make a T, and that
 * wall stays whole (Chief: only Add Break divides walls). Doors and windows
 * in the stretched walls stay where they are. The wall `ownerId` (whose end
 * handle is dragged), or a lone wall end, turns about its far end at Allowed
 * Angles (Chief's Extend/Change Angle; Shift 45°/90°, Ctrl unrestricted). At a T
 * only the end of the wall teeing in moves (Chief): the wall it meets stays
 * straight and whole and the joint slides along it (where the owner's
 * Allowed Angle ray crosses it, or straight across from the pointer when
 * `ownerId` is that wall), between the T's next to it (a wall split there
 * stays straight the same way: its pieces never turn around), and where two
 * such walls cross the joint stays: also where two walls tee into a whole
 * wall from both sides in a straight line, as at the four-way joint of
 * those walls split there (Chief's manual does not say; they cross it as
 * one wall would); walls teeing in from both sides at an angle slide
 * along it together, as they do where it is split. Walls on locked or hidden
 * layers move with the corner too ("Locking a layer does not prevent
 * objects on that layer from being modified", Chief: Layer Attributes), a
 * connected end dragged less than the wall's thickness snaps back to its
 * corner (Chief: Editing Walls > Wall Length), and no wall is ever dragged
 * onto its own far end. Where the joint is dropped, collinear walls of one
 * specification meeting end to end merge (Auto Merge Collinear Walls), also
 * back where it started: Chief removes a wall break by dragging the end at
 * it away and back.
 */
export function jointDrag(app: App, from: Vec2, ownerId?: string): DragSession {
  const levelId = app.levelId;
  let current = { ...from };
  const ends = endsAt(app, levelId, from);
  // A wall running whole through the joint (a T on its middle) stays as it is.
  const hosts = wholeThrough(app, levelId, from);
  const host = hosts.find((h) => h.wall.id === ownerId)?.wall;
  const owner = host ? undefined : (ends.find((e) => e.id === ownerId) ?? (ends.length === 1 ? ends[0] : undefined));
  const farOf = (e: WallEnd): Vec2 => {
    const w = app.store.wall(e.id)!;
    return e.end === 'a' ? { ...w.b } : { ...w.a };
  };
  const through = [...throughWalls(app, from, ends, farOf, hosts.length), ...hosts.map((h) => h.line)];
  const line = through[0] as ThroughWall | undefined;
  const held = !!line && (line.lo > line.hi || through.some((x) => Math.abs(cross(x.u, line.u)) >= IN_LINE));
  // The owner turns about its far end, unless it is a piece of the wall the joint slides along.
  const anchor = owner && !(line && Math.abs(cross(line.u, sub(farOf(owner), line.a))) < POINT_EPS) ? farOf(owner) : null;
  /** The joint aimed at q, on the through wall: where the line from `anchor` through q crosses it, else straight across from q. */
  const onLine = (l: ThroughWall, q: Vec2, free: boolean): Vec2 => {
    const x = anchor && !free ? lineIntersect(anchor, sub(q, anchor), l.a, l.u) : null;
    const s = dot(sub(x ?? q, l.a), l.u);
    const along = (t: number): Vec2 => round3(add(l.a, scale(l.u, t)));
    const p = along(Math.min(l.hi, Math.max(l.lo, s)));
    // Rounding to thousandths can take a point on a slanted wall just past a
    // limit, where tooShort would refuse it: then it stays a hair inside.
    const t = dot(sub(p, l.a), l.u);
    return t < l.lo ? along(l.lo + 1e-3) : t > l.hi ? along(l.hi - 1e-3) : p;
  };
  // Wall ends join other walls within the wall's thickness (Chief: Connecting Walls > Wall Snapping).
  const thick = ends.map((e) => app.store.wall(e.id)!.thickness);
  const join = Math.max(1, host ? host.thickness : owner ? app.store.wall(owner.id)!.thickness : Math.max(0, ...thick));
  // The joint never lands on the far end of a wall it stretches: the wall would vanish with its doors and windows.
  const fars = ends.map((e, i) => ({ p: farOf(e), min: minWallLength(app, thick[i]) }));
  // Nor does it turn a wall so that a wall teeing into it would vanish or turn around.
  const stems = ends.map((e) => stemsOf(app, levelId, e.id));
  const tooShort = (q: Vec2): boolean => fars.some((f, i) => dist(q, f.p) < f.min || stemsCollapse(stems[i], f.p, q));
  const anchors = anchorOpenings(app.store.data, ends.map((e) => e.id));
  return {
    move(p: Vec2, e: ToolPointer) {
      if (!ends.length || held) return;
      let target: Vec2;
      if ((ends.length > 1 || hosts.length) && !e.ctrl && dist(p, from) < join) target = { ...from };
      else {
        const opts: WallSnapOptions = { from: anchor, ...drawSnap(e), preferAngle: true, joinDistance: join, ignore: [current] };
        // With Ctrl the joint goes straight across from the pointer onto the through wall.
        const place = (q: Vec2): Vec2 => (line ? onLine(line, e.ctrl ? p : q, e.ctrl) : q);
        target = place(e.snap(opts).point);
        if (tooShort(target)) {
          const free: WallSnapOptions = { ...opts, joints: false };
          target = place(e.snap(free).point);
        }
        if (tooShort(target)) return;
      }
      if (dist(target, current) < 1e-6) return;
      setEnds(app.store.data, ends, target);
      restoreOpenings(app.store.data, anchors);
      current = { ...target };
    },
    end() {
      if (!ends.length) return;
      // Walls meet anew where the joint moved; where it stayed, only the wall
      // whose end was dragged asks to merge (dragged away and back, Chief's
      // way to remove a break), never the walls at a T a wall teeing in was
      // dragged along.
      const moved = dist(current, from) > 1e-6;
      const ids = moved ? ends.map((x) => x.id) : owner ? [owner.id] : ownerId ? [] : ends.map((x) => x.id);
      if (ids.length) requestWallMerge(app.store.data, levelId, current, ids);
    },
  };
}

/**
 * Is p where two facets of one curved wall meet? That is no corner: Chief
 * edits a curved wall as one arc, with corners only at its two ends.
 */
function facetJoint(app: App, levelId: string, p: Vec2): boolean {
  const ends = endsAt(app, levelId, p);
  if (ends.length < 2) return false;
  const curves = new Set(ends.map((e) => app.store.wall(e.id)?.curve?.id));
  return curves.size === 1 && !curves.has(undefined);
}

function jointNear(app: App, screen: Vec2, tolPx = 8): Vec2 | null {
  let best: Vec2 | null = null;
  let bestD = tolPx;
  const editable = selectableWalls(app);
  for (const w of app.store.wallsOn(app.levelId)) {
    if (editable && !editable.has(w.id)) continue;
    for (const q of [w.a, w.b]) {
      const s = app.editor.planToScreen(q);
      const d = Math.hypot(s.x - screen.x, s.y - screen.y);
      if (d < bestD && !(w.curve && facetJoint(app, app.levelId, q))) {
        best = q;
        bestD = d;
      }
    }
  }
  return best ? { ...best } : null;
}

// ---------------------------------------------------------------------------
// Moving and turning walls

/** The Rotate handle sits this many screen pixels beside a selected wall (as the editor's group rotate handle). */
const ROTATE_PX = 18;

/** A number written on the plan: its middle and half its width and height, in screen px. */
interface NumberBox {
  at: Vec2;
  half: Vec2;
}

/**
 * The temporary dimensions of a selected wall (wallTempDims in
 * features/annotations/tempdims.ts; its overlay draws them and takes a press
 * on one to type a new distance): from each face to the nearest parallel
 * wall beside it, 30% along the stretch they share, with the distance written
 * halfway across in 11 px figures (a press within 5 px of the number or 4 px
 * of the line is the dimension's). Walls at any distance count, so none is
 * missed. `out` and `reach` are how far the number and the far end of the
 * line are from the wall's centreline (plan, signed along its left normal).
 */
function tempDimSpots(app: App, w: Wall): { a: Vec2; b: Vec2; label: NumberBox; out: number; reach: number }[] {
  const u = norm(sub(w.b, w.a));
  const n = perp(u);
  const L = dist(w.a, w.b);
  const h = w.thickness / 2;
  const best = new Map<number, { gap: number; s0: number; s1: number }>();
  for (const o of app.store.wallsOn(w.levelId)) {
    if (o.id === w.id || Math.abs(cross(norm(sub(o.b, o.a)), u)) > 0.0175) continue;
    const dc = dot(sub(o.a, w.a), n);
    const gap = Math.abs(dc) - h - o.thickness / 2;
    const ta = dot(sub(o.a, w.a), u);
    const tb = dot(sub(o.b, w.a), u);
    const s0 = Math.max(0, Math.min(ta, tb));
    const s1 = Math.min(L, Math.max(ta, tb));
    if (gap < 0.5 || s1 - s0 < 1) continue;
    const side = dc > 0 ? 1 : -1;
    const cur = best.get(side);
    if (!cur || gap < cur.gap) best.set(side, { gap, s0, s1 });
  }
  return [...best].map(([side, b]) => {
    const a = add(add(w.a, scale(u, b.s0 + (b.s1 - b.s0) * 0.3)), scale(n, side * h));
    const pb = add(a, scale(n, side * b.gap));
    const label = { at: app.editor.planToScreen(scale(add(a, pb), 0.5)), half: v((formatLength(b.gap).length * 11 * 0.6) / 2 + 5, 11 * 0.75 + 3) };
    return { a: app.editor.planToScreen(a), b: app.editor.planToScreen(pb), label, out: side * (h + b.gap / 2), reach: side * (h + b.gap) };
  });
}

/**
 * Where a selected straight wall's Rotate handle goes: beside its middle,
 * opposite its length dimension. A press on a temporary dimension types a
 * new distance for it instead, so the handle never sits on one: where one
 * is in the way it goes to the nearest clear place beside the middle of
 * either side, past a dimension's number (or the length dimension's) or the
 * end of its line, or a little along the wall.
 */
function rotateHandleAt(app: App, w: Wall): Vec2 {
  const zoom = Math.max(app.editor.zoom, 0.01);
  const u = norm(sub(w.b, w.a));
  const n = perp(u);
  const L = dist(w.a, w.b);
  const h = w.thickness / 2;
  const at = (along: number, out: number): Vec2 => add(add(w.a, scale(u, along)), scale(n, out));
  const home = at(L / 2, -(h + ROTATE_PX / zoom));
  // A press this far from a handle's middle (either way, screen px) takes it (the editor's handleAt), and 2 px to spare.
  const grab = handlePixels(editPrefs(app.prefs).handleSize) / 2 + 3 + 2;
  const dims = tempDimSpots(app, w);
  // The wall's own length dimension (lengthDimension): its 12 px number on the middle of its line, ROTATE_PX out on the left.
  const own: NumberBox = { at: app.editor.planToScreen(at(L / 2, h + ROTATE_PX / zoom)), half: v((formatLength(L).length * 12 * 0.6) / 2 + 4, 8) };
  const boxes = [own, ...dims.map((d) => d.label)];
  const clear = (p: Vec2): boolean => {
    const s = app.editor.planToScreen(p);
    const offBoxes = boxes.every((b) => Math.abs(s.x - b.at.x) > b.half.x + grab || Math.abs(s.y - b.at.y) > b.half.y + grab);
    return offBoxes && dims.every((d) => closestOnSegment(s, d.a, d.b).d > 4 + grab);
  };
  // Past a number or a line's end across the wall: how far it reaches along the normal, then a handle's grab.
  const past = (out: number, px: number): number => Math.sign(out) * (Math.abs(out) + (px + grab) / zoom);
  const across = (b: NumberBox): number => Math.abs(n.x) * b.half.x + Math.abs(n.y) * b.half.y;
  const outs = [-(h + ROTATE_PX / zoom), past(h + ROTATE_PX / zoom, across(own))];
  for (const d of dims) outs.push(past(d.out, across(d.label)), past(d.reach, 4));
  const places: Vec2[] = [];
  for (let k = -3; k <= 3; k++) {
    const along = L / 2 + (k * ROTATE_PX) / zoom;
    if (along > 0 && along < L) for (const out of outs) places.push(at(along, out));
  }
  places.sort((p, q) => dist(p, home) - dist(q, home));
  return places.find(clear) ?? home;
}

/**
 * Remember wall `id`, the walls joined at its ends and their doors, windows
 * and wall material regions as they are; the returned function puts them
 * back. A drag starts every move from them, so the walls it moves are fixed
 * when it starts and moving over other corners never drags their walls along.
 */
function keepWall(app: App, id: string): (d: PlanData) => void {
  const d0 = app.store.data;
  const w = findWall(d0, id)!;
  const others = new Set([id]);
  const ids = new Set([id, ...[...wallsWithEndAt(d0, w.levelId, w.a, others), ...wallsWithEndAt(d0, w.levelId, w.b, others)].map((x) => x.id)]);
  const base = d0.walls.filter((x) => ids.has(x.id)).map((x) => ({ id: x.id, a: { ...x.a }, b: { ...x.b } }));
  const offsets = d0.openings.filter((o) => ids.has(o.wallId)).map((o) => ({ id: o.id, offset: o.offset }));
  const spans = (d0.wallRegions ?? []).filter((r) => ids.has(r.wallId)).map((r) => ({ id: r.id, s0: r.s0, s1: r.s1 }));
  const c0 = w.curve ? { ...w.curve } : null;
  return (d) => {
    for (const b of base) {
      const x = findWall(d, b.id);
      if (!x) continue;
      x.a = { ...b.a };
      x.b = { ...b.b };
    }
    for (const o of offsets) {
      const x = d.openings.find((q) => q.id === o.id);
      if (x) x.offset = o.offset;
    }
    for (const r of spans) {
      const x = d.wallRegions?.find((q) => q.id === r.id);
      if (x) Object.assign(x, { s0: r.s0, s1: r.s1 });
    }
    const x = findWall(d, id);
    if (x?.curve && c0) {
      x.curve.cx = c0.cx;
      x.curve.cy = c0.cy;
    }
  };
}

/** Turn a wall by `angle` (radians, clockwise on screen) about a point. */
function turnWall(w: Wall, angle: number, about: Vec2): void {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const rot = (p: Vec2): Vec2 => {
    const x = p.x - about.x;
    const y = p.y - about.y;
    return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
  };
  w.a = rot(w.a);
  w.b = rot(w.b);
  rotateCurve(w, angle, about);
}

/**
 * Dragging a wall's Rotate handle turns it about its middle; with Angle
 * Snaps on the wall snaps to Allowed Angles (its direction, not the amount
 * it turns; Shift 45°/90°), Ctrl turns it freely (Chief: Rotating Objects).
 * The walls joined at its corners extend or contract along their own lines
 * to stay joined.
 */
function turnSession(app: App, id: string, about: Vec2, start: Vec2): DragSession {
  const w = app.store.wall(id);
  if (!w) return { move() {} };
  const was = { a: { ...w.a }, b: { ...w.b } };
  const reset = keepWall(app, id);
  const from = Math.atan2(start.y - about.y, start.x - about.x);
  const dir = Math.atan2(w.b.y - w.a.y, w.b.x - w.a.x);
  const stems = stemsOf(app, w.levelId, id);
  /** Turn the wall by `angle`: false when a wall teeing into it would vanish or turn around. */
  const apply = (angle: number): boolean => {
    const d = app.store.data;
    reset(d);
    const x = findWall(d, id);
    if (!x) return true;
    turnWall(x, angle, about);
    editOf(d).moved.add(id);
    followTurnedWalls(d, new Map([[id, was]]));
    return !stemsCollapse(stems, x.a, x.b);
  };
  let last = 0;
  let good = 0;
  return {
    move(p, e) {
      let angle = Math.atan2(p.y - about.y, p.x - about.x) - from;
      if (!e.ctrl && app.prefs.get('snapAngles') !== false) {
        const step = e.shift ? Math.PI / 4 : Math.PI / 12;
        angle = Math.round((dir + angle) / step) * step - dir;
      }
      if (Math.abs(angle - last) < 1e-9) return;
      last = angle;
      // A turn that would make a wall teeing in vanish stops the wall at the last angle it could take.
      if (apply(angle)) good = angle;
      else apply(good);
    },
  };
}

/**
 * How far the Move handle moves a wall whose normal is `n` (Chief: Moving
 * Objects; Edit Handles for Walls): perpendicular to itself in steps of the
 * snap grid (1/16" with Grid Snaps off), sticking at its original position
 * with Object Snaps on. With Alt (the Alternate behaviour) it moves in any
 * direction at Allowed Angles (Shift 45°/90°), or along or across itself
 * with Angle Snaps off. Ctrl removes the restrictions.
 */
function moveDelta(app: App, n: Vec2, start: Vec2, p: Vec2, e: ToolPointer): Vec2 {
  const raw = sub(p, start);
  const free = e.ctrl;
  const grid = app.prefs.get('snapGrid') === false ? 1 / 16 : Number(app.prefs.get('grid')) || 1;
  const snapped = (dir: Vec2): Vec2 => {
    const along = dot(raw, dir);
    return scale(dir, free ? along : Math.round(along / grid) * grid);
  };
  let delta: Vec2;
  if (!e.alt) delta = snapped(n);
  else if (free) delta = raw;
  else if (app.prefs.get('snapAngles') === false) delta = Math.abs(dot(raw, n)) >= Math.abs(cross(n, raw)) ? snapped(n) : snapped(perp(n));
  else delta = sub(e.snap({ from: start, angleStep: e.shift ? Math.PI / 4 : undefined, joints: false, walls: false, points: false }).point, start);
  const moved = e.alt ? len(raw) : Math.abs(dot(raw, n));
  // The original position is a snap point: the wall sticks there within the Snap Distance (Preferences > Snap Properties).
  if (!free && app.prefs.get('snapObjects') !== false && moved < editPrefs(app.prefs).snapDistance / Math.max(app.editor.zoom, 0.01)) return v(0, 0);
  return delta;
}

/**
 * What the edit in progress did to walls: the walls it turned and the
 * corners they keep, the walls it pasted, the walls it moved or turned, and
 * the pieces of split walls moved as one with the first of them in the move
 * under way (one pass over the selection: a pass with another selection, or
 * one that comes back to a wall, is the next move, as each step of a drag).
 * The rotations of a selection arrive one wall at a time; after each one the
 * walls that stayed extend or contract along their own lines to stay joined
 * (Make Parallel/Perpendicular, Transform, the group rotate handle), worked
 * out so that every frame of a drag shows what its drop will hold. Pasted
 * copies that turn (Transform/Replicate) leave the walls they meet alone.
 * The edit ends with the commit or drag (the normalizer below runs at the
 * end of each).
 */
let edit: { d: PlanData; turns: TurnedCorners; pasted: Set<string>; moved: Set<string>; runs: RunPass } | null = null;

/** One move of a selection: the walls it went over and those it moved with another (the pieces of a run). */
interface RunPass {
  walls: Wall[];
  moving: readonly EntityRef[] | null;
  seen: Set<string>;
  moved: Set<string>;
}

const newPass = (walls: Wall[], moving: readonly EntityRef[] | null): RunPass => ({ walls, moving, seen: new Set(), moved: new Set() });

function editOf(d: PlanData): NonNullable<typeof edit> {
  if (edit?.d !== d) edit = { d, turns: new TurnedCorners(), pasted: new Set(), moved: new Set(), runs: newPass(d.walls, null) };
  return edit;
}

/** The move under way when wall `id` of the selection `moving` moves (see `edit`). */
function passOf(d: PlanData, id: string, moving: readonly EntityRef[]): RunPass {
  const e = editOf(d);
  if (e.runs.walls !== d.walls || e.runs.moving !== moving || e.runs.seen.has(id)) e.runs = newPass(d.walls, moving);
  e.runs.seen.add(id);
  return e.runs;
}

// The edit is over. Auto Merge Collinear Walls: a wall it moved, turned or
// pasted merges with a collinear wall of one specification that stayed where
// it is and that it now meets end to end (walls moved together keep the
// breaks between them, as Add Break left them; a wall teeing in there
// stays a T).
registerNormalizer((d) => {
  if (edit?.d !== d) return;
  const { moved, pasted } = edit;
  edit = null;
  const went = new Set([...moved, ...pasted]);
  for (const id of went) {
    const w = findWall(d, id);
    if (!w || dist(w.a, w.b) < 1e-6) continue;
    const u = norm(sub(w.b, w.a));
    const inLine = (x: Wall): boolean => dist(x.a, x.b) > 1e-6 && Math.abs(cross(u, norm(sub(x.b, x.a)))) < IN_LINE;
    for (const p of [w.a, w.b]) if (wallsWithEndAt(d, w.levelId, p, went).some(inLine)) requestWallMerge(d, w.levelId, p, [w.id]);
  }
});

// Lock Start / Center / End only says which point a typed Length or Angle keeps in place, so walls locked differently
// still merge (the merged wall keeps the kept wall's). A wall turned around (to merge) keeps the same end locked.
registerWallMergeSpec((_w, spec) => void delete spec.lock);
registerWallReverseHook((_d, w) => {
  if (w.lock === 'end') delete w.lock;
  else if (w.lock !== 'center') w.lock = 'end';
});

// ---------------------------------------------------------------------------
// Entity type

/** Painted overrides of an entity, keyed by slot ("left", "trim"...). */
function overridesOf(d: PlanData, id: string): Record<string, string> {
  const prefix = `${id}:`;
  const out: Record<string, string> = {};
  for (const [k, m] of Object.entries(d.materials)) if (k.startsWith(prefix)) out[k.slice(prefix.length)] = m;
  return out;
}

function applyOverrides(d: PlanData, id: string, slots: Record<string, string> | undefined): void {
  for (const [slot, m] of Object.entries(slots ?? {})) d.materials[`${id}:${slot}`] = m;
}

interface WallClip {
  wall: Wall;
  openings: Opening[];
  materials?: Record<string, string>;
  openingMaterials?: Record<string, Record<string, string>>;
}

registerEntityType({
  id: 'wall',
  title: (app, id) => wallTitle(app.store.wall(id)),
  exists: (app, id) => !!app.store.wall(id),
  levelOf: (app, id) => app.store.wall(id)?.levelId,
  // A selected wall merged into another (Auto Merge Collinear Walls) is selected as the wall it became part of.
  mergedId: (app, id) => app.store.wallMergedInto(id),
  remove: (d, id) => deleteWall(d, id),
  translate(d, id, delta, moving) {
    const w = findWall(d, id);
    if (!w) return;
    // The selected pieces of a wall split where others tee into it move as
    // the one wall Chief keeps (anchors.ts WallRun), all with the first of them.
    const runs = passOf(d, id, moving);
    if (runs.moved.has(id)) return;
    const movingWalls = new Set(moving.filter((r) => r.type === 'wall').map((r) => r.id));
    movingWalls.add(w.id);
    const run = wallRun(d, w, { has: (x: string) => movingWalls.has(x) && !runs.moved.has(x) });
    const own = new Set(run.walls.map((x) => x.wall.id));
    if (own.size > 1) for (const x of own) runs.moved.add(x);
    // A wall moved on its own (a nudge, Transform, Point to Point Move) while
    // joined across to walls that stay moves only perpendicular to itself,
    // so those joins stay square (Chief's Move handle; the 3D nudge does the same).
    const alone = moving.every((r) => r.type === 'wall' && own.has(r.id));
    const step = alone && !run.curved && joinedAcross(d, run, movingWalls) ? acrossWall(run, delta) : delta;
    if (len(step) < 1e-9) return;
    for (const x of own) editOf(d).moved.add(x);
    // The walls joined at its ends extend or contract along their own lines
    // (Chief: connected walls edit as an open polyline); their doors and
    // windows stay put.
    applyEndMoves(d, run, step, segmentMoves(d, run, step, movingWalls) ?? plainMoves(d, run, step, movingWalls));
    for (const x of run.walls) translateCurve(x.wall, step);
  },
  rotate(d, id, angle, about) {
    const e = editOf(d);
    e.moved.add(id);
    if (e.pasted.has(id)) {
      const w = findWall(d, id);
      if (!w) return;
      turnWall(w, angle, about);
      e.turns.moved(w);
      return;
    }
    // The walls that stayed keep their corners with the turned walls after every turn (see `edit`).
    const w = e.turns.wall(d, id);
    if (w) e.turns.turn(d, w, () => turnWall(w, angle, about));
  },
  copy(app, id) {
    const w = app.store.wall(id);
    if (!w) return null;
    const d = app.store.data;
    const openings = clone(d.openings.filter((o) => o.wallId === id));
    const materials = overridesOf(d, id);
    // Paint on the part of a side that looks into one room (a section) is the copy's side paint, as the side shows
    // it along its longest face: the copy looks into none of those rooms.
    for (const side of ['left', 'right'] as const) {
      const sections = Object.keys(materials).filter((slot) => slot.startsWith(`${side}@`));
      if (!sections.length) continue;
      let best: FaceSpan | null = null;
      for (const sp of faceSpans(app.store, w, side)) if (!best || sp.f1 - sp.f0 > best.f1 - best.f0) best = sp;
      const m = best ? paintedFace(d, id, side, best.room?.id ?? null) : materials[side];
      for (const slot of sections) delete materials[slot];
      if (m) materials[side] = m;
      else delete materials[side];
    }
    const clip: WallClip = {
      wall: clone(w),
      openings,
      materials,
      openingMaterials: Object.fromEntries(openings.map((o) => [o.id, overridesOf(d, o.id)])),
    };
    return clip;
  },
  paste(d, data, levelId, delta) {
    const src = data as WallClip;
    if (!src?.wall) return null;
    const { id: _id, levelId: _l, a, b, thickness, height, ...rawExtra } = src.wall;
    const extra = clone(rawExtra);
    void _id;
    void _l;
    if (extra.curve) {
      // The pasted facets of a curved wall make a new curved wall around the moved center.
      extra.curve = { ...extra.curve, id: pastedCurveId(extra.curve.id, levelId, delta), cx: extra.curve.cx + delta.x, cy: extra.curve.cy + delta.y };
    }
    const pa = add(a, delta);
    const pb = add(b, delta);
    // The pasted wall may be split where it crosses other walls (walls it meets at a T stay whole); where
    // it lands end to end on a collinear wall of one specification, they merge once it is placed (the normalizer above).
    const pieces = addWallPieces(d, levelId, pa, pb, thickness, height, extra, { merge: false });
    if (!pieces.length) return null;
    for (const p of pieces) {
      applyOverrides(d, p.id, src.materials);
      editOf(d).pasted.add(p.id);
    }
    const u = norm(sub(pb, pa));
    for (const o of src.openings ?? []) {
      const at = add(pa, scale(u, o.offset));
      const host = pieces.find((p) => closestOnSegment(at, p.a, p.b).d < 1);
      if (!host) continue;
      const id = newId('o');
      d.openings.push({ ...clone(o), id, wallId: host.id, offset: dist(host.a, at) });
      applyOverrides(d, id, src.openingMaterials?.[o.id]);
    }
    return pieces[0].id;
  },
  handles(app, id): Handle[] {
    const w = app.store.wall(id);
    if (!w) return [];
    const ends: Handle[] = [w.a, w.b].map((p) => ({
      p: { ...p },
      kind: 'corner' as const,
      cursor: 'crosshair',
      drag: (a: App) => jointDrag(a, { ...p }, id),
    }));
    if (w.curve) return ends.filter((h) => !facetJoint(app, w.levelId, h.p));
    // Chief's Rotate handle, beside the wall's middle (opposite its length dimension, clear of temporary dimensions).
    const mid = scale(add(w.a, w.b), 0.5);
    return [...ends, { p: rotateHandleAt(app, w), kind: 'rotate', drag: (a, start) => turnSession(a, id, mid, start) }];
  },
  drag(app, id, start) {
    const w = app.store.wall(id);
    if (!w) return null;
    const reset = keepWall(app, id);
    const only = new Set([id]);
    const stems = stemsOf(app, w.levelId, id);
    // The walls joined at its ends extend or contract along their own lines, and those teeing into it follow it;
    // false when one would vanish (or turn around).
    const apply = (delta: Vec2): boolean => {
      const d = app.store.data;
      reset(d);
      const x = findWall(d, id);
      if (!x || len(delta) < 1e-9) return true;
      const moves = segmentMoves(d, x, delta, only);
      if (!moves) return false;
      editOf(d).moved.add(id);
      applyEndMoves(d, x, delta, moves);
      translateCurve(x, delta);
      return !stemsCollapse(stems, x.a, x.b);
    };
    const n = perp(norm(sub(w.b, w.a)));
    let last: Vec2 = v(0, 0);
    return {
      move(p, e) {
        const delta = moveDelta(app, n, start, p, e);
        if (delta.x === last.x && delta.y === last.y) return;
        // A move that would make a wall vanish stops the wall where it was.
        if (apply(delta)) last = delta;
        else apply(last);
      },
    };
  },
  overlay(app, id, d) {
    const w = app.store.wall(id);
    if (!w) return;
    if (w.curve) {
      // A curved wall shows its radius and arc length once, not a dimension per facet.
      const ch = curveChain(app.store.data, w.curve.id);
      if (ch && ch.walls[0]?.id === id) drawCurveReadout(app, d, ch, w.thickness);
      return;
    }
    lengthDimension(app, d, w.a, w.b, w.thickness);
  },
});

// Pressing on a wall near one of its corners and dragging reshapes the walls
// that meet there; the wall pressed turns about its far end. A press on
// empty space or a room near a corner is a marquee (Chief).
registerFeature({
  id: 'walls',
  init(app) {
    app.editor.pressHooks.push((a, e, hit) => {
      if (hit?.type !== 'wall') return null;
      const j = jointNear(a, e.screen);
      if (!j) return null;
      const w = a.store.wall(hit.id);
      // The wall pressed when it ends at the corner, or runs whole through it (a T on its middle: the corner slides along it).
      const owner = w && (samePoint(w.a, j) || samePoint(w.b, j) || closestOnSegment(j, w.a, w.b).d < POINT_EPS) ? w.id : undefined;
      return () => jointDrag(a, j, owner);
    });
  },
});

// ---------------------------------------------------------------------------
// Plan drawer

registerDrawer({
  id: 'walls',
  order: 30,
  draw(app, d, level, opts) {
    const outlines = app.store.outlines(level.id);
    const openingsByWall = new Map<string, Opening[]>();
    for (const o of app.store.openingsOn(level.id)) {
      let list = openingsByWall.get(o.wallId);
      if (!list) openingsByWall.set(o.wallId, (list = []));
      list.push(o);
    }
    for (const w of app.store.wallsOn(level.id)) {
      const outline = outlines.get(w.id);
      if (!outline) continue;
      const kind = wallKinds.get(w.kind ?? 'wall');
      if (opts.ghost) {
        d.with({ layer: 'walls-ghost' }, () => {
          if (kind?.draw2d) kind.draw2d(app, d, w, outline, opts);
          else d.polygon(outlinePolygon(w, outline), { stroke: { color: '#a29e94', width: 1 } });
        });
        continue;
      }
      d.with({ layer: 'walls', ref: { type: 'wall', id: w.id }, pick: 1 }, () => {
        if (kind?.draw2d) {
          kind.draw2d(app, d, w, outline, opts);
          return;
        }
        const { pieces } = wallPieces(w, outline, openingsByWall.get(w.id) ?? []);
        for (const p of pieces) d.polygon(p.poly, { fill: WALL_FILL });
      });
    }
    if (opts.ghost) return;
    // A break between two walls in line (Add Break, Break Wall) shows as a line across the wall (Chief); the walls'
    // fills would hide where one ends and the next begins.
    d.with({ layer: 'walls', ref: null }, () => {
      for (const [a, b] of wallBreaks(app, level.id)) d.line(a, b, { color: STOCK.layerLine, width: 1 });
    });
  },
});

/**
 * Where two straight walls drawn as walls meet end to end in line with no
 * other wall there (a break: Add Break, Break Wall, older plans' pieces),
 * the line across the wall at the joint, face to face.
 */
function wallBreaks(app: App, levelId: string): [Vec2, Vec2][] {
  const walls = app.store.wallsOn(levelId);
  const outlines = app.store.outlines(levelId);
  const plain = (w: Wall): boolean => !w.curve && !wallKinds.get(w.kind ?? 'wall')?.draw2d && dist(w.a, w.b) > 1e-6;
  const ends = new Map<string, { w: Wall; end: 'a' | 'b' }[]>();
  for (const w of walls) {
    for (const end of ['a', 'b'] as const) {
      const k = `${Math.round(w[end].x * 10)},${Math.round(w[end].y * 10)}`;
      ends.set(k, [...(ends.get(k) ?? []), { w, end }]);
    }
  }
  const out: [Vec2, Vec2][] = [];
  for (const list of ends.values()) {
    if (list.length !== 2 || !samePoint(list[0].w[list[0].end], list[1].w[list[1].end])) continue;
    const [m, k] = list;
    if (m.w === k.w || !plain(m.w) || !plain(k.w)) continue;
    const p = m.w[m.end];
    const away = (e: { w: Wall; end: 'a' | 'b' }): Vec2 => norm(sub(e.w[e.end === 'a' ? 'b' : 'a'], p));
    if (Math.abs(cross(away(m), away(k))) >= IN_LINE || dot(away(m), away(k)) >= 0) continue;
    if (walls.some((x) => x !== m.w && x !== k.w && closestOnSegment(p, x.a, x.b).d < POINT_EPS)) continue;
    const o = outlines.get(m.w.id);
    if (o) out.push(m.end === 'a' ? [o.aLeft, o.aRight] : [o.bLeft, o.bRight]);
  }
  return out;
}

// ---------------------------------------------------------------------------
// 3D builder

/** Height of a top profile at distance s along the wall. */
function profileAt(profile: WallProfilePoint[], s: number): number {
  if (s <= profile[0].s) return profile[0].y;
  for (let i = 1; i < profile.length; i++) {
    const p = profile[i - 1];
    const q = profile[i];
    if (s <= q.s) return q.s - p.s < 1e-9 ? q.y : p.y + ((q.y - p.y) * (s - p.s)) / (q.s - p.s);
  }
  return profile[profile.length - 1].y;
}

/** The extra cuts of a wall (wallHooks.cuts) as cut-only openings. */
function wallCuts(plan: PlanData, w: Wall): Opening[] {
  const out: Opening[] = [];
  for (const h of wallHooks.cuts) {
    try {
      for (const c of h(plan, w)) out.push({ ...c, wallId: w.id, kind: 'opening' });
    } catch (err) {
      console.error('Wall cut hook failed', err);
    }
  }
  return out;
}

registerBuilder3D({
  id: 'walls',
  order: 10,
  build(ctx) {
    const store = ctx.store;
    const openingsByWall = new Map<string, Opening[]>();
    for (const o of store.data.openings) {
      let list = openingsByWall.get(o.wallId);
      if (!list) openingsByWall.set(o.wallId, (list = []));
      list.push(o);
    }
    for (const level of ctx.plan.levels) {
      const outlines = store.outlines(level.id);
      const elev = level.elevation;
      // Walls above the bottom level run down through the floor structure so the rim is closed.
      const y0 = store.levelBelow(level.id) ? elev - level.floorThickness : elev;
      const holes = y0 < elev ? ctx.floorHoles(level.id) : [];
      for (const w of store.wallsOn(level.id)) {
        const outline = outlines.get(w.id);
        if (!outline) continue;
        const kind = wallKinds.get(w.kind ?? 'wall');
        if (kind?.build3d) {
          kind.build3d(ctx, w, outline);
          continue;
        }
        const flatTop = elev + w.height;
        const rawProfile = firstHook(wallHooks.topProfile.map((h) => () => h(ctx, w)));
        const profile = rawProfile && rawProfile.length ? [...rawProfile].sort((p, q) => p.s - q.s) : null;
        const { u, n } = wallFrame(w);
        const sOf = (p: Vec2): number => dot(sub(p, w.a), u);
        const topAt = (p: Vec2): number => (profile ? profileAt(profile, sOf(p)) : flatTop);
        const face = (side: 'left' | 'right' | 'end'): string => firstHook(wallHooks.faceMaterial.map((h) => () => h(w, side))) ?? 'paint-white';
        const left = ctx.mat(`${w.id}:left`, face('left'));
        const right = ctx.mat(`${w.id}:right`, face('right'));
        const end = ctx.mat(null, face('end'));
        const sideKind = (out: Vec2): 'left' | 'right' | 'end' => {
          const k = dot(out, n);
          return k > 0.7 ? 'left' : k < -0.7 ? 'right' : 'end';
        };
        const side = (_i: number, out: Vec2): THREE.Material => {
          const k = sideKind(out);
          return k === 'left' ? left : k === 'right' ? right : end;
        };
        const surfaces = {
          sideSurface: (_i: number, out: Vec2): string | null => {
            const k = sideKind(out);
            return k === 'end' ? null : `${w.id}:${k}`;
          },
        };
        const meta = { layer: 'walls', ref: { type: 'wall', id: w.id }, levelId: level.id };
        /** Add a piece from ya up to yb, or up to the top profile when yb is null. */
        const addPiece = (poly: Vec2[], ya: number, yb: number | null): void => {
          if (yb !== null || !profile) {
            const top = yb ?? flatTop;
            if (top - ya < 0.01) return;
            const mesh = prismSides(poly, ya, top, side, end, end, surfaces);
            if (mesh) ctx.add(mesh, meta);
            return;
          }
          // Sloped top: cut the piece where the profile bends so each strip's top is planar.
          const ss = poly.map(sOf);
          const lo = Math.min(...ss);
          const hi = Math.max(...ss);
          const cuts = [lo, ...profile.map((p) => p.s).filter((s) => s > lo + 0.01 && s < hi - 0.01), hi];
          for (let i = 0; i + 1 < cuts.length; i++) {
            const strip = cuts.length === 2 ? poly : clipToStrip(poly, w, cuts[i], cuts[i + 1]);
            const mesh = prismSides(strip, ya, (p) => Math.max(ya, topAt(p)), side, end, end, surfaces);
            if (mesh) ctx.add(mesh, meta);
          }
        };
        const maxTop = (s0: number, s1: number): number => {
          if (!profile) return flatTop;
          let m = Math.max(profileAt(profile, s0), profileAt(profile, s1));
          for (const p of profile) if (p.s > s0 && p.s < s1) m = Math.max(m, p.y);
          return m;
        };
        const ownOpenings = openingsByWall.get(w.id) ?? [];
        const cuts = wallCuts(store.data, w);
        const { pieces, gaps } = wallPieces(w, outline, cuts.length ? [...ownOpenings, ...cuts] : ownOpenings);
        const seg = (s0: number, s1: number, ya: number, yb: number): void => {
          if (yb - ya < 0.01 || s1 - s0 < 0.01) return;
          ctx.addBlocker({ a: add(w.a, scale(u, s0)), b: add(w.a, scale(u, s1)), thickness: w.thickness, y0: ya, y1: yb });
        };
        for (const p of pieces) {
          addPiece(p.poly, y0, null);
          seg(p.s0, p.s1, y0, maxTop(p.s0, p.s1));
        }
        for (const g of gaps) {
          const o = g.opening;
          const top = maxTop(g.s0, g.s1);
          // No floor rim under a doorway entirely over a stairwell. Leaving
          // it here would put a solid bar across the final treads.
          const overHole = o.kind !== 'window' && o.sill === 0 && holes.some(h => g.rect.every(p => pointInPolygon(p, h)));
          const sillY = overHole ? y0 : elev + o.sill;
          const headY = Math.min(top, elev + o.sill + o.height);
          addPiece(g.rect, y0, sillY);
          addPiece(g.rect, headY, null);
          if (o.kind === 'window') seg(g.s0, g.s1, y0, top);
          else {
            seg(g.s0, g.s1, y0, sillY);
            seg(g.s0, g.s1, headY, top);
          }
        }
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Tools: Straight Exterior Wall, Straight Interior Wall, Room Divider, Rectangular Room

import { toolWallType } from './common';

registerTool(
  chainTool({
    id: 'wall',
    label: 'Wall',
    key: 'w',
    order: 0,
    kind: null,
    settings: exteriorSettings,
    menu: 'Build/Walls',
    icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="6" width="13" height="4" fill="currentColor"/></svg>',
  }),
);

registerTool(
  chainTool({
    id: 'interior-wall',
    label: 'Interior Wall',
    key: 'i',
    order: 5,
    kind: null,
    settings: interiorSettings,
    menu: 'Build/Walls',
    icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="6.75" width="13" height="2.5" fill="currentColor"/></svg>',
  }),
);

const dividerSettings: NewWallSettings = { thickness: null, height: null, kind: 'divider', interior: true };

registerTool(
  chainTool({
    id: 'divider',
    label: 'Room Divider',
    order: 20,
    kind: 'divider',
    settings: dividerSettings,
    menu: 'Build/Walls',
    noun: 'a room divider',
    dashed: true,
    icon: '<svg viewBox="0 0 16 16"><path d="M1.5 8h13" stroke="currentColor" stroke-width="1.6" stroke-dasharray="3 2"/></svg>',
  }),
);

// Room: drag (or click-click) a rectangle to create four joined walls.
const roomState = { start: null as Vec2 | null, end: null as Vec2 | null, dragging: false };

function roomRect(a: Vec2, b: Vec2): Vec2[] {
  return [v(a.x, a.y), v(b.x, a.y), v(b.x, b.y), v(a.x, b.y)];
}

const roomTool: Tool = {
  id: 'room-rect',
  label: 'Room',
  group: 'walls',
  menu: 'Build/Walls',
  order: 10,
  icon: '<svg viewBox="0 0 16 16"><rect x="2" y="3" width="12" height="10" fill="none" stroke="currentColor" stroke-width="2"/></svg>',
  hint: () => (roomState.start ? 'Release (or click) at the opposite corner. Esc cancels.' : 'Drag a rectangle to create a room enclosed by four walls.'),
  deactivate() {
    roomState.start = null;
    roomState.end = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      roomState.start = null;
      return;
    }
    const p = e.snap().point;
    if (roomState.start && !roomState.dragging) {
      createRoom(app, roomState.start, p);
      return;
    }
    roomState.start = p;
    roomState.end = p;
    roomState.dragging = true;
  },
  pointerMove(_app, e) {
    const p = e.snap().point;
    if (roomState.start) roomState.end = p;
  },
  pointerUp(app, e) {
    if (!roomState.start || e.button !== 0) return;
    roomState.dragging = false;
    const p = e.snap().point;
    if (Math.abs(p.x - roomState.start.x) >= 12 && Math.abs(p.y - roomState.start.y) >= 12) createRoom(app, roomState.start, p);
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && roomState.start) {
      roomState.start = null;
      roomState.end = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const a = roomState.start;
    const b = roomState.end;
    if (!a || !b) return;
    const pts = roomRect(a, b);
    const kind = exteriorSettings.kind;
    const t = wallThickness(app, kind, exteriorSettings);
    d.polygon(pts, { fill: 'rgba(47,125,225,0.10)', stroke: kind === 'divider' ? { color: PREVIEW, width: 1.5, dash: [6, 4] } : { color: PREVIEW, planWidth: t } });
    if (Math.abs(b.x - a.x) >= 1) lengthDimension(app, d, b.y > a.y ? pts[1] : pts[0], b.y > a.y ? pts[0] : pts[1], t);
    if (Math.abs(b.y - a.y) >= 1) lengthDimension(app, d, b.x > a.x ? pts[2] : pts[1], b.x > a.x ? pts[1] : pts[2], t);
  },
  idleProps: (app) => newWallFields(app, null, exteriorSettings, 'New walls'),
};
registerTool(roomTool);

function createRoom(app: App, a: Vec2, b: Vec2): void {
  roomState.start = null;
  roomState.end = null;
  roomState.dragging = false;
  if (Math.abs(b.x - a.x) < 12 || Math.abs(b.y - a.y) < 12) return;
  const pts = roomRect(a, b);
  const kind = exteriorSettings.kind;
  const t = wallThickness(app, kind, exteriorSettings);
  const h = wallHeight(app, kind, exteriorSettings);
  // The Straight Exterior Wall tool's walls, with its Wall Type.
  const extra = { ...(kind === 'wall' ? {} : { kind }), ...toolWallType(exteriorSettings, kind) };
  app.store.commit((d) => {
    for (let i = 0; i < 4; i++) addWallPieces(d, app.levelId, pts[i], pts[(i + 1) % 4], t, h, extra);
  });
}

// The rest of the Wall family and the Wall Specification panels.
import './footing';
import './general';
import './tools';
import './hatching';
import './regions';
